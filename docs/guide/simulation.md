# Failure simulation

Real mail servers are slow, reject messages, drop connections and enforce quotas. Mailcove can
reproduce all of that per inbox so you can test retries, error handling and timeouts.

<Screenshot name="inboxes" alt="Inboxes and failure simulation in Mailcove" caption="Inboxes and failure simulation" />

<UiPath :items="['Inboxes', 'Simulation']" /> (project admins), or `PATCH
/api/v1/projects/{project}/inboxes/{inbox}` with a `simulation` object:

```json
{
  "simulation": {
    "enabled": true,
    "latency_ms": 2000,
    "latency_jitter_ms": 1000,
    "reject_rate": 20,
    "reject_code": 451,
    "reject_message": "Try again later",
    "disconnect_rate": 5,
    "quota_per_hour": 100,
    "max_size": 1048576,
    "reject_recipients": ["bounce@*"],
    "tempfail_recipients": ["greylist@*"]
  }
}
```

| Setting | Effect |
| --- | --- |
| `latency_ms`, `latency_jitter_ms` | delay before replies to `RCPT TO` and after `DATA` |
| `reject_rate` + `reject_code` | percentage of messages rejected after `DATA` with this code (4xx = temporary, 5xx = permanent) |
| `disconnect_rate` | percentage of sessions dropped after `DATA` without any reply |
| `quota_per_hour` | messages accepted per rolling hour, then `452 4.2.2` |
| `max_size` | per-inbox size limit, then `552 5.3.4` |
| `reject_recipients` | recipient globs rejected with `550 5.1.1` at `RCPT TO` |
| `tempfail_recipients` | recipient globs rejected with `450 4.2.1` at `RCPT TO` |

The inbox is resolved from SMTP credentials or recipient patterns, so a dedicated inbox with
credentials (e.g. `shop-chaos`) lets you point only some tests at a misbehaving server.
Rejected messages are counted in the `mailcove_messages_rejected_total` metric.
