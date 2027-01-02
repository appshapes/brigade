# A team's Jira space on its Brigade Board, in step

Status: **built on `master`, 2027-01-02**, by the work items 833 to 840. The plan is of 2026-12-31 (work item 817, under roadmap item 754). Reading and writing are tried at a made-up Jira, with a person's account and with the server's own (section 12).

A team that keeps its work in Jira gets the same work on its Brigade Board, and the two stay in step. This plan comes after [the Trello plan](trello-sync.md) and says **only what is
different at Jira**. What it does not name is as at Trello. Where the Trello plan is older than a decision of the owner, this plan follows the decision.

Our code was read on `master` at `6ece4a04`. Each statement on Jira has a mark:

- **[read]**: it stands in Atlassian's description of Jira's interface, version 3 (read on 2026-12-31), or in our research: [jira-way-in.md](../../docs/research/jira-way-in.md) and
  [board-sync.md](../../docs/research/board-sync.md).
- **[concluded]**: no page says it.
- **[tried]**: a made-up Jira showed it on 2026-12-31. Section 12 has the results that a decision rests on; a small one stands only where it is used. Each write was tried with a person's account, and none yet with the server's own.
- **[to try]**: nothing is built on it before a real Jira has shown it. Section 12 says how each is tried.

**Words.** Jira now calls a project a *space* and an issue a *work item*. Here a **space** and an **issue** are Jira's, and a **work item** is always ours.

| Word | What it is |
| --- | --- |
| Site | one Jira of one company, with its own address |
| Organization admin | the person who looks after a company's Atlassian account. Often neither the admin of a space nor whoever runs our server |
| Service account | an account of Jira's for a program and no person |
| Status, status group | a status is where an issue stands, such as "In review". Each is in one of three groups: to do, in progress, done |
| Transition | a step from one status to another. A status cannot be written; only a step that is allowed can be taken |
| Epic | an issue that groups other issues |
| Version | a name in a space under which work goes out. An issue's *fix versions* are those that it goes out in |

**What the owner has decided**, beside what holds from Trello:

- `754 b71ba4a0`: the Jira sync is consistent with the one for Trello, and the designer's session makes every page that a person sees.
- `754 8af2931e`: names of people from Jira are stored as those from Trello are.
- `754 21b592e5` and `82c7a748`: an epic is no roadmap item. It is a release here, or a tag where the space uses versions (section 2.5).
- `754 6c4002dd`: the comments that come in are those that active accounts of people wrote (section 2.4).
- `754 3d62c13f`: a code in the space's description is the way in everywhere, and since `754 5d195a3f` a code behind its name is as good (ADR 0150). On a Free site the page says plainly what it proves there (section 4.2).
- `754 adf49b96`: the server's id and secret reach more spaces than Brigade uses, and the code is our bound (section 7).
- `754 91008a45` and `d2cba73f`: a made-up Jira site for the tries, in an organization of its own, at no cost.
- From Trello and the same here: `6617d266` (simple by default; no due dates; the server does not act as a person), `0c24e31b` (the way back is a yes of its own). In place of `aff6b8bd` (whose text comes in) Jira has `6c4002dd`.

## 1. The shape

The same three parts, the same kind of connection, the same switch for a feature in trial. Its own:

- **Jira Cloud alone.** Jira Data Center ends on 2029-03-28 [read] and is left out.
- **One site for a server.** The server's account belongs to one organization, so its operator names the site once. A server whose teams use the Jira of different companies cannot serve them all
  [concluded].
- **One tool for a team.** In the first version a team has boards of Trello or spaces of Jira, not both. That is one check at the way in. The part that follows boards takes both (section 10).
- **One space, or several of that site, each brought by itself.** "All active boards of the workspace" has no equal here: the account can open every space that is open to its whole company, and none of
  them was meant for us.
- **What the server signs in with** is the id and secret of a service account, made for the OAuth 2.0 client credentials flow. The server gets a pass of 60 minutes for them [read], keeps it in memory alone, and gets
  the next one before it ends. **Never an API token** ([jira-way-in.md](../../docs/research/jira-way-in.md)).
- **One address:** `https://api.atlassian.com/ex/jira/{site id}/…` [read]. Order in a list is in a second interface at the same host, Jira Software's [read]. The rights that the id needs are `read:jira-work` and `read:jira-user` to
  read, `write:jira-work` to write, and `write:issue:jira-software` for the order [read].

## 2. What becomes what

### 2.1 With what the board has today

| At Jira | On the Brigade Board |
| --- | --- |
| A space | what a Trello board is |
| A status | a list. The statuses come by type of issue [read], and those of one name are one list. Jira's own board plays no part, because one of its columns can hold several statuses [read] |
| What a list means | read from the status group and not guessed from a name |
| The statuses of the group "done" | **one list, the last one**, because our board has one list for finished work (`finished_list` in `board.rs`). Jira's own status stands as a line beside the text |
| A status that the owner calls "dropped here" | no list. The work item has ended as dropped (section 2.5) |
| An issue | a work item, with its own time and whoever created it |
| The key, such as `KEY-41` | with one space the work item is 41 here and shows `KEY-41`. With several spaces the first keeps its numbers, and the next ones get new ones, as several Trello boards do. Work made here is numbered far above the highest key (ADR 0130). So the server asks for that key too, because finished issues stay behind and are not read |
| An issue that moved to another space | its key changes and its id does not [read]. When the other space is on this board too, the work item keeps its number and shows the new key. When it is not, nothing more of the issue comes. The work item says that it moved, without the name of the other space |
| Type (bug, task, story) | a tag. Taking the tag off here does not change the type there |
| Labels | tags, after the type and the epic, up to our 12. The server knows for each tag which of the three it is, also when a label has the same word |
| Epic | a release, or a tag with its name where the space uses versions (section 2.5) |
| Version | a release, one to one (section 2.5) |
| Sub-task | a work item of its own, with a line "Part of KEY-12". Here no work item can be under another. Its epic is the one of the issue that it belongs to |
| A level above the epic | does not come, and the look names it |
| Assignee | the same: both have one |
| Priority, reporter where it is another than the creator, links to other issues, the issue that a sub-task belongs to | one small table under the description, with the due date, in Jira's words. A line is there only when it says something. They are changed at Jira alone. A link "is blocked by" is no wait here, because nobody here said it. **The title of another issue comes only when that issue may come itself.** Otherwise its key stands alone: it can have a security level, or be in a space that gave no code |
| Due date | a line of that table. Jira has a day and the board a moment, so it is kept as 10:00 UTC of that day: read from Honolulu to Auckland it is the same day |
| Sprint, components, versions that an issue was found in, estimates, logged time, votes, watchers, fields that a company made | no place. The look names those that the space uses, but for watchers: whoever makes an issue watches it, so each space has them |
| Description | Markdown, made from Jira's own form of text (section 2.3) |
| A comment | the same, but for one that only some may read: it stays at Jira. Jira marks it with the field `visibility`, in each way to read comments [tried]. It is counted when Brigade can read it. One that Brigade cannot read is not in Jira's own number of comments either [tried] |
| **An issue with a security level** | does not come. In a space that a team manages itself, this is the lock on the issue: Jira gives such an issue a level as well [tried]. To set a level moves the issue's time [tried]. Those that Brigade can open are counted. One that it cannot open answers as if it did not exist [tried]. The page says "up to" how many of those there are (section 4.3). **When an issue that is here gets a level later,** its work item stays with what was here, and nothing more comes. If Brigade can still open the issue, the work item says that Jira shows it only to some people now. If not, it reads like an issue that is not there any more |
| An issue that was finished before the space came | comes with the first press when it would still be on the lists by the rule of section 2.5: finished in the last 14 days, or in a version that is still to be released. The rest is counted, and comes with a second press, as archived cards do |
| An issue that is finished while connected | stands in the one list for finished work, and leaves the lists by section 2.5 |
| An archived issue | ends here, as an archived card does. It can no longer be edited there [read] |
| An issue that is not there any more | Jira does not say if it was deleted or hidden from Brigade [tried], so the work item says "cannot be read there any more". Otherwise as a deleted card. With an issue its sub-tasks are deleted [read] |
| Files | later, by the rules that were built for Trello, but for whose files come (section 2.4) |

**The priority always has its line,** also when it is the one that Jira gives by itself. An account that may only read has no lasting way to learn which one that is: Jira tells it for company-managed spaces alone, and has announced the end of that
[read]. The other ways need the right to make issues or to administer Jira [read].

**Which kinds of space.** Jira has four: software, business, service, and product discovery [read]. The first version takes **software and business**. In a service space, customers of the company
write issues and comments, and some of its comments are for the company's own people alone. That is another question of whose text comes in, and it is not answered here. Since work item 903 each question for a space names the two kinds (`typeKey=software,business`), so a space of another kind looks like one that is not there; until then, in 0.78.0, no code held this [tried on 2027-01-01 with software spaces: the site has none of another kind].

**Not in the first version: an issue that comes as its title and link alone.** An issue that not everybody may read gets a security level at Jira, and stays there. A team that needs such an issue on its board all the same, without its text, would bring this back.

### 2.2 New things that the board has to be able to hold

