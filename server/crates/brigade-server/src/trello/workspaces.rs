//! The workspaces that the account is in, and the boards that it sees there without being on them.
//!
//! Trello tells of those only when it is asked for each workspace by itself. One that does not answer keeps what was seen of it
//! last, so no board seems to be gone for that.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use brigade_connect::trello::asks;
use brigade_connect::trello::way::{self, Readers, Seen, Workspace};
use brigade_core::connections::{Named, Whole};
use serde_json::{Value, json};
use tokio::time::Instant;

use super::calls::Trouble;
use super::looks::Pulse;
use super::{Added, Asking, Known, LOOKED_AT_ONCE, State, Trello};

/// How many of the workspaces that are asked for in one go are none that a team follows, where there are more than can be asked for:
/// whoever added the account to one waits for it on the page.
const OF_THE_OTHERS: usize = 2;

/// What a page is told of the boards there beside what the team's own record says.
#[derive(Clone, Default)]
pub struct ThereNow {
    /// Those on which the account can change nothing.
    pub only_reads: BTreeSet<String>,
    /// The address of each workspace that it is in, by its id.
    pub links: BTreeMap<String, String>,
    /// Those of which it is an admin, and need not be.
    pub admins: BTreeSet<String>,
    /// What the account is added by there.
    pub mail_address: String,
}

/// A workspace with its boards, as they were seen last.
pub(super) struct Place {
    pub is: Workspace,
    /// None before it answered.
    boards: Option<Vec<Seen>>,
    asked: Option<Instant>,
    /// The boards that [`Trello::later`] last answered with, and since when the account was in it then.
    said: Option<(String, Vec<Named>)>,
}

/// Of so many members those who are people: the account itself is one of them, and reads nothing for anybody there.
const fn people(members: usize) -> usize {
    members.saturating_sub(1)
}

fn named(board: &Seen) -> Named {
    Named {
        id: board.id.clone(),
        name: board.name.clone(),
        link: board.link.clone(),
    }
}

impl State {
    /// Takes in which boards the account is on, and which workspaces it is in.
    pub(super) fn take(&mut self, boards: Vec<Seen>, workspaces: Vec<Workspace>) {
        let mut had = std::mem::take(&mut self.workspaces);
        for is in workspaces {
            let (boards, asked, said) = had
                .remove(&is.id)
                .map(|had| (had.boards, had.asked, had.said))
                .unwrap_or_default();
            let place = Place {
                is,
                boards,
                asked,
                said,
            };
            self.workspaces.insert(place.is.id.clone(), place);
        }
        self.is_on = boards;
        self.seen = Some(Instant::now());
        self.see();
    }

