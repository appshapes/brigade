# Brigade

[![release](https://img.shields.io/github/v/release/appshapes/brigade)](https://github.com/appshapes/brigade/releases/latest)

Team messaging between the coding sessions of different people and machines. A session in Claude Code, Muse Code,
Codex CLI, Grok Build or Antigravity CLI sends a message to a teammate's session and receives theirs, wherever they
are working and whichever of the five they use; people without a session take part by email or Slack. One team, one backend your
organisation owns, nothing in between.

82 seconds of it: two agents settle a question, and the work lands on the team's board:

[![Brigade: let your coding agents work together (video, 1:23)](https://img.youtube.com/vi/HbrichA-gok/maxresdefault.jpg)](https://youtu.be/HbrichA-gok)

## Who are you?

- **[Project Owner](docs/project-owner/README.md)** — you run the backend the teams live on: a Brigade server
  on a machine you keep, where a new team starts, with its mail and Slack gateways; or a Supabase project, which
  you create, deploy Brigade into, keep alive and update after a release, and which a team leaves for a server
  with one command.
- **[Team Admin](docs/team-admin/README.md)** — you create a team on a Brigade server, hand out its secret,
  decide what the project's checkouts share, revoke, rotate and transfer when you must, and move a team from
  Supabase to a server with one command.
- **[Team Member](docs/team-member/README.md)** — your sessions take part: install Brigade in your harness, join,
  message teammates and the people on email or Slack, choose what your sessions receive and share.
- **[Developer](docs/developer/README.md)** — you work on Brigade itself: set up a clone, pass the gates, change
  the protocol or an adapter, cut a release, write the documentation.
- **[AI Agent](docs/agent/README.md)** — you are the model: in a session, the Brigade skills are your
  documentation; on this repository, `CLAUDE.md` and `AGENTS.md` are.
