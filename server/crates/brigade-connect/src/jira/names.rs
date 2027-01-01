//! Names of Jira's that do not fit here as they are.

/// Whether a name has a mail address in it: Jira calls somebody so who was invited and has not said a name yet.
pub(super) fn has_address(name: &str) -> bool {
    name.split_whitespace().any(|word| {
        let parts = word.trim_start_matches('@').split_once('@');
        parts.is_some_and(|(who, at)| !who.is_empty() && at.contains('.'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_address_is_a_name() {
        for is in ["kim@quay.example", "Kim kim@quay.example", "@kim@quay.example"] {
            assert!(has_address(is), "{is}");
        }
        for is in ["Kim", "@kim", "Kim @ home", "a@b", "kim at quay.example"] {
            assert!(!has_address(is), "{is}");
        }
    }
}
