//! One space, read whole: a row of each of its issues, and then the text of those that come. Read again, it is the rows of what was changed.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::apart::apart;
use brigade_connect::attached::Hangs;
use brigade_connect::jira::asks::{self, Ask, Came, Id, MOST_ISSUES};
use brigade_connect::jira::{Answered, Kept, Settled, Wanted};
use brigade_connect::source::{Gone, How, SourceBoard};

use tokio::time::Instant;

use super::calls::Calls;
use crate::trello::Trouble;

/// The longest that a space is read.
const MOST_TIME: Duration = Duration::from_secs(5 * 60);

/// How long it is asked at most what the comments for some say. The files of an issue that it is not asked of any more wait for the next look.
const NAMED_FOR: Duration = Duration::from_secs(60);

/// The most of one space that is held while it is read, in bytes.
const MOST_BYTES: usize = 64 << 20;

/// More issues that would come than a board takes: nothing of such a space is read whole.
const MOST_CARDS: usize = 11_000;

/// For so many seconds an issue that the server made and that Jira does not give is not taken for one that was deleted.
const IS_NEW: i64 = 60;

/// The issues that something goes to, and when the space was read before.
type Going<'a> = (&'a BTreeSet<String>, Moment);

/// The issues that the server made and that no work item knows yet, each with since when; and the team's other spaces, by their ids.
type New<'a> = (&'a BTreeMap<String, Moment>, &'a BTreeMap<String, String>);

/// How often the rows are read where the number of issues is another afterwards.
const TRIES: usize = 3;

/// What Jira answered of a space.
#[derive(Default)]
pub struct Whole {
    /// Where people open the site.
    site: String,
    account: String,
    space: String,
    statuses: String,
    versions: Vec<String>,
    rows: Vec<String>,
    issues: Vec<String>,
    /// Beside the id of the issue that they are of.
    comments: Vec<(String, String)>,
    forms: Vec<String>,
    /// The same in the older form, of the issues that have a file and a comment for some only.
    named: Vec<(String, String)>,
    /// Of the issues that something goes to.
    history: Vec<String>,
    /// When the space was read before, by our clock.
    seen: Moment,
    /// What time it was there, once its first answers were here.
    now: Option<Moment>,
}

impl Whole {
    /// Reads apart what strangers wrote.
    fn read<T>(&self, read: impl FnOnce(&Answered<'_>) -> Option<T>) -> Result<T, Trouble> {
        fn texts(of: &[String]) -> Vec<&str> {
            of.iter().map(String::as_str).collect()
        }
        fn beside(of: &[(String, String)]) -> Vec<(&str, &str)> {
            let of = of.iter();
            of.map(|(issue, text)| (issue.as_str(), text.as_str())).collect()
        }
        let answered = Answered {
            site: &self.site,
            space: &self.space,
            statuses: &self.statuses,
            versions: &texts(&self.versions),
            rows: &texts(&self.rows),
            issues: &texts(&self.issues),
            comments: &beside(&self.comments),
            named: &beside(&self.named),
            history: &texts(&self.history),
            seen: self.seen,
            now: self.now,
            forms: &texts(&self.forms),
        };
        apart(|| read(&answered)).flatten().ok_or(Trouble::Unread)
    }

    /// The space as it comes here, and what is kept of it for the next look.
    pub fn space(&self, settled: &Settled, at: Moment) -> Result<(SourceBoard, Kept), Trouble> {
        self.read(|answered| {
            let mut kept = Kept::of(answered).ok()?;
            let space = kept.read(answered, &self.account, settled, at).ok()?;
            Some((space, kept))
        })
    }
}

/// Reads one space.
struct Reads<'a> {
    calls: &'a Calls,
    space: Id,
    /// How many bytes may still come.
    room: usize,
    /// Until when comments are read for the names of files; none where no file of what is read comes.
    names_until: Option<Instant>,
}

