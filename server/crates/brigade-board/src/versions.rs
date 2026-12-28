//! What a title and a description keep when two people change one at the same moment.
//!
//! A change that sets a text says which versions of it its writer was given. So a text has the versions that nobody
//! has written over: the latest is the one shown, and any other stands beside it until somebody settles it. A change
//! from before says nothing of that and takes every version away.

use serde::{Deserialize, Serialize};

use crate::change::{Change, Fields};
use crate::decisions::MAX_NAMED;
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
}

/// What an act and the app's pages ask of a text's versions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Standing {
    /// The names of each version that nobody has written over, the one shown first, and its own name before those of the
    /// same words.
    names: Vec<Vec<String>>,
    /// Who wrote the one shown, while others stand beside it.
    pub(crate) by: Option<Writer>,
    /// How often the text became another.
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

/// A text as it once stood.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Had {
    #[serde(flatten)]
    pub text: TextVersion,
    /// It stood beside another until somebody chose, and other words were chosen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_kept: bool,
}

/// One change of a text: the change, who made it, the text it wrote and the versions it names.
pub(crate) type Wrote<'a> = (&'a Change, Who, &'a String, Option<&'a Vec<String>>);

/// Every text that these changes gave, oldest first: the last is the one shown.
pub(crate) fn every_text<'a>(wrote: impl Iterator<Item = Wrote<'a>>) -> Vec<Had> {
    let mut standing = Versions::default();
    let mut all: Vec<Had> = Vec::new();
    for (change, by, text, named) in wrote {
        let last = standing.all.len().saturating_sub(1);
        // Of what had another beside it: its name, and whether it was the one shown.
        let was = standing.all.iter().enumerate();
        let was: Vec<(String, bool)> = was
            .filter(|(_, had)| last > 0 && had.text != *text)
            .map(|(at, had)| (had.version.clone(), at == last))
            .collect();
        let turns = standing.turns;
        let settled = standing.write(Some(text), named, change, &by);
        for (version, was_shown) in was {
            // Whoever writes over the one shown alone chose nothing: the others stand there still.
            let gone = standing.all.iter().all(|had| had.version != version);
            if gone && (settled || !was_shown) {
                let of = all.iter_mut().rfind(|had| had.text.version == version);
                if let Some(had) = of {
                    had.not_kept = true;
                }
            }
        }
        if let Some(text) = standing.all.last().filter(|_| standing.turns > turns) {
            all.push(Had {
                text: text.clone(),
                not_kept: false,
            });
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
        self.turns += usize::from(shown != text);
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
        });
        (shown.version, self.all, standing)
    }
}
