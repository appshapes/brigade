//! A change's JSON, read as the Go side's `encoding/json/v2` reads it: no member twice at any depth, `null`
//! for a member's zero, an unknown member ignored, a wrong type refused.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

use crate::time::Instant;

/// The members of one object, each as the text it arrived as; [`Members::parse`] has seen that no name is twice.
pub struct Members<'a>(BTreeMap<String, &'a RawValue>);

impl<'de: 'a, 'a> Deserialize<'de> for Members<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Members<'de>;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Members<'de>, A::Error> {
                let mut members = BTreeMap::new();
                while let Some((name, value)) = map.next_entry::<String, &'de RawValue>()? {
                    members.insert(name, value);
                }
                Ok(Members(members))
            }
        }
        deserializer.deserialize_map(Reader)
    }
}

/// How deep a document nests at most, as Go's decoder has it.
const DEEPEST: usize = 10_000;

/// Whether no object at any depth names a member twice and every text is one. The document is well formed
/// already, so one pass over its brackets and its texts is enough: the file is anyone's, and its cost has to be
/// its length and nothing more.
fn sound(document: &str) -> bool {
    // For each open object the names it has; none for a list.
    let mut open: Vec<Option<BTreeSet<String>>> = Vec::new();
    let bytes = document.as_bytes();
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let from = at;
        at += 1;
        match byte {
            b'{' | b'[' => {
                if open.len() >= DEEPEST {
                    return false;
                }
                open.push((*byte == b'{').then(BTreeSet::new));
            }
            b'}' | b']' => {
                open.pop();
            }
            b'"' => {
                while bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
                let Ok(text) = serde_json::from_str::<String>(&document[from..at]) else {
                    return false;
                };
                let named = document[at..].trim_start().starts_with(':');
                if let (true, Some(Some(names))) = (named, open.last_mut())
                    && !names.insert(text)
                {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// A text that is no document of the expected shape.
pub struct Malformed;

impl<'a> Members<'a> {
    /// Reads one document.
    pub fn parse(text: &'a [u8]) -> Result<Self, Malformed> {
        let text = std::str::from_utf8(text).map_err(|_| Malformed)?;
        let members = serde_json::from_str(text).map_err(|_| Malformed)?;
        if sound(text) { Ok(members) } else { Err(Malformed) }
    }

    /// A member; `None` when it is absent or `null`.
    pub fn get<T: Deserialize<'a>>(&self, name: &str) -> Result<Option<T>, Malformed> {
        match self.0.get(name) {
            None => Ok(None),
            Some(value) => serde_json::from_str(value.get()).map_err(|_| Malformed),
        }
    }

    /// Whether a member is there and not `null`.
    pub fn has(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|value| value.get() != "null")
    }

    /// A whole number; `None` when it is absent or `null`. Go reads `-0` as one, and serde as a fraction.
    pub fn integer(&self, name: &str) -> Result<Option<i64>, Malformed> {
        if self.0.get(name).is_some_and(|value| value.get() == "-0") {
            return Ok(Some(0));
        }
        self.get(name)
    }

    /// A text; empty when it is absent or `null`.
    pub fn text(&self, name: &str) -> Result<String, Malformed> {
        Ok(self.get(name)?.unwrap_or_default())
    }

    /// A time that may be left out: `None` when it is absent, `null` or Go's "no time".
    pub fn time(&self, name: &str) -> Result<Option<Instant>, Malformed> {
        self.get::<String>(name)?
            .map(|text| Instant::read(&text).ok_or(Malformed))
            .transpose()
            .map(|time| time.filter(|time| *time != Instant::NONE))
    }

    /// The objects of a list; none when it is absent or `null`. A `null` among them is an empty object.
    pub fn objects(&self, name: &str) -> Result<Vec<Members<'a>>, Malformed> {
        let values: Vec<Option<Members<'a>>> = self.get(name)?.unwrap_or_default();
        Ok(values
            .into_iter()
            .map(|value| value.unwrap_or(Members(BTreeMap::new())))
            .collect())
    }

    /// The texts of the whole object by their names. A `null` among them is an empty text.
    pub fn all_words(&self) -> Result<BTreeMap<String, String>, Malformed> {
        let names = self.0.keys();
        names
            .map(|name| Ok((name.to_string(), self.text(name)?)))
            .collect()
    }

    /// The texts of an object by their names; none when it is absent or `null`. A `null` among them is an empty text.
    pub fn words(&self, name: &str) -> Result<BTreeMap<String, String>, Malformed> {
        let words: Option<BTreeMap<String, Option<String>>> = self.get(name)?;
        let words = words.unwrap_or_default().into_iter();
        Ok(words
            .map(|(name, word)| (name, word.unwrap_or_default()))
            .collect())
    }

    /// The texts of a list; `None` when it is absent or `null`. A `null` among them is an empty text.
    pub fn texts(&self, name: &str) -> Result<Option<Vec<String>>, Malformed> {
        let values: Option<Vec<Option<String>>> = self.get(name)?;
        Ok(values.map(|values| values.into_iter().map(Option::unwrap_or_default).collect()))
    }
}
