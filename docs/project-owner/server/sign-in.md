# Let people sign in to the board

A team's board can be opened in a browser, by its members and by people who have no session, such as a team's leader.
They sign in with a Google or a Microsoft account. Nobody gets in by their address: each person needs a link that a
member of the team made for them, once. You set the sign-in up once for the whole server, with one provider or with both.
It needs `brigade-server` 0.11.0 or later. Until you do it a browser is told at `/app/` that the
board does not open there yet, and the server keeps the boards all the same.

## What you need

| | |
| --- | --- |
| A public name with a certificate that browsers trust | The server's HTTPS address as people type it, `https://brigade.example.com`: a certificate of a public authority, on the server or on a proxy in front of it ([Sample setups](sample-setups.md)). The certificate a server makes for itself does not do: browsers refuse it. Google takes no bare IP address either. |
| A way out | The server calls the provider over HTTPS when a sign-in begins and when it ends: `accounts.google.com`, `oauth2.googleapis.com` and `www.googleapis.com` for Google, `login.microsoftonline.com` for Microsoft. |
| At Google | An account that may make a project in the [Google Cloud console](https://console.cloud.google.com). |
| At Microsoft | An account that may register an application in the [Microsoft Entra admin center](https://entra.microsoft.com). |

Below, `https://brigade.example.com` stands for your server's address. A port that is not 443 belongs to it, in all three
places: `https://brigade.example.com:8743`.

## A file for each secret

Each provider shows its client secret once, so make the files before you go there. Each secret has one of its own that only
the server's user can read, outside the data directory; the server does not check the mode. With `brigade` as that user:

```sh
sudo install -d -o brigade -g brigade -m 0700 /etc/brigade-server
sudo install -o brigade -g brigade -m 0600 /dev/null /etc/brigade-server/google-client-secret
sudo tee /etc/brigade-server/google-client-secret > /dev/null    # when you have it: paste the secret, Enter, Ctrl-D
```

No secret is ever an argument, and the configuration below never holds one. A server in a container needs the files mounted,
and the paths are those inside it.

## Google

1. In the Cloud console choose a project, or make one, and open **Google Auth Platform**. The first time it asks for the
   app's name (what people see when they sign in, `Brigade` for one), a support address and a contact address.
2. Under **Audience** choose who may sign in: **Internal** for the people of your own Google Workspace only, which a
   project outside an organization does not offer, or **External** for anyone with a Google account. An external app
   starts in *Testing*: press **Publish app**, so that it does not stay with the test users you name.
3. Under **Clients** press **Create client**, choose the type for a web application, and add this one address under
   **Authorized redirect URIs**, exactly, with nothing under the JavaScript origins:

   ```
   https://brigade.example.com/app/signed-in/google
   ```

4. Copy the **client ID**, and the **client secret** into its file. Google shows the whole secret this once. A
   lost one is replaced with **Add secret** on the client's page.

Add no further permission. The server asks for the name, the address and nothing else, which Google counts as neither
sensitive nor restricted.

**What publishing takes**, as we met it on our own server on 2026-12-26:

- An external app is published only with a home page and a privacy page on the server's own domain, named under
  **Branding**. The words are yours: say who runs the server and what it keeps, which
  [Security, section 23](../../security.md#23-the-board-in-a-browser) lists. Where the pages can stand is under
  [Start it](#start-it).
- Google then checks the name and the logo, and shows both to whoever signs in. Ours took about a minute. An app with no logo
  works as well.

## Microsoft

1. In the Entra admin center: **Entra ID**, **App registrations**, **New registration**. Give it a name.
2. Under **Supported account types** choose **Single tenant only** for your own organization's people, or **Multiple Entra
   ID tenants** for people of any organization. For the first, the file must name the organization too, as below: Microsoft
   refuses the sign-in otherwise.
3. Leave the form's own redirect address empty and press **Register**. On the application's **Overview** copy the
   **Application (client) ID** and, for a single tenant, the **Directory (tenant) ID**.
4. Under **Manage**, **Authentication**, **Add Redirect URI**, choose **Web** and enter, exactly:

   ```
   https://brigade.example.com/app/signed-in/microsoft
   ```

5. Under **Certificates & secrets**, **Client secrets**, **New client secret**: choose how long it lasts, 24 months at
   most. Copy its **Value** into its file: it is shown this once. The *Secret ID* beside it is not the secret.
   Note the day it ends.

**What Microsoft shows meanwhile.** Its page says "unverified" under your app's name until Microsoft has verified who publishes
it. People can sign in all the same. For the word to go, your organization joins Microsoft's partner program, which checks
the business, and the app is then marked with that membership, from a work account of the directory it is registered in. What
else it asks for is in Microsoft's list
([Publisher verification](https://learn.microsoft.com/en-us/entra/identity-platform/publisher-verification-overview)).
**Branding & properties** takes a logo and the addresses of your two pages at once.

An organization may allow no application that its administrator has not approved. Its people then see Microsoft's own page
that says so, and their administrator approves yours there.

**Personal Microsoft accounts** (outlook.com, hotmail.com) are refused until you allow them: choose **Any Entra ID Tenant +
Personal Microsoft accounts** in step 2, and put `"personal_accounts": true` in the file.

## The configuration file

Write `/etc/brigade-server/app.json`, which the server's user can read:

```json
{
  "address": "https://brigade.example.com",
  "providers": [
    {
      "name": "google",
      "client_id": "1234567890-abc.apps.googleusercontent.com",
      "client_secret_file": "/etc/brigade-server/google-client-secret"
    },
    {
      "name": "microsoft",
      "client_id": "00000000-0000-0000-0000-000000000000",
      "client_secret_file": "/etc/brigade-server/microsoft-client-secret",
      "client_secret_ends": "2027-11-30",
      "organization": "11111111-1111-1111-1111-111111111111"
    }
  ]
}
```

| Member | |
| --- | --- |
| `address` | the server's public address, with nothing after the host and the port |
| `providers` | one entry for each provider; leave one out to have only the other |
| `name` | `google` or `microsoft` |
| `client_id` | the client ID; it is not a secret |
| `client_secret_file` | the path of the file that holds the client secret |
| `client_secret_ends` | the day the secret ends, for either provider, if you want the server's log to say so from 30 days before; it is for the log alone and stops nobody |
| `organization` | Microsoft only: the Directory (tenant) ID whose people alone may sign in; leave it out for every organization |
| `personal_accounts` | Microsoft only: `true` lets personal accounts in; it does not go with `organization` |

A member the server does not know is refused, so a misspelt name never leaves the sign-in half set up.

## Start it

Add `--app-config /etc/brigade-server/app.json` to the server's other options, in its unit too, and start it again. Its log
then has a line:

```
brigade-server: the board's app is at https://brigade.example.com/app/, and people sign in to it with Google and Microsoft
```

A file that is wrong stops the start, and the line on stderr names the member that is, or for a name the server does not
know or one that is missing, the line and the column.

**Check it.** Open `https://brigade.example.com/app/` in a browser and sign in, once with each provider. "No team here knows
this account yet" is the right answer: it means that the redirect address and the secret are good. Then a member of a team whose
board is on runs `brigade board open` and signs in. When that says that the board is not on the server yet, a session of the
team adds a work item first.

A proxy passes `/app/` on as it passes the rest, with its answers as they are. It must keep the `Origin` header of a
request and change no answer of the server's. The home page and the privacy page that Google asks for can stand on the proxy,
under addresses of their own such as `/about` and `/privacy`, but with no script and a policy that allows none
(`Content-Security-Policy: default-src 'none'`): a script under this name could read what the browser keeps for the app, and
act in it. The app's answers tell a browser to use HTTPS alone for this host name for a year, on
every port, so serve nothing over plain HTTP under the same name.

## Keep it

- **A client secret that ends** stops new sign-ins with that provider, and the page and the log say so. Whoever is signed
  in stays. Make a new secret at the provider and put it in the same file, which the server's user must still be able to
  read. The server reads it at each sign-in, so it needs no restart. Correct `client_secret_ends` too: until you have, and
  have started the server again, the log goes on saying that the secret ended.
- **Another address** for the server is a new `address` here and a new redirect address at each provider, before anyone
  signs in there.
- **Do not make a second Google or Microsoft client in place of the first** without a reason. Who somebody is does not
  depend on the client, so nobody is locked out by a new one; it is only work.
- **What is kept.** The server's data directory has the name and the address each account had when it last signed in, and a
  hash of its number at the provider. It keeps no password and nothing it could call the provider with. No log line and no
  file of the board has that name, that address or a link; the board does have the name that somebody was invited under. The
  nightly copy of the directory holds what the directory does, as it holds the messages.
- **To turn it off**, start the server without `--app-config`. Nobody can open the app then, and who was let in stays
  recorded for when it is on again.

## When a sign-in fails

| What the person sees | What it is |
| --- | --- |
| the provider's own page, `redirect_uri_mismatch` or `AADSTS50011` | the redirect address at the provider is not the one above, letter for letter; Google can take minutes to some hours to know a new one |
| the provider's own page, that the app is being tested, or is for an organization's people only | Google: the app is not published, or it is internal; Microsoft: a single tenant, and the person is of another |
| "No team here knows this account yet" | they have no link, or it was for another account; somebody in the team makes them one |
| "This invitation has been used" | a link lets one person in, once: when that was them, they sign in without it |
| "This invitation is over" | it ran out or was withdrawn, or whoever made it is no longer let in; anybody in the team makes a new one |
| "This link lets nobody in any more" | it ended more than 30 days ago, or a part of it was lost on the way |
| "You are not signed in yet" | they stopped it at the provider, or their organization does not allow the app |
| "Let us begin again" | more than ten minutes passed at the provider, or the server started again meanwhile |
| "Google does not take this server's own secret any more" | the secret in the file is not the provider's: put a new one there |
| "Google did not confirm who you are" | the log has a line that says why, at most once a minute: the provider could not be reached, or the secret's file could not be read |
| "Something broke on our side", or "This page has stopped", with a short reference | the server's log has a line with that reference, which begins `the board's app failed at` or `the board's app stopped in a browser` and says what broke |
| "this page was opened under another address than the server's own" | the app was opened under another name than `address`, or a proxy takes the `Origin` header away |

Who is let in, and who is not, is the team's: [Say who opens the board in a browser](../../team-admin/members/app.md).
The security discussion: [Security, section 23](../../security.md#23-the-board-in-a-browser).
