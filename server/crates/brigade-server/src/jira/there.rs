//! Jira as the follower asks it. It has no history and calls nobody. What goes there are the title, the description, who has
//! it, its tags, its list and place, how it ended, comments and new work; never a file.
//!
//! **What is known of a space** is in memory: the row of each of its issues, without a title but for the few that wait because of a copy here. So a minute in which something was changed asks for
//! that alone. What no search shows is found by the rows of all: an issue that was deleted or moved away, and a link.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::apart::apart;
use brigade_connect::arrive::labels_of;
use brigade_connect::back::Goes;
use brigade_connect::copies::{Issue, Those};
use brigade_connect::jira::asks::{self, Id, MOST_ISSUES, MOST_SPACES};
use brigade_connect::jira::writes::{self, Asks};
use brigade_connect::jira::{JIRA, Kept};
use brigade_connect::made::{Made, Told};
use brigade_connect::source::{Attached, Label, Row, Smaller, Source, SourceBoard, Tool};
use brigade_connect::tells::Write;
use brigade_connect::trello::{Hung, Left};
use brigade_core::connections::{Cut, Named};
use brigade_core::hash::sha256_hex_of;
use brigade_core::people::instant;
use ring::rand::{SecureRandom, SystemRandom};
use tokio::time::Instant;

use super::{Jira, reading, settled};
use crate::app::filed::Going;
use crate::engine::AtWork;
use crate::note::now;
use crate::outbound::Takes;
use crate::tool::{Alone, NotDone, There};
use crate::trello::Trouble;
use crate::trello::looks::{Bar, Look, Pulse, What};

/// How often the rows of all issues are read, and how many of them in that time for all spaces together: a quarter of what Jira allows a
/// program, which counts each.
const ROWS_EVERY: Duration = Duration::from_secs(60 * 60);
const ROWS_AT_MOST: usize = 16_000;

/// How often a space is read whole, for what neither the search nor the rows show: the name of an epic that is a tag.
const WHOLE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// How long after a change it is asked once more: Jira's search can be later than its word that something was changed.
const ONCE_MORE: Duration = Duration::from_secs(3 * 60);

/// How many pages of what the account made are looked through for one issue, of 100 each.
const MOST_PAGES: usize = 20;

/// One space, for one team.
#[derive(Default)]
struct Its {
    /// None while somebody looks at it, and before the first time.
    kept: Option<Kept>,
    /// How many issues it has.
    total: usize,
    has_versions: bool,
    /// When it was read whole.
    whole: Option<Instant>,
    /// Whether somebody asked since for what was changed alone, and so has all that was read then. Else it can be lost: what goes wrong after it
    /// has the one who asked begin anew.
    is_taken: bool,
    /// When the rows of all its issues were read, how often that was, and how often as it was said last.
    rows: Option<Instant>,
    nth: u64,
    said: u64,
}

impl Its {
    /// `misses`: one of its issues is missing, and only the rows say which.
    fn is_due(&self, least: Duration, misses: bool) -> bool {
        let every = if misses { least } else { least.max(ROWS_EVERY) };
        self.rows.is_none_or(|at| at.elapsed() >= every)
    }
}

/// A space as the one question for all of them had it last.
#[derive(Default)]
struct Beats {
    as_it_is: String,
    since: Option<Instant>,
    /// Its versions, where a team has those as its releases.
    versions: u64,
}

/// What is known of the spaces that are followed.
#[derive(Default)]
pub(super) struct Spaces {
    /// By the team and the space.
    its: HashMap<(String, Id), Its>,
    beats: HashMap<Id, Beats>,
}

impl Spaces {
    /// The same in hours, as somebody is told.
    pub fn again_hours(&self) -> u64 {
        self.least()
            .max(ROWS_EVERY)
            .as_secs()
            .div_ceil(ROWS_EVERY.as_secs())
    }

