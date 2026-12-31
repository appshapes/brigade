# What Trello and Jira give a sync, what they limit, and how the best tools do it

Work item 755, for the plan of a sync into the Brigade Board (work item 756, under roadmap item 754). Every page was
read on **2026-12-29**, without signing in to anything. So this page is what the vendors write, and what others report,
**but for what is marked "seen"**: that was read on the same day, without an account, from the public board on which
Trello's developers announced their work, through Trello's own interface for programs.

How to read a claim:

- **[T3]** means it was read there; the list is in [Sources](#sources). Sources that begin with T are Atlassian's own
  pages; **[X1]** and the like are somebody else's.
- **Inferred** means that no page says it in so many words, and the reason is beside it.
- **Contradiction** means that two pages disagree.

Part 1 is Trello, part 2 the other tools, part 3 Jira, part 4 what makes a sync hard in both directions,
part 5 how the server can act without being a person. Each part ends
with the facts that a plan must not get wrong and with what could not be found out.

## Part 1: Trello

### The short answer

- **Everything on a Trello board can be read, and nearly all of it can be written.** A first import is a handful of
  requests, not thousands.
- **A team's owner can connect with one press only after somebody registered an app at Trello for that server, once.**
  Atlassian's terms forbid sharing one registration's secret or shipping it in an open project.
- **No allowance is held to one board.** It covers every board that the person who connects can see.
- **Everything we write at Trello stands under the name of the person who connected.**
- **We never learn the email addresses of a board's members**, so people cannot be matched by address.
- **Webhooks alone lose changes.** Trello tries again three times in three and a half minutes and then drops the
  change. Trello's history does not show every change either. Only reading the board again and comparing finds all.
- **The terms have a clause on competing products**: no use of the platform "to build a competitive product" (section 6).

### 1. How a program is let in

There are two ways, and both are open to a new app today:

| | Key and token ("Trello Auth") [T1] | OAuth 2.0, since 2026-09-15 [T2] [T3] |
| --- | --- | --- |
| What Trello's staff say | "not going away", no end date set [T4] | recommended for new apps, "to avoid transitioning … in the future" [T4] |
| What the person sees | Trello's older page: the app's name, what it may do, for how long; the button is "Allow" [T1] | a newer consent page like Jira's; "Allow" as well [T3] [T4] |
| What can be asked for | `read`, `write`, `account`, each for everything the person can see | ten separate permissions, among them `read:board:trello` and `write:board:trello` [T2] |
| How long it lasts | 1 hour, 1 day, 30 days or for ever, as the app asks [T1] | the pass 1 hour; the renewal pass 90 days, good **once**, and each renewal gives a new one [T3] |
| Where the person comes back to | an address whose origin is in the app's list; with none in the list "no redirect URL will work"; `*` stands for a part of a name [T1] | an address that is in the app's list [T2] |
| Without a return address | Trello shows the token, and the person copies it [T1] | not possible (inferred: the address is one of the required fields) |
| Attachments | can be fetched [T5] [X1] | **refused**, one developer reports on 2026-10-13 [X1]; Trello's description of the interface has no word on it |

- **A renewal must be saved at once.** The renewal pass works a single time. A server that loses the new one, for
  example in a crash between Trello's answer and its own disk, has to send the person back to Trello [T3] [T4].
  Trello's staff admit that this is hard for "long-running server processes" and name the older way for "long-lived
  unattended access" [T4].
- **Ending of the old way:** in 2025 Trello meant to end it. In September 2026 it wrote that there is no date, and that
  none will be set before programs without a signed-in person have another way [T4] [T6].

**Can one app of ours serve everybody's servers?** Not as things stand:

1. "All Atlassian Platform access keys or developer credentials are Atlassian's Confidential Information and may not be
   shared with third parties", and a developer "must not embed them in open-source projects" [T7, 2.1]. *Contradiction:*
   the guide for programs calls the key alone "intended to be publicly accessible" [T8]. The secret never is.
2. Each server's address must be in the app's list at Trello, which only the app's owner can edit [T1] [T2].
3. Calls are counted for each key: every server would share 300 calls in 10 seconds [T9].
4. A webhook's signature is checked with the app's secret [T10], which would then be on every server.

**So each operator registers an app of their own** (inferred from the four). Atlassian's guide for **Jira** forbids just
that at first sight; its staff excepted software on customers' own servers. Both are in part 3, section 1. On none of the
Trello pages read does the rule stand.

The registration is done at `trello.com/apps/admin` by an
admin of a Trello workspace: "New", then "My app doesn't use Power-Up capabilities", then name, workspace, two
email addresses and author. The first time, an agreement has to be accepted [T11]. Then the return address and the
permissions are entered, and the key and its secret are copied to the server. After that every team's owner on that
server only presses. A page for this step is what we already have for Slack and for Teams.

**What the allowance reaches.** Every board the person can see, private ones too: a token gives "access to the entire
user's account" [T1]. An OAuth pass is held to one *workspace* when the app is a Power-Up, and then it always has the
right to write as well. An app that is no Power-Up has no such limit, and can ask for reading alone [T2]. **No way holds
it to one board.** A workaround (inferred): a Trello account of its own, a member of that one board only. It then sees
one board, and our comments stand under its name and not under a person's. It counts as one of the 10 people a
free workspace may have [T12].

**When the allowance ends.** The person can take it back at Trello at any time. The next call is then answered 401,
"invalid token" [T1], and **the webhooks are deleted without a word to us** [T10]. When the person leaves the board, the
webhook stays and simply brings nothing [T10]. So silence can mean "nothing changed" or "we are cut off", and only
a call of our own tells which.

### 2. How a change arrives

**What the server must offer** [T10]: an address on the internet that answers `HEAD` with 200 when the webhook is made. A bad
certificate is refused; Trello speaks TLS on port 443 alone. Calls come from `104.192.142.240/28` (Trello also
points to `ip-ranges.atlassian.com`). One webhook on the board is enough; there is no limit on their number [T8].

**What comes:** a `POST` for each change with the action (its id, type, time, who did it, and `old` with the former
value) and the board. The header `X-Trello-Webhook` signs body and address together, HMAC-SHA1 with the app's secret,
in base64 [T10].

**When we do not answer:** Trello tries again after 30, 60 and 120 seconds, "before stopping" [T10]. An outage of four
minutes therefore loses changes for good. The webhook itself is switched off only after 30 days of failures *and* more
than 1,000 of them; one success clears both counts. Answering 410 deletes it [T10].

**What is not promised anywhere:** how soon a call comes, that calls come in order, that none comes twice. No page gives
a number. The action's id and time have to do that work.

**Reading what was missed.** `GET /boards/{id}/actions` gives up to 1,000 actions a call, `since` and `before` a date or
an action's id [T8] [T13]. *Seen:* two calls went back from 2026 to 2015 on the public board, and an action given as
`since` is not repeated. No page says how far back it is promised. **But this history leaves out** [T14]:

| Trello sends it by webhook, and the history does not list it |
| --- |
| a label put on a card or taken off; a label made, renamed or deleted |
| a comment **edited** or **deleted** |
| a checklist's item added, renamed or deleted (its ticking is listed) |
| a member taken off the board; votes |

Custom fields' actions are in neither of Trello's two lists; their own page says that webhooks bring them [T18].

**So the history cannot repair a gap by itself.** What can: read all cards again and compare. A card's
`dateLastActivity` also moves for some changes that leave no action, as Trello says of a renamed checklist item [T15].
A first pass that reads only `id` and `dateLastActivity` is one call for 1,000 cards. Whether a label or an edited
comment moves it, no page says.

**Telling our own changes apart** (Trello's own advice against loops [T10]): send the header
`X-Trello-Client-Identifier`, up to 1,000 characters, with each write, and it comes back with the webhooks of the same
key. It is **not stored**, so what is read later from the history does not carry it. *Seen:* actions made by a program
carry `appCreator` with an id, in no documentation. The person's id does not help, because we write as them.

### 3. What is on a board, and how it fits ours

| Trello | What a program finds [T13] [T15] [T16] | The Brigade Board today |
| --- | --- | --- |
| **List** | name, order (`pos`, a number with fractions), archived or not. A board in Trello's example takes 475 open ones | 24 lists, a name of 64 characters |
| **Card, title** | no limit stated | 200 characters |
| **Description** | up to 16,384 characters, Markdown | 65,536 |
| **Order in a list** | `pos`; written as `top`, `bottom` or a number | a place in the list |
| **Labels** | any number on a card, 10 colours or none, a name that may be **empty** | 12 tags of 48 characters, no colour |
| **Members** | any number on a card | one assignee |
| **Start, due, "complete"** | two dates and a mark; the mark is separate from the list | no dates |
| **Comments** | actions of type `commentCard`; reactions beside them. No limit stated by Trello; others write 16,384 [X2] | 16,384 |
| **Checklists** | several, each item with state, order, due date and one member | none |
| **Attachments** | uploads (10 MB, or 250 MB on paid plans) and links [T17] | none |
| **Custom fields** | text, number, date, tick, choice; at most 50 a board [T18] | none |
| **Cover, stickers, votes, place on a map** | readable | none |
| **Special cards** | `cardRole`: a line between cards, a link, another board, a **mirror** of a card elsewhere (`mirrorSourceId`) | none |

Large boards: about 5,000 open cards and 2 million in all. The numbers are examples and "may vary" [T19].

**Archived and deleted are different things:**

- **Archived** is `closed: true`, kept for ever and brought back at will [T20]. **An archived list does not mark its
  cards**: they keep `closed: false` [T15]. The filter `visible` leaves them out, and `open` does not [T13].
- **Deleted** cannot be undone, and a card must be archived first in Trello's own app [T20]. What reaches us is the
  action `deleteCard`, or nothing when we missed it. Then the card is just absent from the next reading.
- **Moved to another board** looks like a deletion from here: `moveCardFromBoard`. The card's number on the board
  (`idShort`) is "subject to change as the card moves" [T15]. Only the long `id` is safe to keep.

**People.** Name, username, picture, initials and role, for every member of the board [T13]. **No email address:**
"You can only access the email address of users who granted that token. 1 token == 1 email address", Trello's staff
wrote in 2020 [T21]. *Seen:* none of the public board's 12 members came with an address; all came with `aaId`, which is
the Atlassian account's id (inferred from its name; if so, it is the same person's id in Jira). A person who was invited and never signed up is a member too and
can have cards [T22].

**Files and pictures.** Since December 2023 an uploaded file opens only for somebody signed in to Trello who can see the
board [T17]. *Seen:* on a card that is not public the address answers "unauthorized permission requested"; on a public board it
opens for anyone. That holds for covers and their smaller versions as well, whose addresses have the same form. **So a picture shows to a teammate
without a Trello account only if our server fetches it and keeps or passes on a copy.** Trello's staff advise just
that [T5]. Fetching needs the key and token in the `Authorization` header, not in the address [T5].

**Who can put text on a board without being a member of it:**

- **Whom the board lets comment**: nobody, members (the default), observers too, workspace members too, or, on a public
  board, any Trello user [T25]. A program reads it as `prefs.comments`: `disabled`, `members`, `observers`, `org`, `public`
  [T16].
- **Whoever knows a member's mail address for the board or for a card.** "If you share them, other people can create cards
  or comments as you" [T26]. The text then stands under the member's name. There is an action type `emailCard` [T14];
  whether today's mails make it was not found, and for a comment by mail there is no type.
- **Trello's automation** writes under the name of the person who made the rule, as users report [X3].

Workspace members can join by themselves where the board allows it (`prefs.selfJoin`) and it is not private; an invitation link lets in anyone who has it
[T25] [T27]. `memberships` lists every member with `admin`, `normal` or `observer`, and whether they are confirmed. Guests
are in it as normal members, without a mark [T15] [T28].

### 4. Limits, and what an import costs

- **300 calls in 10 seconds for a key, 100 for a token** [T9]. Every answer says how many are left. Too many gives 429;
  more than 200 such answers in the window blocks the key until it ends [T9].
- `/1/members/…` has a limit of its own: 100 calls in 15 minutes. `/1/boards/{id}/members` does not count to it [T9].
- **A board of 1,000 cards with 3,000 comments is about 6 calls** (inferred): one for the board with lists, labels,
  members and fields; one or two for the cards with checklists, attachments and field values, at most 1,000 a call [T8];
  three for the comments, 1,000 a call. Trello may refuse an answer that grows too large, and advises smaller parts [T9].
  *Seen:* 174 cards with all that came in one answer of 1.1 MB in half a second. Attached files are one call each.
- Asking for cards *with* their comments is the wrong way: it stops at 300 actions [T13].

### 5. Writing back

- **The name on it is the connected person's**, always: a program acts "on behalf of the user" [T1]. There is no field for
  another's name when a comment is written [T16]. The usual way out is to write the name into the text (part 2).
- All can be written: cards, order, labels, members, dates, checklists, fields, comments, archiving, deletion [T16].
- **A comment can be edited and deleted by the program**, through its action's id [T16].
- Trello has no "write this only if nobody changed it since" (not found in the description of the interface). Two writes at
  one time: the later one wins, and nobody is told.

### 6. The terms

What they say, word for word where it matters. **This is not legal advice.**

- **"[You agree not to] use the Atlassian Platform to build a competitive product or offering, or with Marketplace Apps that
  substantially replicate any features or functionality of Atlassian Apps, except as expressly authorized by Atlassian in
  writing"** [T7, 6(f)].
- The agreement with customers has a clause on the same subject: a customer must not "use the Products to develop a similar or
  competing product or service" [J16, 2.2(d)].
- On the EU Data Act, Atlassian writes that it "enables customers to export their data at anytime" [J15].
- Atlassian may end the agreement with 30 days' notice, for any reason [T7, 16.2].
- **Data:** consent of the users, terms and a privacy policy of our own, "industry-standard security measures", no selling [T7, 9].
  Under a server of its own, each operator is the one who agrees and who owes this (inferred).
- **Deleting:** the present terms name no day by which a copy must go. A **public** app that keeps personal data
  longer than 14 days must ask Trello at least every 14 days who has deleted their account, and delete what it holds of
  them. Trello's page says this "only applies to public Trello apps" [T23]. An operator's own unlisted app would be none (inferred).
- **Copies on members' machines:** nothing found that forbids them, and nothing that mentions them. Atlassian's security
  requirements ask for "full disk encryption" wherever users' data is stored outside Atlassian. They are written for
  apps on its marketplace [T24], but the developer terms point to them for all [T7, 9.6].

### 7. What a plan must not get wrong

1. **The operator registers an app once.** A connect with one press exists only after that.
2. **The allowance is for all the person's boards.** Say so on our page before they press.
3. **Choose the way in with attachments in mind.** If the 2026-10-13 report holds, OAuth 2.0 cannot fetch files and the
   older way can. The older way also has no pass to lose every hour, and no announced end.
4. **Webhook first, re-reading always.** Read the whole board again at set times and after every silence or outage.
5. **Watch the connection itself**, with a small call of our own, because a revoked or powerless connection is silent.
6. **Never use a list's archiving, a missing card or a moved card as a deletion** without asking Trello about that card.
7. **Hold on to the long ids** of cards, lists, labels, members and comments. Names, numbers and places all change.
8. **Ours is smaller in five places**: titles, lists, labels, one assignee, no dates, checklists or files. What does
   not fit must be shown as such, and a sync that writes back must never shorten Trello's text to ours.
9. **People are matched by hand once**, with name and picture beside each other. No address will do it.
10. **Every write of ours is under the connected person's name.**
11. **A member's name on a text does not prove that the member wrote it.** For our sessions all text from Trello is an
    outsider's text.

### 8. What could not be found out without an account

- Whether OAuth 2.0 is still refused for attachments, or can be made to work.
- How soon a webhook comes, in what order, and whether twice.
- Whether the header of our own writes comes back in the webhook's headers or its body; the page says only "returned to webhooks".
- What the new consent page says, word for word, and whether it lets a person choose a workspace for an app that is no Power-Up.
- Whether using the renewal pass every day keeps a connection alive for ever, or the 90 days end it all the same.
- The longest title and comment that Trello takes, and what it answers above that.
- Whether `dateLastActivity` moves for labels, custom fields and edited comments.
- Whether `appCreator` is on every action a program makes.

All of these need one free Trello account, one app and one board, for about an hour.

## Part 2: how the best tools do it

What their own pages and their users say. **None of the tools was run.** Reddit, G2 and Capterra refused to be read, so
"no complaint found" proves nothing. Height closed on 2025-09-24 [L9].

### 1. What each does

| | From Trello | From Jira | Live | Run again | How it is let in at Atlassian |
| --- | --- | --- | --- | --- | --- |
| **Linear** | a command-line tool on Trello's export file; its docs name no other, one page of its own claims one | assistant, API or CSV | Jira and GitHub Issues, both ways | skips what is there, without refreshing it; undo for 14 days | Jira: the customer's API token [L1] [L2] [L3] |
| **Shortcut** | once, in the app | in the app | Jira only, uneven: a status goes to Jira and never comes back | Trello: makes doubles, as its own page says | Trello: a key and token that the customer makes [L4]. Jira: not found |
| **Height** | not found | in the app | none | updated what was there | the customer's API token [L5] |
| **GitHub Projects** | no importer found | no importer found | none with either | | |
| **Unito** | both ways | both ways | yes | links known pairs again | Trello: its own Power-Up; Jira: OAuth or the customer's API token [U1] [U2] |
| **Exalate** | no Trello | both ways | yes | goes on where it stopped | an app on Atlassian's marketplace [U3] |
| **Notion** | once | one way, repeated | Jira | | the person signs in and grants access [U4] [U5] |
| **Asana** | points to Unito | both ways | Jira | | "Asana for Jira Cloud", on Atlassian's marketplace [U6] |
| **ClickUp** | once | page refused | | "others might sneak in twice" [U7] | asks to authorize access [U7] |
| **monday** | page refused | page refused | | | |

Left out, most often: **the order of cards** (named by neither Unito nor Exalate), **edits of a comment** (Unito [U8]),
members, due dates and custom fields (Linear's Trello tool, by our reading of its code).

### 2. What each shows before anything is brought in

- **Linear is the best**: it lists the fetched issues, projects, labels and users, lets people be paired, then sums up:
  "If it looks as you expect, hit Finish to start the import" [L2].
- **Exalate** has a "Test Run" that creates nothing, and shows raw data [U9].
- **Unito** has no preview that was found. Its guide says to build a board for testing.
- **Nobody shows real cards in their new places.**

### 3. How each says that it is behind or broken

- **Linear**: a banner across each issue, "GitHub issue test #37 connected", or red with "Sync error", which opens to the cause
  [L1]. The words are from undated pictures in its docs.
- **Unito's new builder** (Enterprise) is the best on state. A flow is *Healthy*, *Needs review* (an error in the last 3
  hours), *Critical* (nothing worked for 24 hours, with the day on which it will pause) [U10]. For each item, every field is "written or
  not written, with the reason in plain words", and each failure says "Unito retries this by itself" or "Unito does not
  retry this" [U11]. Its messages are weak: to the flow's creator only, without the cause, and never that all is well again [U12].
- **Exalate**: on the item, "Not synchronized", "Synced", "Syncing...", "Error", with "Retry sync" [U13]. Users still tell of a
  status that stopped, and "there is no error anywhere" (2026-09-03) [U14].
- **A time at which the two were last in step was found in none of them.**

### 4. When both sides changed one thing

- **No tool says that it keeps both texts.**
- **Unito's new builder**: the owner picks "the truth side, which decides whose value Unito keeps" [U15]. For its older builder no
  rule was found.
- **Exalate**: in the order in which they arrive; anything finer is a script [U16].
- **Linear, Shortcut**: no rule found in their pages. Linear writes that "some drift is inevitable" [L6].
- **When the other side refuses a change**: GitHub moves the card back [L7]. Linear keeps its own, "but the Jira issue will
  not" change [L1].

### 5. People, comments, deletion

- **A person missing here**: Shortcut's importer from Linear makes a placeholder with their real name, who can be invited later and then owns
  the old work [L8]. Linear puts the person who connected in the creator's place [L1].
- **A comment's author**: Unito and Exalate write under the connected account, with the true author's name in the text.
- **Deletion**: neither Unito [U17] nor Linear's Jira sync [L1] deletes on the other side. Unito **archives** its copy
  when a card leaves the filter, which surprises.
- **Only one thread is synced** in Linear, so a private talk can stand beside it [L3].

### 6. What a plan must not get wrong

1. **Never pair lists by equal names behind the owner's back.** At GitHub it moved work backwards: "Five issues were reset
   this way within 35 minutes" (2026-11-24). Seventeen days after its start the sync was off by default [L10]. At Linear a
   status without a partner silently stays. Show the pairs, let them be changed, say what a list without a partner does.
2. **Bring the old cards too.** Unito skips them unless told, and a user concluded that it "doesn't import existing data" [U18].
3. **Run again means update**, never double and never skip.
4. **Several lists into one** has no way back: Unito then always writes the first [U19].
5. **A silent skip is the worst failure.** Say per card what was not taken over, and why.
6. **Say when it is well again**, and tell more than one person.

**Free places**, since none of the tools read has them: a preview with real cards; "last in step at"; both texts kept; the
order of cards; edits of comments (with Trello).

### 7. What could not be found out

- What the tools do that their pages do not say; how long a first import takes, in figures.
- How Linear, Shortcut and Unito prevent loops.

## Part 3: Jira

Only what differs from Trello. The clause on competing products is the same (part 1, section 6).

### The short answer

- **Jira's webhooks are better** (five more tries, an id against doubles), but they **end after 30 days** unless renewed.
- **Our copy can only move a status along the workflow's paths**, and Jira may ask for fields on the way.
- **Its text is a tree, not Markdown.** Not everything in it has a Markdown form.
- **The way in needs the app's secret all the time**, to renew a pass that lasts about an hour.
- **Jira Data Center ends on 2029-03-28.** New customers cannot buy it since 2026-03-30 [J1].

### 1. How a program is let in

- **OAuth 2.0 (3LO)**: the owner presses on Atlassian's page and picks the **site**. Everything there that the person can open is then reachable;
  a grant can be held to the picked sites, not to one project [J2].
- One return address for each app [J2]. An app is private at first: "only you can install and use it", until sharing is turned on [J2]. For an
  app that is not shared, webhooks come only when the app's owner is the person who connected [J3].
- **The pass** is renewed with one that works once and ends after 90 days without use. A second use within 10 minutes is forgiven [J2],
  which a crash needs. **A changed password ends it** [J2]. Every renewal needs the app's secret.
- **API tokens are closed to us**: apps "cannot collect or store" them, "even after taking the user's consent" [J4].

**Whose app?** *Contradiction*, and the newest word is a forum answer:

- The guide: apps that "instruct customers to create individual 3LO apps don't comply" [J2]. A post of 2025-06-06 adds that
  this holds "regardless of whether your app is publicly available or not" [J5].
- Asked about software on customers' own servers, Atlassian's staff wrote on 2025-07-30: "each customer will need to
  create their own credentials and define their specific callback URLs. The note applies to developers building cloud
  apps that would have a single callback URL" [J6].
- The same question by another vendor in September 2025 has no answer on its page [J7].

So each operator registers an app, as at Trello. It rests on one answer; it is worth asking in writing.

GitLab, which customers run themselves too, offers its marketplace app with gitlab.com passing on the installing, and a
manual way in which the operator registers a copy [X4].

### 2. How a change arrives

| | Trello | Jira, OAuth app [J8] |
| --- | --- | --- |
| More tries | 3, within 3.5 minutes | up to 5, each 5 to 15 minutes after the last |
| How soon | nothing said | "should be delivered within 30 seconds"; after bulk changes up to 15 minutes |
| Doubles | nothing said | possible; `X-Atlassian-Webhook-Identifier` is the same across tries |
| Ends | after 30 days of failures | **after 30 days, always**, unless extended |
| How many | no limit | 5 for each app and person on a site |
| Signed | HMAC-SHA1 | a bearer token (JWT) signed with the app's secret |
| Own changes | a header that comes back | that header is for Connect apps, a kind that is being ended |
| Which changes | all | issues, comments, sprints, versions. **Not attachments or links between issues** as events of their own |

- The filter takes few fields, `project` among them, so one project is possible.
- After 30 minutes without a good answer, Jira tries each webhook only once until one succeeds [J8].
- The list of failed webhooks is for Connect apps only [J3].
- **Catching up is easier than at Trello**: JQL finds what has `updated` since a time. But the time has **minutes, no
  seconds, and is in the person's time zone** [J9], and the search lags "from a few seconds to minutes" [J10]. Always ask from
  some minutes before the last reading. A deleted issue is in no search.
- An issue's history of changes can be read, for up to 1,000 issues a call [J3].

### 3. What is in a project, and how it fits

- **Status and column are two things.** A board's column holds one or several statuses. Projects run by their team set
  up their own; in those run by Jira's administrators a workflow is shared by several projects [J11].
- **A status is not written; a transition is made.** Editing an issue ignores it. The open transitions depend on the issue, its
  status and the person's rights, and some want fields filled in [J3]. So a card moved here can be impossible there.
- **Order** is a rank: "before" or "after" another issue, at most 50 at once [J12].
- **Type, parent, sprint**: an epic is a parent. The Brigade Board has a roadmap item above a work item, and no sprint.
- **One assignee**, as ours. A reporter beside it. Priority on a scale; ours is one mark.
- **People**: `accountId` and a name. **An app gets the email address of the person who connected and of nobody else** [J13].
  A name can be hidden, and an account can be `unknown`.
- **Text** is the Atlassian Document Format [J14]. In Markdown these have no form of their own: panel, expand, status, date, mention,
  text colour, underline, media. Writing back Markdown that was made from it **loses them** (inferred). A text or comment ends at 32,767
  characters; the number is from an error message that Atlassian's own tracker quotes [J17].
- **A comment can be for some only** (`visibility`) [J3]. Copied here, everybody on our team reads it.
- **Archived** issues cannot be edited and are out of the lists [J18]. A deleted one is gone, its subtasks with it.
- **Writing sends mail**: an edit notifies the issue's watchers, and only an administrator's token can turn that off [J3].
- **Attachments** are fetched with the person's pass.

### 4. Limits

- **65,000 points an hour for the whole app, over all its customers** [J19]. An issue read is a point and a call is one more; a
  write is one. With an app for each operator, do not count on an allowance of its own: Atlassian groups copies of one app made for each
  customer and gives them one quota [J24]. The post calls such copies against its policy; staff said in 2025 that the notice is not meant
  for apps on customers' own servers [J6]. (Corrected 2026-12-31: this page said that such an app has an allowance of its own.)
- For each address, 100 calls a second on paid sites and 25 on free ones, some addresses other.
- For one issue, 20 writes in 2 seconds and 100 in 30.
- **1,000 issues are about 1,000 to 3,000 points** (inferred; comments may need calls of their own).

### 5. Personal data

An app that stores names or pictures has to report whose it stores, **every 7 days** as a rule, and erase or refresh when told
[J20]. Trello asks this of public apps only; Jira's page makes no such exception. Atlassian's advice is to store none.
A copy on every member's machine makes erasing harder.

### 6. Jira Data Center

- It ends on **2029-03-28** and is then read-only; longer support is an exception. Existing customers can still buy until 2028-03-30 [J1].
- There the way in is a personal access token, or OAuth 2.0 with an app that Jira's administrator sets up [J21] [J22].
- Webhooks are made by an administrator. Their address and form changed with Jira 10 [J23]. No promise of more tries was found.
- Its server is often not reachable from outside, and ours may not be from inside.
- Users have names and keys, not `accountId`; its text is Jira's own markup, not the document format (from general
  knowledge, not from a page read today).

