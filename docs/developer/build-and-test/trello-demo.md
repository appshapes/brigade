# Show the Trello sync

The sync with Trello (roadmap item 754) is shown in three minutes on [the development server](development-server.md): the made-up company's board `Ferry app` at Trello, and a team at Brigade with nothing on it.

## Before it

1. **The board at Trello.** It has 22 open cards and some that are archived, and the server's account and one person are on it. Put it back as the story begins, before each showing: `go run ./cmd/brigade-trello-demo --board <its short id> --key-file <file> --token-file <file>`.
   - The key and the token are the development server's own, each a file outside the repository. No person's token is needed, and neither is ever put on a command line.
   - Lists, order, titles, texts, labels and dates are the story's again, and that person is on the cards 38, 41 and 45 and on no other. The command finds them among the board's members and prints no name. A card that the last showing made is archived, and the comments that the server wrote are taken off. A person's comment stays: the command names one that the story has not, and whoever wrote it deletes it. It counts those that the story has and the board has not: that person writes them, word for word as in `cmd/brigade-trello-demo/ferry-app.json`.
   - So each showing leaves one more comment of that person's on card 41, and only they can delete it.
   - Let go of the board in the team of the last showing first. Otherwise what is put back comes there as news.
   - It changes nothing on a board that is not the story's.
   - It makes no card, so it can run while the server does. Never make one by hand with the server's account either: the server would take it for its own ([ADR 0138](../../decisions/0138-put-work-made-here-on-trello-by-a-second-yes-or-one-by-one.md)).
2. **The team at Brigade.** In a new, empty folder that is a git repository, `brigade team create` with the development server's address and its creation token's file ([Create a team](../../team-admin/create/README.md)), then `brigade board people open`, and sign in. The board starts with the lists every new one has.
3. **Trello, for the team.** On the page of what is in trial, turn on **Trello**. The board is brought in front of everybody, not before.
4. **A session of that team** in the same folder, for the step at 2:15.

## The three minutes

| | What is shown | What to do |
| --- | --- | --- |
| 0:00 | The Trello board, as everybody knows it, beside an empty Brigade Board | |
| 0:15 | Their board drawn as ours, with nothing written yet | On **Home**: **Bring it from Trello**. The account that the app names is on the board already. At Trello, make the list that it names |
| 0:50 | The cards with their numbers, people and comments | Under **Who is who**, say that you are the person at Trello, then **Bring it here** |
| 1:15 | What moves there moves here, with nobody touching the page | At Trello, move card 41 and comment on it |
| 1:35 | The way back, with a yes of its own | **Let them go to Trello…** on the page **Trello** |
| 1:50 | Both texts stand, and one press settles them on both sides | Begin to write in the description of 38 here and change it at Trello meanwhile. The page says so; send yours, and press **Use mine** |
| 2:15 | A session does work, and Trello follows | Tell the session "take 38, and say on it that you have begun". Then add "Say on the ticket when the money comes" with **On Ferry app too**: its card is there with the next number |
| 2:45 | It can be left again | **Let go of it…**, open and not pressed |

For whoever asks what happens without the network: take this computer off it, move a card at Trello from a phone, and bring it back. What was moved comes with the first answer.

Run it through twice before anybody watches, with the board put back and a new team each time.