impl Reads<'_> {
    /// Counts what came against what may come.
    fn takes(&mut self, text: &str) -> Result<(), Trouble> {
        self.room = self.room.checked_sub(text.len()).ok_or(Trouble::TooLarge)?;
        Ok(())
    }

    async fn read<T>(
        &mut self,
        ask: &Ask,
        read: impl FnOnce(&str) -> Option<T>,
    ) -> Result<(String, T), Trouble> {
        let (text, of) = self.calls.read(ask, read).await?;
        self.takes(&text)?;
        Ok((text, of))
    }

    /// The space, and how many issues Jira counts in it. It is gone when Jira has none of that id for us, and for no other reason.
    async fn counted(&mut self) -> Result<(String, usize), Trouble> {
        self.read(&asks::space(self.space), asks::of_space)
            .await?
            .1
            .ok_or(Trouble::Gone)
    }

    async fn versions(&mut self, asks: fn(Id, usize) -> Ask) -> Result<Vec<String>, Trouble> {
        let (mut pages, mut from) = (Vec::new(), 0);
        loop {
            let ask = asks(self.space, from);
            let (text, (had, is_last)) = self.read(&ask, asks::of_versions).await?;
            pages.push(text);
            from += had;
            if is_last {
                return Ok(pages);
            }
        }
    }

    async fn rows(&mut self, asks: impl Fn(Option<&str>) -> Ask) -> Result<Vec<String>, Trouble> {
        let (mut pages, mut next) = (Vec::new(), None);
        loop {
            let ask = asks(next.as_deref());
            let (text, (_, then)) = self.read(&ask, asks::of_rows).await?;
            pages.push(text);
            if then.is_none() {
                return Ok(pages);
            }
            // It would go on from where it was, and never end.
            if then == next {
                return Err(Trouble::Unread);
            }
            next = then;
        }
    }

    /// Those issues whole, with the comments that do not come with them. One that is not there any more is left out.
    async fn issues(
        &mut self,
        ids: &[String],
        ask: fn(&[Id]) -> Ask,
        whole: &mut Whole,
        count: &AtomicUsize,
    ) -> Result<(), Trouble> {
        let ids: Result<Vec<Id>, _> = ids.iter().map(|id| id.parse()).collect();
        let mut waiting = ids.map_err(|_| Trouble::Unread)?;
        let mut size = MOST_ISSUES;
        // What was not in the first answer is asked for once more: Jira can have it a moment later.
        for is_again in [false, true] {
            let mut missing = Vec::new();
            while !waiting.is_empty() {
                let some: Vec<Id> = waiting.iter().take(size).copied().collect();
                let Some(text) = self.calls.text(&ask(&some)).await? else {
                    if size == 1 {
                        return Err(Trouble::TooLarge);
                    }
                    size = (size / 4).max(1);
                    continue;
                };
                self.takes(&text)?;
                let of = apart(|| asks::of_issues(&text)).flatten();
                let (came, cannot) = of.ok_or(Trouble::Unread)?;
                if is_again && cannot > 0 {
                    return Err(Trouble::Down);
                }
                waiting.drain(..some.len());
                let had: BTreeSet<Id> = came.iter().map(|one| one.id).collect();
                missing.extend(some.iter().filter(|id| !had.contains(id)));
                whole.issues.push(text);
                let mut is_whole = had.len();
                for one in came {
                    let Some(has_one_for_some) = self.comments(one, whole).await? else {
                        // The issue is read again, with all that is beside it.
                        if is_again {
                            return Err(Trouble::Down);
                        }
                        let id = one.id.to_string();
                        whole.comments.retain(|(issue, _)| *issue != id);
                        missing.push(one.id);
                        is_whole -= 1;
                        continue;
                    };
                    let is_time = self.names_until.is_some_and(|until| Instant::now() < until);
                    // After the list of its files, so that no comment is missing which names one of them.
                    if is_time && one.has_files && (one.has_one_for_some || has_one_for_some) {
                        self.named(one.id, whole).await?;
                    }
                }
                count.fetch_add(is_whole, Ordering::Relaxed);
            }
            waiting = missing;
        }
        Ok(())
    }

    /// Those issues whole, each with the steps that are open from where it stands.
    async fn going(&mut self, ids: &[String], whole: &mut Whole) -> Result<(), Trouble> {
        let before = whole.issues.len();
        self.issues(ids, asks::going, whole, &AtomicUsize::new(0)).await?;
        let mut open = Vec::new();
        for text in &whole.issues[before..] {
            let of = apart(|| asks::of_going(text, self.space)).flatten();
            open.extend(of.ok_or(Trouble::Unread)?);
        }
        self.history(&open, whole).await?;
        for (issue, _) in open.into_iter().filter(|(_, has_form)| *has_form) {
            let form = asks::form(issue);
            // It can have gone since: then nothing is known of its steps, and the other issues do not wait for it.
            let text = self.calls.of_typed(&form, |text| Some(Some(text.to_owned())));
            if let Some(text) = text.await? {
                self.takes(&text)?;
                whole.forms.push(text);
            }
        }
        Ok(())
    }

    /// Who changed what those issues say. One whose history is too much to read has none: only what somebody wrote there in the moment before
    /// one of ours is not seen then.
    async fn history(&mut self, of: &[(Id, bool)], whole: &mut Whole) -> Result<(), Trouble> {
        let ids: Vec<Id> = of.iter().map(|(id, _)| *id).collect();
        for ids in ids.chunks(MOST_ISSUES) {
            let (mut pages, mut next) = (Vec::new(), None);
            loop {
                let ask = asks::history(ids, next.as_deref());
                let (text, then) = match self.read(&ask, asks::of_history).await {
                    Err(Trouble::TooLarge) => break,
                    read => read?,
                };
                pages.push(text);
                if then.is_none() {
                    whole.history.append(&mut pages);
                    break;
                }
                if then == next {
                    return Err(Trouble::Unread);
                }
                next = then;
            }
        }
        Ok(())
    }

    /// The comments of an issue that did not come with it, and whether one of them is for some only. None where it had another number of them
    /// meanwhile: one that was deleted moves the next page, and the one that is passed over can be for some only.
    async fn comments(&mut self, one: Came, whole: &mut Whole) -> Result<Option<bool>, Trouble> {
        let (mut from, mut has_one_for_some) = (0, false);
        while from < one.older {
            let ask = asks::comments(one.id, from);
            let (text, page) = self.read(&ask, asks::of_comments).await?;
            if page.total != one.total {
                return Ok(None);
            }
            whole.comments.push((one.id.to_string(), text));
            has_one_for_some |= page.has_one_for_some;
            if page.count == 0 {
                break;
            }
            from += page.count;
        }
        Ok(Some(has_one_for_some))
    }

    /// All comments of an issue in the older form. None of them counts where it had another number of them meanwhile.
    async fn named(&mut self, issue: Id, whole: &mut Whole) -> Result<(), Trouble> {
        let (mut from, mut total) = (0, None);
        loop {
            let ask = asks::named_in(issue, from);
            let (text, page) = self.read(&ask, asks::of_comments).await?;
            if *total.get_or_insert(page.total) != page.total {
                let id = issue.to_string();
                whole.named.retain(|(issue, _)| *issue != id);
                return Ok(());
            }
            whole.named.push((issue.to_string(), text));
            from += page.count;
            if page.count == 0 || from >= page.total {
                return Ok(());
            }
        }
    }

    async fn whole(
        &mut self,
        (settled, at): (&Settled, Moment),
        (going, seen): (&BTreeSet<String>, Moment),
        count: &AtomicUsize,
    ) -> Result<Whole, Trouble> {
        let (mut whole, count_of) = self.begun().await?;
        whole.seen = seen;
        let mut before = (std::mem::take(&mut whole.space), count_of);
        let space = self.space;
        // What Jira counts and what it shows are compared, so neither may have changed in between.
        let room = self.room;
        for _ in 0..TRIES {
            self.room = room;
            whole.rows = self.rows(|next| asks::rows(space, next)).await?;
            let after = self.counted().await?;
            let is_same = before.1 == after.1;
            before = after;
            if is_same {
                break;
            }
        }
        whole.space = before.0;
        let wanted = whole.read(|answered| Some(Kept::of(answered).ok()?.wanted(settled, at)))?;
        self.wanted(wanted, going, &mut whole, count).await?;
        Ok(whole)
    }

    /// What is asked before any issue: the account, the space, its statuses and its versions. Beside it, how many issues Jira counts.
    async fn begun(&mut self) -> Result<(Whole, usize), Trouble> {
        let account = self.calls.own().await?.id;
        let (space, count) = self.counted().await?;
        let statuses = self.read(&asks::statuses(self.space), |_| Some(())).await?.0;
        let whole = Whole {
            site: self.calls.site(),
            account,
            space,
            statuses,
            versions: self.versions(asks::versions).await?,
            now: self.calls.time_there(),
            ..Whole::default()
        };
        Ok((whole, count))
    }

    /// Those that are `going` somewhere come with their ways and their history.
    async fn wanted(
        &mut self,
        wanted: Wanted,
        going: &BTreeSet<String>,
        whole: &mut Whole,
        count: &AtomicUsize,
    ) -> Result<(), Trouble> {
        if wanted.cards.len() > MOST_CARDS {
            return Err(Trouble::TooLarge);
        }
        self.issues(&wanted.epics, asks::epics, whole, count).await?;
        self.issues(&wanted.aside, asks::titles, whole, count).await?;
        let is_going = |issue: &String| going.contains(issue);
        let (going, cards): (Vec<String>, Vec<String>) = wanted.cards.into_iter().partition(is_going);
        self.issues(&cards, asks::cards, whole, count).await?;
        self.going(&going, whole).await
    }

    /// See [`again`].
    async fn again(
        &mut self,
        kept: &mut Kept,
        (minutes, are_all, were_read): (u64, impl FnOnce(bool) -> bool, impl FnOnce()),
        ((going_there, seen), (made, others)): (Going<'_>, New<'_>),
        (settled, at): (&Settled, Moment),
    ) -> Result<(SourceBoard, bool), Trouble> {
        let (mut whole, _) = self.begun().await?;
        whole.seen = seen;
        let space = self.space;
        whole.rows = self.rows(|next| asks::changed(space, minutes, next)).await?;
        whole.read(|answered| kept.takes(answered, false).ok())?;
        // One that came in the same minute is counted, and one that is no more is known still.
        let are_all = are_all(kept.misses());
        if are_all {
            whole.rows = self.rows(|next| asks::rows(space, next)).await?;
            whole.read(|answered| kept.takes(answered, true).ok())?;
            were_read();
        }
        // The search learns some seconds late of what the server made right before, and that can have left the space already. Jira does not say
        // that one was deleted, and can have a new one a moment later.
        let unknown = made.keys().filter(|issue| !kept.has(issue));
        let unknown: Vec<String> = unknown.cloned().collect();
        let mut gone = self.went(kept, &unknown, others).await?;
        gone.retain(|one| one.how != How::Unreadable || made[&one.card].seconds < at.seconds - IS_NEW);
        let missing = kept.epics_missing(settled);
        let mut is_gone = !gone.is_empty();
        for some in missing.chunks(MOST_ISSUES) {
            let ids: Result<Vec<Id>, _> = some.iter().map(|id| id.parse()).collect();
            let ask = asks::rows_of(&ids.map_err(|_| Trouble::Unread)?);
            let (text, (_, cannot)) = self.read(&ask, asks::of_issues).await?;
            if cannot > 0 {
                return Err(Trouble::Down);
            }
            is_gone |= apart(|| kept.epics_are(some, &text).ok())
                .flatten()
                .ok_or(Trouble::Unread)?;
        }
        // When the account was put out of the space meanwhile, every issue of it seems to be gone.
        if is_gone {
            self.counted().await?;
        }
        kept.reads_again(going_there);
        let wanted = kept.wanted(settled, at);
        self.wanted(wanted, going_there, &mut whole, &AtomicUsize::new(0))
            .await?;
        let mut space = whole.read(|answered| kept.read(answered, &whole.account, settled, at).ok())?;
        space.gone.append(&mut gone);
        // What is finished there has left the lists, and can be commented on here and go on all the same.
        let is_there = |issue: &&String| space.cards.iter().any(|card| card.id == **issue);
        let ended: Vec<String> = { going_there.iter() }
            .filter(|issue| kept.has(issue) && !is_there(issue))
            .cloned()
            .collect();
        if !ended.is_empty() {
            joins(
                &mut space,
                self.ended(kept, &ended, Some(seen), (settled, at)).await?,
            );
        }
        Ok((space, are_all))
    }

    /// Issues of the space that are on none of its lists, whole. `seen`: something goes to them, and the space was read then, so they come with
    /// their ways and their history.
    async fn ended(
        &mut self,
        kept: &mut Kept,
        issues: &[String],
        seen: Option<Moment>,
        (settled, at): (&Settled, Moment),
    ) -> Result<SourceBoard, Trouble> {
        let mut whole = Whole {
            site: self.calls.site(),
            account: self.calls.own().await?.id,
            now: self.calls.time_there(),
            seen: seen.unwrap_or_default(),
            ..Whole::default()
        };
        match seen {
            Some(_) => self.going(issues, &mut whole).await?,
            None => {
                let count = AtomicUsize::new(0);
                self.issues(issues, asks::cards, &mut whole, &count).await?;
            }
        }
        let settled = Settled {
            past: Some(issues.iter().cloned().collect()),
            ..settled.clone()
        };
        let mut space = whole.read(|answered| kept.read(answered, &whole.account, &settled, at).ok())?;
        space.cards.retain(|card| issues.contains(&card.id));
        Ok(space)
    }

    /// See [`finished`].
    async fn finished(
        &mut self,
        kept: &mut Kept,
        issues: &[String],
        others: &BTreeMap<String, String>,
        how: (&Settled, Moment),
    ) -> Result<(SourceBoard, Vec<Gone>), Trouble> {
        let here: Vec<String> = { issues.iter() }
            .filter(|issue| kept.has(issue))
            .cloned()
            .collect();
        let space = self.ended(kept, &here, None, how).await?;
        let elsewhere: Vec<String> = { issues.iter() }
            .filter(|issue| !kept.has(issue))
            .cloned()
            .collect();
        let gone = self.went(kept, &elsewhere, others).await?;
        Ok((space, gone))
    }

    /// Where issues are now, and which of them are not in the space any more.
    async fn went(
        &mut self,
        kept: &mut Kept,
        issues: &[String],
        others: &BTreeMap<String, String>,
    ) -> Result<Vec<Gone>, Trouble> {
        let ids: Result<Vec<Id>, _> = issues.iter().map(|id| id.parse()).collect();
        let mut gone = Vec::new();
        for (some, of) in
            { issues.chunks(MOST_ISSUES) }.zip(ids.map_err(|_| Trouble::Unread)?.chunks(MOST_ISSUES))
        {
            let (text, (_, cannot)) = self.read(&asks::rows_of(of), asks::of_issues).await?;
            // Those that Jira could not give for now are not gone.
            if cannot > 0 {
                return Err(Trouble::Down);
            }
            let went = apart(|| kept.went(some, &text, others).ok()).flatten();
            gone.extend(went.ok_or(Trouble::Unread)?);
        }
        Ok(gone)
    }
}

