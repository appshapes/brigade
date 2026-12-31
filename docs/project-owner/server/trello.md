# Let teams bring their board from Trello

A team that works on Trello can have its board on the Brigade Board. For that your server gets an account of its own at Trello, one for the
whole server. An owner of a team adds that account to their Trello board, as they would a colleague, and the board shows up in Brigade's app by itself.
You set the account up once.

This is in trial. Brigade reads the board, shows the team's owners how it would stand here, brings it when one of them presses, and keeps it in step with Trello from then on. It changes no card on Trello before one of them lets it, for that one board.
It needs the board's app with its sign-in ([Let people sign in to the board](sign-in.md)).

## What you agree to

Whoever registers an app at Trello agrees to [Atlassian's Developer Terms](https://developer.atlassian.com/platform/marketplace/atlassian-developer-terms/).
Each organization that runs a Brigade server registers its own app, so you agree for yours. Read section 6(f) before you do. It says that a developer does not

> use the Atlassian Platform to build a competitive product or offering … except as expressly authorized by Atlassian in writing

The Brigade Board can be read as such a product. We asked Atlassian for no permission and know of none. The terms also let Atlassian end an app's access, and they ask for the
users' consent and for a privacy policy (sections 9.2 and 9.5). If the access ends, Brigade reads nothing more there.

## Make the account and its key

1. **Make a Trello account for Brigade**, with a mail address that you hold and a name that people will know on their board, `Brigade` for one. That address is what the
   teams add. The account itself is free.
   - **One account is for one Brigade server.** A second server needs an account of its own.
   - **Nobody makes cards on Trello with that account.** When an answer of Trello's was lost, the server knows its own card by being the only one that the account made and that it had no answer for ([ADR 0138](../../decisions/0138-put-work-made-here-on-trello-by-a-second-yes-or-one-by-one.md)).
   - **To give the server another account,** add it to the boards first, then change the files and start the server again. The card that was being made then, if there was one, is asked about at its work item: only the account that made a card can say so. Every board then waits until an owner of its team brings it back and says again what may go there, so tell them before.
2. **Make a board with that account**, if Trello has not made one, so that it has a workspace. No team is ever offered the account's own boards.
3. Signed in as that account, open [Trello's page for apps](https://trello.com/apps/admin) and press **New**. The app belongs to the account's own workspace and uses no
   Power-Up capabilities, so it needs no address for a connector.
4. On the app's page open **Trello Auth**, press **Generate a new API Key** and put the key into a file, as below. Put the *secret* beside it into a file too when Trello can reach your server: with it Trello says at once when something changes ("How soon a change comes", below).
5. **Make the token.** Still signed in as Brigade's account, open this address with your key in it, and press **Allow**. Put the token that you are shown into its file.

   ```
   https://trello.com/1/authorize?expiration=never&scope=read,write&response_type=token&name=Brigade&key=YOUR-KEY
   ```

With `scope=read,write` a team's owner can also [let changes go to their board](../../team-admin/configure/features-in-trial.md#let-changes-go-to-trello). It is asked of them for each board, and nothing is written there before. With `scope=read` Trello itself holds Brigade to reading, and such an owner is told that your key only reads. We have not tried whether Trello also calls your server for a token that only reads. Where it does not, boards are read every minute.

## Put it into the server

With `brigade` as the server's user:

```sh
sudo install -o brigade -g brigade -m 0600 /dev/null /etc/brigade-server/trello-api-key
sudo install -o brigade -g brigade -m 0600 /dev/null /etc/brigade-server/trello-token
sudo tee /etc/brigade-server/trello-api-key > /dev/null    # paste the key, Enter, Ctrl-D
sudo tee /etc/brigade-server/trello-token > /dev/null      # paste the token, Enter, Ctrl-D
```

Add this to the file that `--app-config` names:

```json
"trello": {
  "mail_address": "brigade@example.com",
  "api_key_file": "/etc/brigade-server/trello-api-key",
  "token_file": "/etc/brigade-server/trello-token",
  "api_secret_file": "/etc/brigade-server/trello-api-secret"
}
```

The last line, and its file, are for the *secret* of step 4, made as the two others. Leave it out where Trello cannot reach your server.

Then ask whether it is right, as the server's user, and start the server again:

```sh
brigade-server --check-trello --app-config /etc/brigade-server/app.json
```

It says which account the key and the token are of, whether the token may write, when it ends, how many boards it is on that somebody else made, and for how many Trello calls your server. It names no board. When something is wrong it
says what, and ends with the status 1. The server may run meanwhile. Trello does not tell the account's mail address, so see for yourself that the one in the file is right.

The server has to reach `api.trello.com` over HTTPS. From then on an owner of each team finds **Trello** under **In trial** on the page **People**
([Try a new part of the app first](../../team-admin/configure/features-in-trial.md#a-board-from-trello)).

## How soon a change comes

**A server that Trello cannot reach needs nothing more.** It asks Trello once a minute what changed, and misses nothing. The secret only makes most changes come sooner.

| | Without the secret | With it, when Trello reaches your server |
| --- | --- | --- |
| A card that is made, moved, changed, commented on, archived or deleted | within a minute | within seconds |
| A label's new name or colour, who is on the board | within the hour | within the hour |

With `api_secret_file` the server asks Trello to call `https://<your server>/app/heard/trello` for each board that a team follows, and to stop when the team lets go of it. The address has to be open to the internet over HTTPS, with a certificate that Trello takes. A call that has not Trello's signature is refused. One that has it makes the
server ask Trello what changed, and nothing is written from the call itself. So a call that is lost does no harm: the server asks for all boards once a minute, and reads each board whole once an hour.

The archived cards of a board come only when a team's owner asks for them. The server reads them one by one, at most four a second for all teams together, and at most 5,000 of a board, so that every team's boards stay in step meanwhile.

One question a minute is for all teams together. A board of 1,000 cards takes about ten more each hour, and each time that something changes on a board, a few more.

## The files on the cards

Where your server keeps files ([Files on work items](run-the-server.md#files-on-work-items)) and a team has both **Trello** and **Files** on, the files of the team's open cards come onto your server's disk. They count in the team's room, 5 GB unless you set another, and stop before its last tenth, so that the team's people can still add some.
Where they are more than that, an owner of the team is asked first. The hourly bound for a person does not hold for them.

They come from `api.trello.com` as everything else does, one at a time for a board, in the same 80 questions in ten seconds. With `--files off` they stay on Trello.

Where an owner of a team lets files go to their board, what the team adds goes there from your server's disk, one at a time as well. Trello takes files up to 10 MB on a free workspace and up to 250 MB on one that is paid for, and what is larger stays here. It needs a token that may write.

## What it costs at Trello

| The team's Trello workspace | The account on it |
| --- | --- |
| Free | costs nothing |
| Standard or Premium | is free as a guest on one board. On two or more boards of the same workspace Trello [bills it like a member](https://support.atlassian.com/trello/docs/multi-board-guests/) |

That is the team's own bill. A workspace can also let only its own people onto its boards. Then Trello refuses the address, and an admin of the workspace has to let it in.

## Whose board it is

All teams use the one account, so on a server with more than one team each owner shows that a board is theirs.

1. The owner is given a name in the app, such as `ferry-7Q2K`, which is good for an hour, or until the server is started again. A page that is open gives another then, and says so: a list that has the name from before is renamed to it.
2. Somebody who is an admin of the board on Trello makes a list there with that name. The list may be archived once the board shows up in the app, not before: an archived one is not looked at. Such a list never comes to the board here, whichever team's name it has, unless somebody puts cards into it.
3. The board is that team's then. Until that, no owner is told of any board. The server holds that in memory, so after a restart it is to be shown again, but for a board that the team has brought: that one stays its own until it lets go of it.

With one team on the server there is nobody else whose the board could be. So every board that somebody added the account to is offered to that team's owners, with nothing to show.
That is so too when you take teams off the server until one is left: take Brigade's account off the boards of the others first.

## When something is wrong

| The app says | What it is |
| --- | --- |
| Trello does not let Brigade in | The key or the token is not right, or was taken back. The server's log says so once a minute, and `--check-trello` says more |
| Trello does not answer | It is down or slow, or your server does not reach it. The page goes on asking |
| A board has been behind since some time | Trello did not answer, or did not let Brigade in. The server asks again every minute, and brings what changed with the first answer. When something is wrong with one board alone, that board is tried again after a minute at first and at least once an hour |
| A change takes a minute to come | Trello does not call your server. `--check-trello` says for how many boards it does. Is the address open to the internet, and is the secret that of the same app as the key? |
| A board stopped on its way | The page **Trello** says why, to everybody in the team that has it on. The server tries again by itself, after a minute at first and at least once an hour, and its log has the reason once |
| This server's key may only read at Trello | An owner of a team wants changes to go to their board, and the token was made with `scope=read`. Make another with `scope=read,write`, put it into the token's file and start the server again |
| Brigade may only look at this board on Trello | Brigade is on that board as an observer. An admin of the board makes it a normal member there |
| Brigade's server cannot read its own list of the cards it asked for | The file `trello/asked.json` in the data directory, or the file `trello.asked` beside that folder. The server's log says which, and why it cannot be read. No team gets a new card until it can, and changes to the cards that are there go on. When it is its owner or its mode, put that right: the server goes on by itself. When it is damaged, stop the server, remove that one file and start it. When both are, the log names the other one after that start: do the same with it then. After `trello.asked` nothing else is to do. After `asked.json`, for a little over a minute the server then asks for no card at all. After that, in each team that had a card made before, every older work item without a card that is meant for a board says that nobody knows whether it has one, and somebody presses **Make a card** or **Only here** there, once for each. That holds as well for one that is meant for a board only later. What is added after that gets its card. Which teams those are, `trello.asked` says. Never remove both at once: the server then takes itself for one that never asked for a card, and can make a second one |
| Trello asks Brigade to wait | It was asked more often than it allows. The server keeps to 80 questions in ten seconds, and waits as long as Trello says, a minute at most |

**To stop it,** take `trello` out of the file and start the server again. What teams brought stays on their boards. To take the token back, sign in at Trello as Brigade's account and revoke it under its account's settings.
To take one board back, its people remove the account from it. Brigade reads nothing of it from then on.
