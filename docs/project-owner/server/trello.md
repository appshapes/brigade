# Let teams bring their board from Trello

A team that works on Trello can have its board on the Brigade Board. For that your server gets an account of its own at Trello, one for the
whole server. An owner of a team adds that account to their Trello board, as they would a colleague, and the board shows up in Brigade's app by itself.
You set the account up once.

This is in trial. Brigade reads the board, shows the team's owners how it would stand here, and brings it when they press. It writes nothing on Trello.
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
2. **Make a board with that account**, if Trello has not made one, so that it has a workspace. No team is ever offered the account's own boards.
3. Signed in as that account, open [Trello's page for apps](https://trello.com/apps/admin) and press **New**. The app belongs to the account's own workspace and uses no
   Power-Up capabilities, so it needs no address for a connector.
4. On the app's page open **Trello Auth**, press **Generate a new API Key** and put the key into a file, as below. The *secret* beside it is not needed.
5. **Make the token.** Still signed in as Brigade's account, open this address with your key in it, and press **Allow**. Put the token that you are shown into its file.

   ```
   https://trello.com/1/authorize?expiration=never&scope=read&response_type=token&name=Brigade&key=YOUR-KEY
   ```

`scope=read` has Trello itself hold Brigade to reading. Nothing that Brigade does today needs more.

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
  "token_file": "/etc/brigade-server/trello-token"
}
```

Then ask whether it is right, as the server's user, and start the server again:

```sh
brigade-server --check-trello --app-config /etc/brigade-server/app.json
```

It says which account the key and the token are of, whether the token may write, when it ends, and how many boards it is on that somebody else made. It names no board. When something is wrong it
says what, and ends with the status 1. The server may run meanwhile. Trello does not tell the account's mail address, so see for yourself that the one in the file is right.

The server has to reach `api.trello.com` over HTTPS. From then on an owner of each team finds **Trello** under **In trial** on the page **People**
([Try a new part of the app first](../../team-admin/configure/features-in-trial.md#a-board-from-trello)).

## What it costs at Trello

| The team's Trello workspace | The account on it |
| --- | --- |
| Free | costs nothing |
| Standard or Premium | is free as a guest on one board. On two or more boards of the same workspace Trello [bills it like a member](https://support.atlassian.com/trello/docs/multi-board-guests/) |

That is the team's own bill. A workspace can also let only its own people onto its boards. Then Trello refuses the address, and an admin of the workspace has to let it in.

## Whose board it is

All teams use the one account, so on a server with more than one team each owner shows that a board is theirs.

1. The owner is given a name in the app, such as `ferry-7Q2K`, which is good for an hour.
2. Somebody who is an admin of the board on Trello makes a list there with that name. The list may be archived once the board shows up in the app, not before: an archived one is not looked at. Such a list never comes to the board here, whichever team's name it has, unless somebody puts cards into it.
3. The board is that team's then. Until that, no owner is told of any board. The server holds that in memory, so after a restart it is to be shown again, but for a board that the team has brought: that one stays its own until it lets go of it.

With one team on the server there is nobody else whose the board could be. So every board that somebody added the account to is offered to that team's owner, with nothing to show.

**You can do without the list** on a server with several teams. Add this line beside the three under `trello`:

```json
"offer_every_board": true
```

Then, while one team alone has Trello on, its owner is offered **every board that Brigade was added to, another team's too**, and can read its cards. That happens when somebody of another team adds Brigade before their own team has Trello on, or leaves it on the board after
turning Trello off. A board that a team has brought is offered to no other. Write the line only where every owner on the server may see every such board. While two or more teams have Trello on, each shows its boards by the list all the same.

## When something is wrong

| The app says | What it is |
| --- | --- |
| Trello does not let Brigade in | The key or the token is not right, or was taken back. The server's log says so once a minute, and `--check-trello` says more |
| Trello does not answer | It is down or slow, or your server does not reach it. The page goes on asking |
| A board stopped on its way | The page **Trello** says why, to everybody in the team that has it on. The server tries again by itself, after a minute at first and at least once an hour, and its log has the reason once |
| Trello asks Brigade to wait | It was asked more often than it allows. The server keeps to 80 questions in ten seconds, and waits as long as Trello says, a minute at most |

**To stop it,** take `trello` out of the file and start the server again. What teams brought stays on their boards. To take the token back, sign in at Trello as Brigade's account and revoke it under its account's settings.
To take one board back, its people remove the account from it. Brigade reads nothing of it from then on.
