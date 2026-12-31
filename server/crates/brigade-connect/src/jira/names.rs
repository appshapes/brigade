//! Names of Jira's that do not fit here as they are.

use std::collections::BTreeMap;

use brigade_board::change::valid_id;
use brigade_board::releases::MAX_RELEASE;
use brigade_board::text::{line, same_without_case, without_case};

use crate::arrive::{cut_at_a_word, name_of};

/// Whether a name has a mail address in it: Jira calls somebody so who was invited and has not said a name yet.
pub(super) fn has_address(name: &str) -> bool {
    name.split_whitespace().any(|word| {
        let parts = word.trim_start_matches('@').split_once('@');
        parts.is_some_and(|(who, at)| !who.is_empty() && at.contains('.'))
    })
}

/// The names of people, by their ids: a number stands behind each of those who have one name, because Jira says nothing else that tells
/// them apart. `all` is in the order in which they are to be counted, each once.
pub(super) fn of_people(all: &[(&str, &str)]) -> BTreeMap<String, String> {
    let shown = |name: &str| match has_address(name) {
        true => String::new(),
        false => line(name),
    };
    let mut same: BTreeMap<String, usize> = BTreeMap::new();
    for (_, name) in all {
        *same.entry(without_case(&shown(name))).or_default() += 1;
    }
    same.retain(|name, many| !name.is_empty() && *many > 1);
    let mut last: BTreeMap<String, usize> = BTreeMap::new();
    let one = |(id, name): &(&str, &str)| {
        let name = shown(name);
        let small = without_case(&name);
        let name = match same.contains_key(&small) {
            true => {
                let nth = last.entry(small).or_default();
                *nth += 1;
                format!("{name} (Jira {nth})")
            }
            false => name,
        };
        ((*id).to_owned(), name)
    };
    all.iter().map(one).collect()
}

/// A name that a release here can have, and none of `taken` has. `front` tells it from another of the same name there.
pub(super) fn of_release(whole: &str, front: &str, taken: &[String]) -> String {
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
    let fits = |name: &str| cut_at_a_word(name, MAX_RELEASE);
    let with_front = || fits(line(&format!("{front} {name}")).as_str());
    let numbered = (2..).map(|nth| fits(&format!("Release {front} {nth}")));
    let mut all = Some(fits(&name))
        .into_iter()
        .chain([with_front()])
        .chain(numbered);
    all.find(is_free).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_people_of_one_name_are_told_apart_and_no_address_is_a_name() {
        let all = [
            ("1", "Mira Lund"),
            ("2", "Tomas Reed"),
            ("3", "mira  lund"),
            ("4", "kim@quay.example"),
            ("5", "ola@quay.example"),
        ];
        let names = of_people(&all);
        let names: Vec<&str> = names.values().map(String::as_str).collect();
        assert_eq!(
            names,
            ["Mira Lund (Jira 1)", "Tomas Reed", "mira lund (Jira 2)", "", ""]
        );
        for is in ["kim@quay.example", "Kim kim@quay.example", "@kim@quay.example"] {
            assert!(has_address(is), "{is}");
        }
        for is in ["Kim", "@kim", "Kim @ home", "a@b", "kim at quay.example"] {
            assert!(!has_address(is), "{is}");
        }
    }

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
            assert_eq!(of_release(whole, front, &taken), name, "{whole}");
        }
        let had = [of_release(long, "QUAY-9", &[])];
        let next = of_release(long, "QUAY-12", &had);
        assert_eq!(next, "QUAY-12 Nobody has to call the harbour for…");
        assert!(next.chars().count() <= MAX_RELEASE);
    }
}
