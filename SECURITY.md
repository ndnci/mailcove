# Security policy

## Supported versions

Security fixes are released for the latest minor version. Images tagged `latest` and the major
tag (e.g. `1`) always point to a fixed release.

## Reporting a vulnerability

Please **do not open a public issue**. Report privately through
[GitHub security advisories](https://github.com/ndnci/mailcove/security/advisories/new) with:

- the affected version or commit;
- steps to reproduce or a proof of concept;
- the impact you observed.

We acknowledge reports within 3 working days, agree on a disclosure date with you, and credit
you in the release notes unless you prefer otherwise.

## Scope

In scope: the Mailcove server, web UI, Docker images and release binaries. Out of scope: issues
requiring a local-mode instance (authentication disabled by design) to be exposed to untrusted
networks, and denial of service through unbounded legitimate traffic on instances without limits.

Hardening guidance: <https://ndnci.github.io/mailcove/reference/security>.