**Advice:** leave it out of the first version. It is a second connector for a product with a date of death.

### 7. What a plan must not get wrong

1. **Extend the webhooks well before 30 days**, and show when that failed.
2. **Ask for the open transitions first**, and have an answer for "there is no way to that status".
3. **Never write back a description that lost something on the way here.** Write back only what was changed here, or say no.
4. **Read from some minutes before the last time**, and know an issue by its id, since its key changes when it moves.
5. **Leave out comments that are for some only**, or say that they come.
6. **Tell the owner that Jira mails the watchers** when we write.
7. **No API tokens.**
8. **The duty to report personal data** belongs to the operator who registered the app, and our server has to make it possible.

### 8. What could not be found out without an account

- What Atlassian's page says to the person, word for word, for an app that it has not reviewed.
- Whether an app that is shared but not listed really gets webhooks for everyone.
- How many comments come with a search, and what an import of 1,000 issues truly costs.
- Whether other people's email addresses are really always missing.
- How to recognise our own changes; by the person alone it cannot be done when that person also works in Jira.

## Part 4: what makes it hard both ways

Mostly inferred from parts 1 to 3; the numbers point there.

| What | Why it goes wrong | What the facts allow |
| --- | --- | --- |
| **Loops** | we write, the change comes back as news, we write again | Trello: our header comes back. Both: remember what we wrote, and drop news that equals it. Never by the person's name: we write as them |
| **Order of changes** | no promise at Trello; repeated tries arrive late at both | take a webhook as a hint, and read the card itself |
| **Lost changes** | Trello gives up after 3.5 minutes, Jira after five tries; an ended permission is silent | read everything again at set times; show "last read at" |
| **Two changes to one thing** | neither offers "only if unchanged" (not found) | read just before writing; keep both texts when both moved. No tool read claims to |
| **Deleted, archived, moved** | all three look like "gone" | ask for the one card; mark it here, never delete by inference |
| **People in one and not the other** | no email addresses from either | pair by hand once; a placeholder with the real name until then |
| **Text in two forms** | Trello's Markdown is near ours; Jira's tree is not | compare with what we last read, and write back only a text that a person changed here |
| **Fields without a place** | dates, checklists, fields, second members, labels over 12 | keep them beside the work item, show that they exist, never write them back empty |
| **Our limits** | a title over 200 characters, more than 24 lists | show the short form, keep the long one, never write the short one back |
| **Strangers' text** | mail, automation and guests put words under a member's name | for a session it is an outsider's text |