/// Takes what was read of a space's issues beside it into that space.
pub fn joins(space: &mut SourceBoard, mut more: SourceBoard) {
    space.cards.append(&mut more.cards);
    space.notes.append(&mut more.notes);
    space.stays.append(&mut more.stays);
    space.deeds.append(&mut more.deeds);
    more.people
        .retain(|one| !space.people.iter().any(|had| had.id == one.id));
    space.people.append(&mut more.people);
}

fn reads(calls: &Calls, space: Id) -> Reads<'_> {
    Reads {
        calls,
        space,
        room: MOST_BYTES,
        names_until: Some(Instant::now() + NAMED_FOR),
    }
}

/// Reads of a space what was changed in the last so many minutes. The rows of all its issues are read as well where `are_all` says so, which is
/// told whether Jira counts fewer issues than before; `were_read` is called once they are. Those that are `going` somewhere are read whether
/// they were changed or not, with their ways and their history, and the space was read before at the time beside them. Those that are `new` were
/// made by the server, and are read or are known to be gone. Beside the space, whether all rows were read.
///
/// # Errors
/// What Jira did not answer. What was changed is read by the next look then. After `Unread`, `kept` is not to be used any more.
pub async fn again(
    calls: &Calls,
    space: Id,
    kept: &mut Kept,
    how: (u64, impl FnOnce(bool) -> bool, impl FnOnce()),
    (going, new): (Going<'_>, New<'_>),
    (settled, at): (&Settled, Moment),
) -> Result<(SourceBoard, bool), Trouble> {
    let mut reads = reads(calls, space);
    let read = reads.again(kept, how, (going, new), (settled, at));
    tokio::time::timeout(MOST_TIME, read)
        .await
        .unwrap_or(Err(Trouble::Late))
}