    /// How long there is between two readings of all rows at least, so that all spaces together stay within what is theirs.
    fn least(&self) -> Duration {
        let all: usize = self.its.values().map(|its| its.total).sum();
        ROWS_EVERY.mul_f64(all as f64 / ROWS_AT_MOST as f64)
    }
}

#[cfg(test)]
impl Spaces {
    /// Moves what is known into the past, as if time had gone by.
    pub fn goes_by(&mut self, time: Duration) {
        let its = self.its.values_mut();
        let read = its.flat_map(|its| its.rows.iter_mut().chain(&mut its.whole));
        let since = self.beats.values_mut().filter_map(|beats| beats.since.as_mut());
        for at in read.chain(since) {
            *at = at.checked_sub(time).unwrap();
        }
    }
}

/// Where each open issue stands.
fn rows(space: &SourceBoard) -> BTreeMap<String, Row> {
    let read = space.cards.iter().map(|card| Row {
        id: card.id.clone(),
        list: card.list.clone(),
        order: card.order,
        rank: card.rank.clone(),
        active: card.active.clone(),
        stands_since: card.stands_since,
    });
    let all = read.chain(space.others.iter().cloned());
    all.map(|row| (row.id.clone(), row)).collect()
}

impl Jira {
    pub(super) fn spaces(&self) -> MutexGuard<'_, Spaces> {
        self.spaces.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the account can open a space, and its site is the one that it was brought from.
    async fn opens(&self, space: Id) -> Result<bool, Trouble> {
        Ok(self
            .calls
            .read(&asks::space(space), asks::of_space)
            .await?
            .1
            .is_some())
    }

    /// Those of these spaces that the account can open.
    async fn open_ones(&self, spaces: &BTreeSet<Id>) -> Result<Vec<asks::Beat>, Trouble> {
        let mut open = Vec::new();
        for some in Vec::from_iter(spaces.iter().copied()).chunks(MOST_SPACES) {
            open.extend(self.calls.read(&asks::spaces(some), asks::of_spaces).await?.1);
        }
        Ok(open)
    }

    async fn beats(&self, spaces: &BTreeSet<Id>) -> Result<BTreeMap<String, Pulse>, Trouble> {
        let site = self.calls.id_of_site().await?;
        let beats = self.open_ones(spaces).await?;
        // To bring a version out moves no time of the space.
        let has_versions: BTreeSet<Id> = {
            let all = self.spaces();
            let with = all.its.iter().filter(|(_, its)| its.has_versions);
            with.map(|((_, space), _)| *space).collect()
        };
        for beat in beats.iter().filter(|beat| has_versions.contains(&beat.id)) {
            match reading::versions(&self.calls, beat.id).await {
                Ok(text) => {
                    let mut hasher = DefaultHasher::new();
                    text.hash(&mut hasher);
                    self.spaces().beats.entry(beat.id).or_default().versions = hasher.finish();
                }
                // The next minute asks again, and the other spaces do not wait for it.
                Err(trouble) => self.say(trouble),
            }
        }
        let mut all = self.spaces();
        let least = all.least();
        let Spaces { its, beats: known } = &mut *all;
        let pulses = beats.into_iter().map(|beat| {
            let mut nth = 0;
            for its in { its.iter_mut() }.filter(|((_, space), _)| *space == beat.id) {
                let misses = its.1.kept.as_ref().is_some_and(Kept::misses);
                its.1.said = its.1.nth + u64::from(its.1.is_due(least, misses));
                nth += its.1.said;
            }
            let had = known.entry(beat.id).or_default();
            let as_it_is = format!("{} {} {}", beat.changed, beat.total, beat.name);
            if had.as_it_is != as_it_is {
                (had.as_it_is, had.since) = (as_it_is, Some(Instant::now()));
            }
            let is_late = had.since.is_some_and(|since| since.elapsed() >= ONCE_MORE);
            let as_it_is = format!("{} {nth} {} {is_late}", had.as_it_is, had.versions);
            let pulse = Pulse {
                name: beat.name,
                workspace: site.clone(),
                is_closed: false,
                as_it_is,
            };
            (beat.id.to_string(), pulse)
        });
        Ok(pulses.collect())
    }

