# Let teams bring their space from Jira

A team that works in Jira can have its space on the Brigade Board, or up to ten of them. A *space* is what Jira called a project before. For that your server gets an
account of its own at Jira, one for the whole server and for one Jira site. You set it up once. It needs the board's app with its sign-in ([Let people sign in to the board](sign-in.md)).

This is in trial. Nothing goes back to Jira until an owner of a team allows it for a space, and never with an id that may only read.


It can take two people:

- **whoever runs your Jira**, the organization admin at Atlassian. Only they can make the account, which is a *service account*: an account at Atlassian for a program, not for a person;
- **you**, who put its id and its secret into the server.

## What the account can reach

It can open each space that is open to your whole company, without anybody letting it in. On a Free site of Jira it can open and administer every space.
**Brigade reads, counts and names only the spaces that somebody gave a code for.** That is a promise of Brigade's, and Jira does not hold it to that.

Whoever runs your Jira can hold it tighter there:

- **Give the id no right to write.** The two rights to read are enough to bring a space here. Then nothing can go back to Jira.

- **Make a space private** that is not for everybody. Then Brigade's account opens it only after an admin of the space let it in.

## Make the account, its id and its secret

Whoever runs your Jira does this, at [Atlassian's administration](https://admin.atlassian.com). Atlassian's own pages say more: [service accounts](https://support.atlassian.com/user-management/docs/understand-service-accounts/), and
[their id and secret](https://support.atlassian.com/user-management/docs/create-oauth-2-0-credential-for-service-accounts/), with what the organization needs for them.

1. Open **Directory**, then **Service accounts**, and press **Create a service account**. Call it by a name that people will know in Jira, `Brigade` for one, and give it a role for Jira on your site.
   Atlassian gives it a mail address by itself. By that address people let it into a private space.
2. On the account's page press **Create credentials** and take **OAuth 2.0**.
3. Choose the rights `read:jira-work` and `read:jira-user`. If teams are to [let changes go to Jira](#let-changes-go-to-jira), choose `write:jira-work` and `write:issue:jira-software` too. **They cannot be changed later.** Another choice needs a new id and secret.

4. Copy the client ID and the client secret. Atlassian shows the secret only this once.

Hand the secret to whoever runs the server as you hand over a password, and never by chat or on a work item.

## Put it into the server

With `brigade` as the server's user:

```sh
sudo install -o brigade -g brigade -m 0600 /dev/null /etc/brigade-server/jira-client-secret
sudo tee /etc/brigade-server/jira-client-secret > /dev/null    # paste the secret, Enter, Ctrl-D
```

Add this to the file that `--app-config` names:

```json
"jira": {
  "site": "strait-ferries.atlassian.net",
  "client_id": "…",
  "client_secret_file": "/etc/brigade-server/jira-client-secret"
}
```

`site` is the address that people open your Jira at. It can stand there as you copy it from the browser.

Then ask whether it is right, as the server's user, and start the server again:

```sh
brigade-server --check-jira --app-config /etc/brigade-server/app.json
```

It says whose the id and the secret are, for which Jira, whether they may write, and by which address people let Brigade into a private space. It reads nothing of a space, and never prints the secret. The server may run meanwhile.

The server has to reach three places over HTTPS: your site, `auth.atlassian.com` and `api.atlassian.com`. From then on an owner of each team finds **Jira** under **In trial** on the page **People**.

## Whose space it is

All teams use the one account, and it can open spaces that nobody gave it. So an owner shows that a space is theirs, also on a server with one team:

1. The owner types the space's key in the app, such as `FERRY`, and is given a code, such as `ferry-7Q2K`. It is good for an hour, or until the server is started again. A page that is open gives another then, and says so.
2. An admin of the space puts the code into the space's description in Jira, or at the end of its name. A space that a team manages itself has no description on its page. The app shows the name without the code.
3. The server asks Jira for the name and the description of that one space every few seconds while the page is open. Once the code is there, the space is that team's to bring, and the code can be taken out again.

Until then the app says of every key the same, whether there is no such space, it is of another kind than software or business, Brigade may not open it or the code is missing. So nobody can learn from it which spaces your company has.

Once a space is here, the server asks Jira each minute what was changed in it. About once an hour it asks where each issue stands, less often when the spaces together are very large, and once a day it reads a space whole. For that it keeps in its memory where each issue stands, and the title and the text of each epic. Under `jira/` in the data directory it has numbers that tell whether an issue changed, and no text.

**How much memory that takes:** about 2.5 kB for each issue, a finished one too, so 25 MB for 10,000 issues. While a space is read whole it takes more, up to 250 MB for a space of 10,000. The server reads one at a time, so after a start the page of a team with many large spaces can say for some minutes that one is not read yet.

**When the server could not open a space any more,** the space waits, also once the server can open it again. An owner of the team brings it back in the app with a new code: one from before does not count.

**On a Free site everybody who uses the Jira can change every space.** There the code shows that one of them put it there, and not that they look after the space. Jira does not tell the server which plan the site is on, so the app warns the owner wherever the account itself has the rights of an admin in the space.

## Let changes go to Jira

An owner of a team can let what is changed here go to their space, each space by itself. They read before that who reads it then, and that Jira sends mail ([what goes there](../../team-admin/configure/features-in-trial.md#let-changes-go-to-jira)). It needs two things:

- **an id that may write**, with `write:jira-work`, and with `write:issue:jira-software` for the order of work items in a list. Without the second the order alone stays as it is in Jira. `--check-jira` says what yours may do. Where it may not, [give the server another one](#give-it-another-id-and-secret);
- **a role in the space** with which the account may comment on work items, move them and edit them. An admin of the space gives it. To give somebody work, to put work in another place and to make work items are rights of their own there, and without one of them that part stays here.

**To hold it back for every team,** give the server an id that may only read. A yes that an owner gave before waits then, and does not end.

- **Once the server has an id that may write again, all that waited goes to Jira at once:** of every team whose owner's yes still stands, and with Jira's mail for each change.
- **To end it instead,** ask an owner of each such team to press **Stop sending changes…** on the page **Jira**. They can while it waits too. Then what was changed here meanwhile does not go, also not after a later yes.

Everything in Jira then stands under the account's name, and a comment begins with the name of whoever wrote it. So call the account by a name that people know.

## When something is wrong


| The app says | What it is |
| --- | --- |
| No code in FERRY | The key is another, the space is neither a software space nor a business space, Brigade may not open it, or the code is in neither place. Brigade sees only that it finds none. An admin of the space looks there |
| Brigade cannot open Ferry app any more | Somebody took Brigade out of the space, made it private or deleted it, and Jira does not say which. The other spaces go on. An owner of the team brings it back once Brigade is let in again. A service space or a product discovery space that 0.78.0 let in says the same after the update, and cannot come back: an owner lets go of it |
| Jira does not let Brigade in | The id or the secret is not right, or was revoked, and `--check-jira` says more. Or Jira refuses one question, and the server's log says which one and what Jira answered. The server asks again once a minute |
| Jira does not answer | It is down or slow, or your server does not reach it. The page goes on asking |
| Jira asks Brigade to wait | It was asked more often than it allows. The server waits as long as Jira says, and a day at most |

`--check-jira` ends with the status 1 when something is wrong.

| It says | What to do |
| --- | --- |
| There is no Jira at strait-ferries.atlassian.net | Open your Jira in a browser and take the name from its address. It ends in .atlassian.net |
| Atlassian does not know this id | Copy `client_id` again from where it was made |
| Atlassian knows the id and does not take the secret | See that the file holds all of it, and that it was made with this id. Atlassian shows a secret only once: if it is lost, ask whoever runs your Jira for a new one |
| Atlassian does not take the id and the secret together | See that both were made together, and that the file holds the whole secret |
| The id may not read work items, or may not read people | That cannot be changed later. Ask whoever runs your Jira for a new id and secret of the same account, with the rights `read:jira-work` and `read:jira-user` |
| Atlassian takes the id and the secret, but they do not open the Jira at strait-ferries.atlassian.net | Ask whoever runs your Jira to let the account use Jira there, and see that the site is the right one |
| auth.atlassian.com does not answer | This server has to reach it on port 443 |
| auth.atlassian.com gave an answer that Brigade cannot read | Try again in a minute. If it stays so, something between this server and Atlassian may be answering instead, such as a proxy. Ask whoever looks after your network |

## Give it another id and secret

The same service account can have more than one. Make the new id and secret, change `client_id` and the secret's file, ask `--check-jira`, and start the server again. Then whoever runs your Jira revokes the old one: **Directory**, **Service accounts**, the account, **Credentials**, **Revoke**.

**To stop it,** take `jira` out of the file and start the server again, and have the id and the secret revoked.
