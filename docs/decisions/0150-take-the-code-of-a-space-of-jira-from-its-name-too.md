# 0150. Take the code of a space of Jira from its name too

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** 0148 in part: the description as the one place of the code, and how the page knows that everybody there can change a space

## Context

A team's owner shows that a space of Jira is theirs by a code that somebody puts into the space's description (ADR 0148). On the first day at a real site two things of it did not hold.

Jira has two kinds of space. One that the company manages has a description on its page "Details". One that a team manages itself has no such field on any page, though the interface for programs can write it. So the admins of such a space could not let Brigade in.

And the server asked Jira which plan the site is on, to say on a Free site that everybody there can write the code. Jira refuses that question to an account with the rights to read work and people, which are the two that we ask for. So no space was found at all.

## Decision

- **The code counts in the name of a space as well as in its description**, in both kinds of space.
- **The name is shown without it**, everywhere: in the window, in the look, on the page Jira and in the project that the space becomes. Every word of the name that has the form of a code of ours is left out, whichever team it was for.
- **The plan is not asked for.** The page warns the owner wherever Brigade's own account has the rights of an admin in the space. Nobody is asked to give it those. So everybody has them there, as on a Free site, or somebody gave them to it.

## Alternatives considered

- **The description alone, and a sentence that a team's own space cannot come.** Lost: a team can make such a space without anybody who runs the Jira, and could then not bring it.
- **A version, a status or a work item with the code as its name.** Lost: people who do not look after a space can make each of these.
- **Ask for the right to read the plan as well.** Lost: that right is the one to manage the whole Jira, or a second kind of right that our page would have to explain. It would be asked of every operator for one sentence.
- **Warn on every site, whatever the rights are.** Lost: on a paid plan the code does show that somebody looks after the space.

## Evidence

2027-01-01, at a made-up site of Jira on a paid plan, with made-up spaces.

- **Tried:** an admin of the whole Jira changed the name of a space that a team manages itself on its page "Details", and its page has no description. The next question of the server's account had the new name, and the key had not changed. A name can have 80 characters, and 81 are refused. The question for the plan was answered with 401, "scope does not match", to the server's account, and with 200 to a person's.
- **Read, in Atlassian's documentation:** the name and the description are changed by one request, and it needs the right to administer the space. On a Free site everybody has that right.
- **Not tried:** that Jira refuses the change to somebody without that right, for the name or for the description. That waits for an account with more rights. And that Brigade's account has the rights of an admin in every space of a Free site. The made-up site goes to the Free plan later and keeps the permissions of its trial, so it can show a site that once was paid for, and not one that was always Free.

The code in both places, the name without it in each place where it shows, and the warning by the account's own rights are held by tests against a stand-in, which refuses the question for the plan as the real site did.

## Consequences

- For the minute that the code is in a name, everybody who can open the space sees it there, and a saved search that names the space by its name does not find it.
- A space whose own name has a word of that form, such as `dock-7Q2K`, is shown without the word.
- The page warns once too often where somebody gave Brigade's account an admin's role on a paid plan.
- We would look at it again if Jira showed the description of every space on a page, or told such an account which plan it is on.

## References

- Work items 754 and 834; decisions `754 5d195a3f` and `754 3d62c13f`; `.context/plans/jira-sync.md`, section 4.2.
- ADR 0148, and ADR 0125 for the form of the code.
