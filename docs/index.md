---
layout: home

hero:
  name: Mailcove
  text: Catch, inspect and test every email your apps send
  tagline: A tiny SMTP capture server with a modern UI. One binary, one container, for your laptop, your staging servers and your CI pipelines.
  image:
    src: /logo.png
    alt: Mailcove

heroActions:
  - theme: brand
    text: Get started
    link: /guide/introduction
    icon: rocket
  - theme: alt
    text: Testing & CI
    link: /guide/automation
    icon: robot
  - theme: alt
    text: View on GitHub
    link: https://github.com/ndnci/mailcove
    icon: github

featureCards:
  - icon: feather
    title: Featherweight
    details: A single static Rust binary with the UI embedded. A few MB of RAM at rest, a ~10 MB image, starts in milliseconds.
    link: /reference/architecture
  - icon: robot
    title: Built for automated tests
    details: Wait for emails over HTTP, get magic links and one-time codes already extracted, assert counts, or receive everything by webhook.
    link: /guide/automation
  - icon: folders
    title: Projects and inboxes
    details: Isolate teams and apps with projects, per-inbox SMTP credentials, recipient routing and self-destroying temporary inboxes.
    link: /guide/projects
  - icon: shield-lock
    title: Real authentication
    details: A proper sign-in page, user accounts, project roles, API tokens and OpenID Connect single sign-on.
    link: /guide/authentication
  - icon: simulate
    title: Failure simulation
    details: Inject latency, SMTP errors, dropped connections and quotas to test how your app copes with a bad mail server.
    link: /guide/simulation
  - icon: sidebar
    title: Simple or advanced
    details: A Mailpit-like inbox for everyday use, and an advanced mode with quick actions, webhooks, comparison and statistics.
    link: /guide/ui-modes
---
