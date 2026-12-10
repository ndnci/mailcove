# Quick actions

In advanced mode, the <Icon name="bolt" /> **Quick actions** button (<kbd>Ctrl</kbd>/<kbd>⌘</kbd> +
<kbd>K</kbd>) opens a searchable grid of guided tasks. Only the actions allowed by your role on
the current project are shown.

<Screenshot name="quick-actions" alt="The Quick actions launcher of Mailcove" caption="Quick actions" />

| Group | Actions |
| --- | --- |
| Testing & CI | temporary inbox, send a test message, automation recipes, add a webhook, simulate failures |
| Capture | SMTP settings (with a `.env` snippet), new inbox |
| Messages | compare, import, export as mbox, delete all |
| Access | project API token, new project, invite a user |

"Send a test message" creates the message directly in the project (through the import API):
nothing leaves the server.
