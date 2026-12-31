//! What a title and a description keep when two people change one at the same moment.
//!
//! A change that sets a text says which versions of it its writer was given. So a text has the versions that nobody
//! has written over: the latest is the one shown, and any other stands beside it until somebody settles it. A change
//! from before says nothing of that and takes every version away.

use serde::{Deserialize, Serialize};

use crate::change::{Change, Fields};
use crate::decisions::MAX_NAMED;
use crate::elsewhere::Theirs;
use crate::item::Item;
use crate::people::Who;
use crate::time::Instant;

/// How many versions of one text stand beside the one shown; more are in the item's history alone.
pub const MAX_BESIDE: usize = 8;

/// The versions that the writer of a change was given of each text it sets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Over {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Vec<String>>,
    /// The decisions whose next this change settles, which says anew what the item waits on ([`crate::decisions`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

/// One version of a text, by the eight characters that end the name of the file of the change that wrote it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TextVersion {
    pub version: String,
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    pub text: String,
    /// That it was written in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<Theirs>,
    /// The names of the versions with the very same words that this one took the place of: who read one of those has
    /// read this.
    #[serde(skip)]
    also: Vec<String>,
}

impl TextVersion {
    fn is_in(&self, names: &[String]) -> bool {
        names.contains(&self.version) || self.also.iter().any(|name| names.contains(name))
    }
}

pub(crate) fn valid_version(name: &str) -> bool {
    name.len() == 8 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Keeps of what a change names what can be a version, once.
pub(crate) fn clean_versions(named: Option<&mut Vec<String>>) {
    let Some(named) = named else { return };
    let mut clean: Vec<String> = Vec::new();
    for name in named.drain(..) {
        if valid_version(&name) && !clean.contains(&name) && clean.len() <= MAX_BESIDE {
            clean.push(name);
        }
    }
    *named = clean;
}

impl Over {
    pub(crate) fn sanitize(&mut self) {
        clean_versions(self.title.as_mut());
        clean_versions(self.description.as_mut());
        let mut next: Vec<String> = Vec::new();
        for name in self.next.drain(..) {
            if valid_version(&name) && !next.contains(&name) && next.len() < MAX_NAMED {
                next.push(name);
            }
        }
        self.next = next;
    }

    /// What a change of these texts of an item is written over: the version of each that is shown.
    pub(crate) fn shown(item: &Item, set: &Fields) -> Option<Self> {
        let named = |version: &str| {
            let version = (!version.is_empty()).then(|| version.to_owned());
            version.into_iter().collect::<Vec<_>>()
        };
        let over = Self {
            title: set.title.as_ref().map(|_| named(&item.title_version)),
            description: set.description.as_ref().map(|_| named(&item.description_version)),
            next: set
                .waits_on
                .as_ref()
                .map_or_else(Vec::new, |_| item.next_settled()),
        };
        (over != Self::default()).then_some(over)
    }
}

/// Who wrote a text, and when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Writer {
    pub at: Instant,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// That it was written in another tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs: Option<Theirs>,
}

/// What an act and the app's pages ask of a text's versions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Standing {
    /// The names of each version that nobody has written over, the one shown first, and its own name before those of the
    /// same words.
    names: Vec<Vec<String>>,
    /// Who wrote the one shown, while others stand beside it.
    pub(crate) by: Option<Writer>,
    /// How many texts there have been: one that was kept of several is no other.
    pub(crate) turns: usize,
}

impl Standing {
    /// Whether a version stands there that the names leave out.
    pub(crate) fn unread(&self, named: &[String]) -> bool {
        let is_named = |of: &Vec<String>| of.iter().any(|name| named.contains(name));
        !self.names.iter().all(is_named)
    }

    /// Every version there is, which is what the change that settles them is written over.
    pub(crate) fn all(&self) -> Vec<String> {
        self.names.iter().filter_map(|of| of.first().cloned()).collect()
    }
}

/// A text as it once stood, under whoever wrote it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Had {
    #[serde(flatten)]
    pub text: TextVersion,
    /// The version its writer had, which can be an earlier one than the last before it. Empty: there was none. None:
    /// the change does not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub over: Option<String>,
    /// Who chose it, word for word, of several that stood beside each other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<Writer>,
    /// It stood beside another until somebody chose, and other words were chosen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_kept: bool,
    /// It stands beside the one shown, and nobody has chosen yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_beside: bool,
    /// Its name, and those of the changes that wrote the same words again.
    #[serde(skip)]
    names: Vec<String>,
}

/// One change of a text: the change, who made it, the text it wrote and the versions it names.
pub(crate) type Wrote<'a> = (&'a Change, Who, &'a String, Option<&'a Vec<String>>);