**The one rule under all of them** (inferred): keep, for every card, what the other side said when we last read it. Only
with that third copy can one tell who changed what.

## Part 5: acting without being a person

The question: can the server read and write under a name of its own, and not under a teammate's? **Yes at both.** At
Trello with an ordinary account that was made for the program, at Jira with a *service account*.

### 1. Trello

- **There is no way in without a member.** Every action stands under the account whose token it is [T1]. Trello's staff:
  OAuth 2.0 "won't be supporting grant types like client credentials", and "we're working on alternative authorization
  types to cover these cases" [T4]. No date was found.
- **An account made for the program** has no name or kind of its own at Trello. None of the pages read forbids it, and none allows it in so
  many words. Unito's help tells its customers to make one for Trello, with a mail address such as bot@ their company [B1]. A
  forum answer of 2022 quotes Trello's guide: "it is often a good idea to create a Trello user specifically for building a
  single application or integration" [B2]. **The guide of today does not have that sentence**, and its older version could not be
  seen.
- The use policy forbids "Misrepresentation of yourself" [B3]. So the account's name should say that it is a program (inferred).
- **What it reaches**: the boards it was added to, and with the same token every board to which it is added later: a token "will be able to
  access any boards and Workspaces you gain access to in the future" [B4]. Guests "can only see the board they're invited to" [T28].