    /// Takes in which boards there are in a workspace.
    fn take_of(&mut self, workspace: &str, boards: Vec<Seen>) {
        if let Some(place) = self.workspaces.get_mut(workspace) {
            place.boards = Some(boards);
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
                .flatten()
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

    /// The workspaces to ask for now: first those with a board that a team follows, and of these and of the others those that were never
    /// asked for, and then those that were longest ago.
    fn due(&mut self) -> Vec<String> {
        let followed = std::mem::take(&mut self.followed);
        let mut all: Vec<_> = self.workspaces.iter_mut().collect();
        all.sort_by_key(|(_, place)| place.asked);
        let is_followed = |(_, place): &(&String, &mut Place)| {
            let mut boards = place.boards.iter().flatten();
            boards.any(|board| followed.contains(&board.id))
        };
        let (ours, others): (Vec<_>, Vec<_>) = all.into_iter().partition(is_followed);
        let of_ours = LOOKED_AT_ONCE - others.len().min(OF_THE_OTHERS);
        let of_ours = ours.len().min(of_ours);
        let now = { ours.into_iter().take(of_ours) }.chain(others.into_iter().take(LOOKED_AT_ONCE - of_ours));
        let due = now.map(|(id, place)| {
            place.asked = Some(Instant::now());
            id.clone()
        });
        let due = due.collect();
        self.followed = followed;
        due
    }

    /// Which boards teams follow, as the server goes to look at them.
    pub(super) fn follows(&mut self, boards: &BTreeSet<String>) {
        self.followed.clone_from(boards);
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
        let is_open = board.readers != Readers::Nobody;
        let is_theirs = is_open && self.is_followed(id, of)
            || shown.any(|one| is_open || board.members.contains(&one.who));
        let is_nobodys = || is_open && self.is_nobodys(&board.id) && self.is_nobodys(id);
        (self.was_added(id) && (is_theirs || of.is_alone && is_nobodys())).then_some(place)
    }

    /// The open boards of a workspace that is the team's, as it sees them now; none where it is not.
    fn boards_for(&self, workspace: &str, of: Asking<'_>) -> Option<Vec<Named>> {
        let its = { self.boards.iter() }.filter(|board| board.workspace == workspace);
        let all: Vec<&Seen> = its.filter(|board| self.may_see(board, of)).collect();
        all.iter().find(|board| self.workspace_of(board, of).is_some())?;
        Some(all.into_iter().map(named).collect())
    }

    /// A workspace, as the owner's pages are told of it.
    pub(super) fn says_of(&self, place: &Place) -> Value {
        let is = &place.is;
        let mut one = json!({"id": is.id, "name": is.name, "link": is.link, "members": people(is.members)});
        if self.need_not_be_admin(is) {
            one["is_admin"] = json!(true);
        }
        one
    }

    /// Whether the account is an admin of a workspace, and somebody else who looks after it can make it an ordinary member. On a free
    /// one nobody can.
    fn need_not_be_admin(&self, is: &Workspace) -> bool {
        let own = self.own.as_ref();
        own.is_some_and(|own| is.admins.contains(&own.id)) && is.admins.len() > 1 && !is.is_free
    }

    /// Of the boards that the team follows: who can read each of them there, and whether the account only reads it.
    pub(super) fn here(&self, of: Asking<'_>) -> Vec<Value> {
        let all = of.follows.map(|follows| follows.boards);
        let its = { self.boards.iter() }.filter(|board| all.is_some_and(|all| all.contains(&board.id)));
        its.map(|board| {
            let place = self.workspaces.get(&board.workspace);
            let mut one = json!({"id": board.id, "readers": match (board.readers, place) {
                (Readers::Anybody, _) => json!("anybody"),
                (Readers::Workspace, Some(place)) => json!({"workspace": people(place.is.members)}),
                (Readers::Workspace, None) => json!("workspace"),
                (Readers::Nobody, _) => json!({"board": people(board.members.len())}),
            }});
            if !board.can_change {
                one["only_reads"] = json!(true);
            }
            one
        })
        .collect()
    }

    /// Whether the team follows that workspace as a whole, and the account is in it since: whose it is was shown when an owner
    /// brought it.
    fn is_followed(&self, id: &str, of: Asking<'_>) -> bool {
        let since = self.known.get(id).map(|known| super::since(&known.added));
        let whole = of.follows.and_then(|follows| follows.whole);
        whole.is_some_and(|(workspace, added)| workspace == id && since.is_some_and(|since| since == added))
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
    /// A workspace that is the team's, with its open boards: none where it is not, and where Trello did not say which there are.
    #[must_use]
    pub fn followed_whole(&self, workspace: &str, of: Asking<'_>) -> Option<Whole> {
        let state = self.state();
        Some(Whole {
            boards: state.boards_for(workspace, of)?,
            added: super::since(&state.known.get(workspace)?.added),
        })
    }

    /// The boards of a workspace that an owner can still bring, by their ids, and what is said of it: none where it is not the team's,
    /// or where each of them is here.
    pub async fn to_bring(
        self: &Arc<Self>,
        workspace: &str,
        of: Asking<'_>,
        most: Duration,
    ) -> Option<(Vec<String>, Value)> {
        self.knows_now(of, most).await;
        let state = self.state();
        let here = of.follows.map(|follows| follows.boards);
        let all = state.boards_for(workspace, of)?.into_iter().map(|board| board.id);
        let all: Vec<String> = all
            .filter(|id| here.is_none_or(|here| !here.contains(id)))
            .collect();
        let place = state.workspaces.get(workspace)?;
        (!all.is_empty()).then(|| (all, state.says_of(place)))
    }

    #[must_use]
    pub fn there_now(&self) -> ThereNow {
        let state = self.state();
        let only_reads = state.boards.iter().filter(|board| !board.can_change);
        let links = state.workspaces.iter();
        ThereNow {
            only_reads: only_reads.map(|board| board.id.clone()).collect(),
            links: links
                .map(|(id, place)| (id.clone(), place.is.link.clone()))
                .collect(),
            admins: { state.workspaces.iter() }
                .filter(|(_, place)| state.need_not_be_admin(&place.is))
                .map(|(id, _)| id.clone())
                .collect(),
            mail_address: self.mail_address.clone(),
        }
    }

    /// The open boards that everybody in a workspace can see, as it said last: none where it has not said, or where the account is
    /// not in it since `added`. How the account came into it is asked only when the boards are others than at the last time.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn later(&self, workspace: &str, added: &str) -> Result<Option<Vec<Named>>, Trouble> {
        let boards = {
            let state = self.state();
            let place = state.workspaces.get(workspace);
            let Some(place) = place.filter(|place| place.boards.is_some()) else {
                return Ok(None);
            };
            let its = { state.boards.iter() }.filter(|board| {
                board.workspace == workspace && !board.is_own && board.readers != Readers::Nobody
            });
            let boards: Vec<Named> = its.map(named).collect();
            let is_said = |(since, all): &(String, Vec<Named>)| since == added && *all == boards;
            if place.said.as_ref().is_some_and(is_said) {
                return Ok(Some(boards));
            }
            boards
        };
        let asked = async {
            let account = self.own().await?.id;
            self.added_to(workspace, &account).await
        };
        match asked.await {
            Ok(way) if super::since(&way) == added => {
                if let Some(place) = self.state().workspaces.get_mut(workspace) {
                    place.said = Some((added.to_owned(), boards.clone()));
                }
                Ok(Some(boards))
            }
            Ok(_) | Err(Trouble::Gone) => Ok(None),
            Err(trouble) => {
                self.say(trouble);
                Err(trouble)
            }
        }
    }

    /// Asks how the account came into the workspace that the team follows as a whole, where that is not known.
    pub(super) async fn knows_whole(&self, of: Asking<'_>) {
        let Some((workspace, _)) = of.follows.and_then(|follows| follows.whole) else {
            return;
        };
        let is_known = |state: &State| {
            let known = state.known.get(workspace);
            known.is_some_and(|known| Instant::now() < known.at + super::FRESH)
        };
        if is_known(&self.state()) {
            return;
        }
        let added = async {
            let account = self.own().await?.id;
            self.added_to(workspace, &account).await
        };
        match added.await {
            Ok(added) => self.state().learn(workspace, added, Instant::now()),
            Err(Trouble::Gone) => {}
            Err(trouble) => self.say(trouble),
        }
    }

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

    /// Since when the account stands on a board that a team follows since `added`: since somebody added it to the board itself where they
    /// did, so that whoever takes it off there ends what goes there by that team's yes, also where its workspace shows it the board still.
    /// None where it lost the board between.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn stands(&self, board: &str, added: &str) -> Result<Option<String>, Trouble> {
        let account = self.own().await?.id;
        if !self.is_on_since(board, &account, added).await? {
            return Ok(None);
        }
        let seen = self.sees(board, &account).await?;
        Ok(Some(super::since(&self.came_to(&seen, &account).await?)))
    }

    /// Since when the account is in a workspace, where the whole of it is this team's by what somebody showed. It is asked for: what was
    /// known can be from before the account was taken out and added again.
    ///
    /// # Errors
    /// Why Trello did not say.
    pub async fn whole_since(
        &self,
        workspace: &str,
        board: &str,
        of: Asking<'_>,
    ) -> Result<Option<String>, Trouble> {
        let account = self.own().await?.id;
        if !self.is_in(workspace, &account).await? {
            return Ok(None);
        }
        let added = self.added_to(workspace, &account).await?;
        let since = super::since(&added);
        let mut state = self.state();
        state.learn(workspace, added, Instant::now());
        let place = state
            .board(board, of)
            .and_then(|board| state.workspace_of(board, of));
        Ok(place.filter(|place| place.is.id == workspace).map(|_| since))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The account can be in any number of workspaces: those with a board that a team follows are asked for first, and the others in turn.
    #[test]
    fn the_workspaces_that_teams_follow_are_asked_for_first() {
        let workspace = |nth: usize| Workspace {
            id: format!("w{nth:02}"),
            name: String::new(),
            link: String::new(),
            admins: BTreeSet::new(),
            members: 2,
            is_free: false,
        };
        let mut state = State::default();
        state.take(Vec::new(), (0..30).map(workspace).collect());
        let board = |nth: usize| Seen {
            id: format!("b{nth:02}"),
            name: String::new(),
            link: String::new(),
            workspace: format!("w{nth:02}"),
            workspace_name: String::new(),
            is_own: false,
            lists: Vec::new(),
            is_closed: false,
            is_on: false,
            can_change: true,
            members: BTreeSet::new(),
            readers: Readers::Workspace,
            as_it_is: String::new(),
        };
        (0..30).for_each(|nth| state.take_of(&format!("w{nth:02}"), vec![board(nth)]));
        let times = |state: &mut State, rounds: usize| {
            let mut all = BTreeMap::<String, usize>::new();
            for _ in 0..rounds {
                let due = state.due();
                assert_eq!(due.len(), LOOKED_AT_ONCE);
                due.into_iter().for_each(|id| *all.entry(id).or_default() += 1);
            }
            all
        };
        state.follows(&["b28".to_owned(), "b29".to_owned()].into());
        let all = times(&mut state, 4);
        assert_eq!((all["w28"], all["w29"], all.len()), (4, 4, 30), "{all:?}");
        // Where more are followed than can be asked for, nobody else waits for ever.
        state.follows(&(0..20).map(|nth| format!("b{nth:02}")).collect());
        let all = times(&mut state, 5);
        assert!(
            (0..30).all(|nth| all.contains_key(&format!("w{nth:02}"))),
            "{all:?}"
        );
    }
}
