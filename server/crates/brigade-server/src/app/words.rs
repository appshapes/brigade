//! What a person reads when something was not done: one sentence for each refusal, by its code and its reason.
//!
//! The rules in `brigade-core` answer the commands too, whose reader is a session, so their words stay as they are and
//! the app's are here. A message that is a sentence already was written for a person where it was made.

use brigade_core::{Code, Error};

/// The words for a refusal; none when nobody wrote any.
fn sentence(code: Code, reason: &str, field: &str) -> Option<&'static str> {
    Some(match (code, reason, field) {
        (Code::Unauthenticated, _, _) => "Sign in to go on.",
        (Code::Unauthorized, "not_owner", _) => "Only an owner of the team can do that.",
        (Code::Unauthorized, "not_yours", _) => {
            "Only they themselves or an owner of the team can say what the board shows somebody as."
        }
        (Code::Unauthorized, _, _) => {
            "You are not let in to this team's board. If somebody removed you, ask an owner of the team for a new link."
        }
        (Code::NotFound, "no_such_work_item", _) => "The board has no such work item.",
        (Code::NotFound, "no_such_project", _) => "The board has no such project.",
        (Code::NotFound, "no_such_requirement", _) => "The project has no such requirement.",
        (Code::NotFound, _, _) => "This server has nothing of that kind. Load the page again.",

        (Code::Conflict, "no_board", _) => {
            "This team has no board on this server yet. It comes with the next session of a member."
        }
        (Code::Conflict, "link_used", _) => {
            "This link was used: it lets one person in, once. If that was you, sign in without it."
        }
        (Code::Conflict, "link_over", _) => {
            "This link is over: it ran out, or was taken back. Ask for a new one."
        }
        (Code::Conflict, "link_ended", _) => {
            "This link lets nobody in: it was used, it ended, or whoever made it took it back or is let in no more. Ask \
             for a new one."
        }
        (Code::Conflict, "person_removed", _) => {
            "An owner of the team removed this person from the board, and only an owner lets them in again."
        }
        (Code::Conflict, "too_many_links", _) => {
            "The team has as many open invitations as it can have. Withdraw one, or wait until one ends."
        }
        (Code::Conflict, "has_account", _) => "That person has signed in already and needs no link.",
        (Code::Conflict, "unknown_account", _) => {
            "This account is in no team here. Ask somebody in the team for a link."
        }
        (Code::Conflict, "other_account", _) => {
            "The person this link is for signs in with another account. Sign in with that one, or ask an owner of the team."
        }
        (Code::Conflict, "is_two_persons", _) => {
            "The team has one owner, and only the computer that this link comes from says who that is. You signed in as \
             somebody else in the team, so the computer would have become theirs, and nobody would own the team."
        }
        (Code::Conflict, "account_taken", _) => {
            "This account is in the team already. If that person is you too, ask an owner of the team to join the two."
        }
        (Code::Conflict, "too_many_stars", _) => {
            "You have starred as much as the side bar holds. Take a star away first."
        }
        (Code::Conflict, "name_taken", _) => "Somebody else in the team has that name, or had it.",
        (Code::Conflict, "nobody_yet", _) => {
            "The board does not know yet who you are: an owner of the team has to say so first."
        }
        (Code::Conflict, "last_owner", _) => "A team keeps at least one owner. Make somebody else one first.",
        (Code::Conflict, "not_known_yet", _) => {
            "An owner is somebody who has signed in, or has a computer that is theirs for certain, and whose name is \
             confirmed. Nothing was changed."
        }
        (Code::Conflict, "is_a_gateway", _) => "That is a gateway and no person. Nothing was changed.",
        (Code::Conflict, "people", _) => "The team has as many people as it can have.",

        (Code::InvalidInput, _, "picture") => "The server does not take this picture. Choose another one.",
        (Code::InvalidInput, "invalid_value", "people") => {
            "Somebody you chose is not in the team any more. Nothing was changed."
        }
        (Code::InvalidInput, "too_long", "says") => "A description has 80 characters at most.",
        (Code::InvalidInput, "too_long", _) => "That is more text than the server takes at once.",
        (Code::InvalidInput, _, "origin") => {
            "This page was opened under another address than the server's own. Open the board at the address that its \
             operator gave you."
        }
        (Code::InvalidInput, "nothing_to_read", "says") => "There is nothing to read in that description.",
        (Code::InvalidInput, "secret_shaped", _) => {
            "This looks like it has a password or a key in it, and the whole team can read the board. Take it out."
        }
        (Code::InvalidInput, "nothing_to_read", _) => "There is nothing to read in that name.",
        (Code::InvalidInput, _, "name") => "Say who it is for.",
        (Code::InvalidInput, _, "person_id") => {
            "That person cannot be chosen: they are not in the team, or they own it."
        }
        (Code::InvalidInput, _, "invitation_id") => {
            "That invitation is not open any more: somebody used it, it ended, or it was withdrawn."
        }
        (Code::Conflict, "left_team", _) => "This account is not in the team any more.",
        (Code::InvalidInput, _, "mine") => "Say first that the link is yours.",
        (Code::InvalidInput, "malformed_json", _) => {
            "The server could not read what this page sent, so nothing was changed. If you wrote or pasted a text, there is \
             something in it that is no character: take it out and try again."
        }
        (Code::InvalidInput, _, "lines") => {
            "That was settled meanwhile, or two of the lines say different things. Look at the list as it is now."
        }
        (Code::InvalidInput, _, "into" | "principal_ref") => {
            "That is not in the team any more. Load the page again."
        }
        (Code::InvalidInput, "required" | "invalid_value" | "out_of_range", _) => {
            "This page asked for something that the server does not take. Load the page again."
        }

        (Code::RateLimited, "board_bytes", _) => {
            "You have written as much in this hour as the server takes. What you did is sent again by itself."
        }
        (Code::RateLimited, "waiting", _) => {
            "The board is open in as many places as the server keeps up with. It goes on here in a moment."
        }
        (Code::Unavailable, _, _) => "The server cannot answer just now. Try again in a moment.",
        (Code::Internal, _, _) => "Something went wrong on the server.",
        _ => return None,
    })
}

