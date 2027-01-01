//! The workspaces that the account is in, and the boards that it sees there without being on them.
//!
//! Trello tells of those only when it is asked for each workspace by itself. One that does not answer keeps what was seen of it
//! last, so no board seems to be gone for that.

use std::collections::BTreeMap;

use brigade_connect::trello::asks;
use brigade_connect::trello::way::{self, Readers, Seen, Workspace};
use tokio::time::Instant;

use super::calls::Trouble;
use super::looks::Pulse;
use super::{Added, Asking, Known, LOOKED_AT_ONCE, State, Trello};

/// A workspace with its boards, as they were seen last.
pub(super) struct Place {
    pub is: Workspace,
    boards: Vec<Seen>,
    asked: Option<Instant>,
}

impl State {
    /// Takes in which boards the account is on, and which workspaces it is in.
    pub(super) fn take(&mut self, boards: Vec<Seen>, workspaces: Vec<Workspace>) {
        let mut had = std::mem::take(&mut self.workspaces);
        for is in workspaces {
            let (boards, asked) = had
                .remove(&is.id)
                .map(|had| (had.boards, had.asked))
                .unwrap_or_default();
            self.workspaces.insert(is.id.clone(), Place { is, boards, asked });
        }
        self.is_on = boards;
        self.seen = Some(Instant::now());
        self.see();
    }

    /// Takes in which boards there are in a workspace.
    fn take_of(&mut self, workspace: &str, boards: Vec<Seen>) {
        if let Some(place) = self.workspaces.get_mut(workspace) {
            place.boards = boards;
        }
        self.see();
    }

    /// Puts together what the account sees: what it is on, and what else there is in its workspaces.
    fn see(&mut self) {
        let mut all: BTreeMap<&str, &Seen> = BTreeMap::new();
        for (id, place) in &self.workspaces {
            // One that it was taken off a moment ago, or that went to another workspace, is there no more.
            let there = place
                .boards
                .iter()
                .filter(|board| board.workspace == *id && board.readers != Readers::Nobody);
            all.extend(there.map(|board| (board.id.as_str(), board)));
        }
        all.extend(self.is_on.iter().map(|board| (board.id.as_str(), board)));
        self.pulses = all
            .iter()
            .map(|(id, board)| ((*id).to_owned(), Pulse::of(board)))
            .collect();
        self.boards = all
            .into_values()
            .filter(|board| !board.is_closed)
            .cloned()
            .collect();
        // One that the account was taken off is nobody's when it comes back. One that is closed is on the list still.
        let (boards, workspaces) = (&self.pulses, &self.workspaces);
        let is_there = |id: &String| boards.contains_key(id) || workspaces.contains_key(id);
        self.shown.retain(|id, _| is_there(id));
        self.known.retain(|id, _| is_there(id));
        self.tried.retain(|id, _| is_there(id));
    }

    /// The workspaces to ask for now: those that were never asked for, and then those that were longest ago.
    fn due(&mut self) -> Vec<String> {
        let mut all: Vec<_> = self.workspaces.iter_mut().collect();
        all.sort_by_key(|(_, place)| place.asked);
        let now = all.into_iter().take(LOOKED_AT_ONCE);
        now.map(|(id, place)| {
            place.asked = Some(Instant::now());
            id.clone()
        })
        .collect()
    }

    /// The board of that id, where this team may know of it.
    pub(super) fn board(&self, id: &str, of: Asking<'_>) -> Option<&Seen> {
        let board = self.boards.iter().find(|board| board.id == id)?;
        self.may_see(board, of).then_some(board)
    }

    pub(super) fn may_see(&self, board: &Seen, of: Asking<'_>) -> bool {
        !board.is_own && (self.is_by_itself(board, of) || self.workspace_of(board, of).is_some())
    }

    /// Whether the board is this team's for what somebody did on the board: they added the account to it, and showed whose it is
    /// where that is to be shown.
    fn is_by_itself(&self, board: &Seen, of: Asking<'_>) -> bool {
        let is_nobodys = || self.is_nobodys(&board.id) && self.is_nobodys(&board.workspace);
        self.was_added(&board.id)
            && (self.is_shown(&board.id, of.team_ref) || of.is_alone && board.is_on && is_nobodys())
    }

    /// The workspace whose board it is for this team, where the whole workspace is the team's. A private board is among its boards
    /// only for whoever is on it too.
    pub(super) fn workspace_of(&self, board: &Seen, of: Asking<'_>) -> Option<&Place> {
        let place = self.workspaces.get(&board.workspace)?;
        let id = &board.workspace;
        let shown = self.shown.get(id).into_iter().flatten();
        let mut shown = shown.filter(|one| one.team_ref == of.team_ref);
        let is_theirs = shown.any(|one| board.readers != Readers::Nobody || board.members.contains(&one.who));
        let is_nobodys =
            || board.readers != Readers::Nobody && self.is_nobodys(&board.id) && self.is_nobodys(id);
        (self.was_added(id) && (is_theirs || of.is_alone && is_nobodys())).then_some(place)
    }

