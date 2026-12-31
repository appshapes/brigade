# Jira Cloud: showing that you look after a project, and the server's own account

Two questions for the plan of the Jira sync, and a third that came out of them, on Trello (part 4). Every page was read on **2026-12-30** in the evening, US time (2026-12-31, 02:36 to
02:46 UTC), without an account and without signing in to anything. Nothing was tried at Atlassian: this is what the pages say, not what
Jira was seen to do. It goes on from part 3 and part 5 of [board-sync.md](board-sync.md), read a day earlier.

How to read a claim: **[A1]** means it was read there; the list is in [Sources](#sources). **Inferred** means that no page says it in so many
words. **Contradiction** means that two pages disagree. **Users** marks a forum answer by somebody who is not Atlassian's staff.

Jira's pages now call a project a **space** and an issue a **work item**; its interface for programs still says `project` and `issue`. Our page
has to say "space" where it sends a person into Jira's settings.

## The short answer

1. **The named thing: a code in the project's description, or a version with a name that we give.** Both can be read with read access alone,
   and no page says that either mails anybody.
   - The **description** is the stricter proof: only who may administer the project can change it, in both kinds of project. It has to be put back by hand.
   - A **version** is nearer to Trello's list and easier to take away. But it can also be made by whoever was given the newer permission
     "Manage versions", everybody in the project sees it, and in a team-managed project the Releases feature has to be on.
   - **On a site that has always been on the Free plan, everybody who uses Jira administers every project.** There, no named thing proves more than that somebody uses this Jira.
2. **"My permissions" cannot stand in for it.** It speaks of the asking account alone, never of the person at our page.
3. **A service account** is made by an organization admin only; 5 are free on the page's own words, and it takes no Jira licence.
4. **Whether its credentials may go into a program that somebody else wrote is not settled in writing.** For its **API token** Atlassian's
   staff said no. For its **OAuth 2.0 id and secret** the pages lean to yes, and the direct question of 2025-12-18 was closed without an answer.
   So: the id and secret, never the token, and ask Atlassian.
5. **The report every 7 days** is asked of "all apps storing personal data", but its two ways in are for Connect and for OAuth 2.0 (3LO) apps. None is
   given for a service account. Whether a program run by its own operator is meant is not said.
6. **Limits**: 65,000 points an hour are for Forge, Connect and 3LO apps. API tokens have only the limits by the second. A service account's OAuth
   credential is named in neither. Plan for the stricter.

## Part 1: the way in

### 1. The candidates

"Project admin" is who has *Administer projects*. "Jira admin" has *Administer Jira*, and with it every project's administration [A2].

| | Who may make or change it | Kind of project | Read by a program | Who sees it in Jira | Taken away |
| --- | --- | --- | --- | --- | --- |
| **Description** | project admin [A1] [A2] | both | `GET /rest/api/3/project/{key}`, field `description` [A1] | "Administrators can view the description" in the settings [A3]; a program or person with *Browse projects* reads it too [A1] | put the old text back; the audit log has "Space updated" [A9] |
| **Version** | project admin, **or who has "Manage versions"** [A4] [A5] | both; in a team-managed one Releases has to be turned on first, by the same people [A4] | `GET /rest/api/3/project/{key}/version?query=<name>`, or `/versions` for all [A1] | everybody in the project: the Releases page, and lists of versions on issues [A4] [A6] | deleted; see section 3 |
| **Component** | project admin [A1] [A7] | **company-managed only** [A7] [A8] | `GET /rest/api/3/project/{key}/components` [A1] | everybody: a new field appears on issues with the first one [A7] | deleted [A7] |
| **Project property** | project admin [A1] | both (nothing says otherwise) | `GET /rest/api/3/project/{key}/properties/{name}` [A1] | nobody; **no page was found where a person can make one by hand** | deleted, by a program only |
| **Category** | made by a Jira admin [A10]; choosing one: contradiction, below | both | `projectCategory` in `GET /rest/api/3/project/{key}` [A1] | whoever looks through the projects [A3] | chosen away |
| **Address (URL) of the project** | project admin [A2] | company-managed only [A3] | `url` in the same call [A1] | everybody, in the list of projects [A3] | emptied |
| **Board, its name or filter** | **anybody** who can see the project or a saved filter [A11] [A12] | extra boards only by a filter in team-managed ones [A12] | `GET /rest/agile/1.0/board?projectKeyOrId=<key>&name=<name>` [A13] | who can see its filter [A12] | deleted |
| **Sprint** | in a team-managed project the role **Member** already may [A14] | with sprints on | `GET /rest/agile/1.0/board/{id}/sprint` [A13] | everybody | deleted |

- **Out**: board and sprint (a member can make them), category (needs a Jira admin, and is for the whole site), property (a person cannot make one without a program).
- **Turning Releases on is seen**: it adds a "Fix versions" field to the issues and a Releases tab [A4]. A team that does not use it should not have to, for our sake.
- **Component** proves as much as the description, but is missing in team-managed projects. Atlassian said so in July 2023, "not something that we will be focusing on"; the
  help page today is "for company-managed spaces" [A7] [A8].
- **Contradiction, category:** one page says "Changing the category of a Jira space requires Administer Jira global permission" [A15]; another lets the
  admin of a team-managed project choose it [A3].
- **Contradiction, version:** the interface's description still asks for *Administer Projects* to create one [A1]; the help pages and the announcement of 2025-09-04 add
  "Manage versions", "without giving them full project administrator privileges" [A4] [A5]. Whether anybody has it from the start was not found. The help page for team-managed projects asks for it by name [A4], but the page that lists their permissions does not have it [A14].

### 2. On which plans

- **Paid plans:** as in the table.
- **Free:** "On Free Jira sites, all users have this permission" (*Administer spaces*) [A2]. Roles and permission schemes cannot be changed there [A16].
- **Free, but once on a paid plan or moved from a server of one's own:** the old permissions stay, locked [A16]. A user of such a site found in September 2026 that not even
  the Jira admin administered the project, and that nobody could be made to [A17, users]. **There the way in can be shut for everybody**, and our page needs a sentence for that.
- **By default anyone with Jira may create a team-managed project** [A18]. That proves nothing about somebody else's project, so it does no harm.

### 3. Does it mail anybody, and does it leave a trace

- **Mail:** Jira's list of events that can send mail has issues, comments and logged work, and "Generic event" and custom events that come from a workflow. **No event for a version, a
  component or a project's details** [A19]; the list for team-managed projects has none either [A20]. So nobody is mailed (inferred from the lists; no page says it outright).
- **But a version can set something off.** An automation rule can start when "a version is created, updated or released" [A21], and a webhook that a Jira admin set up can
  listen for `jira:version_created` [A22]. A team with such a rule gets whatever the rule does. Nothing of the kind was found for the description or a component.
- **Trace of a version:** "The Jira Cloud audit log does not capture changes to the Release/Version entity", says Atlassian's own open request of 2026-05-06 [A23]. Deleted while on
  no issue, nothing of it is left that a page names (inferred).
- **Trace of a description:** the audit log lists "Space updated". The log is for Jira admins, and is missing when everything is on Free [A9].
- **Trace of a component:** users say that the audit log had it [A24, users]; the page's list of what is logged does not name components [A9].
- **Deleting a version** that is on issues clears it there [A1]. Ours is on none.

### 4. What a program sees

- **Read access is enough.** Each call in the table but the boards' asks for *Browse projects* and the scope `read:jira-work` [A1]; boards and sprints have scopes of their own [A13].
- **No answer says who made the thing or when.** A version has no maker and no time of making; a component, a description and a category neither [A1]. So the hour
  has to be counted by our server, from when it gave out the name, and the name has to be impossible to guess.
- **A version's "driver" is by default who made it** [A4] and can be asked for (`expand=driver`) [A1]. It is a field that can be changed: a hint, no proof. No page says the default holds for a version made elsewhere than on Jira's page.
- **Within a minute:** no page gives a time for these calls. Atlassian warns of delay for the **search** of issues only (board-sync.md, part 3). To be tried.
- **Lengths:** a version's or a component's name up to 255 characters [A1].
- **The administrators of a project cannot be read with read access.** The calls that list the people in a role, or the people who have a permission, want *Administer projects* themselves [A1].

### 5. "My permissions"

`GET /rest/api/3/mypermissions?projectKey=<key>&permissions=ADMINISTER_PROJECTS,BROWSE_PROJECTS,…` [A1]

- It answers for the **asking account**: a `havePermission`, yes or no, for each permission that was named. The names are required. Scope `read:jira-work`; no permission needed.
- **It overstates.** "Users may be shown as having an issue permission (such as EDIT_ISSUES) in the global context or a project context but may not have the permission for any or all
  issues" [A1]. A yes for the project is no promise for one issue.
- **It cannot stand in for the named thing.** It never says who let the account in, when, or for which of our teams. In an open team-managed project "anyone on your Jira site" is a
  Member [A14], so our account may be in with nobody having decided it. In a company-managed one it is the same where *Browse* is given to any logged-in user [A25].
- **What it is good for:** to say before the first import what our account can do there (read, create, edit, move, comment, administer), and which is missing.
- **A thought, not from a page:** only a project admin can give our account a role in a private project. That shows that *an* administrator wants it there, but two of our teams could both claim it. It could be asked for beside the code, not instead of it.

## Part 2: the server's own account

### 1. What a service account is

| | |
| --- | --- |
| Who makes one | an **organization admin** only [B1]. A project admin or Jira admin cannot. Atlassian is "fleshing out" others asking for one, for 2027 [B4] |
| Plan and count | "5 free", up to 250 with Atlassian Guard Standard, up to 1,000 with Enterprise [B1] |
| Price | takes no Jira or Confluence licence [B1]. Guard Standard is shown at $4.35 per user a month [B5]; for how many users that price holds the page's text did not show |
| Signing in | it cannot sign in to Jira's own pages [B4]. So it cannot press "Allow" for an ordinary OAuth app (inferred; a user says the same [B4, users]) |
| **API token** | 1 to 365 days, scopes chosen when it is made and fixed after; sent as a bearer token or with the account's address [B2] |
| **OAuth 2.0 id and secret** | `grant_type=client_credentials`, a pass of 60 minutes, scopes chosen when it is made [B3]. "do not expire except if you revoke it" [B6, users]; Atlassian's page names no end |
| Address | always `https://api.atlassian.com/ex/jira/{cloudId}/…`, never the site's own [B2] [B3] |
| Condition | OAuth 2.0 needs the organization to be on "the centralized user management experience" [B3] |

- **Contradiction, plan:** the page's text gives 5 free to every organization; its box "Who can do this" names only Guard Standard and Enterprise [B1]. The page on tokens and Atlassian's December post side with the five [B2] [B4].
- **What it may do in a project is the smaller of two things**: its scopes, and its permissions there, "the same permission and scope requirements as user accounts" [B2]. For a sync
  `read:jira-work` and `write:jira-work` are the pages' own examples [B2]; `read:jira-user` for names (inferred).
- **Held to one project:** it gets a role in the project like a person [B2]. On a Free site there are no roles, so it reaches every project, as an administrator (inferred from [A2] [A16]).
- **Webhooks:** the calls that register them are for "Connect and OAuth 2.0" apps [A1]. A service account got errors on them [B7, users]. So it has to ask, or a Jira admin sets one up by hand.
- **Recognised by others:** `accountType` `app` and `appType` `service` [A1].
- **Personal API tokens are on their way out**: Atlassian plans to stop new ones, with no date and at least three months' notice, and names service accounts as the place to go [B4].

### 2. May its credentials go into a program that somebody else wrote

The case: an organization makes the credentials, and puts them into a program that it runs on its own server.

**What speaks for it**

- "You can integrate your third-party OAuth apps to access Atlassian APIs", and one can "configure your apps or scripts with client ID and client secret", says the page on the id and secret; its example is another vendor's product [B3].
- Service accounts are for "automations, AI agents, and third-party integrations"; the id and secret are "a good fit for supported machine-to-machine integrations and backend services". "If you use a third-party tool, check that it supports this connection method too" (2026-12-03) [B4].
- For build and deployment tools on a customer's own server, Atlassian describes just this: a site admin makes an id and secret and "provides the credentials to the integration" [B8]. Those are credentials of another kind, for four interfaces only.
- The customer agreement lets a customer use the products with "third-party platforms, apps, add-ons, services or products" [B9, 7.2].

**What speaks against it**

- **For the API token: no.** The rule against collecting tokens "applies equally to both user accounts and service accounts" (staff, 2025-11-21) [B10]. Asked about a private app for one customer, "owned and controlled by that customer", staff said on 2025-11-25: "Current enforcement initiative
  targets Marketplace listed apps but the overall guidance is, apps must not prompt, collect or store API tokens", "so yes, this restriction still applies for your app" [B10].
- **Contradiction:** Atlassian's post of 2026-12-03 names service accounts **with API tokens**, also for "external tools and third-party systems" [B4].
- The guidance of June 2025 wants one app for all customers, and holds "regardless of whether your app is publicly available or not" [B11]. It speaks of API tokens and of 3LO apps made for each customer. It does not name service accounts.

**What is not said**

- **The very question was asked** on 2025-12-18: may an app store a service account's id and secret, when its token is forbidden? Nobody answered, and the thread was closed on 2026-01-17 [B10].
- No page says "allowed" or "forbidden" for a program that the customer runs and somebody else wrote.

**The developer terms** (of 2025-12-01) [B12]

- They bind "all developers on the Atlassian Platform, whether you are an end user of Atlassian Apps or a third party". "Marketplace Apps" are any "applications, plugins or extensions that are designed to interoperate with Atlassian Apps", listed or not.
- Credentials "may not be shared with third parties" and must not be embedded "in open-source projects" (2.1). **We must never see one, nor ship one.**
- No use "to build a competitive product or offering" (6 f); the customer agreement has the like (2.2 d) [B9]. This is the clause that Trello's part of [board-sync.md](board-sync.md) already names.
- Security incidents: notice to Atlassian within 48 hours (9.7), and a privacy policy for the users (9.5).

**Advice:** the OAuth 2.0 id and secret, made by the operator, kept on its server, never the API token. Ask Atlassian in writing, with the words of the question that stayed open. The other way, an OAuth 2.0 (3LO) app that each operator registers, rests on one staff answer [D2], and stands under the person who pressed "Allow".

### 3. The report every seven days

- **The rule:** "All apps storing personal data must report user personal data"; "By default, the cycle period is 7 days", and the answer's `Cycle-Period` header can change it [B13]. An app that stores none need not: "we recommend that your apps do not store any user personal data" [B13].
- **What counts:** the guide names email, avatar, username and full name [B13]. The **account id alone does not**: Atlassian's staff, after asking the privacy team, 2021-12-15 [B14]. Two people asked in February and June 2026 whether that still holds, without an answer [B14].
- **To which kinds of app:** the guide has exactly two ways to report, one "for Connect apps" and one "for OAuth 2.0 authorization code grants (3LO) apps only" [B13]. Forge has a guide of its own [B15].
- **A program with a service account: not said.** Neither way in is for its credential, and no page tells such a program how to report. A staff member found in 2021 that "any bearer token appears to work" [B16]; that is no promise.
- **The duty behind it stays in any case.** Under the GDPR data has to be erased or put right when a person asks [B13].
- **The easy way out:** keep account ids and no names, addresses or pictures of people who are not paired with one of ours, and fetch a name when it is shown.

### 4. Limits on calls today

| | Whom it holds | How much |
| --- | --- | --- |
| **Points, by the hour** | "all Forge, Connect, and OAuth 2.0 (3LO) apps" [B17] | 65,000 an hour for the app over all its customers; starts again at each full hour UTC. A call is 1, plus 1 for each issue read, plus 2 for each user, role or permission; a write is 1 [B17] |
| **By the second** | everybody: "how many requests a single tenant can send per second" to one address [B17] | GET and POST 100, PUT and DELETE 50. **On Free: 25 and 12** [B17]. One issue read: 150, on Free 37 |
| **On one issue** | everybody | 20 writes in 2 seconds, 100 in 30 [B17] |

- **With an API token:** "API token-based traffic is not affected by this change, and will continue to be governed by existing burst rate limits" [B17]. Atlassian is working "towards a more scalable, quota-based approach" for them, with notice [B18].
- **With a service account's OAuth id and secret: not said.** It is OAuth 2.0, but not 3LO. **Plan for 65,000 points.** 1,000 issues read in pages of 100 are about 1,010 points (inferred from the formula).
- **The second's limit is the whole site's** for that address, by its wording. Another program of the customer can use it up (inferred).
- **Copies of one app share one allowance.** Atlassian clusters "separate apps deployed for each customer", says that such copies violate its policy, and lets them "share one rate limit quota" [B18]. That is written of apps; of service accounts it says nothing. So with a 3LO app for each operator, do not count on an allowance of its own. Staff said in 2025 that the notice against an app for each customer is not meant for apps on customers' own servers [D2]; part 4 has the words.
- **Contradiction:** enforcement "will begin on March 2, 2026", and the same page still calls the points' headers beta, "informational only" [B17]. Handle a 429 and its `Retry-After` from the first day.

## Part 3: mail to watchers

- **By default a change mails** the issue's watchers, its reporter and its assignee, and people who are mentioned; each can turn it off for themselves [A19] [A20]. Adding a comment, editing one and changing the issue are events of their own; deleting a comment counts as a change [A19].
- "Jira's default setting is to not notify users of their own changes" [A19]. For a service account that spares nobody, since it is nobody's own.
- **No page says that a service account's changes are quiet.** Expect mail as for a person's.
- **A change can ask for silence:** `PUT /rest/api/3/issue/{key}?notifyUsers=false`. "To disable the notification, administer Jira or administer project permissions are required. If the user doesn't have the necessary permission the request is ignored" [A1].
  Whether "ignored" means that the mail goes out or that the change is not made is not clear; developers without the right got a 403 [C1].
- **A new comment cannot ask.** The call that adds one has no such switch; an open request of 2026-03-04 says so and gives the way round: add the comment through the call that edits the issue, with `notifyUsers=false` [C2]. The call that edits a comment has the switch [A1].
- `notifyUsers` is also listed, without a word of explanation, for creating, deleting, assigning and moving an issue [A1]. Known fault: a changed parent mails all the same [C3].
- **So silence costs the right to administer the project.** That is much to ask for a sync. The other way is the project's own: its admin (team-managed) or a Jira admin (company-managed) takes the event out of the notification settings [A19] [A20], for everybody's changes.

## Part 4: does the guidance against an app for each customer reach Trello?

Read on 2026-12-30 (2026-12-31 UTC, 02:44 to 02:46). This part has what the pages say, in their words, and no conclusion.

### 1. The post on limits, and the guidance it links to

**The post** "Evolving our API rate limits" (2025-12-12, changed 2026-10-22) [B18]

- Products: "consistent performance and fair usage across Jira and Confluence Cloud". Trello, its keys and its Power-Ups are not named in the text.
- Kinds of app: quotas "that apply consistently across the Atlassian platform, covering apps built on Forge, Connect, and OAuth 2.0 (3LO) integrations".
- On copies: "we will cluster apps that are functionally identical or created as copies, such as separate apps deployed for each customer rather than a single distributable app. These clustered apps share one rate limit quota, treating them as a single app."
- On policy: "distributing duplicate or per-tenant versions of the same app violates our platform policy." For more it links to the guidance.

**The guidance** for third-party apps (2025-06-06, changed 2025-06-13) [B11]

- It names no product but "Atlassian products". Trello is neither named nor left out.
- Among the ways that "violate our policies": "Asking customers to create individual apps for each Atlassian tenant, rather than using a single, centralized app."
- The reason: "When apps collect personal API tokens or use per-customer 3LO apps, it makes it difficult to trace the true origin of API requests."
- What to do: "Create a single Forge app or a single, distributable 3LO app that can be used across multiple customers."
- For whom: "Regardless of whether your app is publicly available or not, these standards and policies are applicable to everyone."
- It says that such practices go against the Acceptable Use Policy, "which forbids misrepresenting the source of API traffic". The policy itself forbids "Misrepresentation of yourself, or disguising the origin of any content" [D1]; no sentence about an app for each customer was found in it.
- It does not speak of a program that a customer runs on its own server.

**Atlassian's staff on programs that run on customers' own servers**, 2025-07-30 [D2]

- The question, of 2025-06-13, was about Atlassian's OAuth 2.0 (3LO) apps, named the notice not to tell customers to make apps of their own, and asked about "an App that my customers install on their servers".
- The answer: "If your app is running on customer servers with different domains then each customer will need to create their own credentials and define their specific callback URLs. The note applies to developers building cloud apps that would have a single callback URL."
- Neither names Trello. A vendor asked much the same on 2025-09-05 and got no answer [D3].

### 2. Trello's own pages

- **Limits** (2026-10-01): "There is a limit of 300 requests per 10 seconds for each API key and 100 requests per 10 second interval for each token" [D4]. Nothing on points, on copies of an app, or on whose key it is.
- **Keys** (2026-10-01): "an API key is tied to a Power-Up"; "It is ok for your API key to be publicly available, but a token should never be publicly available" [D5]. An app has a workspace, "The Trello Workspace that owns the app" [D6]. Neither page gives a number of apps or keys that one may have, or says whose program may use a key.
- **Which sign-in** (staff, 2026-09-15): "If your app runs without a logged-in user (bots, automations, server-to-server integrations) OAuth 2.0 3LO isn't built for that, and API tokens remain your best option." "Both OAuth 2.0 and our current protocol remain fully supported today." "There's no deprecation timeline, and we won't set one until critical use cases like server-to-server integrations, bots, and unattended processes have a secure, supported alternative" [D7]. In May 2025 staff wrote that Trello "does intend to eventually deprecate the current AppKey/Token auth solution" [D8].
- **Security requirements** (2026-12-17), the table for Trello apps: "An application must not collect or store credentials belonging to Atlassian user accounts such as user passwords or user API tokens", and beside it "Power-Ups should only store Trello API tokens obtained after user consent is granted via the Trello authorization flow" [D9].
- **Developer terms** (2025-12-01) [B12]: they cover "any Forge Apps, Trello Apps, and Loom Apps". One may not "copy, distribute, sell, sublicense, rent or lease the Atlassian Platform or any access key provided by Atlassian or use such items for hosting, service provider or like purposes" (6 h). No sentence on an app for each customer was found there, or in the terms for Trello apps (2022-11-11) [D10].
- **Another product that people run themselves** asks for a Trello key made by its operator, or by each user: Kaneo, for its import [D11]. That is what a vendor does, not what Atlassian says.

### 3. What is said nowhere

- Whether the guidance of June 2025 is meant for Trello.
- Whether an organization's own Trello key may be used by a program that somebody else wrote and the organization runs on its own server.
- Whether copies of a Trello app are counted together.

Two searches of the web and one of Atlassian's developer forum found no answer by its staff to any of the three. That is not proof that there is none.

## What a plan must not get wrong

1. **Say "space", and name both kinds.** Settings differ between team-managed and company-managed projects.
2. **Offer two ways to show it**: the version where Releases is on, else the code in the description. One alone leaves somebody out or asks for more than needed.
3. **On a Free site the proof is weak.** Say so to the operator, or take the team owner's word there.
4. **Keep the hour ourselves**, since Jira says neither who nor when.
5. **Tell the owner to take the code out again.** Our account has read access only at that moment and cannot.
6. **Never ask for an API token.** Id and secret, made by the operator, on the operator's server.
7. **The organization admin is a third person**, beside the operator and the project's admin. The page has to be something that can be sent to them.
8. **Do not store names unless they are needed**, and then make the report possible or say why not.
9. **Do not ask for administer rights only to keep the mail quiet.** Say that Jira mails the watchers.

## What the pages do not answer

- How soon a new version or a changed description shows to a program. To be tried.
- Whether "Manage versions" is given to anybody from the start, and to which role in a team-managed project.
- Whether a **team-managed business** project has versions. For company-managed business projects a help page says yes [A26].
- Whether a service account can be found and given a role on a team-managed project's Access page; the page speaks of people, groups and agents.
- Whether a service account's id and secret may go into somebody else's program. **A question for Atlassian, in writing.**
- Whether such a program has to report personal data, and how.
- Whether the guidance against an app for each customer reaches Trello (part 4).
- Which hourly limit holds for a service account's OAuth credential.
- Whether a service account's changes mail like a person's, and what "ignored" does.

**Not read or tried:** nothing was called at a Jira site, so every status and field is from the description, not from an answer. The marketplace partner agreement, Forge's own terms and Atlassian's data processing addendum were not read. Pages in the government cloud were left out. Jira Service Management differs in places and was not looked at.

## Sources

All read on 2026-12-30 (2026-12-31 UTC, 02:36 to 02:46). "Changed" is the page's own date, where it shows one.

| | Page | Changed |
| --- | --- | --- |
| A1 | [Jira Cloud's interface for programs, version 3](https://developer.atlassian.com/cloud/jira/platform/swagger-v3.v3.json) (OpenAPI) | not given |
| A2 | [Space access and configuration permissions](https://support.atlassian.com/jira-cloud-administration/docs/permissions-for-company-managed-projects/) | not given |
| A3 | [Edit a space's details](https://support.atlassian.com/jira-software-cloud/docs/edit-a-projects-details/) | not given |
| A4 | [Enable releases and versions](https://support.atlassian.com/jira-software-cloud/docs/enable-releases-and-versions/); [Create a version](https://support.atlassian.com/jira-software-cloud/docs/create-a-version-in-a-classic-project/) | not given |
| A5 | Atlassian's staff, [Announcing new permission for Version management](https://community.atlassian.com/forums/Jira-articles/Announcing-new-permission-for-Version-management-Releases-in/ba-p/3102212) | 2025-09-04 |
| A6 | [Manage versions](https://support.atlassian.com/jira-cloud-administration/docs/manage-versions/) | not given |
| A7 | [Configure Jira components](https://support.atlassian.com/jira-software-cloud/docs/configure-jira-components/) | not given |
| A8 | [JSWCLOUD-25827](https://jira.atlassian.com/browse/JSWCLOUD-25827), components in team-managed projects | 2025-02-06; the quoted note 2023-07 |
| A9 | [Audit activities in Jira](https://support.atlassian.com/jira-cloud-administration/docs/audit-activities-in-jira-applications/) | not given |
| A10 | [Add, assign, and delete space categories](https://support.atlassian.com/jira-cloud-administration/docs/add-assign-and-delete-project-categories/) | not given |
| A11 | [Create a scrum board based on spaces](https://support.atlassian.com/jira-software-cloud/docs/create-a-board/) | not given |
| A12 | [Create a board based on filters](https://support.atlassian.com/jira-software-cloud/docs/create-a-board-based-on-filters/) | not given |
| A13 | [Jira Software's interface](https://developer.atlassian.com/cloud/jira/software/swagger.v3.json) (OpenAPI) | not given |
| A14 | [Team-managed space permissions](https://support.atlassian.com/jira-software-cloud/docs/next-gen-permissions/) | not given |
| A15 | [Configure spaces](https://support.atlassian.com/jira-cloud-administration/docs/configure-projects/) | not given |
| A16 | [Permissions limitations in Free Jira sites](https://support.atlassian.com/jira-cloud-administration/docs/permissions-limitations-in-free-jira-sites/); older: [Free plans](https://confluence.atlassian.com/servicedeskcloud/project-permissions-roles-and-issue-level-security-in-free-plans-1097175961.html) | not given; 2021-11-17 |
| A17 | Users, [Jira admin has ADMINISTER_PROJECTS=false](https://community.atlassian.com/forums/Jira-questions/Jira-Cloud-Free-Jira-admin-has-ADMINISTER-PROJECTS-false-and/qaq-p/3283926) | 2026-09-03 |
| A18 | [Manage and administer team-managed spaces](https://support.atlassian.com/jira-software-cloud/docs/manage-and-administer-team-managed-projects/) | not given |
| A19 | [Configure notification schemes](https://support.atlassian.com/jira-cloud-administration/docs/configure-notification-schemes/) | not given |
| A20 | [Customize notifications in team-managed spaces](https://support.atlassian.com/jira-software-cloud/docs/customize-notifications-in-team-managed-projects/) | not given |
| A21 | [Jira automation triggers](https://support.atlassian.com/cloud-automation/docs/jira-automation-triggers/) | not given |
| A22 | [Webhooks](https://developer.atlassian.com/cloud/jira/platform/webhooks/) | 2026-12-30 |
| A23 | [JRACLOUD-98266](https://jira.atlassian.com/browse/JRACLOUD-98266), audit log for versions | 2026-09-04 |
| A24 | Users, [Who created a component?](https://community.atlassian.com/forums/Jira-questions/Who-created-a-component/qaq-p/2336249) | not noted |
| A25 | [What are permission schemes in Jira?](https://support.atlassian.com/jira-cloud-administration/docs/manage-project-permissions/) | not given |
| A26 | [View and manage versions in business projects](https://support.atlassian.com/jira-software-cloud/docs/view-and-manage-versions-in-business-projects/) | not given |
| B1 | [Understand service accounts](https://support.atlassian.com/user-management/docs/understand-service-accounts/) | not given |
| B2 | [Manage API tokens for service accounts](https://support.atlassian.com/user-management/docs/manage-api-tokens-for-service-accounts/) | not given |
| B3 | [Create OAuth 2.0 credential for service accounts](https://support.atlassian.com/user-management/docs/create-oauth-2-0-credential-for-service-accounts/) | not given |
| B4 | Atlassian's staff, with users' comments, [From personal API tokens to service accounts](https://community.atlassian.com/forums/discussion/3320253/from-personal-api-tokens-to-service-accounts-what-s-next-for-atlassian-cloud-automation) | 2026-12-03 |
| B5 | [Atlassian Guard, pricing](https://www.atlassian.com/software/guard/pricing) | not given |
| B6 | Users, [Can I set an expiry to Oauth credential](https://community.atlassian.com/forums/Confluence-questions/Can-I-set-an-expiry-to-Oauth-credential-under-a-Service-Account/qaq-p/3276210) | not noted |
| B7 | Users, [Manage webhooks through service account](https://community.developer.atlassian.com/t/manage-webhooks-through-service-account/98284) | 2026-07-10 |
| B8 | [Integrating Jira Software Cloud with on-premises tools](https://developer.atlassian.com/cloud/jira/software/integrate-jsw-cloud-with-onpremises-tools/) | 2026-12-30 |
| B9 | [Atlassian Customer Agreement](https://www.atlassian.com/legal/atlassian-customer-agreement) | 2026-10-01 |
| B10 | Atlassian's staff and vendors, [Reminder: migrate from using API tokens](https://community.developer.atlassian.com/t/reminder-migrate-from-using-api-tokens-to-officially-supported-authentication-for-atlassian-apps-integrations/97221), posts 6, 11, 14, 21, 22 | 2026-01-17 |
| B11 | [Our guidance for third-party apps](https://www.atlassian.com/blog/developer/building-secure-and-scalable-integrations-our-guidance-for-third-party-apps) | 2025-06-13 |
| B12 | [Atlassian Developer Terms](https://developer.atlassian.com/platform/marketplace/atlassian-developer-terms/) | 2025-12-01 |
| B13 | [User privacy guide for app developers](https://developer.atlassian.com/cloud/jira/platform/user-privacy-developer-guide/) | 2026-12-30 |
| B14 | Atlassian's staff and vendors, [Do I have to implement Personal Data Reporting](https://community.developer.atlassian.com/t/do-i-have-to-implement-personal-data-reporting-in-my-oauth2-app/54402), posts 9, 14, 15 | 2026-06-02 |
| B15 | [User privacy guide for Forge app developers](https://developer.atlassian.com/platform/forge/user-privacy-guidelines/) (opened, not read through) | 2024-10-30 |
| B16 | Atlassian's staff, [Authentication for the Personal data reporting API](https://community.developer.atlassian.com/t/authentication-for-the-personal-data-reporting-api-oauth2-type/53720), post 4 | 2021-11-17 |
| B17 | [Rate limiting](https://developer.atlassian.com/cloud/jira/platform/rate-limiting/) | 2026-12-30 |
| B18 | [Evolving our API rate limits](https://www.atlassian.com/blog/development/evolving-api-rate-limits) | 2026-10-22 |
| C1 | Developers, [Is it possible to suppress notifications](https://community.developer.atlassian.com/t/is-it-possible-to-supress-notifications-when-forge-app-makes-changes/50139) | 2021-11-25 |
| C2 | [JRACLOUD-97682](https://jira.atlassian.com/browse/JRACLOUD-97682), `notifyUsers=false` for comments | 2026-09-30 |
| C3 | [JRACLOUD-98956](https://jira.atlassian.com/browse/JRACLOUD-98956), the parent field mails all the same | 2026-07-25 |
| D1 | [Acceptable Use Policy](https://www.atlassian.com/legal/acceptable-use-policy) | 2026-11-24 |
| D2 | Atlassian's staff, [3LO app for customers with different URLs](https://community.developer.atlassian.com/t/3l0-app-for-customer-with-diffrent-urls/92967), post 2 | 2025-07-30 |
| D3 | A vendor's question, [SaaS and on-premises](https://community.developer.atlassian.com/t/clarification-on-oauth2-3lo-app-usage-for-saas-vs-on-premises-jira-cloud-integrations/95089) | 2025-09-05 |
| D4 | Trello, [Rate limits](https://developer.atlassian.com/cloud/trello/guides/rest-api/rate-limits/) | 2026-10-01 |
| D5 | Trello, [Authorization](https://developer.atlassian.com/cloud/trello/guides/rest-api/authorization/) | 2026-10-01 |
| D6 | Trello, [App admin portal](https://developer.atlassian.com/cloud/trello/guides/power-ups/managing-apps/) | 2026-10-01 |
| D7 | Atlassian's staff, [OAuth 2.0 (3LO) is now available for Trello](https://community.developer.atlassian.com/t/oauth-2-0-3lo-is-now-available-for-trello/102691), post 1 | 2026-09-15 |
| D8 | Atlassian's staff, [RFC-89: Introducing OAuth2 to Trello](https://community.developer.atlassian.com/t/rfc-89-introducing-oauth2-to-trello/90359), post 15 | 2025-05-21 |
| D9 | [Security requirements for cloud apps](https://developer.atlassian.com/platform/marketplace/security-requirements/), the table for Trello apps | 2026-12-17 |
| D10 | [Developer Terms: Trello-Specific Terms](https://developer.atlassian.com/platform/marketplace/trello-specific-terms/) | 2022-11-11 |
| D11 | Kaneo, [Import from Trello](https://kaneo.app/docs/core/migrations/from-trello) | not given |