- **Getting onto a board**: by its mail address, under "Share" [B5]. By default every member may add people; a board can leave that
  to its admins [T25]. A workspace's admins can allow only the workspace's own members [T28].
- **What it costs**:

| Where the account is | Free workspace | Standard or Premium |
| --- | --- | --- |
| Guest on one board | free; one of 10 collaborators [B6] | free [B7] |
| Guest on two or more boards of one workspace | free; still one of the 10 | a paid seat [B7] |
| Member of the workspace | free; one of the 10 | a paid seat [B7] |

- An account without any activity for 2 years may be deleted [B8].

### 2. Jira Cloud

- **A service account** is "an account that is not associated with a person" [B9]. 5 are free, up to 250 come with Atlassian Guard Standard, up to
  1,000 with Enterprise. They "do not count towards your user limit" [B9].
- **Only an organization admin** can make one [B9]. An administrator of a project cannot.
- It is given roles in projects as a user is [B10]. So it can probably be held to one project (inferred).
- **It signs in** with an API token of 1 to 365 days [B10], or with an OAuth 2.0 id and secret [B11] for passes of 60 minutes
  [B12]. Both go through `api.atlassian.com` [B10] [B11].
- **Atlassian's rule against API tokens covers it**: it "applies equally to both user accounts and service accounts", its
  staff wrote on 2025-11-21 [B13]. *Contradiction:* a post of Atlassian's team in December 2026 recommends service accounts, API tokens
  among the ways, for "automations, AI agents, and third-party integrations" [B12]. **Nothing was found on a customer who hands the
  id and secret to somebody else's program.** One vendor's guide asks for just that [B14].