    /// Whether somebody else added the account to this board or workspace, as far as Trello says.
    fn was_added(&self, id: &str) -> bool {
        matches!(
            self.known.get(id),
            Some(Known {
                added: Added::By(..) | Added::Unknown,
                ..
            })
        )
    }

    /// Whether no team showed it to be its own. One that another team did is not this one's, also when that team was taken off the
    /// server.
    fn is_nobodys(&self, id: &str) -> bool {
        self.shown.get(id).is_none_or(Vec::is_empty)
    }

    fn is_shown(&self, id: &str, team_ref: &str) -> bool {
        let shown = self.shown.get(id);
        shown.is_some_and(|all| all.iter().any(|one| one.team_ref == team_ref))
    }
}

impl Trello {
    /// Asks for the boards of the account, and takes in what there is.
    pub(super) async fn ask_for_boards(&self) -> Result<(), Trouble> {
        let account = self.own().await?.id;
        let of = account.clone();
        let (boards, workspaces) = self
            .calls
            .read(&asks::boards(), move |text| way::boards(text, &of))
            .await?;
        let due = {
            let mut state = self.state();
            state.take(boards, workspaces);
            state.due()
        };
        for workspace in due {
            let of = account.clone();
            let asked = asks::boards_of(&workspace);
            match self
                .calls
                .read(&asked, move |text| way::boards_of(text, &of))
                .await
            {
                Ok(boards) => self.state().take_of(&workspace, boards),
                // The account was taken out of it between the two questions: the next ones say so.
                Err(Trouble::Gone) => {}
                Err(of_all) if of_all.is_of_all() => return Err(of_all),
                Err(of_one) => self.say(of_one),
            }
        }
        Ok(())
    }

    /// A board as it is now, where the account sees it: as one of those on it, or because it is in a workspace whose boards
    /// everybody there can see.
    ///
    /// # Errors
    /// [`Trouble::Gone`] where it does not, also of one that Trello shows it because anybody can read it or because it looks after
    /// the workspace, and what else became of the question.
    pub(super) async fn sees(&self, board: &str, account: &str) -> Result<Seen, Trouble> {
        let us = account.to_owned();
        let asked = asks::one(board);
        let seen = self.calls.read(&asked, move |text| way::one(text, &us)).await?;
        let seen = seen.ok_or(Trouble::Gone)?;
        if !seen.is_on && !self.is_in(&seen.workspace, account).await? {
            return Err(Trouble::Gone);
        }
        Ok(seen)
    }

    /// Whether the account is in a workspace, by the workspace's own word.
    async fn is_in(&self, workspace: &str, account: &str) -> Result<bool, Trouble> {
        if workspace.is_empty() {
            return Ok(false);
        }
        let us = account.to_owned();
        let is_in = move |text: &str| way::is_on(text, &us);
        match self.calls.read(&asks::members_of(workspace), is_in).await {
            Err(Trouble::Gone) => Ok(false),
            is_in => is_in,
        }
    }

    /// How the account came to a board: onto it, or else into its workspace.
    pub(super) async fn came_to(&self, seen: &Seen, account: &str) -> Result<Added, Trouble> {
        match seen.is_on {
            true => self.added(&seen.id, account).await,
            false => self.added_to(&seen.workspace, account).await,
        }
    }

    pub(super) async fn added(&self, board: &str, account: &str) -> Result<Added, Trouble> {
        self.who_added(&asks::adding(board), account).await
    }

    pub(super) async fn added_to(&self, workspace: &str, account: &str) -> Result<Added, Trouble> {
        self.who_added(&asks::adding_to_workspace(workspace), account)
            .await
    }

    async fn who_added(&self, asked: &str, account: &str) -> Result<Added, Trouble> {
        let account = account.to_owned();
        let added = self.calls.read(asked, move |text| way::added(text, &account));
        added.await
    }

    /// Whether the account sees a board still since `added`, and did not lose it between. Somebody may have added it to a board of its
    /// workspace since, as one does to let it change things there.
    ///
    /// # Errors
    /// [`Trouble::Gone`] when it does not see it, and what else became of the question.
    pub(super) async fn is_on_since(&self, board: &str, account: &str, added: &str) -> Result<bool, Trouble> {
        let seen = self.sees(board, account).await?;
        if super::since(&self.came_to(&seen, account).await?) == added {
            return Ok(true);
        }
        let may_be_of_all = seen.is_on && seen.readers != Readers::Nobody;
        Ok(may_be_of_all
            && self.is_in(&seen.workspace, account).await?
            && super::since(&self.added_to(&seen.workspace, account).await?) == added)
    }

    /// Whether the account sees a board, by the board's own word.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn is_on(&self, board: &str) -> Result<bool, Trouble> {
        let account = self.own().await?.id;
        match self.sees(board, &account).await {
            Ok(_) => Ok(true),
            Err(Trouble::Gone) => Ok(false),
            Err(trouble) => Err(trouble),
        }
    }
}