| | What | What has to be shown before it lands |
| --- | --- | --- |
| a | **`key`** in `elsewhere`: the whole key as a text, beside `number` | see below |
| b | **`lines`** in `elsewhere.added`: a row of a name and a text, for priority, reporter, links and the issue that a sub-task belongs to. The resolution is kept there too, and is shown on the line "Jira" (section 2.5). One member for all of them, so that the next one needs no change of the board. The rows and their lengths have limits, as `links` has | the same |
| c | **`elsewhere` on a release**: which epic or version it is, with the link | that the app and `brigade release show` print it, and that a session reads the release's text as an outsider's; an ADR; a case on each run of `versions-apart.sh` |
| d | **An act that says that a release is not out after all.** Both readers know such a change already. At first the server alone writes it, when Jira says so. A person's command for it is not in this work | the same as c |
| e | **One more word in `elsewhere.stands`: `done`.** The issue is finished there and has left our lists. It is not "archived", because it can still be written to there | the board's cases on both sides. Today both readers take a word that they do not know as "open". So an older plugin shows the work item as ended and its card as open |

**An older plugin cannot lose such a member.** Read in the code:

- The server alone writes `elsewhere`. No command of the plugin does.
- A change is a file of its own and holds only what it sets. When somebody with an older plugin edits the title, the file with `elsewhere` stays as it is.
- Both readers pass over a member that they do not know (`Elsewhere::read` in Rust reads by name, and Go decodes with `json.Unmarshal`).

An older plugin shows the number without the key. Tests have to hold this: the board's cases on both sides (`make board-cases`), and the released plugin on the new server (`scripts/ci/versions-apart.sh`).

### 2.3 Text

Jira's text is a tree and not Markdown [read]. Coming here, each part becomes its Markdown. Panels, sections that open, status marks, dates, mentions, colours, underlines and pictures have none [read]. Their words
come, and nothing else of them.

- **A text that lost something on the way here never goes back.** Whole is only what is known to be whole. A part that nobody thought of counts as lost.
  The work item says so, and the page has a sentence for it.
- **A mention** comes as the name that Jira shows. It reaches nobody here.
- **Length:** Jira takes 32,767 characters for a description and for a comment [read, from its tracker]. Our description holds 65,536, and our comment 16,384. So a long comment is cut here and says so, as at Trello. What counts is the length as
  Markdown, which can be more.
- **A password in a text** is found and left out as at Trello.

### 2.4 The people, and whose text comes in

The people are as at Trello, with these differences.

- **No mail address of a person is ever kept.** Jira can send one with what it says of a person [read]. The part that reads Jira's answers drops it, so it reaches no file, no log and no page. An address that somebody wrote into a text stays in
  the text, as at Trello.
- **Who comes:** the people of the issues that come, as creator, assignee or writer. Not everybody who can open the space: that can be a whole company.
- **Two people of one name.** Jira gives no user name that tells them apart. So each gets a number and keeps it, such as "Mira Lund (Jira 1)", and "Who is who" names some of their work. One alone beside somebody of the team with that name
  reads "Mira Lund (Jira)". Before the owner makes two people one, the page links to that person's page at Jira. That link can be made from the id that we keep [tried].
- **Jira's list of a space's people cannot be read** with the right to read alone [read]. So the rule for Trello, "a comment comes in when its writer is a member of the board", cannot be kept word for word.
  What Jira says of each writer is the kind of account and whether it is active [read]. So a comment comes in when its writer is a **person's account that is active** (`754 6c4002dd`). A customer's, a program's and a
  closed account's comments stay there, and so do comments without an account. The page says to everybody in the team how many. Our own account is of the kind "app", as other programs are [tried]. The comments of **our own account** are read all the same: by them the server knows which of ours went out, and sends none twice.
  - *When the account is closed later,* what came while it was active stays, as at Trello for somebody who leaves the board.
  - *A comment that only some may read* is counted only among the comments for some only (section 4.3), whoever wrote it.
- **An issue comes whoever made it,** a program too. The rule on writers is for comments and files. The look says so in one sentence.
- **Files follow the rule for comments:** a file comes when a person's active account attached it, and no comment for some only names it. The others stay at Jira and are counted. Jira says of each file who attached it, with the kind of account and whether it is active [tried].
  - *A file inside a comment that Brigade cannot read* is not in the list of files, and Jira refuses it with 403 [tried]. So it is not counted either.
  - *A file inside a comment that Brigade can read, and that only some may,* is in the list like any other. Jira's page shows a lock on it, and the interface has no mark [tried]. So the server looks for its name in the comments. Version 2 of the interface has it in the text: a file as `[^name.txt]`, and a picture as `!name.png|width=40!` [tried]. The server looks for the name alone, in whatever form it stands.
  - *Before it takes a file,* the server reads the list of files and then **all** comments of that issue, not the 20 newest alone: `GET /rest/api/2/issue/{id}/comment`.
  - *When such a comment names a file, and two files of the issue have that name,* nobody can tell which one it means. Then both stay.
  - *When such a comment is deleted, or the file is taken out of its text,* Jira deletes the file as well [tried]. So it does not come later either.
- **A comment that Jira shows only to some people later** is here as if somebody had deleted it there: it is no longer shown. Where Brigade can read it, it is counted with what stays. A file that it names is taken off here.
  - *So it ends alike in both cases.* Where Brigade cannot read such a comment, it leaves Jira's list, and that is a deletion to us. Where Brigade can read it, `visibility` says it.
  - *As at Trello, the text of a deleted comment stays in the board's files* (section 7).
  - *An issue that gets a security level later stays* (section 2.1), because the work item holds what our own side did.

**This is weaker than at Trello:** where a space is open to the whole company, everybody in it can write what our sessions read. The look says who can write there, as far as Jira tells. All of it is an outsider's text to a session, as
at Trello.

### 2.5 What comes out: epics, versions and finished work

A release here belongs to a project. So **a space brings a project of its own**, with the name of the space, and "(Jira)" behind it where the team has a project of that name. Of the space's description nothing comes, and a code in its name is left out, because the code stands there (section 4.2). The roadmap is
empty on the first day.

**What a release is, is settled once for each space, on the look,** and is kept with the space. Never both hold for one work item: finished work leaves the lists only when every release that it names is out, and an epic that never
ends would keep it there.

| | The space has a version with open work | It has none |
| --- | --- | --- |
| A release is | a version | an epic with open work. An epic without any stays at Jira |
| The epic's name | is a tag on its work | is the release's name |
| The release's text | the version's description | the epic's text, with a link. The epic's comments, status and assignee stay at Jira |
| It is out | when Jira says "released" | when the epic's status is in the group "done", and the owner does not call it "dropped here" |
| Unfinished work then | stays on the lists. Whoever releases the version at Jira can move it to another one, and then it is in that release [tried] | stays on the lists, in no release |
| Finished work leaves the lists | when its version is out. An issue can have several versions [read], and then all of them are out | 14 days after it was finished, or earlier when its epic is out |
| Finished work in no release | leaves after 14 days | leaves after 14 days |

- **How Jira tells which of the two holds:** its list of versions gives for each the number of issues in each status group [read].
- **When a space gets its first version later,** nothing changes by itself. The space's page offers it. Nor does anything change when a team that uses versions has none with open work for a while.
- **An issue with more than eight versions** is in the first eight here, because a work item names at most eight releases. The rest stand in the last row beside the text: "Versions: also 1.16 and 1.17".
- **A release here comes out because Jira says so,** never the other way. The version's day goes over, and its other dates do not.
- **A work item is put into a release only while that release is not out.** So a version that was out before the space came makes no release here. Neither an issue that is put into a version later, nor one that was unfinished when the
  version came out, is put into it. They leave the lists by the 14 days.
- **How a release comes out:** in three writes, as `brigade release publish` does it (`publish` in `release.go`). First, what is done and is in it is written down as carried. Then the release is taken off what is not done. Then it is
  written as out. One change that wants all of its work done would be refused as a whole.
- **What is in a release is read from the board** (`contents().within`), never from the space's cards alone. Since work item 819 a release also holds work that was made here, where its roadmap item names the release. Such work is out of the
  release as soon as the roadmap item loses it, so what was carried is written first. On the server no act writes that before the release is out (`carried-release` in `act.rs` refuses it): step 6 has to add it.
- **When it comes out a second time,** the server says anew of every work item that it ever named if it went out with it. Otherwise an old "carried" would still count for work that was taken out meanwhile (`carried_by`).
- **A version that was never released and is archived, or is gone from Jira's list,** is a release that was dropped. "Gone" holds only while the space itself can be read. The release counts for nothing then, and the other versions of its work still do.
- **An epic that is deleted, or cannot be read any more,** is a release that was dropped as well. This too holds only while the space itself can be read. Its work stays on the lists, in no release.
- **An epic in a status that the owner calls "dropped here"** is dropped in the same way. It is never written as out.
- **The board's own commands** refuse to publish, rename or drop such a release, and name Jira. An older plugin does not know that. What it writes is put right when the versions are read the next time.
- **The release's text begins with a line of ours:** that it was written at Jira, the whole name, and the link. An older plugin shows a release's text without a mark, so its session reads it there.
- **If a version is out is read from the list of versions,** never from the issue. The issue said it a second late [tried].
- **The link to a version** opens only where the space has "Releases" turned on. A space that a team manages itself begins without it, and can have versions all the same [tried]. Then the release has no link.
- **More than 1,000 finished issues in one release** are written in several changes, because one change names at most 1,000 (`MAX_SAID`).

**When a finished issue leaves the lists, in one rule.** Jira's module says of each issue how it stands, from what is so at Jira now:

- It **stands dropped**, at once, when it is in a status that the owner calls "dropped here" (below).
- It **stands done** when it is in the group "done" and there is nothing left to wait for (decision `754 d93c2904` of 2027-01-01, which corrected this rule; the table above holds):
  - Where versions are the releases: when every version that it names is out. No 14 days come on top.
  - Where epics are the releases: after 14 days, or earlier when its epic is out.
  - The 14 days alone count for work with no version or epic to wait for. That is so too where its version was out before the space came, or came out here once and was taken back.
