# Projects and inboxes

## Projects

A project is an isolation boundary: messages, inboxes, SMTP credentials, webhooks, members, API
tokens and retention belong to exactly one project. Users only see the projects they are members
of (instance admins see everything). A `default` project always exists.

Typical layouts:

- one project per application (`shop`, `billing`, `auth-service`);
- one project per environment (`shop-staging`, `shop-preview`);
- one project per team.

Create projects from <UiPath :items="['Projects', 'New project']" /> or `POST /api/v1/projects`
(instance admins).

## Inboxes

Each project has a **default inbox** and any number of extra inboxes. An inbox can have:

- **SMTP credentials**: mail authenticated with them lands in this inbox;
- **recipient patterns**: unauthenticated mail to a matching recipient lands here;
- a **simulation** profile (see [Failure simulation](./simulation)).

### Recipient patterns

Glob patterns (`*` any run, `?` one character), case-insensitive, matched against envelope and
header recipients:

```text
*@ci-1287.test
qa+*@example.com
```

This lets tests isolate their mail without changing SMTP settings: give each run its own
recipient domain and a matching inbox.

### Temporary inboxes

A temporary inbox has a lifetime (`30m` to `90d`, default `24h`). When it expires, it is deleted
with all its messages. Members (not only admins) can create them, which makes them perfect for
CI runs, review apps and Git branches:

```sh
curl -X POST "$MAILCOVE_URL/api/v1/projects/shop/inboxes" \
  -H "Authorization: Bearer $MAILCOVE_TOKEN" -H "Content-Type: application/json" \
  -d '{"temporary": true, "ttl": "2h", "name": "PR 512", "recipient_patterns": ["*@pr-512.test"], "with_credentials": true}'
```

The response contains the inbox and, with `with_credentials`, a username and password to give to
the application under test. Extend the lifetime with `PATCH … {"ttl": "6h"}`.

## Roles

| Role | Can |
| --- | --- |
| Viewer | read messages, search, compare, export |
| Member | viewer + delete, mark, tag, share, import, create temporary inboxes |
| Admin | member + project settings, members, inboxes, credentials, webhooks, simulation, project tokens |

Instance admins have the admin role on every project. See [Users, roles and SSO](./authentication).
