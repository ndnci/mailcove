//! Ensures `web/dist` exists so the server compiles before the UI is built. The placeholder
//! page tells developers how to build the real UI.

use std::path::Path;

fn main() {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist");
    println!("cargo:rerun-if-changed=../web/dist");
    if !dist.join("index.html").exists() {
        let _ = std::fs::create_dir_all(&dist);
        let _ = std::fs::write(
            dist.join("index.html"),
            "<!doctype html><meta charset=\"utf-8\"><title>Mailcove</title>\
             <p style=\"font-family:system-ui;padding:2rem\">The web UI is not built. Run <code>pnpm --filter mailcove-web build</code> \
             and rebuild the server, or use the API at <a href=\"/api/v1/system\">/api/v1</a>.</p>",
        );
    }
}