fn is_sentence(message: &str) -> bool {
    message.ends_with('.') && message.starts_with(|first: char| first.is_uppercase())
}

/// A refusal in words for a person.
pub fn said(mut error: Error) -> Error {
    if !is_sentence(&error.message) {
        let detail = |name| error.details.get(name).map_or("", String::as_str);
        if detail("reason") == "files_an_hour" {
            let minutes = error.retry_after_ms.unwrap_or_default().div_ceil(60_000).max(1);
            let s = if minutes == 1 { "" } else { "s" };
            error.message =
                format!("You have added a lot in the last hour. You can go on in {minutes} minute{s}.");
            return error;
        }
        let words = sentence(error.code, detail("reason"), detail("field"));
        debug_assert!(words.is_some(), "nobody wrote a sentence for {error}");
        words
            .unwrap_or("This could not be done.")
            .clone_into(&mut error.message);
        if let Some(reference) = error.details.get("reference") {
            error.message +=
                &format!(" Whoever runs it finds what it was in its log, by the reference {reference}.");
        }
    }
    error
}

#[cfg(test)]
mod tests {
    use super::{said, sentence};
    use brigade_core::{Code, Error};

    /// Every conflict that the rules and the app itself refuse with, by the code that makes it.
    #[test]
    fn every_refusal_has_a_sentence() {
        let sources = [
            include_str!("../../../brigade-core/src/access.rs"),
            include_str!("../../../brigade-core/src/people.rs"),
            include_str!("mod.rs"),
            include_str!("board.rs"),
            include_str!("../trello/looks.rs"),
            include_str!("../store.rs"),
        ];
        let mut reasons = 0;
        for made in sources
            .iter()
            .flat_map(|source| source.split("Error::conflict(").skip(1))
        {
            // The arguments end at the first line, or the first `)`, that closes them: the reason is the last string.
            let mut strings = made.split('"');
            let message = strings.nth(1).unwrap();
            let reason = strings.nth(1).unwrap();
            if !reason
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
            {
                continue;
            }
            reasons += 1;
            assert!(
                message.starts_with(|first: char| first.is_uppercase() || first == '{')
                    || sentence(Code::Conflict, reason, "").is_some(),
                "nobody wrote a sentence for {reason}: {message}"
            );
        }
        assert!(reasons >= 10, "{reasons} were found");
        for error in [
            Error::required("name"),
            Error::invalid_value("origin", "the server's own address"),
            Error::refused_value("person_id", "a person of the team"),
            Error::wrong_type("team_ref", "a string"),
            Error::out_of_range("wait_seconds", 0, 30),
            Error::malformed_json(),
            Error::not_a_post(),
            Error::body_over(1),
            Error::not_member(),
            Error::not_owner(),
            Error::not_yours(),
            Error::unknown_credential(),
            Error::no_such_endpoint(),
            Error::no_such_work_item(),
            Error::no_board(),
            Error::rate_limited("waiting", 1),
            Error::rate_limited("board_bytes", 1),
            Error::refused_value("lines", "lines that wait for an owner"),
            Error::refused_value("into", "a person of the team"),
            Error::refused_value("principal_ref", "an installation of the team"),
            Error::internal("x"),
            Error::unavailable("the server is stopping"),
        ] {
            let words = said(error).message;
            assert!(
                words.ends_with('.') && words.starts_with(char::is_uppercase),
                "{words}"
            );
        }
    }

    #[test]
    fn whoever_added_many_files_reads_when_they_can_go_on() {
        let words = |wait| said(Error::rate_limited("files_an_hour", wait)).message;
        assert!(words(700_001).ends_with("in 12 minutes."), "{}", words(700_001));
        assert!(words(1).ends_with("in 1 minute."), "{}", words(1));
    }

    #[test]
    fn a_sentence_that_was_written_for_a_person_stays() {
        let error = Error::unavailable("Google did not confirm who you are.");
        assert_eq!(said(error.clone()), error);
    }
}
