//! What changed for a project since a moment: for whoever comes back to its page
//! (`internal/harness/workitem/changed.go`).

use serde::Serialize;

use crate::board::Board;
use crate::decisions::{DecisionRef, QUESTION, TAKEN_BACK, decisions};
use crate::item::{Comment, Item};
use crate::marks::{SAME, Said};
use crate::projects::Project;
use crate::stands::{DONE, DROPPED, ENDED, LATER, ON_THE_LISTS};
use crate::time::Instant;

/// The most of it that one answer has, the latest.
pub const MAX_HAPPENED: usize = 500;

/// How many entries on work items an answer has at most: several times those of the fullest day that a board of ours had.
pub const MAX_WRITTEN: usize = 2000;

/// One thing that changed, and what it is about: a requirement, with a mark's word in `is`, `new` for a
/// demand that was made then and not changed, or a doubt's cause, a work item or a release, or the `project` itself, with
/// what became of it in `is`. A work item that slipped, or that breaks a requirement, has both.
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
    /// The version of a `decided`, whose kind is in `is`.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub decision: &'a str,
    /// The decision that a mark or a demand says it follows from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided: Option<&'a DecisionRef>,
    #[serde(flatten)]
    pub said: Said,
}

/// One work item of a project that nobody has to do now: how it stands, the roadmap item it is under, and since when and by
/// whose word it stands so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Finished<'a> {
    pub item: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub under: &'a str,
    pub is: &'static str,
    #[serde(flatten)]
    pub said: Said,
}

impl<'a> Happened<'a> {
    /// What orders two of one moment.
    fn about(&self) -> [&str; 6] {
        [
            self.what,
            self.requirement,
            self.item,
            self.release,
            self.is,
            self.decision,
        ]
    }

    fn new(what: &'static str, said: &Said) -> Self {
        Self {
            what,
            requirement: "",
            is: "",
            item: "",
            release: "",
            decision: "",
            decided: None,
            said: said.clone(),
        }
    }

    /// Each decision among the comments of what `about` names, and none that was taken back.
    fn decided(about: &Self, comments: &'a [Comment]) -> Vec<Self> {
        let said = decisions(comments)
            .filter(|one| one.kind != QUESTION && !["", TAKEN_BACK].contains(&one.reading.reads));
        said.map(|one| Self {
            what: "decided",
            is: one.kind,
            decision: &one.version,
            said: one.said.clone(),
            ..about.clone()
        })
        .collect()
    }
}

impl Board {
    /// What changed for the project from that moment on, the latest first: the marks that were set and stand, and none
    /// that is said ahead, the answers that one is still so, what was taken back, the demands that are new or ask for something else, the
    /// releases that came out, what a release came out without or lost while it was planned, the work that came to break a
    /// requirement and put no mark in doubt by it, each thing that put a mark in doubt which nobody has answered yet, and
    /// the roadmap items that ended or were put off, and what was decided on the project, on its requirements and in its
    /// work, and the comments on a requirement, and what became of the project's own name and texts. A work item is said once for each, as it stands now: what was opened again since is none.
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
                decided: one.record.made_from.as_ref(),
                ..of("demanded", &one.record.made)
            });
            all.extend(one.edits.iter().map(|edit| Happened {
                decided: edit.decided.as_ref(),
                ..of("demanded", &edit.said)
            }));
            all.extend(Happened::decided(&of("", &Said::default()), &one.record.comments));
            let plain = one.record.comments.iter().filter(|had| had.decision.is_none());
            all.extend(plain.map(|had| {
                let said = Said {
                    at: had.at,
                    by: had.by.clone(),
                    by_id: had.by_id.clone(),
                    session: had.session.clone(),
                    theirs: had.theirs.clone(),
                };
                of("commented", &said)
            }));
            let marks = one
                .marks
                .iter()
                .filter(|mark| (mark.is == SAME || one.takes_back(mark) || mark.confirmed) && !mark.gone());
            all.extend(marks.map(|mark| Happened {
                is: &mark.is,
                decided: mark.decided.as_ref(),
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
        if let Some(project) = self.project(id) {
            let about = Happened::new("", &Said::default());
            all.extend(Happened::decided(&about, &project.record.comments));
            all.push(Happened {
                is: "new",
                decided: project.record.made_from.as_ref(),
                ..Happened::new("project", &project.record.made)
            });
            all.extend(project.rewritten.iter().map(|one| Happened {
                is: one.is,
                decided: one.decided.as_ref(),
                ..Happened::new("project", &one.said)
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
            } else if release.was_out() {
                all.push(Happened {
                    release: &release.record.id,
                    ..Happened::new("not_out", &release.out)
                });
            }
        }
        for item in items {
            let is_in = self
                .project_of(item)
                .is_some_and(|project| project.record.id == id);
            if is_in {
                let about = Happened {
                    item: &item.id,
                    ..Happened::new("", &Said::default())
                };
                all.extend(Happened::decided(&about, &item.comments));
            }
            let mine = is_in && item.is_roadmap();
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

    /// The work of the project that was finished, dropped or put off from that moment on and is so still, the latest first;
    /// at most [`MAX_HAPPENED`] of it belong in an answer, beside what [`Self::changed`] has. A roadmap item is there, and what
    /// one that is put off holds back is told by its own line there. Who said it is whoever moved it to the list for finished
    /// work, and not who closed it later.
    #[must_use]
    pub fn finished_since(&self, project: &Project, from: Instant) -> Vec<Finished<'_>> {
        let is_mine = |item: &&Item| {
            let of = self.project_of(item);
            !item.is_roadmap() && of.is_some_and(|of| of.record.id == project.record.id)
        };
        let all = self.items().filter(is_mine).filter_map(|item| {
            let is = self.stands_by_itself(&item.state, &item.list);
            (is != ON_THE_LISTS).then(|| Finished {
                item: &item.id,
                under: self.roadmap_of(item).map_or("", |above| &above.id),
                is,
                said: self.turned(item, false),
            })
        });
        let mut all: Vec<_> = all.filter(|one| one.said.at >= from).collect();
        all.sort_by(|a, b| b.said.at.cmp(&a.said.at).then_with(|| a.item.cmp(b.item)));
        all
    }

    /// When the item last slipped out of each release of the project: the release came out without it, or the item left
    /// it, also by being put off or dropped. What a release carried is in it. No clock is asked: a publish names its moment
    /// first and then moves what is unfinished.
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