- Otherwise it **stands open**, also while it is in the group "done".

The follower does the rest with the rules that it has: a work item whose issue stands done or dropped has ended there, and one whose issue stands open again is opened. So there is no clock that ends work on our side, and nothing goes
to Jira. What follows from it:

- **From when the 14 days count:** from the day on which the issue last came into the group. A step inside the group does not count anew. Jira has a field with that moment, `statuscategorychangedate`, so no history is read for it. A step from one finished status to another leaves it as it was. To open the issue and finish it again sets it anew [both tried].
- **An issue that leaves the group on day 20** stands open, so its work item is opened again.
- **Jira takes a version back, or an epic is opened again:** the release is not out any more, under the same name. Only what was finished in the last 14 days comes back to the lists. The rest stays ended. So one that was out once is not waited for again:
  the server knows from the board which release was out once. Jira does not say who took a version back, or when [read]. For an epic its history can say it. **A version that was taken back keeps its release date** [tried], so only the word "released" says that it is out.
- **Somebody opens such a work item here** while the issue is still done there. It is back on our list for finished work, and nothing goes to Jira, because that list means "done" there as well. When it is moved to another list, that
  goes as one transition. When that transition is refused, or the way back is off, the work item stays open here all the same, also after 14 days.
- **Somebody ends the work item here first,** and the issue is taken up again at Jira later: the work item is opened again.

**Done or dropped.** The look has a part "What ends in Jira". It lists each status of the group "done", and the owner says of each "is done here" or "is dropped here". Jira gives the statuses of a space by type of issue, each with its group
[read]. The way back uses the same answers (section 6).

- **The owner can change an answer later** on the page Jira. It then holds for what ends from that moment on. So each answer is kept with the time since when it holds. An issue is judged by the answer that held when it came into its status.
- **What was dropped is not counted** among what a release carried.

An issue can also end with a word of its own, its *resolution*, such as "Won't do" [read]. Each site makes its own list of these words, so they decide nothing here. Such an issue is done here, and the line "Jira" on the work item has the
word. Jira's simple workflow sets "Done" by itself at each end. A workflow that a company made can leave the word out, and then the line has none. It can also leave the old word on an issue that is open again [both tried]. So the word is shown only while the issue is in the group "done". The word stands there only when it is another than the name of the status. Otherwise each finished work item would read "Done, as “Done”".

**A name that does not fit.** The name of a release has at most 48 characters and no comma. It cannot be a day, an id, `none` or `before`. No other release of its project has it, in capitals or not (`release_name` and `free_release` in `act.rs`). A version's name can have 255
[read], and two epics can have one title. The limit stays, and the server makes the name fit (settled by the advisor on 2026-12-31).

1. A comma becomes a space.
2. A name that is a day, such as `2026-10-17`, or another word that cannot be a name gets "Release" in front.
3. When another release has the name already, also after the cut, the epic's key goes in front. For a version it is the number that Jira has for it.
4. The whole is cut after a word, with "…", so that it holds 48 characters with what stands in front.

The whole name stands at the beginning of the release's text. A higher limit would not do: an older plugin cuts a longer name at 48 when it reads it, and rules 1 to 3 are needed in any case. An epic's name as a tag is cut the same way,
because a tag has at most 48 characters too.

## 3. How it writes

The same. What arrives is written as old, so nobody gets a message and nothing is marked as new. Jira's arrival has to write the same mark. For the first reading, 1,000 issues are about 1,010 points of Jira's allowance [concluded from its formula], and comments can cost more. Jira's answers do not say what a call cost [tried], so the first large space will show it.

## 4. The way in

### 4.1 The server's account

Three people can be needed, and the page for each has to be something that can be sent on:

1. **The organization admin** makes the service account and its id and secret. Nobody else can [read]. Atlassian has to have moved the organization to its newer way of looking after people ("centralized user management") [read]. Five are free, and it takes no paid seat [read].
   The rights are chosen when the id and secret are made, and cannot be changed later [tried]. So whoever runs that Jira decides first if changes may go there too. Otherwise the way back needs a second id and secret, with the rights to write. The operator's page says how to put them in place later. Jira shows the id and the secret once.
2. **The operator** puts the id into the configuration, the secret into a file of its own, and the name of the site beside them. `--check-jira` says which site it is, as whom the server signs in and what it may do. It never prints
   the secret.
3. **The space's admin** gives the account a role in a private space. The right to read is enough to follow it. On a Free site there are no roles, and the account can open and administer every space [concluded].

### 4.2 Whose space it is

**A code in the space is what lets Brigade in**, on every server, also on one with a single team. Some spaces are open to all, and to others somebody gave the account a role. An account that can only read cannot tell the two apart:
both give it the same rights, and it may not read who has which role [tried]. A Free site cannot show it, because everybody is an admin there. The code is right in both cases.

1. The team's owner names the space on our page, by its key. Jira finds a key in capitals alone [tried], so the server writes it so. The page shows the name and the address of the service account, so that the space's admin can let it in.
   Jira finds the account by its address and by its name. The page for it is called "Access" in a space that a team manages itself, and "People" in one that the company manages. The address is the safe way. To whoever types the name, Jira also offers to invite a mail address that it makes up from that name [all tried]. That could be a stranger's.
2. The page gives a code, made for this team, in the form that it has for Trello (ADR 0125). It is good for one hour and one use. It stays the same while the owner puts a wrong key right. The team gets another one only after a space had it, or after the hour. Otherwise somebody could ask for codes until one is that of another team's space.
3. The space's admin puts the code into the **description** of the space or behind its **name**. A space that a team manages itself has no field for the description on any page [tried]. An admin of the whole Jira can change both, and needs no role in the space for the description [tried]. Atlassian says that only an admin of the space can do so otherwise [read, **not tried**]. It can be read as soon as it is saved [tried]. The server's own account can read it with the right to read alone [tried].
4. The server looks at that one space until the code is there. The owner sees the look, and presses.
5. The page asks to take the code out again. The server cannot do that itself.

- **Before the code is found, our page names, counts and reads no space.** It says "not found yet" in the same words in three cases: the space is not there, Brigade cannot open it, or the code is missing.
  Otherwise the page would tell one team which spaces a company has.
- **What the server keeps when it finds the code:** the site, the space by its id (which stays when the key changes), the team, and the hour. The code need not stay at Jira.
- **From then on every question names the spaces that gave a code.** The question for spaces takes up to 50 ids [read], and a search takes the space. Each issue in an answer is held against that list before anything of it is used, also when
  it was asked for by its id. The server looks for a new space by the one key that the owner gave.
- **On a Free site everybody is an admin of every space** [read]. There the code proves only that somebody uses this Jira. That is enough there (`754 3d62c13f`), because each of them can open and copy the whole space already. The page says
  so where Brigade's account has the rights of an admin in the space: Jira tells it that [tried]. It does not tell it which plan the site has: the question for it is refused to an id with the two rights to read, with 401 [tried 2027-01-01].
  Until that day this plan said that the server's account had been told the plan. It was a person's account that had been, and the way in stood still on that question. So the page warns once too often, where somebody gave the account such a role, and never too seldom.
  **Open:** whether the account has those rights in every space of a Free site is read and not tried (section 12, try 13).
- **A Free site that once was on a paid plan** keeps its old permissions, locked [read]. There it can be that nobody can change the description or the name. The page has a sentence for that.
- **A space that was out of sight and is seen again** waits for the owner and a new code. Jira does not say since when the account can open it. If access is taken and given back between two looks, nobody notices.
- **A version with a name of ours** could be the code's place too. It needs a feature that not every space has turned on, and people who are no admins can have the right to make one [read]. It stays out, because tries 2 and 12 speak for the description and the name.
- **Two teams may follow one space**, and one of them writes back, as at Trello.

### 4.3 The look, and several spaces

The look is the same. Beside what stands there for Trello it says:

- whether epics or versions become the releases, and how many there are;
- how many finished issues stay behind, because they would have left the lists by now (section 2.5);
- how many issues have a security level, and how many comments are for some only. Both numbers are of what Brigade can open;
- how many issues Jira does not show to Brigade, as "up to so many" (below). For comments there is no such number, so the look says only that there can be more;
- how many comments and files stay behind because of whose they are, and who can write in the space (section 2.4);
- that an issue comes whoever made it, a program too;
- how many texts cannot go back;
- which types and fields the space uses.

It also asks which statuses end work as done and which as dropped (section 2.5).

**What Jira does not show can be counted only as "up to so many".** The space's total has every issue, also those that our account cannot open. A search gives only those that it can open. The difference was 1 where one issue was hidden [tried].

- **It can be too high for a long time.** After an issue was moved to another space, the total of the old space still had it. That changed only with the next change of an issue there [tried]. In a quiet space this can take days, so a second reading does not help.
- **The page never leaves out work that is restricted, and never states as a fact what it cannot know** (work item 839). Nothing tells a moved issue from a restricted one in that difference, so wherever the page says "up to" it also says that it can be fewer work items, and why. To take off the ones that our board saw leave was built and taken back. The time of the space goes back when an issue is deleted, an issue can go where our account cannot open it, and one that was never here can go too. In three of the six cases that a review ran, restricted work was left out.
- **It is too low for about a second at most,** right after an issue was made [tried].
- **The search is for everything in the space,** before we leave anything out: finished issues, epics and sub-tasks too. Otherwise what we choose not to bring would count as hidden.
- So the page says "up to" when the two differ, and says nothing of it when they are equal. The total is read before the search and after it. When something changed between, both are read again.
- **Nothing but this line of the page is built on the two being equal.** The difference can be too low for a moment, and something that was not tried could do the same. So it never decides what comes or who may read it.
- **The page adds up the two kinds of issues that stay at Jira:** those that Brigade can open and leaves behind, and those that Jira does not show to it. When there are any of the second kind, the sum is an "up to" as well.

