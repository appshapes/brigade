# 0113. Let people from elsewhere sign in on the development server

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** 0111 in part

## Context

The development server took Microsoft accounts of AppShapes' own directory alone, and its board's app had one user, a
made-up person. On the day it opened, the owner gave a person outside AppShapes access to it (work item 737, decision
`4f32ed6c`) and had Google added beside Microsoft (`187f9f0d`).

## Decision

Whoever has a link from a session on a team there can sign in to the board's app, with a Microsoft account of any
organization or a personal one, or with any Google account. The server's sign-in registrations are its own: production's
are never used there.

Its teams stay made up, and so do the people on them, except those who sign in to test it: that part of ADR 0111 is
superseded, and the rest stands. Nothing of production's goes there, and nothing of a real team's board.

## Alternatives considered

- **Made-up accounts in AppShapes' directory for people from outside.** Each needs a password and a second factor that
  somebody hands over and keeps.
- **Guests in AppShapes' directory.** It lets a person into the company's directory for the sake of a test server.
- **A second Google client in production's project.** Google lists a changed redirect address among what makes it check
  an app again, and its pages do not say whether a second client counts. Production's sign-in page would carry that.

## Evidence

2026-12-29, on the server: Microsoft's sign-in page opens for this app for work, school and personal accounts, and
Google's opens with this server's address, both with no error; the made-up person's sign-in works. Two people signed in
with Google, one of them with an account from outside AppShapes. The project is in testing, and was first taken to let
in its testers alone; Google excepts an app that asks for no more than a name, an address and a profile ([its
page](https://support.google.com/cloud/answer/15549945)). A sign-in from another Microsoft directory was not tried when
this was written.

## Consequences

The server keeps the name and the address of a real person who signs in, until it is emptied; its privacy page says so.
An organization can still refuse an app that its administrator has not approved.

## References

Work item 737; decisions `4f32ed6c`, `792d2d89` and `187f9f0d`; ADR 0111;
[The development server](../developer/build-and-test/development-server.md).
