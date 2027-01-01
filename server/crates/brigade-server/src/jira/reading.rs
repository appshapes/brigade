//! One space, read whole: a row of each of its issues, and then the text of those that come.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use brigade_board::time::Instant as Moment;
use brigade_connect::apart::apart;
use brigade_connect::jira::asks::{self, Ask, Id, MOST_ISSUES};
use brigade_connect::jira::{self, Answered, Settled, Space};

use super::calls::Calls;
use crate::trello::Trouble;

/// The longest that a space is read.
const MOST_TIME: Duration = Duration::from_secs(5 * 60);

/// The most of one space that is held while it is read, in bytes.
const MOST_BYTES: usize = 64 << 20;

/// More issues that would come than a board takes: nothing of such a space is read whole.
const MOST_CARDS: usize = 11_000;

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
}

impl Whole {
    /// Reads apart what strangers wrote.
    fn read<T>(&self, read: impl FnOnce(&Answered<'_>) -> Option<T>) -> Result<T, Trouble> {
        fn texts(of: &[String]) -> Vec<&str> {
            of.iter().map(String::as_str).collect()
        }
        let comments: Vec<(&str, &str)> = { self.comments.iter() }
            .map(|(issue, text)| (issue.as_str(), text.as_str()))
            .collect();
        let answered = Answered {
            site: &self.site,
            space: &self.space,
            statuses: &self.statuses,
            versions: &texts(&self.versions),
            rows: &texts(&self.rows),
            issues: &texts(&self.issues),
            comments: &comments,
        };
        apart(|| read(&answered)).flatten().ok_or(Trouble::Unread)
    }

    /// The space as it comes here.
    pub fn space(&self, settled: &Settled, at: Moment) -> Result<Space, Trouble> {
        self.read(|answered| jira::read(answered, &self.account, settled, at).ok())
    }
}

/// Reads one space.
struct Reads<'a> {
    calls: &'a Calls,
    space: Id,
    /// How many bytes may still come.
    room: usize,
}

impl Reads<'_> {
    /// Asks one thing. That Jira refuses it says nothing of the space: that is gone when the list of spaces has none, and for no other
    /// reason.
    async fn text(&mut self, ask: &Ask) -> Result<Option<String>, Trouble> {
        let text = match self.calls.text(ask).await {
            Err(Trouble::Gone) => Err(Trouble::Down),
            other => other,
        }?;
        if let Some(text) = &text {
            self.room = self.room.checked_sub(text.len()).ok_or(Trouble::TooLarge)?;
        }
        Ok(text)
    }

    async fn read<T>(
        &mut self,
        ask: &Ask,
        read: impl FnOnce(&str) -> Option<T>,
    ) -> Result<(String, T), Trouble> {
        let text = self.text(ask).await?.ok_or(Trouble::TooLarge)?;
        let of = apart(|| read(&text)).flatten().ok_or(Trouble::Unread)?;
        Ok((text, of))
    }

    /// The space, and how many issues Jira counts in it.
    async fn counted(&mut self) -> Result<(String, usize), Trouble> {
        self.read(&asks::space(self.space), asks::of_space)
            .await?
            .1
            .ok_or(Trouble::Gone)
    }

    async fn versions(&mut self) -> Result<Vec<String>, Trouble> {
        let (mut pages, mut from) = (Vec::new(), 0);
        loop {
            let ask = asks::versions(self.space, from);
            let (text, (had, is_last)) = self.read(&ask, asks::of_versions).await?;
            pages.push(text);
            from += had;
            if is_last {
                return Ok(pages);
            }
        }
    }

    async fn rows(&mut self) -> Result<Vec<String>, Trouble> {
        let (mut pages, mut next) = (Vec::new(), None);
        loop {
            let ask = asks::rows(self.space, next.as_deref());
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
                let Some(text) = self.text(&ask(&some)).await? else {
                    if size == 1 {
                        return Err(Trouble::TooLarge);
                    }
                    size = (size / 4).max(1);
                    continue;
                };
                let of = apart(|| asks::of_issues(&text)).flatten();
                let (came, cannot) = of.ok_or(Trouble::Unread)?;
                if is_again && cannot > 0 {
                    return Err(Trouble::Down);
                }
                waiting.drain(..some.len());
                let had: BTreeSet<Id> = came.iter().map(|(id, _)| *id).collect();
                missing.extend(some.iter().filter(|id| !had.contains(id)));
                whole.issues.push(text);
                for (issue, older) in came {
                    self.comments(issue, older, whole).await?;
                }
                count.fetch_add(had.len(), Ordering::Relaxed);
            }
            waiting = missing;
        }
        Ok(())
    }

    /// The oldest so many comments of an issue.
    async fn comments(&mut self, issue: Id, older: usize, whole: &mut Whole) -> Result<(), Trouble> {
        let mut from = 0;
        while from < older {
            let ask = asks::comments(issue, from);
            let (text, had) = self.read(&ask, asks::of_comments).await?;
            whole.comments.push((issue.to_string(), text));
            if had == 0 {
                break;
            }
            from += had;
        }
        Ok(())
    }

    async fn whole(&mut self, settled: &Settled, at: Moment, count: &AtomicUsize) -> Result<Whole, Trouble> {
        let mut whole = Whole {
            site: self.calls.site(),
            account: self.calls.account().await?,
            statuses: String::new(),
            ..Whole::default()
        };
        let mut before = self.counted().await?;
        whole.statuses = self.read(&asks::statuses(self.space), |_| Some(())).await?.0;
        whole.versions = self.versions().await?;
        // What Jira counts and what it shows are compared, so neither may have changed in between.
        let room = self.room;
        for _ in 0..TRIES {
            self.room = room;
            whole.rows = self.rows().await?;
            let after = self.counted().await?;
            let is_same = before.1 == after.1;
            before = after;
            if is_same {
                break;
            }
        }
        whole.space = before.0;
        let wanted = whole.read(|answered| jira::wanted(answered, settled, at).ok())?;
        if wanted.cards.len() > MOST_CARDS {
            return Err(Trouble::TooLarge);
        }
        self.issues(&wanted.epics, asks::epics, &mut whole, count).await?;
        self.issues(&wanted.cards, asks::cards, &mut whole, count).await?;
        Ok(whole)
    }
}

/// Reads a space. `count` goes up with each issue that was read whole. `at` is now, and what is asked for turns on it: read the answer with
/// the same.
pub async fn whole(
    calls: &Calls,
    space: Id,
    settled: &Settled,
    at: Moment,
    count: &AtomicUsize,
) -> Result<Whole, Trouble> {
    let mut reads = Reads {
        calls,
        space,
        room: MOST_BYTES,
    };
    let read = tokio::time::timeout(MOST_TIME, reads.whole(settled, at, count));
    read.await.unwrap_or(Err(Trouble::Late))
}
