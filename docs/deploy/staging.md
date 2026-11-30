# Staging server

A shared server for a team: sign-in required, SMTP authentication, TLS, retention.

## Compose

```sh
git clone https://github.com/ndnci/mailcove && cd mailcove
cp deploy/.env.example deploy/.env   # set the public URL and the first admin
docker compose -f deploy/docker-compose.staging.yml --env-file deploy/.env up -d
```

The [compose file](https://github.com/ndnci/mailcove/blob/main/deploy/docker-compose.staging.yml)
runs Mailcove in `staging` mode with STARTTLS on port 587, implicit TLS on 465, JSON logs, a
one-week retention, private-network webhooks disabled and optional OIDC.

## Reverse proxy

Publish port 8025 through your proxy with HTTPS and set:

```sh
MAILCOVE_HTTP__PUBLIC_URL=https://mail.staging.example.com
MAILCOVE_HTTP__TRUST_PROXY=true    # use X-Forwarded-For for rate limiting and the audit log
```

Server-Sent Events need buffering disabled. Caddy works out of the box:

```txt
mail.staging.example.com {
  reverse_proxy 127.0.0.1:8025
}
```

nginx:

```nginx
location / {
  proxy_pass http://127.0.0.1:8025;
  proxy_set_header Host $host;
  proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
  proxy_set_header X-Forwarded-Proto $scheme;
  proxy_buffering off;            # realtime updates
  proxy_read_timeout 330s;        # long-polling wait endpoint
  client_max_body_size 200m;      # mbox imports
}
```

## TLS for SMTP

Mount your certificate and set `MAILCOVE_SMTP__TLS_CERT` / `MAILCOVE_SMTP__TLS_KEY`, or let
Mailcove generate a self-signed one and configure clients not to verify it. With
`MAILCOVE_SMTP__ALLOW_INSECURE_AUTH=false`, credentials are only accepted after STARTTLS.

## Checklist

- [ ] `MAILCOVE_MODE=staging`
- [ ] HTTPS public URL, `trust_proxy` behind a proxy
- [ ] first admin created, then the initial password removed from the environment
- [ ] SMTP credentials per project or inbox
- [ ] retention configured
- [ ] `MAILCOVE_WEBHOOKS__ALLOW_PRIVATE_NETWORKS=false`
- [ ] `/data` volume backed up ([Backup and upgrades](./backup))
- [ ] `/metrics` scraped or protected at the proxy