/// Reads issues that are on no list of a space any more: what was finished of them, and where the rest went. `others` are the team's other
/// spaces, by their ids.
///
/// # Errors
/// As [`again`]'s.
pub async fn finished(
    calls: &Calls,
    space: Id,
    kept: &mut Kept,
    issues: &[String],
    others: &BTreeMap<String, String>,
    how: (&Settled, Moment),
) -> Result<(SourceBoard, Vec<Gone>), Trouble> {
    let mut reads = reads(calls, space);
    // What was finished brings none.
    reads.names_until = None;
    let read = reads.finished(kept, issues, others, how);
    tokio::time::timeout(MOST_TIME, read)
        .await
        .unwrap_or(Err(Trouble::Late))
}

/// Reads the files of one issue. Beside them, whether the issue is open there.
///
/// # Errors
/// As [`again`]'s: `Gone` where the issue is not in the space any more.
pub async fn files(
    calls: &Calls,
    space: Id,
    issue: &str,
    (settled, at): (&Settled, Moment),
) -> Result<(Hangs, bool), Trouble> {
    let mut reads = reads(calls, space);
    let read = async {
        let (mut whole, _) = reads.begun().await?;
        let issue = [issue.to_owned()];
        reads
            .issues(&issue, asks::cards, &mut whole, &AtomicUsize::new(0))
            .await?;
        // What stands in it is its own row too.
        whole.rows = whole.issues.clone();
        let settled = Settled {
            past: None,
            ..settled.clone()
        };
        let (open, _) = whole.space(&settled, at)?;
        let (board, is_open) = if open.cards.is_empty() {
            let past = Some(issue.iter().cloned().collect());
            (whole.space(&Settled { past, ..settled }, at)?.0, false)
        } else {
            (open, true)
        };
        let hangs = Hangs::on(&board, |_| true).remove(&issue[0]);
        Ok((hangs.ok_or(Trouble::Gone)?, is_open))
    };
    tokio::time::timeout(MOST_TIME, read)
        .await
        .unwrap_or(Err(Trouble::Late))
}