Jira gives a count of issues before anything is read, as an estimate [read]. So the look says at once when a space is too large for our bounds.

Our bounds are the same: 24 lists, and 10,000 work items from other tools. A large space comes near the second one. Then the finished issues are the first that stay behind.

**A space also has to fit into the server's memory while it is read,** which is 64 MiB of Jira's answers. That is some 8,000 issues with short texts. Assumption: it is some 3,000 when each has a page of text and five comments. A space that does not fit is refused whole, and the page says so. The size that the page names has to be one
that holds with long texts.

**How a space is read,** so that no text is asked for that may not come:

1. First comes a row of every issue: its status, type, versions, level and parent, and the few fields that say if it stays. A row has no title, no text and no comment.
2. Of the issues that come, each is then asked for with all its fields and its 20 newest comments. All fields, because the rank and the sprint have another name on each site [tried].
3. An epic is asked for with its title, text and due date, and without its comments.

**Jira sends a title that nobody asked for:** an issue comes with the titles of its parent and of each linked issue, also where only some may read that one [tried]. Where that one may not come, because of its level or because its space gave no code, its title is not kept, not shown and not logged. It stands by its key alone.
Brigade does not leave out parents and links, because without the parent there is no epic.

## 5. Staying in step

**We ask, and Jira does not call.** A service account could not register for calls, as developers report [read]. So a change is here after a minute, plus the delay of Jira's search. That was under a second on a site with few issues [tried], and can be minutes on a large one [read]. The page says when Jira was
last read, as for Trello.

| How often | What is asked | What it costs |
| --- | --- | --- |
| Each minute | one question for all spaces: when was the last change in each? | one call |
| When a space has a change | which issues changed since the last complete search, and then those issues | about one point for each issue |
| Each minute | the versions of each space that uses them. To release one, take it back, rename it or archive it changes no issue and not the time of the space [tried] | 60 calls an hour for each space |
| Each hour | the versions of each space that uses epics, so that its page can offer the change (section 2.5) | one call for each space |
| Each hour, less often for large spaces, and when a space has fewer issues than before or other versions | where every issue stands: its status and since when, its type, its versions, its level and the issue above it. It finds what the search missed, such as an issue that was moved to another space. The rank comes with an issue that was changed, because a move changes its time | one point for each issue |
| Each day | the whole space, for what neither shows, such as the new name of an epic that is a tag | as the first reading |

- **Jira counts by the hour:** 65,000 points for a program [read; whether that holds for our account is not said]. The hourly reading takes a quarter of that at most, for all spaces together. A reading of all rows that a deletion asks for (10.2, group 1) counts in that quarter. When the quarter is used up, the deletion is found with the next hourly reading. Above some 16,000 issues it comes
  less often, and the page says how often. When Jira says "too often", the server waits as long as the answer says, and ten seconds when it says nothing, as at Trello (`held_for`).
- **Jira also counts by the second,** for each kind of call by itself. Each answer says how many are left: 100 for most calls, 150 for one issue, 200 for its history [tried]. The server stays far below that.
- **The start of a search is given as "since so many minutes"** and not as a time of day. Jira reads a time of day in the time zone of the account [read]. Jira takes the form with minutes for a gap of years as well [tried].
- **What moves an issue's time of change** [tried]: title, text, status, person, label, due date, rank, parent, version, file, link, and a comment that is written, edited or deleted. A sub-task that is new or finished moves its own time and not that of the issue above it.
- **What does not move the time of the space** [tried]: a link to another issue or to a page, and an issue that was moved away. The first is here with the next change in that space, and both at the latest with the hourly reading.
- **A change of an issue that Brigade cannot open** moves the time of the space too, also as our account sees it [tried]. Then one search finds nothing, and the server asks again only when the time is another once more.
- **A deleted issue shows at once** [tried]: the space has one issue less, and its time of the last change goes *back* to that of another issue. So the server asks if the two values are other than before, never if the time is later.
- **When Jira takes the id and secret no more**, the page says so and names the operator, who needs the organization admin.

## 6. The way back

Two things have to be there first: an id and secret with the rights to write, from the operator, and the right to write in the space. Some spaces that are open to all give it to everybody, and so does a Free site. Otherwise the space's admin gives our account a role that may write. The page says which is missing, the operator's part first.

- **How the server knows its own rights:** the answer that gives the pass has a field `scope` [tried]. No call to Jira is needed.
- **How it knows what its role allows:** `GET /mypermissions` for the space. That answer looks at the role alone. To an id that may only read it said that the account may edit [tried]. So the server asks both, its own rights first.
  Of the role it wants three at once: to comment, to move an issue and to edit it. A role that lacks one of them counts as one that may not write, so that an admin is asked for a role once and not twice. To ask for a right that Jira does not know is an error, 400 [tried].
  To assign somebody and to make an issue each have a right of their own, `ASSIGN_ISSUES` and `CREATE_ISSUES` [tried]. What the page says where one of those is missing is settled with step 9.
- **The page says what Brigade may do there, and not which role it has.** Our account cannot read the names of the roles [tried]. By the rights that Jira tells us, "Viewer" may write comments and nothing else [tried]. The server asks for these rights before it writes, so it meets no refusal of this kind.
- **When it could write and cannot any more,** what changes at Jira still comes, and what is changed here waits. The page says which of the two is missing then as well.

The same yes for each space, and the same rules: only what somebody changed here after the yes, and only what is another than Jira said last. The page of the yes says three things more:

- **Jira sends mail.** Whoever watches an issue, reported it or has it assigned gets one for each change [read], and also for ours [concluded]. Only an admin of the space can keep a change quiet [read], and for a new comment nobody can [read]. We do not ask for that right.
- **Rules that a company made at Jira can start** when Brigade changes something, as they do for a person.
- **Who can read there.** It can be the whole company.

**A move takes one step or none.** In a person's words: *Brigade moves an issue when Jira allows that move from where the issue stands now. If Jira wants another step first, or a field filled in, the move stays here and the work item says
why.* Brigade never goes through a status that nobody chose, because people get mail about it and rules start from it.

**A move that Jira did not take is tried again when somebody changes the issue there, and with each reading of the whole space.** That is each hour for most spaces (section 5). So whoever fills in the field that was missing has nothing more to do here. The second is for what is mended elsewhere, such as a sub-task that had to be finished first. This also helps where a company's own words stand in the refusal, and nobody can tell from them what is missing.

- What is tried is what the work item says at that moment. A work item that was opened again meanwhile owes nothing.
- When somebody makes the move at Jira by hand, the two agree, and nothing is owed.
- A refused try changes nothing at Jira, not even the issue's time [tried]. So it never starts the next try.
- A move that Brigade itself holds back sends no request. It is judged anew when the issue changes there. So it goes once somebody has taken the step between at Jira, and it goes on waiting while a resolution has to be chosen.

| Here | At Jira |
| --- | --- |
| Title, comments, assignee, place in the list | the same as at Trello. The assignee has to be somebody whom Jira lets be assigned there [read] |
| Description | goes when the text from Jira came here whole, and stays otherwise. Markdown becomes Jira's form of text |
| A tag | goes when it is a label that the space has already, on an issue that came here. Jira has one list of labels for the whole site, and a label of another space is not known here. No label is made, as at Trello. The tag of the type never goes |
| Another list | a transition |
| Ended as done | nothing, when the issue is in a status that is "done here" already. Otherwise one transition to the one status that the yes names for finished work |
| Dropped | one transition to the one status that the yes names for dropped work, also from a status that is "done here". The owner can also choose "stays as it is there", and the work item then says why |
| Opened again | one transition to where it is here |
| Put off | nothing changes there |
| A new work item | as at Trello, by a second yes or one by one. The owner picks the type for them, of the space's own but for epics and sub-tasks. "Task" is proposed where there is one. Where the space wants a field that we do not have, no issue is made, and the work item says so |

The yes proposes both statuses from what the owner said on the look. Only the named status is tried, and no other one of the group "done". The statuses belong to the type of the issue, so a type can lack the named one. The yes says under the choice for which types that is so, and
an end of such a work item stays here. It also stays when Jira's move wants a resolution, because nobody named one.

**We have to look for that ourselves.** Jira refuses a move only when a rule of the workflow wants the field. When only the form of the move marks a field as needed, Jira takes a move without it when it comes by the interface [tried]. The issue would be finished with no resolution, which no person can do on Jira's page. So we hold such a move back.

**Never:** ticks, dates, priority, security levels, which epic or version an issue is in, that a version is released, and what never goes to Trello. A work item that somebody here puts into another release is there on our side alone.

**A candidate, not in the first step: finished work does not go there.** A team may want that no session finishes an issue at Jira. At the yes the owner could choose that. It would be built for Trello as well.

## 7. What the server keeps, and who can read it: what is different

1. **An id and a secret that reach more than at Trello.** The account can open every space that is open to its whole company, and on a Free site it administers all of them. That Brigade reads only spaces with a code is **our** promise,
   and Jira does not hold us to it (`754 adf49b96`). `docs/security.md` says that the id reaches more than Brigade uses. The operator's page says how Jira itself can hold it tighter, such as with an id that may only read.
