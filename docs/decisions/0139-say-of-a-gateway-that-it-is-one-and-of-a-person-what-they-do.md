# 0139. Say of a gateway that it is one, and of a person what they do

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

A gateway of the server's own joins a team as a member (`mail gateway`, `slack gateway`, `Microsoft Teams gateway`), and the board makes a person of every member. So the app's page People listed it among the people, with two letters for a face, "1 computer in the team" and the buttons "The same as…" and "Remove". Whoever read the page had to know what it was, and it was offered wherever somebody is chosen: as an owner, as whose work something is, as whom a decision waits for.

Nothing said either what a person does in the team.

## Decision

- **The server says which people are its own gateways**, from what it runs: at each start for every team, and with a gateway's first heartbeat after it joined a team. It goes by the installation that the gateway joined with. No label says it, no word of a session and no request: anybody can call themselves "slack gateway".
- **A person with an account of the board's app, with a computer of their own, or who owns the team is no gateway** whatever else is theirs, so that nobody loses their place by a wrong join. A computer that has left counts too: whoever only lost theirs is who they were. The server's word about a gateway makes nobody eligible as an owner: who can be made one is as it was before.
- **A gateway is offered nowhere that a person is chosen.** The server puts it among those who are gone, which every such list of the app leaves out already. It is not counted with the people, and nothing asks an owner whose computer it is. `brigade work-item assign` takes its name as before.
- **It is called "Email", "Slack" or "Microsoft Teams"** and has a line that says what it carries. Both are what is shown while nobody said otherwise. They are not kept as a given name: nobody is said to have given them, somebody whose name is Slack can have it and is who `--to Slack` means then, and a later version can word them better.
- **A gateway that joins the team anew is the same one**, beside the member it was before too, and waits for nobody. One that the server has no more, or that was put out of the team, goes from the list, and what it wrote keeps its name.
- **Each person has a line of 80 characters at most on what they do**, written by themselves or by an owner, as with a name (ADR 0091). It stands on People alone.
- **The two frozen contracts gain what an older side does not notice**: the members `says` and `gateway` of a person, and one operation, `board describe` with `/v1/board/describe` and the capability `board.describe`. The roster, the messages and the frames of messages keep the label.

## Alternatives considered

- **`says` as one more member of `board name`.** A server from before this does not know it, and a request of that command without a name means "take the name away". Whoever described a colleague at an older server would have taken their name from them and heard that all went well. An operation of its own is refused there, and nothing is lost. The app's own request is one of its own for the same reason: a window that is open while the server is taken back would send it.
- **Know a gateway by its label, or by the harness that its session names.** Both are a member's own words.
- **Keep the default name as a given one.** It would read "named by" somebody, stand in the way of a person called Slack, and stay as it is for good.
- **Leave the gateways out of the page.** Then nobody could see there that the team can be written to by mail, and what "Slack" on a work item is.

## Consequences

A gateway of a Supabase project and the webhook gateway are members like any other, because no server of ours runs them: they are listed as people, and can be given a name and a line.

A plugin or a server from before this reads the new members and passes over them. A server that is taken back to 0.76.0 lists the gateways as people again and forgets the lines for good. The board's files keep them until the server writes the person anew. So after the next update a person's line can stand for a while and go with the next change of that person, and whoever wants it writes it again; a gateway's goes at once. A gateway that was turned off meanwhile is still shown as one until something about it changes, and as somebody with its label from then on.

A team that moves to another server takes the lines along. Whether somebody is a gateway it does not take along, because a file of the board is a member's word: a gateway that the new server runs is known there as soon as it has joined, and one that it does not run is in the list by its label.

## References

Work item 796. The owner's word on additions to the two contracts is decision `b3e1850f` on the project Brigade. [BAP/1, 4.4.12](../protocol-v1.md#4412-the-people-of-a-board); [The REST backend, section 3e](../backend-rest-v1.md#3e-the-people-of-a-teams-board); [Say who is who on the board](../team-admin/members/people.md#say-what-somebody-does); ADRs [0059](0059-give-a-person-an-id-and-let-the-server-hold-who-is-who.md) and [0091](0091-show-a-person-by-a-name-of-their-own.md).