- **It has no webhooks.** "Service accounts in Jira cannot create webhooks", says Linear, which lets Jira's administrator set one up by hand
  [L1]. Two developers met errors when they tried [B15]. Atlassian's page says that only Connect and OAuth 2.0 apps can register them [J3]. The other way is to ask Jira every few minutes what was
  updated (part 3, section 2).
- **Mail to watchers**: no page was found that exempts a service account. By default Jira does not notify people of their own changes [B16];
  everybody else is told.

### 3. What other tools do, and what users say

- **Unito** advises a bot user. Without one, "While Fred's name shows up in the text, the comment is still attributed to
  Eryk", who set up the sync [B1].
- **Linear** can be set up with a Jira service account. Each person can also link their own Jira account, "to create issues and
  comments on behalf of the user" [L1]. So both ways stand beside each other.
- **Users of Asana with Jira**: "My name appears like everywhere, regardless who raised the comment" (2024) [B17].
- **Users of Trello with Slack**: "How can we ensure that the slack power up posts as the Trello bot and NOT our personal
  profiles?" [B18]
- For Trello's own automation, a community member advises a user of its own as well: so that it is not lost when a person leaves [B19].

### 4. What can be read of the people

| | Trello, a board's members | Trello, a workspace's members | Jira Cloud |
| --- | --- | --- | --- |
| Lasting id | yes; `aaId` beside it [T16] | the same | `accountId` [J3] |
| Name | full name and username | the same | the shown name |
| Picture | address and initials | the same | addresses; only initials when hidden |
| Role | admin, normal, observer [T16] | admin or normal | roles in the project, with the right to administer it [J3] |
| Deactivated | `deactivated` on the membership [T15] | the same, and a filter for it [T16] | `active` [J3] |
| Not signed up yet | `unconfirmed` [T15] | the same | not found |
| Guest | **no mark**; compare the board's members with the workspace's | not in the list (inferred) | `guest` on the user [J3] |
| A program | no mark found | no mark found | `accountType` `app`, and `appType` `service` for a service account [J3] |
| Email address | **no** | **no** | hidden by default |

