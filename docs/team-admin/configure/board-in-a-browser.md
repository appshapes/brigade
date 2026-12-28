# Get the board into a browser

At the end of this page your team's board opens in a browser, for your team and for people who have nothing installed.
What is in quotes you say to a session in your project, in these words or your own.

**Do it on the computer where you made the team.** Nobody else can move it.

**Only you can do these:** choose the server, sign in, say who somebody is, and send an invitation. Your
session does the rest. It may ask you several times before it does something on your computer. Say yes when it is part of
what you asked for.

## 1. Ask whoever runs your Brigade server

Ask for two things:

- the server's address, such as `https://brigade.example.com`;
- the file that lets a team in, if their server asks for one. Save it on your computer, outside your project.

Then open the address in your browser with `/app/` after it. When the page lets you sign in, the server is ready: do not
sign in yet. When it says that the board does not open in a browser here yet (on a server before 0.19.0, only a line of
text with `no such endpoint` in it), ask them to
[let people sign in to the board](../../project-owner/server/sign-in.md). You have no server yet? [Somebody has to run one](../../project-owner/server/README.md).

## 2. Update Brigade

Say: "Update Brigade, and ask my team to update too." Then type `/reload-plugins`. Your session writes to the
sessions that are open now. Tell everybody else yourself: they say "Update Brigade" on their own computer.

You use something other than Claude Code? [Update](../../team-member/update/README.md) has what to type instead.

## 3. Move the team, and turn on the board

Say: "Move our team to https://brigade.example.com, and turn on our board."

It asks about two files. It never needs to see what is in them, so do not paste that.

- **Your team's secret file**, written when you made the team: it shows you the name of the file it found and asks "Is it this
  one?" Say yes or no. If you keep the file somewhere else, it asks where.
- **The file from step 1**, if you were given one: say where you saved it.

When it asks "Shall I save this for everyone?", say yes. Your team does nothing: their next session is on the server. Does your
team have more than one project? It names what is left to do in the others.

**Your team is on that server already?** Say "Turn on our board" instead. It then tells you to type `/clear`.

## 4. Open it

Say: "Open our board." Nothing has to be on it yet.

Your browser asks "Is this your Brigade?" and shows your name and your team. Say yes, and sign in with your Google or Microsoft
account.

No tab opened? Tell your session, and copy the address that it gives you into your browser.

## 5. Let the others in

In the browser, open **People**.

- **Say who each one is**, if it asks. The first question may be about you: whether older work on the board, signed with your
  name or address, is yours. Leave what you do not know.
- **Invite somebody**: write their name, press **Make a link**, and send it to that person and nobody else. It lets one person
  in, once, for 7 days. They need a Google or Microsoft account, and nothing installed.
- **Everyone has arrived**: press it when the whole team is there. You see it only after a move.

Whoever has Brigade needs no link. They say "Open our board" to their own session.

## When it says something else

| It says | What to do |
| --- | --- |
| the project lacks a migration | Your team is in a Supabase project that has to be updated first. Send the sentence to whoever set that project up, and do step 3 again afterwards. |
| only the member who created this team, or its owner, can move it | Go to the computer where the team was made. |
| the server asks for a creation token | Ask whoever runs the server for the file, and do step 3 again. |
| certificate verification failed | Ask whoever runs the server for its certificate's fingerprint, and give it to your session. |
| nobody can sign in at the team's server yet | Send the sentence to whoever runs the server. |
| this session has no Brigade Board | Type `/clear`, and say it again. |
| No team here knows this account yet | You signed in with another account than the first time, or without your own link. Do step 4 again. |

## More about each step

- [Move the team to a server](../members/move-the-team.md): what a move does, and how to undo it.
- [Turn on the Brigade Board](board.md): what the board is, and who can read it.
- [Say who is who on the board](../members/people.md).
- [Say who opens the board in a browser](../members/app.md): invitations, and how to let somebody in no more.
- [Open the board in a browser](../../team-member/use/board-in-a-browser.md): what is there, for each member.