2. **Whoever can open the Brigade Board reads the whole space**, but for issues with a security level and comments for some. That something stays at Jira is shown to everybody in the team, also to those who cannot read it there. The page has the number of what Brigade can read, and "up to so many" for the issues that it cannot. Of comments that it cannot read it says only that there can be some. Otherwise the list would look whole and would not be. A comment that was open and is for some only later is not shown any more. Its text stays in the files, as that of a deleted one at Trello.
3. **Names of people are stored** as at Trello (`754 8af2931e`), and no mail address is.
4. **Who can write what sessions read** can be a whole company (section 2.4).
5. **With the way back**, each change here can send mail to people at Jira.

The sentences in `docs/security.md` come with the step that brings each behaviour. Points 1 and 4 are new risks. The owner was asked about both on 2026-12-31 (`754 adf49b96` and `6c4002dd`).

## 8. The pages and the demo

The pages are drawn on the designer's sheet, in its newest version. Their words are the designer's and are not repeated here. This plan and that sheet were held against each other. The demo comes with the pages and uses the made-up site.

## 9. Open

| | Question | Recommendation | Whose |
| --- | --- | --- | --- |
| 1 | Many moves to "done" at Jira may want a resolution. Does the yes ask for one then? | not in the first version. Such a move is held back, and the work item says why (section 6) | the advisor and the designer |
| 2 | Finished work does not go to Jira, as a choice at the yes | a candidate for later, for Trello too | the advisor and the designer |

The owner's three questions were answered on 2026-12-31, each as this plan recommended: `754 3d62c13f`, `6c4002dd` and `adf49b96`.

Settled by the advisor on 2026-12-31:

- the whole key gets a member of its own;
- an issue with a security level does not come, and is counted;
- copies that are here already are a step of their own;
- software and business spaces come first;
- a team has one tool;
- the name of a release keeps its limit of 48 characters;
- the statuses of the group "done" are one list here, and the look asks which of them are dropped work;
- an issue comes whoever made it, and files follow the rule for comments.

## 10. What the one interface has to give a second tool

This section is for the lane that builds points 3 and 5 of section 11.1 of [the Trello plan](trello-sync.md). It says what the shared code needs
from a tool, what Jira can answer, and where the two differ. How the interface is written in Rust is the lane's choice.

It was read in the code of `6ece4a04`. The lane then held it against work item 793, which is on `master` since 2026-12-31 (`933ee413`). What 793 brought is named here by its new shapes:

- `Stands` (open, done, dropped, away) says how a card stands. `says_done` beside it says that the tool calls the work done.
- `InList` is a place: first, or behind a card.
- `Takes` says what a tool takes: the longest texts, if comments go there, if a text may be written over, and how a file is shown in a text.

### 10.1 What is there today

`app/follower.rs` with its four parts, `app/mod.rs` and `app/arrivals.rs` use 28 methods of the type `Trello`, not some seven.

| | Group | Methods today |
| --- | --- | --- |
| 1 | What changed | `pulses`, `look_again`, `look_for_cards`, `is_on` |
| 2 | May it write, and write | `bars`, `turn`, `writes` |
| 3 | Make a card, and find one whose answer was lost | `makes`, `own_id`, `own_cards`, `left`, `time_there`, `answered` |
| 4 | Files | `attachments`, `gives`, `fetch`, `smaller` |
| 5 | Be called | `is_called`, `is_called_for`, `heard` |
| 6 | Read a board whole, with nobody at a page | `read_on`, `archive`, `archived` |
| 7 | The way in, at a page | `look_for`, `said`, `look`, `reading`, `taken_back` |

Groups 1 to 6 become the interface. Group 7 stays each tool's own (10.2).

The same files also reach into Trello's modules beside those methods. These places move as well: `writes::card`, `writes::comment`, `writes::makes`,
`asks::file`, `asks::takes_off`, `places::numbers`, `places::number_of_new`, `way::lists_in`, `made_at`, the raw board and the labels in `Look`, the two file limits in `follower/gives.rs`, and the
constant `TRELLO`.

### 10.2 What the interface asks, and what each tool answers

**1. What changed**

| The shared code asks | Trello | Jira |
| --- | --- | --- |
| Which of all followed boards changed, and is each still there? | one call for all boards | one call for up to 50 spaces, named by their ids: `GET /project/search?id=…&expand=insight` has `lastIssueUpdateTime` for each and the number of its issues [read; marked experimental]. Both serve [tried]; sections 4.3 and 5 have what they do not show |
| What is on this board that is other than it was? | the row of every open card, then each changed card by itself | search `updated >= …` for the ids, then `POST /issue/bulkfetch`, up to 100 issues a call when comments are asked for [read]. With each issue come its 20 newest comments and how many there are. The others are asked for by themselves, 100 at a time [tried] |
| What of these cards, named by their ids? | one call a card | the same `bulkfetch`. It finds a moved issue as well, also by its old key [tried] |
| What is on the whole board? | about six calls for 1,000 cards | where every issue stands (section 5), and what was changed since by the search, then the issues whose row is another or that the search names. No time of change and no rank is asked for with the rows: of an issue with a level Brigade asks for no more than `docs/security.md` says. A deleted comment moves the time of its issue too [tried], so the search names it |

What follows for the interface:

- **The tool decides how it finds what changed.** The bounds that are Trello's move behind it: 30 cards one by one (`ONE_BY_ONE`), and the ten minutes of `OVERLAP`.
- **The start of the next search is a time of its own.** Today `looked` is the one time, and it also moves after a look at named cards, such as the one before a write
  (`follower.rs:1165`). Trello loses no card by that, because it compares the rows of all cards. Jira would: issue A changes, a write reads only issue B, and the next search
  begins after A's change. So a second time is written down. It moves only when a search covered the whole space and all that it found was taken in.
- **A card that a look does not mention is not gone.** `follow` asks again for a card that it still waits for and that is neither read nor among `others`. That is two more
  readings of 30 cards at most in one look. Jira's search names only what changed, so its module carries the rows of the last look forward into `others`.
- **A card that is gone must leave those rows at once.** `follow` passes over a word that a card is gone while `others` still has it (`follow.rs:1668`).
- **"Not in the answer" is not "gone".** An issue that is missing from a search is asked for by its id. `bulkfetch` lists apart those that it could not give for now [read]; they are asked for again. An issue that is in a space without a code has moved away. `follow` writes the name of the other board today, and
  must not for such a space. An issue that is in neither list was deleted or is hidden from us [read], and nothing is written to it.
- **"Changed" means other than before, never later.** When an issue is deleted, the space's time goes back to that of another issue [tried]. A link and an issue that was moved away change neither the time nor the count (sections 4.3 and 5).
- **A deleted issue** changes the count of its space at once [tried]. Which one it was is found with a reading of all rows, so such a change asks for one, within the limit of section 5.
- **`order` has to be the card's own.** It is part of the print of a card, with its list. A position counted in a list would give every issue below a new one another print.
  Jira's rank is a text that sorts, and a move changes the rank of the moved issue alone [tried]. A sub-task has a rank of its own, though Jira's search puts it behind the issue above it [tried]. `order` is a `u64` today.
- **How often** is the tool's: each minute for the first question, each hour for the whole. A space of 10,000 issues read each hour costs about 10,000 of 65,000 points, if that
  limit holds for our account [read; whether it holds is not said].

**Why a board is read no more** (`Cut`) comes from the same answers. The tool says which it is, and the shared code no longer works it out from `workspace` and `added`:

| `Cut` | Trello | Jira |
| --- | --- | --- |
| `TakenOff` | the account is not on the board | the space is not among those that the account sees |
| `AddedAgain` | it is on the board since another moment than before | it was not seen, and is seen again. That it was away between two looks is not seen. **This is what keeps the server from a board that can be another team's by now.** It hangs on what the server kept when it found the code (section 4.2) |
| `MovedAway`, `MovedBack` | another workspace, and back | never: a space stays on its site [concluded] |
| `Closed` | the board is closed, and goes on by itself once it is open again | never: a space that is archived or in the bin cannot be opened, so it is `TakenOff` and waits for an owner and a new code (ADR 0154). The search can ask for each of the two [read; marked experimental], and our account gets the space in the bin that way [tried], but the answer would change nothing |

**2. May it write, and write**

| The shared code asks | Trello | Jira |
| --- | --- | --- |
| What bars us from writing here? | the token's rights, then the role on the board | the field `scope` in the answer that gives the pass, then `GET /mypermissions` for the space, which looks at the role alone [tried]. A single issue can still say no, so a refusal stays an ordinary answer |
| Do this for one card | `writes::card` makes the requests, the shared code sends them | up to three requests: an edit (title, text, labels, assignee), a transition (the list), a rank (the place, before or after another issue) [read]. The rank is not in the same interface as the rest but in Jira Software's, so it needs a right of its own, `write:issue:jira-software` [read] |

The cut of today stays: the tool makes a list of requests, each with its fields, and the shared code sends them and remembers what has gone. These rules are new:

- **When a change that was not taken is tried again.** One rule holds for both tools. All that is owed to a card is tried again, but for its files, which wait a day after a refusal as today (`REFUSED_FOR`):

  | When | Trello today (`Its.tried`) |
  | --- | --- |
  | something else of the work item is to go there | yes |
  | somebody else changed the card there | **no: this is new** |
  | the whole board was read, each hour | yes |
  | the server started again | yes, because `tried` is in memory alone |

  - **Why the change:** whoever mends a card at the tool does not wait an hour.
  - **Why the hour:** some things are mended with no change of the card. A sub-task that is finished does not move the time of the issue above it [tried]. Yet Jira has a ready rule by which an issue waits for its sub-tasks [read].
    A changed role or workflow is no change of an issue either [concluded].
  - **What it costs:** each hour one request for each work item that owes a move, with a reading of its card before and after it. A refused try moves no issue's time, in 14 tries at 10 issues [tried].
  - **Our own writes** never count as a change there (`is_own`).