- **Who may ask**: a member of a public board's list was read without an account (seen). Whether an account that is only a guest may read the workspace's
  members was not found.
- **Trello's names can be held back.** The interface knows a `nonPublic` name and picture, "visible only to members of the same
  organization" [T16].
- **What Jira's privacy hides** [J13]: the email address by default for everyone; for accounts that a company manages also the picture. The full
  name shows by default. A person who hides it appears with a public name.
- **Jira's whole list of users** needs the right to browse users. The list of who can be assigned in a project is the smaller question [J3].
- **One pairing for both** (inferred): Trello's `aaId` has the form of Atlassian's account id. If it is that, a person paired for Trello
  is paired for Jira.

### 5. What a plan must not get wrong

1. **The owner presses "Allow" while signed in as the program's account**, not as themselves. Show afterwards which account it was.
2. **One program's account for each team.** A shared one opens every team's boards with one token, and shares 100 calls in 10 seconds.
3. **The account's name says that it is a program**, and the teammate's name stands in the comment's text.
4. **Say what it costs before the second board** of a paid workspace.
5. **Recognise our own changes by the account**, which works once nobody else uses it. That answers part 4's first row.
6. **At Jira, plan to ask, not to be told**, and name the organization admin as the person needed.
7. **People are synced by their ids.** Names change, guests are not marked, and an email address never comes.

### 6. What could not be found out without an account

- Whether an existing Trello account has to accept being added to a board.
- Whether Jira sends mail for a service account's edits like for a person's.
- Whether the id and secret of a service account may be handed to a program that is not the customer's own. A question for Atlassian, in writing.
- Whether `aaId` and `accountId` are one and the same.

## Sources

All read 2026-12-29. "Changed" is the day the page itself gives.

