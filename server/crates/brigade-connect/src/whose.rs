//! A card has one work item. This holds it for everything that the server writes on a team's board, whoever made it and whichever switch is
//! on: what gives a card to a work item while another one has it, or while it was made for another one, is not written.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::Change;
use brigade_board::write::File;

use crate::source::Tool;

/// The work items that have a card once these files are written, of those that are asked after (`of`). `made_for` are the cards that were made
/// for a work item which does not know that yet, by their ids.
///
/// # Errors
/// When a card would have two work items, or one that it was not made for: nothing of it may be written then.
pub fn one_each(
    board: &Board,
    tool: Tool,
    files: &[File],
    made_for: &BTreeMap<String, String>,
    of: &BTreeSet<String>,
) -> Result<BTreeSet<String>, TwoOfOne> {
    let given = files.iter().filter_map(|file| gives(file, tool));
    let given: Vec<(String, String)> = given.collect();
    let had = |item: &str| {
        let from = board.item(item).and_then(|item| item.elsewhere.as_ref());
        from.filter(|from| from.tool == tool.key)
    };
    // One that has its card already is only told of it.
    let is_new = |(item, card): &&(String, String)| had(item).is_none_or(|from| from.id != *card);
    if given.iter().any(|one| is_new(&one)) {
        let mut whose: BTreeMap<&str, &str> = BTreeMap::new();
        for item in board.items() {
            if let Some(from) = had(&item.id) {
                whose.insert(&from.id, &item.id);
            }
        }
        for (item, card) in given.iter().filter(is_new) {
            let is_others = |whose: &str| whose != item;
            if whose.insert(card, item).is_some_and(is_others)
                || made_for.get(card).is_some_and(|whose| is_others(whose))
            {
                return Err(TwoOfOne);
            }
        }
    }
    let given: BTreeSet<&str> = given.iter().map(|(item, _)| item.as_str()).collect();
    let has_one = |item: &&String| given.contains(item.as_str()) || had(item).is_some();
    Ok(of.iter().filter(has_one).cloned().collect())
}

/// A card would have had two work items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwoOfOne;

/// The work item that a file gives a card to, with the card's id.
fn gives(file: &File, tool: Tool) -> Option<(String, String)> {
    const NAMES_IT: &[u8] = b"\"elsewhere\"";
    // Most of a board that comes are comments.
    if !file.bytes.windows(NAMES_IT.len()).any(|some| some == NAMES_IT) {
        return None;
    }
    let (item, name) = file.path.strip_prefix("items/")?.split_once('/')?;
    let change = Change::read(item, name, &file.bytes)?;
    let from = change.set?.elsewhere?;
    (from.tool == tool.key).then(|| (item.to_owned(), from.id))
}
