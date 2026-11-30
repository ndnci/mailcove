# Retention

A sweep runs every minute (`retention.sweep_interval_secs`) and:

- deletes messages older than the project's **retention** (hours);
- deletes **expired temporary inboxes** and their messages;
- removes expired sessions, share links and sign-in attempts;
- keeps the audit log to 90 days and webhook history to 14 days.

| Setting | Where | Default |
| --- | --- | --- |
| Retention (hours, 0 = forever) | project settings, or `retention.default_hours` | keep forever |
| Maximum messages (0 = unlimited) | project settings, or `retention.default_max_messages` | unlimited |

When a project exceeds its maximum, the oldest messages are removed right after each new one,
so the store never grows beyond the cap.

Examples: `MAILCOVE_RETENTION__DEFAULT_HOURS=24` for a laptop, `168` (one week) for staging,
and a `max_messages` cap on noisy projects.
