# 0139. Say of a gateway that it is one, and of a person what they do

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

A gateway of the server's own joins a team as a member (`mail gateway`, `slack gateway`, `Microsoft Teams gateway`), and the board makes a person of every member. So the app's page People listed it among the people, with two letters for a face, "1 computer in the team" and the buttons "The same as…" and "Remove". Whoever read the page had to know what it was, and it was offered wherever somebody is chosen: as an owner, as whose work something is, as whom a decision waits for.

Nothing said either what a person does in the team.

## Decision

- **A gateway is an entry of its own among a team's people, which the server makes, and never a person.** Its id is computed from the team and the kind of gateway, so the server knows it by the id alone. No label says it, no word of a session, no account and no count of computers: anybody can call themselves "slack gateway". A person cannot become one, a gateway cannot become a person, and there is one of each kind.
- **The server ties the gateway's installation to that entry**, from what it runs and from the bookkeeping of the gateways that it ran: at each start for every team at once and before any gateway takes its place, and with a gateway's registration in a team it joined. A word about one gateway changes nothing at the entry of another. In a team whose board is not there yet it is said in the moment that the board is made. The tie is not confirmed, so it makes nobody eligible as an owner, and it is set again whatever the installation was tied to in between. A gateway that joins is the entry in the same record of the log that makes it a member.
- **The entry keeps which installations are the server's own**, those that run and those that ran, and nothing but the server's word adds one. Whoever else is in the team and stands at the entry is somebody, and becomes a person of their own: a computer that was away when the two were set apart and comes back, one that an older server left there, or one whose person an owner took for the gateway's past.
- **Nobody joins a gateway with a person, parts it, makes it an owner or invites it.** `board join`, `board part`, `board owner` and `board invite`, and a `team transfer` to its installation, answer `conflict` with the reason `is_a_gateway`. That changes what existing requests of the two frozen contracts answer, and the owner decided it (`796 18b9762f`; that a transfer makes an owner as well is the reading of `796 663b0188`). `--set-owner` of whoever runs the server is refused the same way.
- **The past is handed over.** When a server of this version finds a gateway's installation with somebody, which is at the first time that it runs the gateway for the team, and after an older server ran in between, the person that the gateway was until then becomes the entry's past, and its work reads as the gateway's: when it had the gateway's installation and nobody's name, account, other computer or other label. Where another computer with the gateway's label stands at that person, in the team or not any more, the person is somebody, keeps all of it, and an owner is told that they stand alone. A computer that left does not count so where an owner had said that the gateway is that person, with whom nobody else was joined: then it is what the gateway was before. The mark at that person is the record of it.
- **A mistaken join is undone at the update.** Where an owner had said that a gateway and a person are one, the gateway gets its entry, and the person keeps their id, their label, their accounts, their computers and an owner's place. The server's log says in a line who stands alone again, and an owner reads it on People for a month. An id that somebody wrote with while they waited for the owner says nothing of whose it was, and stays the person's with all that was done while the two were one.
- **One join is let through, into the entry and never out of it**: of somebody whose one label is that of the gateway's own installation, and behind whom nobody is, with no installation in the team, no account, no open invitation, no owner's place, and not put out of the app. That is what a gateway was before it joined anew on an older server, or in a team that moved here. The server does not say it of anybody by itself, because all but the label holds of a colleague whose computer left as well. An owner reads on People who it can be said of, and what to type, for as long as there is somebody.
- **A gateway is offered nowhere that a person is chosen.** The server puts it among those who are gone, which every such list of the app leaves out already. It is not counted with the people, and nothing asks an owner whose computer it is. `brigade work-item assign` takes its name as before.
- **The app reads who is a gateway from the id, and from no file.** Anybody with a computer in the team can write a file of the board, and one that says it of a person, or takes it from the entry, changes nothing there.
- **The entry is made in a team that has as many people as it can have, too**, and so is whoever is set apart from it.
- **It is called "Email", "Slack" or "Microsoft Teams"** and has a line that says what it carries. Both are what is shown while nobody said otherwise. They are not kept as a given name: nobody is said to have given them, somebody whose name is Slack can have it and is who `--to Slack` means then, and a later version can word them better.
- **A gateway that joins the team anew is the same one**, and waits for nobody. One that the server has no more, or that was put out of the team, goes from the list, and what it wrote keeps its name.
- **Each person has a line of 80 characters at most on what they do**, written by themselves or by an owner, as with a name (ADR 0091). It stands on People alone.
- **The two frozen contracts gain what an older side does not notice**: the members `says` and `gateway` of a person, and one operation, `board describe` with `/v1/board/describe` and the capability `board.describe`. The roster, the messages and the frames of messages keep the label.

