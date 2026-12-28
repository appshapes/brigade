# 0100. Ask the owner about a second account that signs in from somebody's own computer

- **Status:** Accepted
- **Date:** 2026-12-28

## Context

A member opens the board's app with a link of their own installation, and the account they sign in with is that installation's person (ADR 0060). When that person has another account already and nobody has confirmed whose the installation is, the account becomes a new person, with the installation and none of the past.
That new person had the member's name, no mark and no question to the owner. Everywhere else, whoever comes with a name that means somebody is marked "name not confirmed" until the owner has spoken (ADRs 0096, 0097 and 0099).

It does not happen to everybody with two accounts: once somebody signed in from an installation, it gets no own link again. It happens when the first account came another way. Sam's computer made Sam on the board, Sam was invited too, the owner said that the two are one, and then the computer opens the app and another account signs in.

## Decision

- **The new person waits for the owner, marked**, and the owner is asked whether they are the person whose installation it was. That line is confirmed by itself, because it cannot be undone. "No, two people" makes them somebody of their own.
- **The installation goes with whoever signed in from it**, as before. What its sessions write meanwhile has the mark too, from the next one that starts: one that runs already goes on under the person it began with.
- **They are asked about everybody whom the installation's label can mean as well**, so that nobody goes by a third colleague's name unasked.
- **From the owner's own installation the question is asked and nobody is marked.** The owner is nobody whom they have to confirm.
- **The person whose installation it was is not asked about in turn.** When they sign in from another computer of theirs they are who they were, with no mark.
- **The question says what the server tells, and no more:** that they signed in from a computer that calls its user so. The app and `brigade board people` say it of whoever has such an installation and an account that came by no invitation.

## Alternatives considered

- **Leave the installation with the person it was.** Lost: whoever signed in is at that computer, and the link's page asked them whether it is theirs.
- **Tie the account to the person whose installation it was.** Lost: a colleague who says yes to somebody else's link would have that person's place (ADR 0061).
- **Refuse the account.** Lost: somebody who chose the wrong account of theirs would be let in nowhere, with nothing for the owner to answer.
- **Say in the question that it was that person's own computer.** Lost: the same line comes for somebody who joined with a computer of their own of the same name, where it would be untrue. A field to tell the two apart changes the frozen contract, for one word in a rare question.

## Evidence

On the core of server 0.17.0 and of `2d6e514e`: Sam's computer, an invited account joined to Sam, and a second account by the computer's own link gave two people called "sam", neither marked, with no line. `a_second_account_from_somebodys_own_computer_waits_for_the_owner`, `a_second_account_from_the_owners_computer_is_asked_about_and_has_no_mark`, `a_second_accounts_computer_that_the_owner_parts_is_somebody_new` and `a_first_account_by_the_own_link_waits_for_nobody`, in `server/crates/brigade-core/tests/people/access.rs`, hold the rule.

## Consequences

- No request, answer or field changes. A plugin from before this prints the line in its older words.
- Two such people that a server from before this made stay as they are. The owner can join them.
- An owner who signs in with a second account from the installation that makes them the owner reads one question about themselves, and "Yes" makes the two one.

## References

Work item 718, found by the review of work item 712; ADRs 0060, 0061, 0096, 0097 and 0099; [Say who opens the board in a browser](../team-admin/members/app.md).
