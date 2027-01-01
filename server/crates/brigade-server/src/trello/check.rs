//! What the operator is told of the server's account at Trello.

use std::fmt::Write;

use brigade_connect::trello::asks;
use brigade_connect::trello::way;

use super::calls::{Calls, Setting, Trouble};

/// Asks Trello, and says what is right.
///
/// # Errors
/// What is not right, and what to do. Neither has the key, the token or the address of a person in it.
pub async fn check(setting: Setting) -> Result<String, String> {
    let address = setting.mail_address.clone();
    let calls = Calls::new(setting);
    let wrong = |trouble: Trouble| {
        match trouble {
            Trouble::Refused => {
                "Trello does not take the key and the token together. It does not say which of the two is wrong. Make a token \
                 with that very key, signed in at Trello as Brigade's own account, and put each into its file whole"
            }
            Trouble::Busy => "Trello was asked more often than it allows. Try again in a minute",
            Trouble::Unread => "api.trello.com answered something that is no answer of Trello's. Is there a proxy between?",
            _ => "Trello does not answer. This server has to reach api.trello.com on port 443",
        }
        .to_owned()
    };
    let own = calls.read(&asks::account(), way::account).await.map_err(wrong)?;
    let may = calls.allowance().await.map_err(wrong)?;
    // Before the boards: Trello refuses those to such a token.
    if !may.reads {
        return Err("the token may not read boards. Make one with the scope read, or read,write".to_owned());
    }
    let called = calls.webhooks().await.map_err(wrong)?;
    let account = own.id.clone();
    let (boards, workspaces) = calls
        .read(&asks::boards(), move |text| way::boards(text, &account))
        .await
        .map_err(wrong)?;
    let others = boards.iter().filter(|board| !board.is_own).count();
    let mut said = format!(
        "Trello takes the key and the token. They are of the account {}.\n",
        own.username
    );
    let _ = writeln!(
        said,
        "{}",
        if may.writes {
            "The token may read and write. Brigade changes no board and no card there."
        } else {
            "The token may only read."
        }
    );
    let _ = match may.ends {
        Some(ends) => writeln!(
            said,
            "It ends on {}: make one that never expires, or Brigade stops then.",
            ends.rfc3339()
        ),
        None => writeln!(said, "It does not end by itself."),
    };
    let _ = writeln!(
        said,
        "The account is on {} that somebody else made.",
        match others {
            1 => "1 board".to_owned(),
            count => format!("{count} boards"),
        }
    );
    if !workspaces.is_empty() {
        let _ = writeln!(
            said,
            "It is in {} that somebody else made, and sees there what everybody in it does.",
            match workspaces.len() {
                1 => "1 workspace".to_owned(),
                count => format!("{count} workspaces"),
            }
        );
    }
    let _ = writeln!(said, "{}", hears(calls.setting(), &called));
    let _ = write!(
        said,
        "Trello does not say which mail address the account has. People are told {address}: see that it is the account's."
    );
    Ok(said)
}

/// Whether Trello tells the server when something changes. It is told where to call by the server, once a team brought a board, and
/// calls the address before it takes it: so one that stands there is one that Trello reached.
fn hears(setting: &Setting, called: &[way::Calls]) -> String {
    if setting.secret.is_none() {
        return "Trello does not tell this server when something changes, because api_secret_file is not in the file. Boards are read \
                every minute."
            .to_owned();
    }
    let at = format!("{}{}", setting.address, super::hooks::PATH);
    match called
        .iter()
        .filter(|one| one.is_active && one.calls == at)
        .count()
    {
        0 => format!(
            "Trello calls this server for no board yet. It is asked to when a team has brought one. When it stays so, Trello does \
             not reach {at}, and boards are read every minute."
        ),
        1 => "Trello calls this server when something changes on 1 board.".to_owned(),
        count => format!("Trello calls this server when something changes on {count} boards."),
    }
}
