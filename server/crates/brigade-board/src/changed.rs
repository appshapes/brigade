//! What changed for a project since a moment: for whoever comes back to its page
//! (`internal/harness/workitem/changed.go`).

use serde::Serialize;

use crate::board::Board;
use crate::item::Item;
use crate::marks::{SAME, Said};
use crate::projects::Project;
use crate::stands::{DONE, DROPPED, ENDED, LATER};
use crate::time::Instant;

/// The most of it that one answer has, the latest.
pub const MAX_HAPPENED: usize = 500;

/// One thing that changed, and what it is about: a requirement, with a mark's word in `is`, `new` for a
/// demand that was made then and not changed, or a doubt's cause, a work item or a release. A work item that slipped, or that breaks a requirement, has both.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Happened<'a> {
    pub what: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub requirement: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub is: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub item: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub release: &'a str,
    #[serde(flatten)]
    pub said: Said,
}

impl<'a> Happened<'a> {
    /// What orders two of one moment.
    fn about(&self) -> [&str; 5] {
        [self.what, self.requirement, self.item, self.release, self.is]
    }

    fn new(what: &'static str, said: &Said) -> Self {
        Self {
            what,
            requirement: "",
            is: "",
            item: "",
            release: "",
            said: said.clone(),
        }
    }
}

impl Board {
    /// What changed for the project from that moment on, the latest first: the marks that were set and stand, and none
    /// that is said ahead, the answers that one is still so, what was taken back, the demands that are new or ask for something else, the
    /// releases that came out, what a release came out without or lost while it was planned, the work that came to break a
    /// requirement and put no mark in doubt by it, each thing that put a mark in doubt which nobody has answered yet, and
    /// the roadmap items that ended or were put off. A work item is said once for each, as it stands now: what was opened
    /// again since is none.
    #[must_use]
    pub fn changed(&self, project: &Project, from: Instant) -> Vec<Happened<'_>> {
        let id = project.record.id.as_str();
        let mut all = Vec::new();
        let items = self.by_number();
        let behind = self.behind();
        for one in self.requirements().into_iter().filter(|one| one.project == id) {
            let requirement = one.record.id.as_str();
            let of = |what, said: &Said| Happened {
                requirement,
                ..Happened::new(what, said)
            };
            all.push(Happened {
                is: "new",
                ..of("demanded", &one.record.made)
            });
            all.extend(one.edits.iter().map(|edit| of("demanded", &edit.said)));
            let marks = one
                .marks
                .iter()
                .filter(|mark| (mark.is == SAME || one.takes_back(mark) || mark.confirmed) && !mark.gone());
            all.extend(marks.map(|mark| Happened {
                is: &mark.is,
                ..of("marked", &mark.said)
            }));
            let doubt = self.reading(one, &behind).doubt;
            let causes = doubt.map_or_else(Vec::new, |doubt| doubt.after);
            let breaking = items.iter().filter(|item| {
                let asked = causes
                    .iter()
                    .any(|cause| cause.cause == "breaks" && cause.item == item.id);
                item.breaks.contains(&one.record.id) && !asked
            });
            for item in breaking {
                if let Some(at) = item.crossed(true, |had| had.breaks.contains(&one.record.id)) {
                    all.push(Happened {
                        item: &item.id,
                        ..of("broken", &at.said)
                    });
                }
            }
            all.extend(causes.into_iter().map(|cause| Happened {
                is: cause.cause,
                item: cause.item,
                release: cause.release,
                ..of("in_doubt", &cause.said)
            }));
        }
        for release in self
            .releases()
            .into_iter()
            .filter(|one| one.project == id && !one.dropped)
        {
            if let Some(at) = release.out_at() {
                let said = Said {
                    at,
                    ..release.out.clone()
                };
                all.push(Happened {
                    release: &release.record.id,
                    ..Happened::new("published", &said)
                });
            }
        }
        for item in items {
            let mine = item.is_roadmap()
                && self
                    .project_of(item)
                    .is_some_and(|project| project.record.id == id);
            let what = match self.stands(item) {
                LATER => "put_off",
                DONE | DROPPED | ENDED => "ended",
                _ => "",
            };
            if mine && !what.is_empty() {
                all.push(Happened {
                    item: &item.id,
                    ..Happened::new(what, &self.turned(item, true))
                });
            }
            self.slips(item, id, &mut all);
        }
        all.retain(|one| one.said.at >= from);
        all.sort_by(|a, b| b.said.at.cmp(&a.said.at).then_with(|| a.about().cmp(&b.about())));
        all
    }

    /// When the item last slipped out of each release of the project: the release came out without it, or the item left
    /// it and was not put off or dropped by the same change. What a release carried is in it. No clock is asked: a publish
    /// names its moment first and then moves what is unfinished.
    fn slips<'a>(&'a self, item: &'a Item, project: &str, all: &mut Vec<Happened<'a>>) {
        let named = item
            .trail
            .iter()
            .flat_map(|had| &had.releases)
            .chain(&item.releases);
        let mut named: Vec<&'a String> = named.collect();
        named.sort_unstable();
        named.dedup();
        for id in named {
            let Some(release) = self
                .release(id)
                .filter(|one| one.project == project && !one.dropped)
            else {
                continue;
            };
            let carried = release.said_of(&item.id).is_some();
            let without = release.came_without(&item.id);
            let said = if without.is_some() || item.releases.contains(id) {
                without
            } else {
                let left = item.trail.windows(2).rev().find(|step| {
                    let (before, now) = (&step[0], &step[1]);
                    before.releases.contains(id)
                        && !now.releases.contains(id)
                        && (release.out_at().is_none() || !carried)
                        && ![LATER, DROPPED].contains(&now.state.as_str())
                });
                left.map(|step| &step[1].said)
            };
            if let Some(said) = said {
                all.push(Happened {
                    item: &item.id,
                    release: id,
                    ..Happened::new("slipped", said)
                });
            }
        }
    }
}