## Alternatives considered

- **Mark the person that the gateway's installation belongs to as a gateway**, unless they have an account, another computer or the team. This was built first, and three reviews each found another order of joins, partings, sign-ins and leavings by which a person was shown as a gateway, or a gateway as a person. Every rule about what a person has is wrong again once they have it no more. With an entry of its own there is nothing to weigh.
- **Let a gateway be joined as before, and take the join back at the next start.** The owner who pressed the button would read that it was done, and find it undone. A refusal says it at once.
- **`says` as one more member of `board name`.** A server from before this does not know it, and a request of that command without a name means "take the name away". Whoever described a colleague at an older server would have taken their name from them and heard that all went well. An operation of its own is refused there, and nothing is lost. The app's own request is one of its own for the same reason: a window that is open while the server is taken back would send it.
- **Know a gateway by its label, or by the harness that its session names.** Both are a member's own words.
- **Keep the default name as a given one.** It would read "named by" somebody, stand in the way of a person called Slack, and stay as it is for good.
- **Leave the gateways out of the page.** Then nobody could see there that the team can be written to by mail, and what "Slack" on a work item is.

## Consequences

A gateway of a Supabase project and the webhook gateway are members like any other, because no server of ours runs them: they are listed as people, and can be given a name and a line.

**Work that a gateway did with a person's id, while the two were joined, stays the person's.** The board's files are signed with the id alone, and nothing says any more which of the two it was. Where the id was the gateway's from the start, and a person was joined into it, the same holds the other way: what that person did from then on reads as the gateway's, and what they did before stays theirs. A name that was given while they were joined can have been meant for either: the entry has none then, and whoever wants one gives it.

Of an account that ended by itself, because its person's computer left, the server keeps no word on whose it was ([Security, section 23](../security.md#23-the-board-in-a-browser)). So an owner can say that somebody was the mail gateway who once signed in through a computer that called itself exactly that, and who has neither any more. Nobody can act as them.

A gateway that joined its team anew before this leaves its earlier self in the list as somebody with the gateway's label, where no owner had joined the two or where the member it had before is still in the team, until an owner joins it into the entry. So does one that came with a team from another server. The ids that a gateway of a server with entries wrote with there come along as nobody, and that work shows the label it was done with. One that it wrote with while it waited can stand in the list beside its earlier self, and goes with it when an owner joins that one into the entry.

A gateway's installation that owns its team, by an older version's `team transfer` or `--set-owner`, stays the person that it is there, because a team is not left without its owner. It becomes the entry with the server's next word after the team has been given to somebody.

An older server forgets which installations were the gateway's own. The bookkeeping of the gateways names the ones they have now. A member that a gateway had before, that nobody put out of the team and that an older server ran with in between, is somebody with the gateway's label after the next update, until it is put out and joined into the entry.

A plugin or a server from before this reads the new members and passes over them. A server that is taken back to an older version lists the entries as people with the names Email, Slack and Microsoft Teams, and keeps their ids and their ties, so the next update knows them again. Somebody can join one with a person there, and the update after it sets them apart. The older server forgets the lines on what people do for good. The board's files keep them until the server writes the person anew, so after the next update a line can stand for a while and go with the next change of that person: whoever wants it writes it again.

A team that moves to another server takes the lines along. Whether somebody is a gateway it does not take along, because a file of the board is a member's word: the new server makes the entries of the gateways that it runs itself.

## References

Work item 796. Decision `796 18b9762f` is the owner's on what the requests answer for a gateway, and `796 663b0188` the one that `team transfer` is among them; decisions `b3e1850f` on the project Brigade and `796 8938b6af` are the ones on additions to the two contracts, and `796 01bf05b5` and `796 f1f7b99e` those on what an owner is told in `/v1/board/people` and on the one join. [BAP/1, 4.4.12](../protocol-v1.md#4412-the-people-of-a-board); [The REST backend, section 3e](../backend-rest-v1.md#3e-the-people-of-a-teams-board); [Say who is who on the board](../team-admin/members/people.md#say-what-somebody-does); ADRs [0059](0059-give-a-person-an-id-and-let-the-server-hold-who-is-who.md) and [0091](0091-show-a-person-by-a-name-of-their-own.md).