/// Every text that these changes gave, in the order in which they came to be shown: the last is shown now.
pub(crate) fn every_text<'a>(wrote: impl Iterator<Item = Wrote<'a>>) -> Vec<Had> {
    let mut standing = Versions::default();
    let mut all: Vec<Had> = Vec::new();
    let of = |all: &[Had], version: &String| all.iter().rposition(|had| had.names.contains(version));
    for (change, by, text, named) in wrote {
        let last = standing.all.len().saturating_sub(1);
        // Of what had another beside it, which ones this one says something of. Whoever had read several chose between
        // them. A Brigade from before took away unseen what stood beside the one shown.
        let kept = standing.kept(text, named).map(|had| had.version.clone());
        let chose = standing.chooses(named);
        let was = standing.all.iter().enumerate().filter(|_| last > 0);
        let was: Vec<String> = was
            .filter(|(at, had)| {
                had.text != *text && named.map_or(*at < last, |named| chose && had.is_in(named))
            })
            .map(|(_, had)| had.version.clone())
            .collect();
        let over = named.filter(|_| !all.is_empty()).and_then(|named| {
            let had = named.iter().filter_map(|version| of(&all, version)).max();
            let version = had.map(|at| all[at].text.version.clone());
            version.or_else(|| named.is_empty().then(String::new))
        });
        let turns = standing.turns;
        standing.write(Some(text), named, change, &by);
        for version in was {
            if let Some(at) = of(&all, &version) {
                all[at].not_kept = true;
            }
        }
        let name = change.version().to_owned();
        if let Some(at) = kept.and_then(|version| of(&all, &version)) {
            let mut had = all.remove(at);
            had.names.push(name);
            had.kept = Some(Writer {
                at: change.at,
                by: by.name,
                by_id: by.id,
                session: change.session.clone(),
                theirs: None,
            });
            all.push(had);
        } else if standing.turns > turns {
            all.extend(standing.all.last().map(|text| Had {
                text: text.clone(),
                over,
                kept: None,
                not_kept: false,
                is_beside: false,
                names: vec![name],
            }));
        } else if let Some(had) = all.last_mut() {
            had.names.push(name);
        }
    }
    let beside = standing.all.split_last().map_or(&[][..], |(_, beside)| beside);
    for one in beside {
        if let Some(at) = of(&all, &one.version) {
            all[at].is_beside = true;
        }
    }
    all
}

/// A text's versions that nobody has written over, oldest first: the last is the one shown.
#[derive(Default)]
pub(crate) struct Versions {
    all: Vec<TextVersion>,
    turns: usize,
}

impl Versions {
    /// Whether whoever names these had read more than one that stands, and so chose between them.
    fn chooses(&self, named: Option<&Vec<String>>) -> bool {
        named.is_some_and(|named| self.all.iter().filter(|had| had.is_in(named)).count() > 1)
    }

    /// The one that such a writer chose word for word. Who comes upon the same words without having read them wrote
    /// them, and so did whoever chose that nothing is to stand there.
    fn kept(&self, text: &str, named: Option<&Vec<String>>) -> Option<&TextVersion> {
        let named = named.filter(|_| !text.is_empty() && self.chooses(named))?;
        self.all.iter().find(|had| had.text == text && had.is_in(named))
    }

    /// Puts what a change wrote on top, over the versions it names or over all of them, and says whether that settled
    /// a text that had several. One with the same words as another is no other version. What is more than
    /// [`MAX_BESIDE`] is gone from here for good, the oldest first, so that settling the others brings none of it back.
    pub(crate) fn write(
        &mut self,
        text: Option<&String>,
        named: Option<&Vec<String>>,
        change: &Change,
        by: &Who,
    ) -> bool {
        let Some(text) = text else { return false };
        let several = self.all.len() > 1;
        let shown = self.all.last().map_or("", |shown| &shown.text);
        self.turns += usize::from(shown != text && self.kept(text, named).is_none());
        let mut also = Vec::new();
        if let Some(named) = named {
            for mut had in std::mem::take(&mut self.all) {
                if had.text == *text {
                    also.push(had.version);
                    also.append(&mut had.also);
                } else if !had.is_in(named) {
                    self.all.push(had);
                }
            }
            self.all.drain(..self.all.len().saturating_sub(MAX_BESIDE));
        } else {
            self.all.clear();
        }
        self.all.push(TextVersion {
            version: change.version().to_owned(),
            at: change.at,
            by: by.name.clone(),
            by_id: by.id.clone(),
            session: change.session.clone(),
            text: text.clone(),
            theirs: change.theirs.clone(),
            also,
        });
        named.is_some() && several && self.all.len() == 1
    }

    /// The name of the version shown, empty for a text nobody wrote, and the ones beside it, the latest first.
    pub(crate) fn told(mut self) -> (String, Vec<TextVersion>, Standing) {
        self.all.reverse();
        let names = |one: &TextVersion| {
            let own = std::iter::once(&one.version);
            own.chain(&one.also).cloned().collect()
        };
        let mut standing = Standing {
            names: self.all.iter().map(names).collect(),
            by: None,
            turns: self.turns,
        };
        if self.all.is_empty() {
            return (String::new(), self.all, standing);
        }
        let shown = self.all.remove(0);
        standing.by = (!self.all.is_empty()).then_some(Writer {
            at: shown.at,
            by: shown.by,
            by_id: shown.by_id,
            session: shown.session,
            theirs: shown.theirs,
        });
        (shown.version, self.all, standing)
    }
}
