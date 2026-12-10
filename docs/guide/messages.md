# Viewing messages

Opening a message marks it as read. The view has these tabs:

| Tab | Content |
| --- | --- |
| Preview | the HTML part, with desktop / tablet / mobile widths and a switch to block remote images |
| Text | the plain-text part |
| Headers | every header, unfolded |
| Source | the raw RFC 5322 message (copy or download as `.eml`) |
| Attachments | files with type, size, image thumbnails and download links |
| Links & codes | every http(s) link and the likely one-time codes, with copy buttons |

Actions: star, mark unread, tags, [share](./sharing), download `.eml`, delete. In advanced mode,
select two messages in the list to [compare](./compare) them.

## Safe HTML rendering

Email HTML is untrusted. Mailcove never injects it into the application page:

- it is served from a dedicated endpoint with a strict `Content-Security-Policy` (no scripts, no
  forms, no plugins) and the CSP `sandbox` directive, so it runs in an opaque origin;
- the preview `<iframe>` is also sandboxed without `allow-scripts` and `allow-same-origin`;
- links open in a new tab; `cid:` images are rewritten to the inline parts of the message;
- attachments are downloaded with `Content-Disposition: attachment` (images and PDFs can be
  previewed inline) and `X-Content-Type-Options: nosniff`.

## Links and one-time codes

<Screenshot name="codes" alt="The Links and codes tab of a message in Mailcove" caption="Links and one-time codes" />

For every message Mailcove extracts:

- `links`: unique http(s) URLs from `href` attributes and from the text, in order;
- `codes`: 4–8 digit numbers and short alphanumeric tokens, those near words such as *code*,
  *verification*, *OTP* or *PIN* first (years are ignored).

They are shown in the UI and returned by the API and webhooks, so end-to-end tests can follow a
magic link or type a code without parsing HTML.
