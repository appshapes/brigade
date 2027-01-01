//! Names of Jira's that do not fit here as they are.

use std::collections::BTreeMap;

use brigade_board::text::{line, without_case};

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
}
