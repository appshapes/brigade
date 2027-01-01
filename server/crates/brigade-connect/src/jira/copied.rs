//! The issues that somebody copied here by a script before their space came ([`crate::copies`]), as far as they are not here. Of each its
//! title is asked for, and nothing else. None that only some may read is among them.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::time::Instant;

use super::{Issue, IssuePage, Kept, Part, Settled, Unreadable, Version, lists, page, stands};
use crate::copies::{Issue as Waits, Those};
use crate::source::Stands;

impl Issue {
    /// Whether it can have a copy: it is work, and everybody may read it.
    fn can_be_copied(&self) -> bool {
        self.fields.is.level < 1 && self.fields.level.is_none()
    }
}

impl Kept {
    /// Those with one of the keys that the owner's board has, each with how it stands.
    pub(super) fn copied(&self, settled: &Settled, at: Instant) -> impl Iterator<Item = (&Issue, Stands)> {
        let is_it = |row: &&Issue| settled.copied.contains(&row.key) && row.can_be_copied();
        self.standing(self.issues.values().filter(is_it).collect(), settled, at)
    }

    fn standing<'a>(
        &self,
        those: Vec<&'a Issue>,
        settled: &Settled,
        at: Instant,
    ) -> impl Iterator<Item = (&'a Issue, Stands)> {
        let out = self.out(settled);
        let ends = match those.is_empty() {
            true => Vec::new(),
            false => {
                lists(
                    &self.types,
                    &self.issues.values().collect::<Vec<_>>(),
                    settled,
                    out,
                )
                .ends
            }
        };
        let versions: BTreeMap<&str, &Version> = { self.versions.iter() }
            .map(|one| (one.id.as_str(), one))
            .collect();
        let those = those
            .into_iter()
            .map(|row| (row, stands(&row.fields, out, &versions, &ends, at)));
        those.collect::<Vec<_>>().into_iter()
    }

    fn meant<'a>(&'a self, those: &Those) -> impl Iterator<Item = &'a Issue> {
        let is_it = |row: &&Issue| those.keys.contains(&row.key) || those.had.contains(&row.id);
        self.issues
            .values()
            .filter(move |row| is_it(row) && row.can_be_copied())
    }

    /// The ids of those whose title is not known as it is now.
    #[must_use]
    pub fn uncalled(&self, those: &Those) -> Vec<String> {
        let all = self.meant(those).filter(|row| !self.called.contains_key(&row.id));
        all.map(|row| row.id.clone()).collect()
    }

    /// Takes in what [`super::asks::titles`] answered.
    ///
    /// # Errors
    /// For an answer that is none of Jira's.
    pub fn calls(&mut self, answered: &str) -> Result<(), Unreadable> {
        for issue in page::<IssuePage>(answered, Part::Issues(0))?.issues {
            // It can have been moved away or closed to us since its row was read.
            if self.space.has(&issue) && issue.can_be_copied() {
                self.called.insert(issue.id, issue.fields.title);
            }
        }
        Ok(())
    }

    /// Those whose title is known, by the numbers of their keys. What is known of any other one is forgotten. One that ended there and has
    /// no copy any more is like all that ended there.
    pub fn with_copies(&mut self, those: &Those, settled: &Settled, at: Instant) -> Vec<Waits> {
        let meant: BTreeSet<String> = self.meant(those).map(|row| row.id.clone()).collect();
        self.called.retain(|id, _| meant.contains(id));
        let rows = self.called.keys().filter_map(|id| self.issues.get(id)).collect();
        let has = |row: &Issue, stands: Stands| stands.is_open() || those.keys.contains(&row.key);
        let waits = self
            .standing(rows, settled, at)
            .filter(|(row, stands)| has(row, *stands));
        let waits = waits.map(|(row, stands)| Waits {
            id: row.id.clone(),
            key: row.key.clone(),
            title: self.called[&row.id].clone(),
            stands,
        });
        let mut waits: Vec<Waits> = waits.collect();
        waits.sort_by(|a, b| (a.key.len(), &a.key).cmp(&(b.key.len(), &b.key)));
        waits
    }
}
