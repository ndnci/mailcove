//! End-to-end tests: real SMTP sessions against an in-memory database, the HTTP router called
//! in-process, and a local webhook receiver.

use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::routing::post;
use axum::Router;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tower::ServiceExt;

use crate::config::{Config, Mode};
use crate::smtp::client::{self, Outgoing};
use crate::state::AppState;

async fn boot(mode: Mode) -> (AppState, SocketAddr, Router) {
    let (state, smtp, _, router) = boot_with_imap(mode).await;
    (state, smtp, router)
}

/// Same as `boot`, with the IMAP listener on; returns `(state, smtp, imap, router)`.
pub(crate) async fn boot_with_imap(mode: Mode) -> (AppState, SocketAddr, SocketAddr, Router) {
    let mut config = Config { mode, ..Default::default() };
    config.smtp.listen = "127.0.0.1:0".into();
    config.imap.listen = Some("127.0.0.1:0".into());
    config.http.listen = "127.0.0.1:8025".into();
    let db = crate::db::test_pool().await;
    crate::store::projects::ensure_default(&db).await.unwrap();
    let state = AppState::new(config, db, None).unwrap();
    let smtp = crate::smtp::start(state.clone()).await.unwrap();
    let imap = crate::imap::start(state.clone()).await.unwrap().expect("IMAP is enabled");
    crate::webhooks::spawn(state.clone());
    let router = crate::api::router(state.clone());
    (state, smtp, imap, router)
}

pub(crate) async fn call(router: &Router, req: Request<Body>) -> (StatusCode, Value, axum::http::HeaderMap) {
    let res = router.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = axum::body::to_bytes(res.into_body(), 10 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null), headers)
}

pub(crate) fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

pub(crate) fn json_req(method: &str, uri: &str, body: Value, cookie: Option<&str>, csrf: bool) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri).header(header::CONTENT_TYPE, "application/json");
    if let Some(c) = cookie {
        b = b.header(header::COOKIE, c);
    }
    if csrf {
        b = b.header("x-mailcove-request", "1");
    }
    b.body(Body::from(body.to_string())).unwrap()
}

const SIGNUP: &str = "From: App <app@example.com>\r\nTo: Bob <bob@example.com>\r\nSubject: Your code\r\n\r\nYour verification code is 731905.\r\nhttps://app.example.com/magic?t=1\r\n";