    /// Looks at a space, all of it, or what was changed since and where the rest stands: [`There::alone`] settled which.
    async fn looked(&self, of: &AtWork, since: Moment, what: What) -> Result<Look, Trouble> {
        let id: Id = of.board.parse().map_err(|_| Trouble::Gone)?;
        let site = self.calls.id_of_site().await?;
        if site != of.workspace {
            return Err(Trouble::Gone);
        }
        let key = (of.team_ref.clone(), id);
        let (settled, at) = (settled(of, None), instant(now()));
        let mut going = of.texts.clone();
        if let What::Cards(cards, _) = &what {
            going.extend(cards.iter().cloned());
        }
        let seen = Moment {
            seconds: since.seconds + Self::OVERLAP,
            nanos: 0,
        };
        let going = (&going, seen);
        let had = {
            let mut all = self.spaces();
            let its = all.its.entry(key.clone()).or_default();
            its.has_versions = of.followed.space.as_ref().is_some_and(|space| space.versions);
            // Nobody else looks at it meanwhile, and after an error that leaves it half read it is read whole.
            its.kept.take()
        };
        let is_whole = had.is_none();
        let (space, kept, are_all) = match had {
            None => {
                let whole =
                    reading::whole(&self.calls, id, (&settled, at), going, &AtomicUsize::new(0)).await?;
                let of = settled.clone();
                let read = tokio::task::spawn_blocking(move || whole.space(&of, at));
                let (space, kept) = read.await.map_err(|_| Trouble::Unread)??;
                (space, kept, true)
            }
            Some(mut kept) => {
                let since = Duration::from_secs(u64::try_from(at.seconds - since.seconds).unwrap_or(0));
                // With the rows of all comes what was changed since those before, because the search can have been late with it.
                let since = {
                    let all = self.spaces();
                    let its = all.its.get(&key).filter(|its| its.is_due(all.least(), false));
                    let rows = its.and_then(|its| its.rows).map(|at| at.elapsed());
                    rows.map_or(since, |rows| since.max(rows + ONCE_MORE))
                };
                let are_all = |misses: bool| {
                    let mut all = self.spaces();
                    let least = all.least();
                    all.its.entry(key.clone()).or_default().is_due(least, misses)
                };
                // They count as read whatever becomes of the rest.
                let were_read = || {
                    let mut all = self.spaces();
                    let its = all.its.entry(key.clone()).or_default();
                    // When that goes wrong, the next minute sees that it is to look again.
                    (its.rows, its.nth) = (Some(Instant::now()), its.nth + 1);
                };
                let how = (since.as_secs() / 60 + 1, are_all, were_read);
                let new = (&of.made, &of.others);
                let read =
                    reading::again(&self.calls, id, &mut kept, how, (going, new), (&settled, at)).await;
                if let Err(trouble) = read
                    && trouble != Trouble::Unread
                {
                    self.spaces().its.entry(key).or_default().kept = Some(kept);
                    return Err(trouble);
                }
                let (space, are_all) = read?;
                (space, kept, are_all)
            }
        };
        // What the account may not do there is not asked for, and the page says it. An admin can have let it since, or taken it away.
        if are_all
            && of.followed.writes.is_some()
            && let Err(trouble) = self.rights(id).await
        {
            self.say(trouble);
        }
        let archived = kept.finished(&settled, at);
        {
            let mut all = self.spaces();
            let its = all.its.entry(key).or_default();
            its.total = kept.total();
            its.kept = Some(kept);
            if are_all {
                (its.rows, its.nth) = (Some(Instant::now()), its.said);
            }
            if is_whole {
                (its.whole, its.is_taken) = (its.rows, false);
            }
        }
        let space = SourceBoard {
            workspace: site,
            workspace_name: self.site.clone(),
            ..space
        };
        Ok(Look {
            rows: rows(&space),
            source: Arc::new(Source {
                tool: JIRA,
                boards: vec![space],
            }),
            is_whole,
            are_all,
            archived: Some(archived),
            lists: String::new(),
            board: String::new(),
            until: None,
        })
    }
}

