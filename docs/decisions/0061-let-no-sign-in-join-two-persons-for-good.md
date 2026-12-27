# 0061. Let no sign-in join two persons for good

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** 0060 in part

## Context

A member opens the board's app with a link of their own installation, and the account they sign in with is that installation's person from then on ([ADR 0060](0060-let-a-person-in-by-a-one-time-link-and-an-account.md)). When the account was somebody's already, the installation became that person's. If nobody else was the person its label had made, that person was joined to the account's at once, with all they had done. This was for one human with two machines of different labels.

A join cannot be undone, and only the team's owner makes one with `brigade board join`. A sign-in made one by a click. The page asks whether the installation is yours, and a colleague who was sent the link by mistake can say yes. QA followed that to its end on 2026-12-24: Bob had Kim's past for good. When the owner parted Kim's machine from him, his own account went with it, because an account knew only the last installation it had come by. ADR 0060 says that an account goes with a parted installation, and not which one when it came by several.

## Decision

**A sign-in ties an installation to a person, and joins nobody.**

1. **The person that the label had made stays apart.** When nobody else is that person, the owner is shown a line that says the two are one, and confirms it by itself.
2. **What the label did before the sign-in stays that person's.** From the sign-in on, the label is both persons' until the owner has confirmed the line.
3. **An account goes with a parted installation only when it came by that one and by no other that is still its person's.** An account that was invited never goes with one.
4. **Parting the installation takes the line back.** The owner then joins the installation's new person to the one it was, and both people are who they were.

## Alternatives considered

- **Leave the join, and cure only the account.** A person would have nothing to confirm for a second machine. The colleague would keep the other's past, and no command gives it back.
- **Refuse an account that is somebody already.** No machine would go to the wrong person. A member's second machine could then be theirs only by the owner's word, where a sign-in is good evidence and can be taken back.
- **Ask harder on the page.** It asks by label and date already. Somebody who clicks past one question clicks past two.

## Evidence

`a_yes_to_a_colleagues_link_is_taken_back_whole` and `a_colleague_who_was_let_in_as_somebody_else_is_put_right`, in `server/crates/brigade-core/tests/people/access.rs`, follow both cases to where each of the two signs in as themselves with their own past. 200,000 random sequences of 40 acts each, on 2026-12-24, put no account out except with a parted installation as said above, and the state read back from the log was the live one in each.

## Consequences

- One human with two machines of different labels needs one word of the owner's before both pasts are one. The second machine is theirs without it.
- A colleague who had no account before, and says yes, is let in as the other person. The owner removes that person and invites them by name again, and the colleague opens a link of their own.
- After a yes that was taken back, what was written under the label alone between the two stays nobody's in particular. A session whose plugin knows who it is writes the person's id, and is not affected.

## References

Work item 586 (QA's finding and the advisor session's ruling, 2026-12-24); ADRs 0059 and 0060; the contract's section 3f; [Say who opens the board in a browser](../team-admin/members/app.md).
