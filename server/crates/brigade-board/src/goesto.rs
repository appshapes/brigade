//! What somebody here says of whether a work item that was made here is to have a card on a board in another tool (work item 762), as
//! `goesto.go` has it. It moves nothing by itself: the server makes the card, and only on a board that an owner of the team said yes to.

use serde::{Deserialize, Serialize};

use crate::elsewhere::{MAX_NAME, valid_elsewhere_id};
use crate::json::{Malformed, Members};
use crate::text::{cut, line};

/// The board, by its id there and the name it had when it was said. One with neither says that the item stays here alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GoesTo {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub board: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub board_id: String,
}

impl GoesTo {
    #[must_use]
    pub fn is_only_here(&self) -> bool {
        self.board_id.is_empty()
    }

    pub(crate) fn read(members: &Members<'_>, name: &str) -> Result<Option<Self>, Malformed> {
        let Some(members) = members.get::<Members<'_>>(name)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            board: members.text("board")?,
            board_id: members.text("board_id")?,
        }))
    }

    /// What can be used of it: nothing of one that names a board without an id that can be one, which must not read as the word to
    /// stay here.
    pub(crate) fn clean(mut self) -> Option<Self> {
        if self == Self::default() {
            return Some(self);
        }
        self.board = cut(line(&self.board), MAX_NAME);
        valid_elsewhere_id(&self.board_id).then_some(self)
    }

    /// What the history says of it.
    pub(crate) fn said(&self) -> String {
        match (self.is_only_here(), self.board.as_str()) {
            (true, _) => "said that it stays here alone".to_owned(),
            (false, "") => "put it on a board elsewhere too".to_owned(),
            (false, board) => format!("put it on the board {board} too"),
        }
    }
}
