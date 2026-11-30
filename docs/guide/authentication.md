# Users, roles and SSO

In `local` mode authentication is off: whoever reaches the UI has full access (a warning is logged
if the UI listens on a non-loopback address). In `staging` mode — or with `auth.enabled = true` —
everyone signs in.

## First administrator

On first start without users, the UI shows a **setup page** to create the first admin. For
unattended deployments set:

```sh
MAILCOVE_AUTH__INITIAL_ADMIN_EMAIL=admin@example.com
MAILCOVE_AUTH__INITIAL_ADMIN_PASSWORD='a long password'
```

or run `mailcove admin create-user --email … --role admin`.

## Users

<UiPath :items="['Users', 'New user']" /> creates accounts with an instance role:

- **Admin**: manages users and every project;
- **Member**: sees only the projects they belong to, with a per-project role (viewer, member,
  admin — see [roles](./projects#roles)).

Admins can disable users, reset passwords (which signs the user out everywhere) and delete
accounts. The last admin cannot be removed.

## Sessions

- Passwords are hashed with **Argon2id**; login failures are rate-limited per IP.
- Sessions use a random 256-bit token in an `HttpOnly`, `SameSite=Lax` cookie (`Secure` when the
  public URL is HTTPS). Only a SHA-256 hash is stored server-side.
- Sliding expiration (`auth.session_ttl_hours`, 7 days by default).
- Unsafe requests authenticated by cookie must send the `X-Mailcove-Request` header (CSRF
  protection); the UI does it automatically.

## API tokens

| Token | Created from | Acts as |
| --- | --- | --- |
| Personal | <UiPath :items="['Account', 'Personal API tokens']" /> | the user, optionally restricted to one project and capped to a role |
| Project | <UiPath :items="['Settings', 'API tokens']" /> (project admins) | the project only, with a fixed role — ideal for CI |

Tokens start with `mc_`, are shown once, can expire, and record their last use. Send them as
`Authorization: Bearer mc_…`.

## Single sign-on (OpenID Connect)

```toml
[oidc]
enabled = true
issuer_url = "https://accounts.google.com"   # Keycloak, Authentik, Okta, Entra ID, Zitadel…
client_id = "…"
client_secret = "…"
display_name = "Google"
auto_create_users = true                     # otherwise only existing users may sign in
allowed_domains = ["example.com"]
admin_emails = ["cto@example.com"]
groups_claim = "groups"                       # optional
admin_group = "mailcove-admins"               # members of this group become instance admins
```

Register the redirect URI `<public url>/api/v1/auth/oidc/callback`. Mailcove uses the
authorization code flow with PKCE, state and nonce, validates the ID token signature and claims,
and links an existing account by email only when the provider marks the email as verified.

Set `auth.password_login = false` to make SSO the only way in.

## Audit log

Sign-ins, failed sign-ins, user/project/inbox/token/webhook changes, shares, imports and bulk
deletions are recorded with actor and IP (<UiPath :items="['Audit log']" />, kept 90 days).
