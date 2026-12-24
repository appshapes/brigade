# 0060. Let a person in by a one-time link and a Google or Microsoft account, never by an email address

- **Status:** Accepted; superseded in part by 0061 and 0062
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

A team's leaders are to open the Brigade Board in a browser (roadmap item 580). They have no installation, no join secret and no session. Until now one thing let anybody into a team, the join secret, and whoever has it can do everything a member can. A Brigade server is run by the team or for it, and has no accounts of its own, no way to send mail and no list of who works where.

The server knows people since [ADR 0059](0059-give-a-person-an-id-and-let-the-server-hold-who-is-who.md): each has an id, and the server holds which installation is which person. A browser brings no installation, so something else has to say who is there.

## Decision

A person is let in by a link that somebody in the team made for them, once, and signs in with an account at Google or Microsoft, which is them from then on.

1. **No address decides anything.** An account is known by the number its provider gives it: Google's `sub`, Microsoft's `tid` with `oid`. The server keeps a hash of that, and the name and the address to show them.
2. **Two links.** A member's own (`brigade board open`) lives 5 minutes and makes the account the person that installation is, after the page has asked whether it is theirs. An invitation (`brigade board invite`) lives 7 days and makes a new person. Only the owner invites somebody the board has already, because that link gives their past away. A link is used up by the sign-in and not by the opening, and one opened by somebody who is in already lets nobody in and waits on.
3. **Everything stands on an installation that came in through the join secret.** An account stays in while the invitation it came by stands, or its person has an active installation that a sign-in or the owner tied to them. A tie that only a label made is not enough. An invitation carries the secret version of the installation its chain began at, so the revocation that follows a leaked secret ends the whole chain, except where it began at the owner's own.
4. **A member who waits for the owner and signs in is a new person at once.** Where one person goes by their label, the owner is shown a line that says the two are one, and confirms it by itself. If one of two persons who are joined was removed, the removal holds for the one they are.
5. **A link is never printed in a session.** It goes to a file that only the user can read, or through a gateway. `open`, `invite` and `withdraw` run in a session; `remove` and `invite --person` refuse there, as `confirm` and `join` do.
6. **The operator sets the sign-in up** (`--app-config`), with one provider or both. A server without it has no page and names no capability, and only `open` and `invite` say what is missing, in one sentence with a page to read. Personal Microsoft accounts are refused until the operator allows them.
7. **The app is the server's own and outside the contract**, which gets four requests (section 3f) and `board.app`. A sign-in that has begun is a sealed cookie in the browser, so strangers who begin any number of them fill nothing here.

## Alternatives considered

- **Let in by an email address or a domain.** The leader would need no link. Microsoft says of its email claim that it is not guaranteed to be correct and must not be used for authorization, an address is given to somebody else when a person leaves, and a team's domain is not its team.
- **A password, or a link by mail each time.** No provider would be needed. The server would keep passwords, or need a way to send mail, which most have none of.
- **Give a leader the join secret.** It exists. It lets in a session that reads and writes to everyone, and it cannot be taken back from one person.
- **Only the owner invites.** The list would be the owner's alone. The owner asked that anyone in the app can invite (roadmap item 580, word 13), and a member could always hand the join secret on.
- **Keep an account in on any tie.** Nobody who signs in would ever be put out by a label. Whoever took somebody's label would then stay in on that person's machine's membership.
- **Refuse all of it inside a session.** A session reads what teammates write. But inviting gives nothing of anybody's away, the link is not in the transcript, and the invitation is listed and can be withdrawn. A member's own link, which `open` puts in a private file for 5 minutes, is worth that member. A session that can be talked into sending it can be talked into sending the credential beside it, which is worth more. Brigade is open where it can be.
- **An identity service in front of the server.** It would do the sign-in. It is one more thing to run, and says nothing of who is which person of a team.

## Evidence

`server/crates/brigade-core/tests/people/access.rs` holds the rules on the engine: links used twice, ended, withdrawn and opened by somebody who is in, labels taken, given up and shared, a chain of three invitations swept by the version it starts at, and the owner's, which is not. `server/crates/brigade-server/tests/app.rs` signs in over HTTP against a stand-in for both providers, with tokens for another audience, of another nonce, issuer, key and organization. Case C-59 and `internal/harness/e2e/rest_app_test.go` run the commands against the real server. The pages were driven in Chromium against the stand-in. **No sign-in with a real provider was made when this was written**: it needs the operator's registration at each, and is on work item 586.

## Consequences

- Whoever opens a link first is let in. A link sent to the wrong person lets that person in, and the owner sees it only afterwards.
- A person the owner removed can be invited again by anybody who is in, as a new person. The owner sees it in the list. To forbid it, the server would have to remember the account, and another account of the same human would get by.
- A stranger who sends the server made-up answers of a provider makes it ask that provider, 32 at once at the most, and a real sign-in may then wait or be told to try again. Nobody is let in by it, and nothing is kept.
- Removing a person does not reach an installation that waits for the owner, because the server does not know whose it is. `brigade board remove` prints those that may be the person's.
- The gap of ADR 0059 is this one's too. Of two members who had one label when the server made the persons, the first to sign in is that person, with what was done under the label, until the owner parts them. The account then goes with the installation.
- A person whose account its provider closed stays signed in for up to 30 days unless the owner removes them.
- A person who is a guest in several organizations has another Microsoft account in each, and signs in with the same one each time or adds the second in the app.
- An operator with a self-signed certificate has no app until the server has a certificate that browsers trust.
- A client secret at Microsoft ends after 24 months at most. The server says so ahead where the operator wrote the day down.
- We would revisit the refusals inside a session together with those of ADR 0059, when the app does the same things.

## References

- Work item 586, with the advisor session's rulings of 2026-12-24, and the owner's on roadmap item 580.
- `.context/plans/brigade-board-web-app.md`, sections 5 and 8; [the contract](../backend-rest-v1.md), section 3f; [the protocol](../protocol-v1.md), section 4.4.13.
- [Let people sign in to the board](../project-owner/server/sign-in.md); [Say who opens the board in a browser](../team-admin/members/app.md); [Security, section 23](../security.md#23-the-board-in-a-browser).
