//! Who somebody of another tool is here, put right after their board came (work item 769).
//!
//! What a card says of who is on it names the person whom they were taken for then. The team's people say whom they are taken for
//! now, so what is left to put right is the difference of the two, and nothing has to be kept of what the owner said.

use std::collections::BTreeMap;

use brigade_board::Board;
use brigade_board::change::Fields;
use brigade_board::elsewhere::{Elsewhere, LET_GO, Theirs};
use brigade_board::item::Item;
use brigade_board::people::People;
use brigade_board::time::Instant;
use brigade_board::write::{File, Refused};

use crate::arrive::write_as;
use crate::source::Tool;

/// Whether a work item is its assignee's because the card gave it to them, and not because somebody here did.
fn is_given_there(item: &Item, from: &Elsewhere, people: &People) -> bool {
    let given = from.given(people);
    let now = people.now(&item.assignee_id);
    let is_theirs = !given.is_empty() && now.map_or(&item.assignee_id, |now| &now.id) == &given;
    // Somebody here can have given it to the same person after the card did. Then it is by their word.
    is_theirs
        && item
            .ours
            .assignee
            .is_none_or(|ours| item.said.assignee_at.is_some_and(|there| ours < there))
}

/// How many work items go with somebody there, when the owner says that they are somebody else here. One is in it that has ended, too.
#[must_use]
pub fn goes_with(board: &Board, tool: Tool, member: &str) -> usize {
    let goes = |item: &&Item| {
        let from = item.elsewhere.as_ref();
        from.filter(|from| from.tool == tool.key && from.stands != LET_GO)
            .is_some_and(|from| {
                let first = from.people.iter().find(|one| !one.person_id.is_empty());
                first.is_some_and(|first| first.id == member) && is_given_there(item, from, &board.people)
            })
    };
    board.items().filter(goes).count()
}

/// Who somebody of another tool is here, by the tool's key and their id there: the id of a person.
pub type KnownAs = BTreeMap<(String, String), String>;

/// The changes that put right who is on the cards of a board there: one for each work item that names somebody who is somebody else by
/// now. It goes to the right one where the card had given it. One that takes no more changes is left as it is.
///
/// `known` is the server's own word and not the board's files', which every member can write.
///
/// # Errors
/// When a change is too large, which one that names as many people as the one before is not.
pub fn put_right(
    board: &Board,
    (tool, connection, board_there): (Tool, &str, &str),
    known: &KnownAs,
    at: Instant,
) -> Result<Vec<File>, Refused> {
    let mut files = Vec::new();
    for item in board.items() {
        let from = item.elsewhere.as_ref();
        let Some(from) = from
            .filter(|from| from.tool == tool.key && from.board_id == board_there && from.stands != LET_GO)
        else {
            continue;
        };
        let mut then = from.clone();
        let mut is_other = false;
        // Whoever did not come along with the card is nobody here, and the next look at it says who they are.
        for one in then.people.iter_mut().filter(|one| !one.person_id.is_empty()) {
            let is = known.get(&(tool.key.to_owned(), one.id.clone()));
            let is = is.and_then(|is| board.people.now(is));
            let was = board.people.now(&one.person_id);
            if let Some(is) = is
                && was.is_none_or(|was| was.id != is.id)
            {
                (one.person_id, one.name) = (is.id.clone(), is.name.clone());
                is_other = true;
            }
        }
        if !is_other {
            continue;
        }
        let to = then.given(&board.people);
        let goes = is_given_there(item, from, &board.people) && to != from.given(&board.people);
        let to = board.people.now(&to).filter(|_| goes);
        let set = Fields {
            assignee: to.map(|to| to.name.clone()),
            assignee_id: to.map(|to| to.id.clone()),
            elsewhere: Some(then),
            ..Fields::default()
        };
        let theirs = Theirs {
            tool: tool.key.to_owned(),
            old: true,
            ..Theirs::default()
        };
        let file = write_as(connection, ("", ""), at, ("put right", &from.id), |who| {
            who.change_there(item, 0, set, theirs)
        });
        match file {
            Err(Refused::Full) => {}
            file => files.push(file?),
        }
    }
    Ok(files)
}