- **A rank that failed after its move is still owed, or is said on the page.** A move with a new place is two requests at Jira. That both name `List` is needed and not enough: once the move
  went, the next reading finds the card in its list, so `others()` in `back.rs` has no `List` to send any more. It has a `Place` only when the work item has a place of its own.
  A refusal is said only while something is still to go. So today's code would lose this place without a word. What is owed is written down in `Went`, on the disk, **before the move goes**, in a form that an older server can read. A newer place
  given here takes its place.
- **A request can need the one before it.** After a refusal, `tells_card` goes on with the next request today. At Jira a rank must not go once its move was refused. So the list says which
  request needs which. For Trello nothing changes.
- **"Behind" has to name an issue that is there.** Trello counts a number between two others. Jira ranks one issue after or before another, so its module needs three things more:
  - *Behind a card that was made just before, in the same go:* the shared code names it by its work item. It has to hand over which work item became which issue.
  - *First:* the module needs the rows of that list, to rank before the issue that is first now. In an empty list no rank goes.
  - *Behind a card whose own move was refused:* a rank behind an issue that stands in another status is taken and means nothing [concluded]. So the place is behind the nearest card above it that is in that list, or
    first. This is settled right before the request, and not when the places are judged.
    An issue that stands there already gets no rank.
- **What was written is read again by its id,** to learn the form that the tool gave our text. At Jira that is `bulkfetch` and never the search, which answers late. `bulkfetch` shows a write at once [tried].
- **The code 401 does not always mean that the pass is over.** Jira also gives it when the id may not do this ("scope does not match") [tried]. And it gives it when our account may not ask for one thing, such as the roles of a space [tried]. So the server
  gets a new pass once. A second 401 is about that one call, and never stops the space or the tool.
- **Jira takes about 20 writes to one issue in two seconds,** and refuses the next with the code 429 and no time to wait [tried]. So a session that writes many comments here is sent on slowly.

**3. Make a card, and find one whose answer was lost.** The two questions stay: *make this*, and *what became of the one that was not answered for* (`Settled`: not yet, not made, is this
one, unclear). The way to the answers moves behind the interface.

- **Trello:** the account's own acts, and what can hide a card (`own_cards`, `left`, `Hidden`), as today.
- **Jira:** an issue can carry a property of ours from the request that makes it, and a search gives up to five named properties back [read]. So a mark tells which issue was made by which request.
- **The mark is on the disk before the request goes.** Today's order is right and stays: the request is built, `Open` is written down (`app/asked.rs`), and then the request goes. What is missing is
  a place for the mark in `Open`. It is set before the request is built, so that it is the same after a restart.
- **"Not found" is not "not made".** Jira's search answers late [read]. While that can be the reason, the answer is *not yet*, and then *unclear*. An empty search alone never lets a second issue be made.
- **When a card was made** comes from the tool with the card. Today it is worked out from Trello's id (`made_at`, in `asked.rs`, `makes.rs` and `hidden.rs`). A Jira id has no time in it.
- **A new issue begins in its workflow's first status**, not in any list. The request that makes it can carry a transition [read]. Jira makes the issue also when it refuses that transition, and says so inside an answer that reads as a success [tried].
  So the answer is read to its end. After such a refusal the issue is remembered as made, and stands in the first status.

**4. Files** follow 780 and 788. The four methods, `asks::takes_off` and the largest size go into the interface as they are. Whether a file comes is said by the tool, as for a comment (below). Jira's calls for them are read when that step is planned.

**5. Be called.** The shared code works without a call already. Jira answers "nothing calls": a service account could not register a webhook, as developers report [read].

**6. Read a board whole.** `Reads` in `app/arrivals.rs` already asks this without the name of a tool, but `App` answers it with Trello alone. The proof that it hands over is `added`, the moment since
when Brigade was let in. For Jira that proof is what the server kept when it found the code (section 4.2). It goes over as a value that only the tool reads.

**7. The way in** is each tool's own page and its own proof. It does not go into the interface now.

**Two tools on one server.** `With` and `App` hold one `Trello` today. With a second tool, each followed board says by its connection which tool is asked. Trouble at one tool never holds up the other:

- **The question for all boards** (`pulses`) is asked of each tool by itself. Today one failure stops every followed board.
- **The pace, and the pause** after "too often" or "not let in", are each tool's own.
- **One new card at a time** is a rule for each tool, not for the server. `Asked` has a single `open` (`asked.rs:122`), and no card is made anywhere while it is taken (`makes.rs:763`). One lost
  answer from Jira would stop all new cards on Trello. So `Asked` needs one such place for each tool. The file is on the disk of servers that run, so the old form is still read.

**What `follow` needs of each change, from any tool:**

- **Whose act it was** (`Deed.is_own`). Without it our own write is told as somebody's. Jira's history names the account that made each change [read], and our account's own id can be asked for [read].
- **What stood there before** (`Deed.was`). Without it, a text of theirs that we wrote over is not kept beside ours. Jira's history gives the whole text from before, tried with 33,000 characters. It has it in Jira's older form of text, the same
  string that version 2 of the interface gives for a description [tried]. So Jira's module answers "in another form". The tool says one of four things: this is the text, this is the text in another form, this is a part of it, or it is not known.
  - *That* something was written over is seen from the order of the changes: somebody else changed this field after our last reading and before our write. The texts are not compared for it.
  - The text is then kept as Jira gives it, and marked with what it is. Where it is not known, the work item says that a text was written over and links to Jira's history.
- **The history is asked for by field, and never for comments or files.** When somebody deletes an open comment, Jira keeps its whole text in the history, for everybody who can open the issue. Of a comment that only some could read it says only that one was
  removed [tried]. So a text that somebody took back must not come here by that way. The history also names a file that our account may not open [tried].
- **If a text came here whole**, said for each text. `Takes` says it for a whole tool, and `come_whole` in `arrive.rs` works it out for each card from passwords and lengths alone. At Jira a panel is enough to lose
  something. So `SourceCard` gets a word from the tool: *this text has something that did not come here*. The way back then says `NotWhole`, which is there already.

### 10.3 A move that needs a way (point 3)

**Jira:** `GET /issue/{id}/transitions` gives the moves that are open to our account from where the issue stands. With each come the status that it leads to and, when asked, the fields of its screen
[read]. Without the right to move, the list is empty and is no error [read]. `bulkfetch` gives them too, by `expand=transitions`. A step that a condition of the workflow bars for our account is not among them [tried].

**What a form asks for takes a second question.** The bulk answer says of a step that it has a form (`hasScreen`), and never what is on it [tried]. So each issue that has such a step is asked for by itself:
`GET /issue/{id}?fields=*all,-comment,-worklog&expand=transitions.fields,editmeta`. That one answer has the forms, what the issue has by now, and what can be filled in on it as it is. `editmeta` has only those of the fields that the question names, and never the resolution [tried].

- **A step wants a field** when its form marks it as needed and the issue has nothing there. What can be filled in on the issue is asked for before the step, and everything else only during it.
- **The second question brings the whole text.** So it is not asked for an issue that the first answer shows with a security level or in another space. When the level came between the two answers, the second one is dropped.
- **Nothing is known of the ways** when a form could not be read, when Jira did not say whether a step has one or whether a field is needed, or when the issue stood somewhere else in the second answer. The server asks again after a minute, and twice as late each time, up to an hour. It is never taken for a step that asks for nothing, or for an issue that has no way.
- **A list with no step in it** can also mean that our account may move nothing. So before a work item says that there is no way, the server asks for the rights. Where one is missing, the page says that of the space, and nothing of the work item. Where that question fails, nothing is said, and the space is asked again like after any other question that failed.

**The list does not say all that a step wants.** It has the fields of a form. It does not have what a rule of the workflow wants [tried]. That shows only in the refusal: either "Field Due date is required.", one sentence for each field, or words that somebody at that company wrote.

**Where it fits:** `goes_back` reads up to 20 cards right before it writes to them. The ways come with that reading. A card then says one of three things:

| A card says | Who says it | What `back::way` does |
| --- | --- | --- |
| it can go anywhere | Trello | as today |
| these are its ways, and there can be none | Jira | takes one of them, or the change stays here |
| its ways are not known | Jira, when they were not read | asks again after a minute, and later each time |

- **All lists that stand for the one here are looked through.** Today `One::list` takes the list where the card is, or else the first. At Jira the first can have no way while the second has one.
- **The id of the transition goes with the list** in `Set`, so that the request is the one that was judged.
- **Ended and list are one move at Jira.** A work item that is opened again has both `State` and `List` to go. They become one transition, never two.
- **An end chooses no status by itself.** Today a work item that ends sends `State` alone, and the tool chooses. For Jira the connection holds the one status for finished work, and the one for dropped work or none (section 6).
  When the issue is in a status that is "done here" already, an end as done sends nothing.
- **An issue in a status that is "dropped here"** stands `Stands::Dropped` at once. No 14 days hold for it.
- **Any other issue in the group "done" stands open and `says_done`** until its time is over. Then Jira's module says `Stands::Done`, and that is an ordinary change of the tool's. Two ways that look simpler are both wrong. Written as a
  change of ours, the end would be due for Jira and could move an issue back that has left the group. Written as an end while the card stands open, the next look would open the work item again (`had_ended_there` in `follow.rs`).
