# Sharing

Members can share a message with someone who has no Mailcove account — a designer, a product
owner, a customer — through an expiring, read-only link.

<UiPath :items="['Message', 'Share', 'Create link']" />, choose an expiry (1 hour to 30 days),
copy the link. The page shows the HTML preview, the text and the attachments; nothing else of the
project is reachable.

- Tokens are random (192 bits); only a hash is stored, so a link cannot be displayed twice.
- Active links are listed in the share dialog and can be revoked at any time.
- Expired links are purged automatically; deleting the message revokes its links.

API: `POST /api/v1/messages/{id}/shares {"expires_in_hours": 24}` returns `{ "url": … }`.
