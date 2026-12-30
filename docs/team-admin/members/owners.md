# Have several owners

A team on a Brigade server of 0.76.0 or later can have several owners, so that what waits for one does not wait until you are back. A team in a Supabase project, or in a folder,
has one administrator, whom [a transfer](transfer-the-team.md) changes.

**Owners are equal.** Each can say who somebody is, invite and remove people, change the join secret, revoke members, move the team, bring a Trello board, and make other owners.
Each can also take the ownership away from any other, you included, though you made the team. There is no owner with fewer rights, so make an owner only of somebody you would hand the team to.

An owner is a person of the board, not a computer. What they sign in to the app with has the owner's place, and so has every computer in the team that is theirs for certain.

## Make somebody an owner

In the app, on **People**, under **Owners**: **Add an owner…**, choose somebody, and say yes. In a terminal:

```sh
brigade board people                 # the persons, with the first characters of their id
brigade team owner add 484045be
```

- They can be an owner once they are signed in to the app, or have a computer in the team that is confirmed as theirs, and their name is confirmed ([Say who is who on the board](people.md)).
  Whoever is not there yet is not in the app's list, and the command answers `not_known_yet`. The quickest way is that they run `brigade board open` on their own computer and sign in.
- They need no computer in the team. Somebody who only opens the board in a browser can be an owner, and does there all that the app offers. Rotating the secret, revoking a computer and moving the team are commands, for which they
  [join the team](../../team-member/join/README.md) on a computer.
- They are not asked first. A line on their Home says it, and one on Home of each other owner.
- `brigade team owner` asks first, and names what the person signs in with, or their computers when they have not signed in: a name can be anybody's. A script answers on its input: `printf 'y\n' | brigade team owner add 484045be`.
  It runs in your own terminal and refuses inside a session, as `brigade team transfer` does.
- **On a server where nobody can sign in to the app**, a computer that is somebody's by its label alone is made theirs for certain with `brigade board part <computer>`. They are a person of their own from then on, whom `brigade team owner add` takes.
  What was done under that label before stays with the person it had.

## Take it away

**No longer an owner…** beside the name, or `brigade team owner remove <person>`. They stay in the team, with all their work, and are not asked first. You can stop being an owner yourself in the same way, and only another owner can take that back.

- **The last owner stays one.** The server refuses to take the ownership from the only owner who can still act (`last_owner`): one who is signed in, or has a computer in the team. It does not hold back an owner who leaves the team with
  `brigade team leave`: make somebody else an owner first.
- **Leaving ends no ownership.** An owner who is signed in to the app and leaves with their last computer is an owner there still. Take the ownership away as well.
- **To put an owner out of the team, take two steps**: the ownership first, then [the person](app.md#let-somebody-in-no-more) and [their computers](revoke-a-member.md). Nothing removes or revokes somebody who is an owner, and
  `brigade team revoke-member --max-version <n>` leaves every owner in.
- **A computer that made the team and is somebody else's now** is parted like any other, with `brigade board part <computer>`. You stay an owner, and it is none any more.
- What they did as an owner stays: whom they invited, whom they confirmed, and whom they made an owner. Look at **People** afterwards.

## When a yes makes an owner

Some questions about who is who decide this too, and then the question says so and is asked by itself:

- **A computer is said to be an owner's.** The sessions on it can then do what an owner can. The page behind `brigade board open` asks the same: when you own the team, say "Yes, it is mine" only of a computer of yours.
  One that you revoked and that joins again is yours for certain once you have signed in from it again.
  Where that computer is all that the last owner has, and you sign in there as somebody else of the team, the server refuses and nothing changes: say first that the two are one (`brigade board join`).
- **Two persons are said to be one, and either owns the team.** Whoever signs in as the other is an owner then as well.
- **The computer that made the team is nobody's yet.** It stands under **Owners** by its label, with "(name not confirmed)". Whoever is said to be its person is an owner.

## Who can see it

Everybody in the team sees on **People** who the owners are. Owners also see since when, and by whose word. `brigade board people` prints the same for an owner.

## Moving, and going back

A move to another server takes one owner along: whoever runs `brigade team move`. The command prints who the others were and the command that makes each one an owner again ([Move the team to a server](move-the-team.md)).
Whoever runs the server can name one owner in place of all of them ([Name a team's owner](../../project-owner/server/name-the-owner.md)), and a server that goes back to 0.75.0 keeps one
([Update it](../../project-owner/server/keep-the-server.md#update-it)).

| The refusal | What it means |
| --- | --- |
| `config`, `server_lacks_board_owners` | the team is not on a Brigade server, or the server is older than 0.76.0 |
| `conflict`, `not_known_yet` | that person has not signed in, or their name is not confirmed |
| `conflict`, `last_owner` | nobody else who can act owns the team: make another one first |
| `unauthorized` | you do not own the team |

The security discussion: [Security, section 20](../../security.md#20-a-team-on-a-brigade-server), "Several owners".