- **The row of a card has to change when its time is over,** though nothing changed at Jira. So the row holds the day on which the issue was finished, and each look works `Stands` out anew.
- **What stands done can still be written to,** other than an archived card. The shared code writes "archived" for every end today, and tests for that word in seven places. Each of them has to say what it does for `done`. In `others()` only
  "opened again" goes to an archived card; to one that is done a changed title, text or person goes too.
- **Ended here, and taken up again there while the card stood open all the time.** Somebody closes the work item here on day 3, and somebody takes the issue up at Jira on day 5. Today nothing opens the work item, because the card never stood
  other than open. So Jira's module gives a deed `Opens` when an issue leaves the group, with who and when. Such a deed opens the work item when it is later than the end here. For Trello nothing changes.
- **Gone on with here, while the issue is done there.** Somebody here moved the work item back to a list of open work, and the move did not go to Jira. The end of day 14 must not end it. So the module gives the day on which the issue came
  into the group as the time of that end. The shared part holds it against `ours.list` as well as `ours.state`. What was moved here after that day stays open.
- **When the end comes:** up to an hour after the 14 days, with the hourly reading, because nothing changes at Jira. That is enough.
- **Two reasons join `Stays`:** *no way there*, and *asks for something first*, with the name of the field that must be filled, or with Jira's own sentence when only the refusal says it. The second has two kinds. Some fields can be filled in on the issue before, such as the fix version, and then the
  move goes by itself. Others can be filled in only during the move, often the resolution, and then a person has to make the move at Jira. We fill in nothing that nobody said. The other fields of the card still go, as today.
- **Never two steps for one.** If "Done" is reached only through "Review", the move stays here and says so. People get mail about each step, and rules start from it.
- **Several transitions can lead to one status.** The first that asks for nothing is taken. Jira's simple workflow sets the resolution "Done" by itself; one that a company made can set none [tried].
- **Somebody can move the issue between the reading and the write.** Jira then refuses, which is `NotTaken` as today, or takes the move from where the issue stands now. So the issue is read again after each move, whatever the answer was.
- **The pages** need a sentence for each of the two reasons. Those are the designer's.

### 10.4 What in the shared shapes has to give way

| Shape | Today | For Jira |
| --- | --- | --- |
| `SourceCard.number`, `Made.number`, `Elsewhere.number` | a number | the whole key as well, such as `KEY-41`: a new member in Go and in Rust |
| `SourceCard.order`, `Row.order` | `u64` | a text, or a number that sorts the same (10.2, group 1). The print of a Trello card stays what it is, or every card looks changed after the update |
| `Set.people`, `Set.everybody` | several people on a card, on and off | one assignee, who takes the place of the one before |
| `Set.labels`, `NewCard.labels` | the ids of labels that the board has | a label is a word without an id. No new one is made (section 6) |
| The print of a card (`Part`, in `follow.rs`) | title, text, list, order, people, labels, what stands beside, comments | the key, the lines, the releases, `Stands`, and if each text came whole, as well. Each new part goes in only where a tool has it, so that the print of a Trello card stays the same. A panel that is added changes no word of the text and still ends that this text may be written |
| `is_id`, in the request builders | 24 hex digits | each tool's own check |
| `Source` | a board, its lists, cards, people and notes | a tool's releases as well: id, name, text, link, out or not, the day, and which cards are in it (section 2.5). Trello gives none |
| `Trouble` and its sentences | say "Trello" | the kinds stay, and the sentence takes the tool's name |
| Whose comments and files come in | `notes()` in `arrive.rs` and `files()` in `attached.rs` look if the writer is in the list of the board's people | the tool says of each comment and file that it comes, or why it stays. Jira's people are also those who made an issue or have it. So a program that made an issue would pass today, with all that it wrote. Two reasons are new. *Not a person's active account* leaves alone what is here already. *For some only* takes it away, as a deletion does (`notes_then` in `follow.rs`, `gone` in `attached.rs`). There a comment that stays counts as read, or the number of comments would never be whole |

**What fits as it is:** `lists`, `people`, and the stop at `may_go` before every write. A status of Jira is a list. Its history can be read for up
to 1,000 issues a call, by field [read], which serves `deeds`.

### 10.5 How the lane knows that it is right

1. Every test of the Trello sync passes with none edited to fit, `tests/stays_so.rs` of 793 among them. One gets more to hold: `what_trello_refuses_is_said_and_keeps_nothing_else` holds the hour today, and then the try at a change there as well (10.2, group 2). The made-up board shows the same as before.
2. No shared file names Trello, but for the words on a page, the configuration and the tool's name in stored data.
3. A second, made-up tool runs beside Trello in the tests and answers as Jira does: it names only what changed, opens only some moves, never calls, and finds a lost card by a mark. The follower passes with it.
4. With that tool, each of these is a test, because each is a loss that nobody would see:
   - A changes, then a write reads only B, and the overlap passes: A's change still comes.
   - The move goes and the rank fails, for a work item with a place of its own and for one without: the place goes the next time, or the page says that it did not.
   - The move is refused: no rank goes, and the title of the same card does.
   - The move is refused, and nothing changes: no second request goes before the hour, and one goes with the hourly reading. Somebody else changes the card there: one goes with that look. That our own comment moved the card's time starts none.
   - The move is refused, and the work item is opened again here before the card changes: no request goes. The same when somebody makes the move at the tool by hand.
   - The move is held back because a step is between: no request goes. Somebody takes that step at the tool: the move goes. One that waits for a resolution sends none, however often the card changes.
   - Three places: a new card behind one that was made in the same go, a card first in an empty list, and a card behind one whose move was refused. Each stands where the work item stands, as far as the tool allows it.
   - A text with something that did not come here is changed here: it stays, and the work item says why.
   - An issue is finished for 14 days with nothing else said of it: its work item ends, and nothing goes to the tool. It leaves the group on day 20: the work item is open again.
   - An issue gets a status that is "dropped here": its work item has ended as dropped with the next look, and nothing goes to the tool.
   - A work item is ended here on day 3 and taken up at the tool on day 5: it is open again. One is moved here to a list of open work while the tool says done: it is still open on day 15.
   - The server stops right after the issue was made, and the search does not know it yet: no second issue is made.
   - A card is gone while the rows of the last look have it: its work item hears of it.
   - The tool says that a board changed, and shows no change, because the card is hidden from us: exactly one reading starts, and nothing is written here.
   - What a release stands for is gone at the tool, while the space can be read: the release is dropped. Its work stays on the lists, in no release but its other versions. When the space cannot be read either, no release is dropped.
   - The made-up tool gives no answer for an hour, and a new card there is unsettled: Trello's boards stay in step, and new cards are made there.

## 11. The steps

Each is a work item that ends with something to look at. All of it is behind the switch, but for one thing in step 2. The advisor's session cuts them.

| | Step | To be seen at its end | Needs |
| --- | --- | --- | --- |
| 1 | **The tries** (section 12) | a table of what a real Jira answered, in place of the marks **[to try]**. What is left needs an id that may write | the made-up site |
| 2 | **One interface to a tool** (section 10), in the general part's lane | the Trello demo as before; the second, made-up tool passes beside it. One thing changes for teams at Trello, and is not behind the switch: what a card did not take is tried again as soon as somebody changes that card (10.2, group 2) | 793 |
| 3 | **The board can hold it** (section 2.2), Go and Rust in one commit | a work item made by hand shows its whole key and its lines, in the app and in a session; a release says which epic or version it is, a work item names its release, and the project's page has "Comes out next"; an older plugin shows the work item and the release without that | |
| 4 | **What becomes what**: Jira's module in `brigade-connect`, held to made-up spaces in files | two made-up spaces from files, one with versions and one with epics alone, drawn as our board with its releases and what stays behind. No comment that only some may read is in the files, and no text of a deleted one. A made-up space with finished issues, an epic and a sub-task, and with nothing hidden, says nothing of hidden issues. One with a hidden issue says "up to 1" | 2, 3 |
| 5 | **The way in**: the operator's files, `--check-jira`, the code, the look, one press | a space of the made-up site on the development server | 1, 4 |
| 6 | **In step** | an issue moved at Jira moves here; the network goes and comes back; a deleted issue is seen; a comment that is for some only later is not shown any more; an epic that is done at Jira is out here, finished work leaves after 14 days, and a release that is taken back stands on Home as one line | 5 |
| 7 | **Copies that are here already**: a team that copied its space by script has the key at the start of each title and no `elsewhere`. The look finds them by that key and shows how many, and the owner's press ties them, by the issue's id from then on. Where two work items have one key, or a title was changed, the look names them and ties none, and the issue stays in Jira. The owner ticks those with another title that are the same work, in the look or later on the page Jira. Once tied, Jira's title, text, list and assignee hold; a comment that is here already does not come again; a copy whose issue was finished long ago ends here. Such scripts made roadmap items of epics. Those stay, the look says how many there are, and the team ends them (work item 836, ADR 0154) | such a board, brought without one issue twice | 5 |
| 8 | **The way back, first half**: comments, moves, ended, opened again | a move that Jira allows, and one that it does not, with its reason | 6 |
| 9 | **The way back, second half**: title, description, labels, assignee, place, new issues | both texts side by side, settled on both sides | 8 |
| 10 | **Several spaces** (work item 839, ADR 0162): ten a team at most, each with its own code, look and press | two spaces with equal numbers on one board | 6 |
| 11 | **Files** | as for Trello. An issue has an open file and one inside a comment for some only, which Brigade can read: the first is here, and the second is counted | 6 |

One way is finished with step 6. From step 5 on each step has a stand-in for Jira on the machine's own address, and is tried at the made-up site as well.

## 12. What a real Jira answered, and what was not tried