impl There for Jira {
    const TOOL: Tool = JIRA;
    const OVERLAP: i64 = 5 * 60;
    const TELLS_NO_BREAK: bool = true;
    const LARGEST: &'static [u64] = &[];

    type Requests<'a> = Asks;

    fn whole_every(_: usize) -> Duration {
        WHOLE_EVERY
    }

    async fn pulses(&self, boards: &BTreeSet<String>) -> Result<BTreeMap<String, Pulse>, Trouble> {
        let spaces: BTreeSet<Id> = boards.iter().filter_map(|space| space.parse().ok()).collect();
        {
            // What no team follows any more is not kept.
            let mut all = self.spaces();
            all.its.retain(|(_, space), _| spaces.contains(space));
            all.beats.retain(|space, _| spaces.contains(space));
        }
        let asked = self.beats(&spaces).await;
        asked.inspect_err(|trouble| self.say(*trouble))
    }

    /// It does not say: no owner decided that anybody may be told of a space that nobody brought.
    async fn later(&self, _: &str, _: &str) -> Result<Option<Vec<Named>>, Trouble> {
        Ok(None)
    }

    /// What is known of a space that is to be read whole goes first, so that the look reads it whole and no other does.
    async fn alone(&self, of: &AtWork, what: &What) -> Option<Alone<'_>> {
        let id: Id = of.board.parse().ok()?;
        let is_known = {
            let mut all = self.spaces();
            let its = all.its.entry((of.team_ref.clone(), id)).or_default();
            let is_whole = *what == What::Whole;
            // After a break the search has what was changed since, however long it was.
            its.is_taken |= !is_whole;
            let is_known = its.is_taken && its.whole.is_some_and(|at| at.elapsed() < WHOLE_EVERY);
            if is_whole && !is_known {
                its.kept = None;
            }
            its.kept.is_some()
        };
        if is_known {
            None
        } else {
            Some(Self::alone(self).await)
        }
    }

    /// Jira does not say that the account was let in anew. A space that could not be opened for a while waits for its owner all the same.
    async fn look_again(&self, of: &AtWork, since: Moment, what: What) -> Result<Option<Look>, Trouble> {
        let looked = self.looked(of, since, what).await;
        looked.map(Some).inspect_err(|trouble| self.say(*trouble))
    }

    async fn look_for_cards(&self, of: &AtWork, look: &mut Look, cards: &[String]) -> Result<(), Trouble> {
        let id: Id = of.board.parse().map_err(|_| Trouble::Gone)?;
        let key = (of.team_ref.clone(), id);
        let kept = self.spaces().its.get_mut(&key).and_then(|its| its.kept.take());
        // The next look knows of them.
        let Some(mut kept) = kept else { return Ok(()) };
        let some = &cards[..cards.len().min(MOST_ISSUES)];
        let settled = settled(of, None);
        let how = (&settled, instant(now()));
        let read = reading::finished(&self.calls, id, &mut kept, some, &of.others, how).await;
        if !matches!(read, Err(Trouble::Unread)) {
            self.spaces().its.entry(key).or_default().kept = Some(kept);
        }
        let (ended, mut gone) = read.inspect_err(|trouble| self.say(*trouble))?;
        // When the account was put out of the space meanwhile, every issue of it seems to be gone.
        if !gone.is_empty() && !self.opens(id).await? {
            return Err(Trouble::Gone);
        }
        let Some(its) = Arc::make_mut(&mut look.source).boards.first_mut() else {
            return Ok(());
        };
        reading::joins(its, ended);
        its.gone.append(&mut gone);
        Ok(())
    }

    async fn copied(&self, of: &AtWork, those: &Those) -> Result<Vec<Issue>, Trouble> {
        let id: Id = of.board.parse().map_err(|_| Trouble::Gone)?;
        let key = (of.team_ref.clone(), id);
        // Somebody else can look at it just now: then this look is not through, and the next minute has it again.
        let in_it = |does: &mut dyn FnMut(&mut Kept)| {
            let mut all = self.spaces();
            let kept = all.its.get_mut(&key).and_then(|its| its.kept.as_mut());
            kept.map(does).ok_or(Trouble::Down)
        };
        let mut uncalled = Vec::new();
        in_it(&mut |kept| uncalled = kept.uncalled(those))?;
        let texts = match uncalled.is_empty() {
            true => Vec::new(),
            false => {
                let asked = reading::titles(&self.calls, id, &uncalled).await;
                asked.inspect_err(|trouble| self.say(*trouble))?
            }
        };
        let mut waits = None;
        in_it(&mut |kept| {
            let read = apart(|| {
                texts.iter().try_for_each(|text| kept.calls(text)).ok()?;
                Some(kept.with_copies(those, &settled(of, None), instant(now())))
            });
            waits = read.flatten();
        })?;
        waits.ok_or(Trouble::Unread)
    }

    async fn is_on(&self, board: &str) -> Result<bool, Trouble> {
        self.opens(board.parse().map_err(|_| Trouble::Gone)?).await
    }

    /// Jira does not say that a space is archived or in the bin: it cannot be opened then. Another Jira can have a space of the same id.
    fn cut(had: &str, (site, _): (&str, bool)) -> Option<Cut> {
        (site != had).then_some(Cut::TakenOff)
    }

    fn is_shut(&self, team_ref: &str, space: &str) {
        Self::is_shut(self, team_ref, space);
    }

    async fn sees_shown(&self, teams: &BTreeSet<String>) {
        let shown = self.shown(teams);
        let open = self
            .open_ones(&shown.iter().map(|(_, space)| *space).collect())
            .await;
        match open {
            Ok(open) => {
                for (team_ref, space) in shown {
                    if !open.iter().any(|beat| beat.id == space) {
                        Self::is_shut(self, &team_ref, &space.to_string());
                    }
                }
            }
            // The next minute asks again.
            Err(trouble) => self.say(trouble),
        }
    }

    fn has_lists_of(_: &Look, _: &str) -> bool {
        true
    }

    /// A label is its name, and Jira makes one that it does not have: those of the space alone are known, so that none is made, and so that
    /// nothing says here which there are in another.
    fn labels(look: &Look) -> Vec<(String, Label)> {
        let all = { look.source.boards.first() }.map(labels_of).unwrap_or_default();
        all.into_iter().map(|label| (label.name.clone(), label)).collect()
    }

    async fn bars(&self, space: &str) -> Result<Option<Bar>, Trouble> {
        let space = space.parse().map_err(|_| Trouble::Gone)?;
        Ok(self.rights(space).await?.1)
    }

    async fn turn(&self) {
        self.calls.turn_to_tell().await;
    }

    fn requests<'a>(&'a self, look: &'a Look, goes: &[Goes]) -> Asks {
        let there = look.source.boards.first();
        let may = there.and_then(|there| self.state().may.get(&there.id.parse().ok()?).cloned());
        Asks::of(there, goes, may)
    }

    async fn writes(&self, write: &Write) -> Result<(), NotDone> {
        self.calls.tells(write).await
    }

    async fn makes(&self, write: &Write) -> Result<Option<Made>, NotDone> {
        let site = self.calls.site();
        match self.calls.says_to(write).await {
            Ok(answer) => Ok(apart(|| writes::made(&answer, &site)).flatten()),
            Err(not) if not.why == Trouble::NotTaken => {
                // What it wants is asked for only now: most are made, and Jira refuses them for more than that.
                let wants = async {
                    let (space, of) = writes::what(write)?;
                    self.wants(space, of).await.ok()
                };
                let wants = wants.await.unwrap_or_default();
                Err(NotDone { wants, ..not })
            }
            Err(not) => Err(not),
        }
    }

    /// Nobody can guess it, and it says nothing of the work item.
    fn mark(&self, _: &str) -> Option<String> {
        let mut bytes = [0; 16];
        SystemRandom::new().fill(&mut bytes).ok()?;
        Some(sha256_hex_of(&bytes))
    }

    /// Jira finds an issue some seconds after it was made, and never says that it has found all there is. So none here is no word of it.
    async fn marked(&self, (space, asked): (&str, Moment), mark: &str) -> Result<Option<Made>, Trouble> {
        let space = space.parse().map_err(|_| Trouble::Gone)?;
        let ago = self.time_there().map_or(0, |now| now.seconds - asked.seconds);
        // With room for the clocks, and for the minute that is cut off.
        let minutes = u64::try_from(ago / 60).unwrap_or(0) + 3;
        let mut next: Option<String> = None;
        for _ in 0..MOST_PAGES {
            let ask = asks::made(space, minutes, next.as_deref());
            let (_, (found, then)) = self.calls.read(&ask, |text| asks::of_made(text, mark)).await?;
            if let Some((id, key)) = found {
                return Ok(writes::of_key(&id, &key, &self.calls.site()));
            }
            if then.is_none() {
                break;
            }
            next = then;
        }
        Err(Trouble::Down)
    }

    async fn own_id(&self) -> Result<String, Trouble> {
        Ok(self.calls.own().await?.id)
    }

    async fn own_cards(&self, _: &BTreeSet<String>, _: Moment) -> Result<Vec<Told>, Trouble> {
        Ok(Vec::new())
    }

    async fn left(&self, _: &str, _: (Moment, Moment)) -> Result<Left, Trouble> {
        Ok(Left::default())
    }

    fn made_at(_: &str) -> Option<Moment> {
        None
    }

    fn time_there(&self) -> Option<Moment> {
        self.calls.time_there()
    }

    fn answered(&self) -> Option<Instant> {
        self.calls.answered()
    }

    async fn attachments(&self, of: &AtWork, issue: &str) -> Result<(Hung, String), Trouble> {
        let space: Id = of.board.parse().map_err(|_| Trouble::Gone)?;
        let account = self.calls.own().await?.id;
        let how = (&settled(of, None), instant(now()));
        let hung = match reading::files(&self.calls, space, issue, how).await {
            // Which files hang there is not known now, and that there are none would have those go that are here.
            Ok((hangs, _)) if !hangs.is_known() => return Err(Trouble::Down),
            Ok((hangs, is_open)) => Hung {
                board: of.board.clone(),
                is_open,
                all: hangs.all,
                told: hangs.told,
            },
            // It is in no space that is known: the next look says what became of it.
            Err(Trouble::Gone) => Hung::default(),
            Err(trouble) => return Err(trouble),
        };
        Ok((hung, account))
    }

    async fn gives(&self, _: &str, _: (&str, &str), _: Going) -> Result<Attached, Trouble> {
        Err(Trouble::NotTaken)
    }

    /// Jira makes one of each picture that it can read, and says nothing of it before.
    async fn smaller(&self, _: &str, file: &str) -> Result<Vec<Smaller>, Trouble> {
        Ok(vec![Smaller {
            id: file.to_owned(),
            size: None,
        }])
    }

    fn file(_: &str, file: &str, small: Option<&str>) -> Option<String> {
        let id = file.parse().ok()?;
        Some(small.map_or_else(|| asks::file(id), |_| asks::small_file(id)))
    }

    fn takes_off(_: &str, _: &str) -> Option<Write> {
        None
    }

    async fn fetch<F: Takes>(
        &self,
        asks: &str,
        most: u64,
        to: &mut F,
    ) -> Result<Result<(), F::Refused>, Trouble> {
        self.calls.fetch(asks, most, to).await
    }

    async fn is_called_for(&self, _: &BTreeSet<String>) -> Result<(), Trouble> {
        Ok(())
    }
}