| | Page | Changed |
| --- | --- | --- |
| T1 | Atlassian, [Authorizing with Trello's REST API](https://developer.atlassian.com/cloud/trello/guides/rest-api/authorization/) | 2026-10-01 |
| T2 | Atlassian, [OAuth 2.0 client configuration](https://developer.atlassian.com/cloud/trello/guides/rest-api/oauth-2-client-configuration/) | 2026-10-01 |
| T3 | Atlassian, [Using OAuth 2.0 with a confidential client](https://developer.atlassian.com/cloud/trello/guides/rest-api/oauth-2-confidential-client-usage/) | 2026-10-01 |
| T4 | Atlassian's staff, [OAuth 2.0 is now available for Trello](https://community.developer.atlassian.com/t/oauth-2-0-3lo-is-now-available-for-trello/102691) | 2026-09-15 |
| T5 | Atlassian's staff, [Authenticated access to S3](https://community.developer.atlassian.com/t/update-authenticated-access-to-s3/43681) | 2021-08-03 |
| T6 | Atlassian's staff, [RFC-89: Introducing OAuth2 to Trello](https://community.developer.atlassian.com/t/rfc-89-introducing-oauth2-to-trello/90359) | 2026-09-15 |
| T7 | Atlassian, [Developer Terms](https://developer.atlassian.com/platform/marketplace/atlassian-developer-terms/) | 2025-12-01 |
| T8 | Atlassian, [API introduction](https://developer.atlassian.com/cloud/trello/guides/rest-api/api-introduction/) | 2026-10-01 |
| T9 | Atlassian, [Rate limits](https://developer.atlassian.com/cloud/trello/guides/rest-api/rate-limits/) | 2026-10-01 |
| T10 | Atlassian, [Webhooks](https://developer.atlassian.com/cloud/trello/guides/rest-api/webhooks/) | 2026-10-01 |
| T11 | Atlassian, [App admin portal](https://developer.atlassian.com/cloud/trello/guides/power-ups/managing-apps/) | 2026-10-01 |
| T12 | Trello, [Pricing](https://trello.com/pricing) | not given |
| T13 | Atlassian, [Nested resources](https://developer.atlassian.com/cloud/trello/guides/rest-api/nested-resources/) | 2026-10-01 |
| T14 | Atlassian, [Action types](https://developer.atlassian.com/cloud/trello/guides/rest-api/action-types/) | 2026-10-01 |
| T15 | Atlassian, [Object definitions](https://developer.atlassian.com/cloud/trello/guides/rest-api/object-definitions/) | 2026-10-01 |
| T16 | Atlassian, [the interface's description for programs](https://developer.atlassian.com/cloud/trello/swagger.v3.json) (OpenAPI) | not given |
| T17 | Atlassian, [Add an attachment to a card](https://support.atlassian.com/trello/docs/adding-attachments-to-cards/) | not given |
| T18 | Atlassian, [Getting started with custom fields](https://developer.atlassian.com/cloud/trello/guides/rest-api/getting-started-with-custom-fields/) | 2026-10-01 |
| T19 | Atlassian, [Limits](https://developer.atlassian.com/cloud/trello/guides/rest-api/limits/) | 2026-10-01 |
| T20 | Atlassian, [Archive or delete a card](https://support.atlassian.com/trello/docs/archiving-and-deleting-cards/) | not given |
| T21 | Atlassian's staff, [Looking for an email address in API call](https://community.developer.atlassian.com/t/looking-for-an-email-address-in-api-call/43048) | 2020-12-01 |
| T22 | Atlassian, [What's a virtual user?](https://support.atlassian.com/trello/docs/whats-a-virtual-user/) | not given |
| T23 | Atlassian, [Personal data storage and GDPR](https://developer.atlassian.com/cloud/trello/guides/compliance/personal-data-storage-gdpr/) | 2026-10-01 |
| T24 | Atlassian, [Security requirements for cloud apps](https://developer.atlassian.com/platform/marketplace/security-requirements/) | 2026-12-17 |
| T25 | Atlassian, [Change permissions on a board](https://support.atlassian.com/trello/docs/changing-permissions-on-a-board/) | not given |
| T26 | Atlassian, [Create cards by email](https://support.atlassian.com/trello/docs/creating-cards-by-email/) | not given |
| T27 | Atlassian, [Invite people with a shareable link](https://support.atlassian.com/trello/docs/inviting-people-by-using-a-shareable-link/) | not given |
| T28 | Atlassian, [What is a Workspace guest?](https://support.atlassian.com/trello/docs/board-guests/) | not given |
| X1 | A developer of a Trello app, [I chose modern OAuth for Trello, then rolled back](https://dev.to/eugeniya_ivanova_4a58eadc/i-chose-modern-oauth-for-trello-then-rolled-back-to-a-key-and-token-3a0g) | 2026-10-20 |
| X2 | A project's bug report, [Workspace board Trello import](https://github.com/kodpen/PinegrapCMS/pull/13584) | 2026-12-05 |
| X3 | Users, [Post comment from another user using Butler](https://community.atlassian.com/forums/Trello-questions/Post-comment-from-another-user-using-Butler/qaq-p/2086013) | not noted |
| X4 | GitLab, [GitLab for Jira Cloud app administration](https://docs.gitlab.com/administration/settings/jira_cloud_app/) | not given |

**Jira.** All are Atlassian's own.

| | Page | Changed |
| --- | --- | --- |
| J1 | [Data Center end of life](https://www.atlassian.com/licensing/data-center-end-of-life) | not given |
| J2 | [OAuth 2.0 (3LO) apps](https://developer.atlassian.com/cloud/jira/platform/oauth-2-3lo-apps/) | 2026-12-29 |
| J3 | [the interface's description for programs](https://dac-static.atlassian.com/cloud/jira/platform/swagger-v3.v3.json) (OpenAPI, version 3) | not given |
| J4 | [Security requirements FAQ](https://developer.atlassian.com/platform/marketplace/security-requirements-faq/) | not noted |
| J5 | [Our guidance for third-party apps](https://www.atlassian.com/blog/developer/building-secure-and-scalable-integrations-our-guidance-for-third-party-apps) | 2025-06-13 |
| J6 | Atlassian's staff, [3LO app for customers with different URLs](https://community.developer.atlassian.com/t/3l0-app-for-customer-with-diffrent-urls/92967) | 2025-07-30 |
| J7 | A vendor's question, [SaaS and on-premises](https://community.developer.atlassian.com/t/clarification-on-oauth2-3lo-app-usage-for-saas-vs-on-premises-jira-cloud-integrations/95089) | 2025-09-05 |
| J8 | [Webhooks](https://developer.atlassian.com/cloud/jira/platform/webhooks/) | 2026-12-29 |
| J9 | [JQL fields](https://support.atlassian.com/jira-software-cloud/docs/jql-fields/) | not given |
| J10 | [Search and reconcile](https://developer.atlassian.com/cloud/jira/platform/search-and-reconcile/) | 2026-12-29 |
| J11 | [Team-managed and company-managed](https://support.atlassian.com/jira-software-cloud/docs/what-are-team-managed-and-company-managed-projects/) | not given |
| J12 | [Jira Software's interface](https://dac-static.atlassian.com/cloud/jira/software/swagger.v3.json) (OpenAPI) | not given |
| J13 | [Profile visibility](https://developer.atlassian.com/cloud/jira/platform/profile-visibility/) | 2026-12-29 |
| J14 | [Atlassian Document Format](https://developer.atlassian.com/cloud/jira/platform/apis/document/structure/) | 2023-02-02 |
| J15 | [EU Data Act](https://www.atlassian.com/trust/compliance/resources/eu-data-act) | not given |
| J16 | [Customer Agreement](https://www.atlassian.com/legal/atlassian-customer-agreement) | not noted |
| J17 | [JRACLOUD-64351](https://jira.atlassian.com/browse/JRACLOUD-64351) | not noted |
| J18 | [Archive a work item](https://support.atlassian.com/jira-software-cloud/docs/archive-an-issue/) | not given |
| J19 | [Rate limiting](https://developer.atlassian.com/cloud/jira/platform/rate-limiting/) | 2026-12-29 |
| J20 | [User privacy guide](https://developer.atlassian.com/cloud/jira/platform/user-privacy-developer-guide/) | 2026-12-29 |
| J21 | Data Center, [Personal access tokens](https://confluence.atlassian.com/enterprise/using-personal-access-tokens-1026032365.html) | not given |
| J22 | Data Center, [OAuth 2.0 provider](https://confluence.atlassian.com/adminjiraserver/jira-oauth-2-0-provider-api-1115659070.html) | not given |
| J23 | Data Center, [Webhooks](https://developer.atlassian.com/server/jira/platform/webhooks/) | not noted |
| J24 | Atlassian, [Evolving our API rate limits](https://www.atlassian.com/blog/development/evolving-api-rate-limits) (read 2026-12-30) | 2026-10-22 |

**The other tools.** Each vendor's own page, but for those marked "users".

| | Page | Changed |
| --- | --- | --- |
| L1 | Linear, [Jira](https://linear.app/docs/jira) | not given |
| L2 | Linear, [Import issues](https://linear.app/docs/import-issues) and [from Jira](https://linear.app/docs/jira-to-linear) | not given |
| L3 | Linear, [GitHub](https://linear.app/docs/github); [its importer's code](https://github.com/linear/linear/tree/master/packages/import) | not given |
| L4 | Shortcut, [Import from Trello](https://www.shortcut.com/help/admin/import-from-trello/); [from Jira](https://www.shortcut.com/help/getting-started/transition-from-jira/) | not given |
| L5 | Height, [Importing from Jira](https://web.archive.org/web/20250115194208/https://help.height.app/en/articles/4445576-importing-tasks-from-jira-cloud-project) (archived) | 2025-01-15 |
| L6 | Linear, [Jira guide](https://linear.app/switch/jira-guide) | not given |
| L7 | GitHub, [About issue statuses](https://docs.github.com/en/issues/tracking-your-work-with-issues/learning-about-issues/about-issue-statuses) | not given |
| L8 | Shortcut, [Import from Linear](https://www.shortcut.com/help/admin/import-from-linear/) | 2026-11-09 |
| L9 | Height, [its closing](https://web.archive.org/web/2025/https://height.app/) (archived) | 2025 |
| L10 | Users, [GitHub discussion 212171](https://github.com/orgs/community/discussions/212171); GitHub, [changelog](https://github.blog/changelog/2026-12-10-issue-statuses-and-repository-boards-public-preview-improvements-public-preview/) | 2026-11-24; 2026-12-10 |
| U1 | Unito, [Trello](https://guide.unito.io/a-guide-to-unitos-trello-integration) | not given |
| U2 | Unito, [Connecting Jira](https://guide.unito.io/technical-guide-connecting-your-jira-account-to-unito) | not given |
| U3 | Exalate, [on Atlassian's marketplace](https://marketplace.atlassian.com/apps/1213645/exalate) | not given |
| U4 | Notion, [Import](https://www.notion.com/help/import-data-into-notion) | not given |
| U5 | Notion, [Jira](https://www.notion.com/help/jira) | not given |
| U6 | Atlassian, [marketplace, search for Asana](https://marketplace.atlassian.com/search?query=asana) | not given |
| U7 | ClickUp, [Import Trello](https://clickup.com/blog/how-to-import-trello-into-clickup/) | not given |
| U8 | Unito, [Limits with Trello](https://guide.unito.io/limitations-trello-integration) | not given |
| U9 | Exalate, [Test Run](https://docs.exalate.com/docs/testrun-configuration-newexalate) | 2026-11-16 |
| U10 | Unito, [Flow statuses](https://guide.unito.io/understanding-flow-statuses) | not given |
| U11 | Unito, [Sync activity](https://guide.unito.io/sync-activity) | not given |
| U12 | Unito, [Notifications](https://guide.unito.io/flow-notifications) | not given |
| U13 | Exalate, [Sync panel](https://docs.exalate.com/docs/how-to-use-the-exalate-sync-panel) | not noted |
| U14 | Users, [Exalate's community](https://community.exalate.com/t/change-request-status-not-syncing-from-jira-cloud-to-jira-on-premise-no-error-shown/8352) | 2026-09-03 |
| U15 | Unito, [Change history](https://guide.unito.io/change-history) | not given |
| U16 | Exalate, [Prevent sync loops](https://docs.exalate.com/docs/prevent-sync-loops) | not noted |
| U17 | Unito, [Deletion](https://guide.unito.io/what-is-unitos-content-deletion-policy) | not given |
| U18 | Users, [Asana's forum](https://forum.asana.com/t/trello-x-asana-import/1105038) | 2025-10-27 |
| U19 | Unito, [Statuses and sections](https://guide.unito.io/how-to-map-statuses-and-sections) | not given |

**Acting without being a person.** "Elsewhere" marks what is not Atlassian's own.

| | Page | Changed |
| --- | --- | --- |
| B1 | Elsewhere: Unito, [Create a service account (or bot user)](https://guide.unito.io/how-to-create-a-bot-user-in-unito) | not given |
| B2 | Elsewhere: a developer, [Is it possible to add a non-editable comment](https://community.developer.atlassian.com/t/is-it-possible-to-add-a-non-editble-comment-by-trello-api/58308) | 2022-05-17 |
| B3 | [Acceptable Use Policy](https://www.atlassian.com/legal/acceptable-use-policy) | 2026-11-24 |
| B4 | [Get started with Trello's REST API](https://support.atlassian.com/trello/docs/getting-started-with-trello-rest-api/) | not given |
| B5 | [Add a person to a board](https://support.atlassian.com/trello/docs/adding-people-to-a-board/) | not given |
| B6 | [Collaborator limit for free Workspaces](https://support.atlassian.com/trello/docs/workspace-user-limit/) | not given |
| B7 | [How billing works with Trello Premium and Standard](https://support.atlassian.com/trello/docs/how-billing-works-with-trello-premium-and-standard/) | not given |
| B8 | [Dormant Trello account policy](https://support.atlassian.com/trello/docs/dormant-trello-account-policy/) | not given |
| B9 | [Understand service accounts](https://support.atlassian.com/user-management/docs/understand-service-accounts/) | not given |
| B10 | [API tokens for service accounts](https://support.atlassian.com/user-management/docs/manage-api-tokens-for-service-accounts/) | not given |
| B11 | [OAuth 2.0 credential for service accounts](https://support.atlassian.com/user-management/docs/create-oauth-2-0-credential-for-service-accounts/) | not given |
| B12 | [From personal API tokens to service accounts](https://community.atlassian.com/forums/discussion/3320253/from-personal-api-tokens-to-service-accounts-what-s-next-for-atlassian-cloud-automation) | 2026-12 |
| B13 | Atlassian's staff, [Reminder: migrate from using API tokens](https://community.developer.atlassian.com/t/reminder-migrate-from-using-api-tokens-to-officially-supported-authentication-for-atlassian-apps-integrations/97221) | 2025-11-21 |
| B14 | Elsewhere: OX Security, [Jira with a service account](https://docs.ox.security/ticketing-and-messaging/ticket-management/jira/connecting-jira/connecting-jira-with-a-service-account-oauth-2.0) | not given |
| B15 | Elsewhere: developers, [Manage webhooks through a service account](https://community.developer.atlassian.com/t/manage-webhooks-through-service-account/98284) | 2026-07-10 |
| B16 | [Notification schemes](https://support.atlassian.com/jira-cloud-administration/docs/configure-notification-schemes/) | not given |
| B17 | Elsewhere: users, [Asana's forum](https://forum.asana.com/t/why-jira-thinks-that-all-of-the-comments-sent-from-asana-are-sent-by-me/819664) | 2024-05-30 |
| B18 | Elsewhere: users, [Trello and Slack](https://community.atlassian.com/forums/Trello-questions/Trello-and-slack-power-up-keep-posting-as-personal-users/qaq-p/1679948) | not noted |
| B19 | Elsewhere: users, [Automated comments](https://community.atlassian.com/forums/Trello-questions/Can-I-automate-adding-a-comment-without-it-coming-from-my/qaq-p/1991666) | not noted |