The tries run at a made-up Jira with made-up content alone. It is on a trial of the Standard plan that costs nothing, and goes to the Free plan by 2027-01-25. What needs roles or private spaces is tried before that day, because a Free site has neither.

**Tried on 2026-12-31**, with a person's account that administers that Jira, in both kinds of space:

| | Try | What came out | It is used in |
| --- | --- | --- | --- |
| 2 | **The code** | a new description can be read 0.1 seconds after it is saved. An admin of the whole Jira can change it without a role in the space | 4.2 |
| 3 | **The text from before** | the history has it whole, also with 33,000 characters, in Jira's older form of text. Version 2 of the interface gives a description in the same form, and the two are equal to the letter | 10.2, `Deed.was` |
| 4 | **What changed** | each act on an issue moves its time, and the search, `bulkfetch` and the issue itself show it in less than a second. To release, take back, rename or archive a version does not; to delete one does (try 6). The space's time does not show a link, nor an issue that was moved away. A deletion shows in the count at once, and the space's time goes back to that of another issue. The text of an open comment that was deleted stays whole in the history | 5, 10.2 |
| 5 | **Moves** | a step that a condition bars is not in the list. What a rule of the workflow wants is not in the list either, and is said only by the refusal. A field that only the form wants is not held to at all. A field that is not on the form of a step cannot be sent with it, so it is filled in before. An issue is made also when Jira refuses the step that comes with it, in an answer that reads as a success. After about 20 writes to one issue in two seconds comes a 429 that names no time to wait | 6, 10.2, 10.3 |
| 6 | **Versions** | to release, take back, rename or archive one moves no issue's time. Unfinished work keeps the name of the released version, unless whoever releases it moves that work. An issue in two versions then keeps the other one. A version that was deleted is gone from its issues, and their time moves | 2.5, 5 |
| 7 | **When it was finished, and how** | `statuscategorychangedate` has the moment, with a resolution and without one. In Jira's simple workflow each end sets the resolution "Done", and to open the issue takes it away. In a workflow of a company's own an end can have none, and an issue that is open again can keep the old one. A step from one finished status to another leaves the moment as it was, and to finish the issue anew sets it anew | 2.5 |
| 9 | **Links** | `/browse/<key>` opens an issue and an epic, also by the key from before a move. The number of an issue does not open it. A version opens by the key of the space and its number, where "Releases" is on. A person's page opens by the id of the account | 2.4, 2.5 |

The numbers 0.1 and "less than a second" are those of a site with some 50 issues. A large one can be slower [read].

**Tried on the same day with the server's own account,** whose id may only read. It made 56 calls and wrote nothing. The spaces are these:

| Space | Who can open it | Our account |
| --- | --- | --- |
| `FERRY`, `QUAY`, `CREW`, `DOCK` | everybody on that Jira. The last three are of the kind that the company manages | has no role, but for a made-up one in `CREW` for try 8d |
| `TIDE` | everybody can read and comment | has no role |
| `PIER` | those with a role | has the role "Viewer" |
| `BUOY` | those with a role | has none |

| | Try | What came out | It is used in |
| --- | --- | --- | --- |
| 1 | **Let in** | `BUOY` is missing from the list of spaces, and all others are there. `PIER` and `TIDE` give the same rights, so a private space cannot be told from an open one. The roles of a space answer 401. The rights in `FERRY` include "edit", although the id may only read | 4.2, 6 |
| 2 | **The code, once more** | the description of `PIER` can be read, with the code at its end | 4.2 |
| 8a | **Reading** | versions, statuses, features, history and the content of a file can be read. A space in the bin comes when the search asks for it. The answer that gives the pass says in `scope` what the id may do. The content comes from another address, which needs no pass. The list of transitions is empty, because "Viewer" may take none. A comment for admins alone is neither shown nor counted. An issue whose level leaves our account out answers 404, and no search counts it | 2.1, 4.3, 10.2, 10.3 |
| 8d | **A comment that only some may read, and our account is one of them** | it comes, and has `visibility` with the kind and the name of the role. That is so in the issue, in the list of comments and in the bulk reading. One for a role that our account does not have does not come, and Jira's number of comments leaves it out | 2.1 |
| 8e | **Hidden issues** | `CREW` has 7 in the total and 6 in a search, and one issue there is hidden from our account. After a move to another space the total stayed too high until the next change. A change of the hidden issue moved the time of the space, to the millisecond | 4.3, 5 |
| 8b | **Refusals, first half** | a comment that the space allows and the id does not: 401, "Unauthorized; scope does not match". Nothing was written | 6, 10.2 |
| 11 | **A file inside a comment for some only** | `CREW-10` has three files: an open one, one in a comment for a role that our account has, and one in a comment for admins. The list has the first two, with no mark on the second. The third answers 403, and only the history names it. The text of the second comment names its file in version 2 of the interface. With a person's account: a picture is named there too, and Jira deletes the file when its comment is deleted or the file is taken out of the text | 2.4, 10.2 |

**Tried on 2027-01-01,** when the server on the development host looked for its first space:

| | Try | What came out | It is used in |
| --- | --- | --- | --- |
| 12 | **The code in the name** | an admin of the whole Jira put a code behind the name of `TIDE` on its page "Details", which has no field for a description. The next question had the name with the code, and the same key. A name has 80 characters at most | 4.2 |
| 5 | **Moves, once more**, in `CREW`, with a person's account | the bulk answer says `hasScreen` of a step and never the fields of its form. The question for one issue has them. A form marked the resolution as needed, and Jira took the step without it: 204, and the issue was finished with none. A rule in words of the company's own refuses with 400 and that one sentence, and names no field. An issue that is not there answers 404 | 6, 10.3 |
| 2 | **The server's questions, as its own account** | the plan of the site is refused with 401, "scope does not match". The rights in a space, the space by its key and by its id, statuses, versions, rows, the bulk reading and comments answer with 200. Two issues whole are 20,385 bytes | 4.2, 5 |

**Tried on 2027-01-02,** for the second half of the way back (work item 838), with a person's account:

| Try | What came out | It is used in |
| --- | --- | --- |
| **A text, there and back** | headings, marks, links, lists within lists, a list that begins at 3, blocks of code, a quote, a rule, a table and ticks came back as they were sent. Jira refuses code with another mark than a link, and a heading or a quote within a list or a quote, each with 400. An empty paragraph comes back as an empty text | 2.3 |
| **What a type needs** | `GET /issue/createmeta/<space>/issuetypes` has the types, and the same with a type's id has its fields. A field is needed when it says `required` and not `hasDefaultValue` | 6 |
| **Make an issue, and find it** | 201 with its id and key. It stands in the first status of its workflow. A search for what our own account made there has the mark 0.6 seconds later. An empty search says nothing all the same (10.2, group 3) | 6, 10.2 |
| **Who has it** | 204, and the same for nobody. Somebody whom Jira does not let have it is refused with 400, in a sentence that holds the id of their account, so that sentence is never shown. The list of those who can have it leaves out some whom Jira takes, so Brigade asks by the try itself | 6 |
| **Labels** | each is put on and taken off by itself, and one that is not there is taken off without an error | 6 |
| **The place** | 204, also behind itself and behind an issue of another space. Behind one that is not there: 400 | 6, 10.2 |
| **The history by field** | `POST /changelog/bulkfetch` with the names of the fields has those alone, the newest first. Of a title it has the title from before, and of a description the older form of text | 10.2 |

**Tried on 2027-01-02,** as the server's own account, with an id that may write, when the second half of the way back ran on the development host (work item 838). Each change was read in Jira's own history afterwards:

| | Try | What came out | It is used in |
| --- | --- | --- | --- |
| 8c | **Writing as the program** | the account of the server stands there as the writer, of a new issue as of each change. A text with a heading, a link, a list and code stood there as it was written, and came back with no change of its own. A label, a place in a list and nobody in place of somebody arrived too. Brigade sends no file, so none was tried. What Jira mails was not seen | 2.3, 6 |
| 10 | **A new id and secret** | the account has two: the first may read, the second may write. Both still get a pass, and each says that it is this account. The account has the roles that it had before, "Viewer" in `PIER` and the made-up one in `CREW` | 4.1, 6 |

**Not tried, and not to be tried any more:**

| | Try | Why |
| --- | --- | --- |
| 8b | **Refusals, second half**: change a title in `PIER`, which "Viewer" may not | the server asks for its rights in a space first, and sends nothing where one is lacking. So Brigade cannot bring this about. That it sends nothing is held by tests with the stand-in |
| 12 | **The code, refused**: change the name or the description of a space with an account that is no admin | it takes an id that may manage spaces, and Brigade asks nobody for one |
| 13 | **A Free site** | the made-up site is on the Free plan from 2027-01-25 on, and the development host stays in step with it. So it shows itself. This one keeps its permissions from the trial [read], so it shows a site that once was paid for, and not one that was always Free |

Three things stay open, and nothing waits for them:

- What does Jira mail of our changes? No such mail was seen. The one person at the made-up site got none, by their own word. That shows nothing: the only space there that Brigade wrote to has no rules for mail [tried].
  Each of the seven spaces there that a team manages itself has such rules. All of them name whoever has the issue, reported it or watches it, at each change and each comment [tried]. So the plan still takes that mail goes out, and the pages say so.
- Who may release a version without being an admin of the space? For us only the result counts.
- Does our account see that a space is archived? Jira refused to archive one for an admin of the whole Jira, on the Standard plan: 403, "You cannot archive this project."

**Not to be tried here: a site that was always Free.** This one keeps its permissions from the trial when it goes to Free [read]. So what this plan says of such a site stays as it was read or concluded.
