//! What Jira answers. Nothing outside this module knows a member of Jira's, or a word of its own.
//!
//! What was seen of a real Jira is in section 12 of `.context/plans/jira-sync.md`. A member that is missing or `null` is as good
//! as empty.

/// A struct of members that may each be missing or `null`.
macro_rules! members {
    ($name:ident { $($member:ident $(= $theirs:literal)?: $type:ty),* $(,)? }) => {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct $name {
            $($(#[serde(rename = $theirs)])? #[serde(deserialize_with = "or_none")] $member: $type,)*
        }
    };
}

pub mod text;

/// Whether a name has a mail address in it: Jira calls somebody so who was invited and has not said a name yet.
fn has_address(name: &str) -> bool {
    name.split_whitespace().any(|word| {
        let parts = word.trim_start_matches('@').split_once('@');
        parts.is_some_and(|(who, at)| !who.is_empty() && at.contains('.'))
    })
}
