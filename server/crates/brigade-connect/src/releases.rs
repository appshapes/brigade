//! The name that a release of another tool has here. The board's own rules for one are in `brigade_board::releases`.

use brigade_board::change::valid_id;
use brigade_board::releases::MAX_RELEASE;
use brigade_board::text::{line, same_without_case};

use crate::arrive::{cut_at_a_word, name_of};
use crate::jira::shape::SourceRelease;

/// The names, in the order of the releases. Where two would have one name, the epic's key goes in front, or the version's id.
#[must_use]
pub fn names(all: &[SourceRelease]) -> Vec<String> {
    let mut names = Vec::new();
    for one in all {
        let front = if one.key.is_empty() { &one.id } else { &one.key };
        names.push(fits(&one.name, front, &names));
    }
    names
}

/// A name that a release here can have, and none of `taken` has. `front` tells it from another of the same name there.
fn fits(whole: &str, front: &str, taken: &[String]) -> String {
    let is_day = |name: &str| {
        let is_right = |(at, byte): (usize, u8)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        };
        name.len() == 10 && name.bytes().enumerate().all(is_right)
    };
    let is_free = |name: &String| !name.is_empty() && !taken.iter().any(|had| same_without_case(had, name));
    let name = name_of(&whole.replace(',', " "), usize::MAX, "");
    let is_word = ["none", "before"]
        .iter()
        .any(|word| same_without_case(word, &name));
    let name = match is_day(&name) || is_word || valid_id(&name) {
        true => format!("Release {name}"),
        false => name,
    };
    let cut = |name: &str| cut_at_a_word(name, MAX_RELEASE);
    let with_front = || cut(line(&format!("{front} {name}")).as_str());
    let numbered = (2..).map(|nth| cut(&format!("Release {front} {nth}")));
    let mut all = Some(cut(&name)).into_iter().chain([with_front()]).chain(numbered);
    all.find(is_free).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_has_a_name_that_the_board_takes() {
        let taken = ["1.8".to_owned(), "QUAY-9 1.8".to_owned()];
        let long = "Nobody has to call the harbour for their money any more";
        for (whole, front, name) in [
            ("1.9", "QUAY-9", "1.9"),
            ("  Tickets,  prams, and vans ", "QUAY-9", "Tickets prams and vans"),
            ("2026-10-17", "QUAY-9", "Release 2026-10-17"),
            ("None", "QUAY-9", "Release None"),
            ("0123456789abcdef", "QUAY-9", "Release 0123456789abcdef"),
            ("1.8", "10041", "10041 1.8"),
            ("1.8", "QUAY-9", "Release QUAY-9 2"),
            (",", "QUAY-9", "QUAY-9"),
            (long, "QUAY-9", "Nobody has to call the harbour for their money…"),
        ] {
            assert_eq!(fits(whole, front, &taken), name, "{whole}");
        }
        let had = [fits(long, "QUAY-9", &[])];
        let next = fits(long, "QUAY-12", &had);
        assert_eq!(next, "QUAY-12 Nobody has to call the harbour for…");
        assert!(next.chars().count() <= MAX_RELEASE);
    }
}
