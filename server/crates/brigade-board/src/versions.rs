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

/// A text's versions that nobody has written over, oldest first: the last is the one shown.
#[derive(Default)]
pub(crate) struct Versions(Vec<TextVersion>);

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
        let several = self.0.len() > 1;
        let mut also = Vec::new();
        if let Some(named) = named {
            for mut had in std::mem::take(&mut self.0) {
                if had.text == *text {
                    also.push(had.version);
                    also.append(&mut had.also);
                } else if !had.is_in(named) {
                    self.0.push(had);
                }
            }
            self.0.drain(..self.0.len().saturating_sub(MAX_BESIDE));
        } else {
            self.0.clear();
        }
        self.0.push(TextVersion {
            version: change.version().to_owned(),
            at: change.at,
            by: by.name.clone(),
            by_id: by.id.clone(),
            session: change.session.clone(),
            text: text.clone(),
            also,
        });
        named.is_some() && several && self.0.len() == 1
    }

    /// The name of the version shown, empty for a text nobody wrote, and the ones beside it, the latest first.
    pub(crate) fn told(mut self) -> (String, Vec<TextVersion>) {
        let shown = self.0.pop().map_or_else(String::new, |shown| shown.version);
        self.0.reverse();
        (shown, self.0)
    }
}
