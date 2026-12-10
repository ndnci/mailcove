# Comparing emails

<UiPath :items="['Compare']" /> (or select two messages in the inbox in advanced mode) shows what
changed between two messages — handy to review a template change, or to check that two
environments send the same thing.

- **Similarity** of the text bodies, as a percentage.
- **Changed fields**: subject, sender, recipients, attachment list.
- **Links** added and removed.
- **Text** and **HTML** line diffs (HTML is normalized to one tag per line), optionally showing
  only changed lines.
- **Headers** that differ, ignoring volatile ones (`Date`, `Message-ID`, `Received`,
  `DKIM-Signature`, `Return-Path`).

<Screenshot name="compare" alt="Two emails compared in Mailcove" caption="Email comparison" />

API: `GET /api/v1/compare?a=<message id>&b=<message id>`.
