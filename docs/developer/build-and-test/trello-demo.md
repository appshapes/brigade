# Show the Trello sync

The sync with Trello (roadmap item 754) is shown in three minutes on [the development server](development-server.md): a made-up company's board of 60 cards at Trello, and a team at Brigade with nothing on it. Each showing begins with both anew, so nothing has to be put back.

## Before it

1. **The board at Trello.** `go run ./cmd/brigade-trello-demo --key-file <file> --token-file <file>` makes a new private board `Ferry app` and prints its link.
   - The key is an app's at Trello, and the token is of whoever shows it, made with that key and allowed to write. Each is a file outside the repository. Neither is ever put on a command line.
   - With a second and a third `--token-file`, of other people, the board has them as members, with work of their own and comments in their own names. With one, what belongs to the others is left out.
   - It makes a board and changes none that is there. Close the one from the last time yourself.
2. **The team at Brigade.** In a new, empty folder that is a git repository, `brigade team create` with the development server's address and its creation token's file ([Create a team](../../team-admin/create/README.md)), then `brigade board people open`, and sign in. The board starts with the lists every new one has.
3. **Trello, for the team.** On the page of what is in trial, turn on **Trello**. The board is brought in front of everybody, not before.
4. **A session of that team** in the same folder, for the step at 2:15.

## The three minutes

| | What is shown | What to do |
| --- | --- | --- |
| 0:00 | The Trello board, as everybody knows it, beside an empty Brigade Board | |
| 0:15 | Their board drawn as ours, with nothing written yet | On the page **Trello**: **Bring it from Trello**. At Trello, add the account that the app names to the board, and make the list that it names |
| 0:50 | The cards with their numbers, people and comments | **Bring it here** |
| 1:15 | What moves there moves here, with nobody touching the page | At Trello, move card 41 and comment on it |
| 1:35 | The way back, with a yes of its own | **Let them go to Trello…** on the page **Trello** |
| 1:50 | Both texts stand, and one press settles them on both sides | Change the description of card 38 on both sides within a few seconds, then choose |
| 2:15 | A session does work, and Trello follows | Tell the session "take 38, and say on it that you have begun". Then add "Say on the ticket when the money comes" with **On Ferry app too**: its card is there with the next number |
| 2:45 | It can be left again | **Let go of it…**, open and not pressed |

For whoever asks what happens without the network: take this computer off it, move a card at Trello from a phone, and bring it back. What was moved comes with the first answer.

Run it through twice before anybody watches, with a new board and a new team each time.