#[tokio::test]
async fn smtp_to_wait_api_and_webhook() {
    let (state, smtp, router) = boot(Mode::Local).await;

    // Local webhook receiver.
    let (tx, mut rx) = mpsc::unbounded_channel::<(String, Value)>();
    let receiver = Router::new().route(
        "/hook",
        post(move |headers: axum::http::HeaderMap, body: String| {
            let tx = tx.clone();
            async move {
                let sig = headers.get("x-mailcove-signature").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
                tx.send((sig, serde_json::from_str(&body).unwrap())).unwrap();
                StatusCode::OK
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hook_addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, receiver).await.unwrap() });
    let (status, hook, _) = call(
        &router,
        json_req(
            "POST",
            "/api/v1/projects/default/webhooks",
            json!({ "name": "ci", "url": format!("http://{hook_addr}/hook") }),
            None,
            false,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{hook}");

    // Start waiting before the message is sent.
    let waiter = {
        let router = router.clone();
        tokio::spawn(async move { call(&router, get("/api/v1/projects/default/messages/wait?to=bob@example.com&timeout=10s")).await })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let to = vec!["bob@example.com".to_string()];
    let reply = client::send(&smtp.to_string(), Outgoing { from: "app@example.com", to: &to, data: SIGNUP.as_bytes(), credentials: None })
        .await
        .unwrap();
    assert!(reply.starts_with("250"));

    let (status, body, _) = waiter.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    let message = &body["messages"][0];
    assert_eq!(message["subject"], "Your code");
    assert_eq!(message["codes"][0], "731905");
    assert_eq!(message["links"][0], "https://app.example.com/magic?t=1");

    let (sig, payload) = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await.expect("webhook delivered").unwrap();
    assert!(sig.starts_with("sha256="));
    assert_eq!(payload["event"], "messages.received");
    assert_eq!(payload["count"], 1);
    assert_eq!(payload["messages"][0]["codes"][0], "731905");

    // Search and assertions.
    let (status, page, _) = call(&router, get("/api/v1/projects/default/messages?q=verification")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 1);
    let (status, result, _) =
        call(&router, json_req("POST", "/api/v1/projects/default/assert", json!({ "to": "bob@example.com", "count": 2 }), None, false))
            .await;
    assert_eq!(status, StatusCode::EXPECTATION_FAILED);
    assert_eq!(result["actual"], 1);

    // HTML preview is sandboxed.
    let id = message["id"].as_str().unwrap();
    let res = router.clone().oneshot(get(&format!("/api/v1/messages/{id}/html"))).await.unwrap();
    let csp = res.headers().get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap();
    assert!(csp.contains("sandbox"));
    assert!(!csp.contains("allow-scripts"));
    drop(state);
}

#[tokio::test]
async fn temporary_inbox_routing_and_simulation() {
    let (_state, smtp, router) = boot(Mode::Local).await;
    let (status, created, _) = call(
        &router,
        json_req(
            "POST",
            "/api/v1/projects/default/inboxes",
            json!({ "temporary": true, "ttl": "1h", "recipient_patterns": ["*@ci-7.test"], "with_credentials": true }),
            None,
            false,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let slug = created["inbox"]["slug"].as_str().unwrap().to_string();
    let user = created["credentials"]["username"].as_str().unwrap().to_string();
    let pass = created["credentials"]["password"].as_str().unwrap().to_string();

    // Routed by recipient pattern.
    let to = vec!["eve@ci-7.test".to_string()];
    client::send(&smtp.to_string(), Outgoing { from: "a@b.c", to: &to, data: b"Subject: pattern\r\n\r\nx\r\n", credentials: None })
        .await
        .unwrap();
    // Routed by credentials.
    let to = vec!["zed@example.com".to_string()];
    client::send(
        &smtp.to_string(),
        Outgoing { from: "a@b.c", to: &to, data: b"Subject: creds\r\n\r\nx\r\n", credentials: Some((&user, &pass)) },
    )
    .await
    .unwrap();
    let (_, page, _) = call(&router, get(&format!("/api/v1/projects/default/messages?inbox={slug}"))).await;
    assert_eq!(page["total"], 2, "{page}");

    // Wrong password is rejected.
    let bad = client::send(
        &smtp.to_string(),
        Outgoing { from: "a@b.c", to: &to, data: b"Subject: x\r\n\r\nx\r\n", credentials: Some((&user, "nope")) },
    )
    .await;
    assert!(bad.is_err());

    // Simulated permanent rejection.
    let (status, _, _) = call(
        &router,
        json_req(
            "PATCH",
            &format!("/api/v1/projects/default/inboxes/{slug}"),
            json!({ "simulation": { "enabled": true, "reject_rate": 100, "reject_code": 554 } }),
            None,
            false,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let err = client::send(
        &smtp.to_string(),
        Outgoing { from: "a@b.c", to: &to, data: b"Subject: x\r\n\r\nx\r\n", credentials: Some((&user, &pass)) },
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("554"), "{err}");
}

#[tokio::test]
async fn staging_requires_login_and_csrf() {
    let (_state, smtp, router) = boot(Mode::Staging).await;
    let (status, _, _) = call(&router, get("/api/v1/projects")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Unauthenticated SMTP is refused in staging mode.
    let to = vec!["x@y.z".to_string()];
    assert!(client::send(&smtp.to_string(), Outgoing { from: "a@b.c", to: &to, data: b"Subject: x\r\n\r\nx\r\n", credentials: None })
        .await
        .is_err());

    let (_, info, _) = call(&router, get("/api/v1/system")).await;
    assert_eq!(info["auth"]["needs_setup"], true);
    let (status, _, headers) = call(
        &router,
        json_req("POST", "/api/v1/auth/setup", json!({ "email": "admin@example.com", "password": "correct horse battery" }), None, false),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap().split(';').next().unwrap().to_string();
    assert!(headers.get(header::SET_COOKIE).unwrap().to_str().unwrap().contains("HttpOnly"));

    let req = Request::get("/api/v1/projects").header(header::COOKIE, &cookie).body(Body::empty()).unwrap();
    let (status, projects, _) = call(&router, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(projects[0]["slug"], "default");

    // Mutations need the CSRF header with cookie auth.
    let (status, body, _) = call(&router, json_req("POST", "/api/v1/projects", json!({ "name": "Shop" }), Some(&cookie), false)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "auth.csrf");
    let (status, _, _) = call(&router, json_req("POST", "/api/v1/projects", json!({ "name": "Shop" }), Some(&cookie), true)).await;
    assert_eq!(status, StatusCode::CREATED);

    // Project token scoped to "shop" as viewer.
    let (status, token, _) =
        call(&router, json_req("POST", "/api/v1/projects/shop/tokens", json!({ "name": "ci", "role": "viewer" }), Some(&cookie), true))
            .await;
    assert_eq!(status, StatusCode::CREATED);
    let secret = token["secret"].as_str().unwrap();
    let req = Request::get("/api/v1/projects").header(header::AUTHORIZATION, format!("Bearer {secret}")).body(Body::empty()).unwrap();
    let (_, visible, _) = call(&router, req).await;
    assert_eq!(visible.as_array().unwrap().len(), 1);
    let req = Request::delete("/api/v1/projects/shop/messages")
        .header(header::AUTHORIZATION, format!("Bearer {secret}"))
        .body(Body::empty())
        .unwrap();
    let (status, _, _) = call(&router, req).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let req =
        Request::get("/api/v1/projects/default").header(header::AUTHORIZATION, format!("Bearer {secret}")).body(Body::empty()).unwrap();
    let (status, _, _) = call(&router, req).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Wrong password.
    let (status, body, _) = call(
        &router,
        json_req("POST", "/api/v1/auth/login", json!({ "email": "admin@example.com", "password": "nope-nope-nope" }), None, false),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "auth.invalid_credentials");
}