/// What those issues are called now, a few at a time.
///
/// # Errors
/// What Jira did not answer.
pub async fn titles(calls: &Calls, space: Id, issues: &[String]) -> Result<Vec<String>, Trouble> {
    let (mut reads, mut whole, count) = (reads(calls, space), Whole::default(), AtomicUsize::new(0));
    let read = reads.issues(issues, asks::titles, &mut whole, &count);
    let read = tokio::time::timeout(MOST_TIME, read).await;
    read.unwrap_or(Err(Trouble::Late))?;
    Ok(whole.issues)
}

/// The versions of a space as Jira writes them: another text once one of them is another.
pub async fn versions(calls: &Calls, space: Id) -> Result<String, Trouble> {
    Ok(reads(calls, space).versions(asks::versions_alone).await?.concat())
}

/// Reads a space. `count` goes up with each issue that was read whole. `at` is now, and what is asked for turns on it: read the answer with
/// the same. Those that are `going` somewhere are read as [`again`] does.
pub async fn whole(
    calls: &Calls,
    space: Id,
    (settled, at): (&Settled, Moment),
    going: (&BTreeSet<String>, Moment),
    count: &AtomicUsize,
) -> Result<Whole, Trouble> {
    let mut reads = reads(calls, space);
    if settled.past.is_some() {
        reads.names_until = None;
    }
    let read = tokio::time::timeout(MOST_TIME, reads.whole((settled, at), going, count));
    read.await.unwrap_or(Err(Trouble::Late))
}
