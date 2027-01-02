//! What the operator is told of the server's account at Jira. Who runs this server need not be who runs the Jira, so a sentence says whom
//! to ask where only the other can mend it.

use brigade_connect::jira::way::{RANKS_WORK, READS_PEOPLE, READS_WORK, WRITES_WORK, Wrong};

use super::Setting;
use super::calls::{NoWay, sign_in};
use crate::outbound::Outbound;

/// What is not right, and what to do.
fn says(none: &NoWay, site: &str) -> String {
    match none {
        NoWay::NoSite => format!(
            "There is no Jira at {site}. Open your Jira in a browser and take the name from its address. It ends in .atlassian.net."
        ),
        NoWay::Wrong(Wrong::Id) => {
            "Atlassian does not know this id. Copy client_id again from where it was made.".to_owned()
        }
        NoWay::Wrong(Wrong::Secret) => {
            "Atlassian knows the id and does not take the secret. See that the file holds all of it, and that it was made with \
             this id. Atlassian shows a secret only once: if it is lost, ask whoever runs your Jira for a new one."
                .to_owned()
        }
        NoWay::Wrong(Wrong::Either) => {
            "Atlassian does not take the id and the secret together. See that both were made together, and that the file holds \
             the whole secret."
                .to_owned()
        }
        NoWay::Lacks { work, people } => {
            let lacks = match (work, people) {
                (false, true) => "may not read work items",
                (true, _) => "may not read people",
                (false, false) => "may read neither work items nor people",
            };
            format!(
                "The id {lacks}. That cannot be changed later. Ask whoever runs your Jira for a new id and secret of the same \
                 account, with the rights {READS_WORK} and {READS_PEOPLE}."
            )
        }
        NoWay::Closed => format!(
            "Atlassian takes the id and the secret, but they do not open the Jira at {site}. Ask whoever runs your Jira to let the \
             account use Jira there, and see that the site is the right one."
        ),
        NoWay::Down(host) => {
            format!("{host} does not answer. This server has to reach it on port 443.")
        }
        NoWay::Unread(host) => format!(
            "{host} gave an answer that Brigade cannot read. Try again in a minute. If it stays so, something between this server \
             and Atlassian may be answering instead, such as a proxy. Ask whoever looks after your network."
        ),
    }
}

/// Asks Jira, and says what is right.
///
/// # Errors
/// What is not right, and what to do. Neither has the secret or the pass in it.
pub async fn check(setting: &Setting) -> Result<String, String> {
    let site = &setting.site;
    let signed = sign_in(&Outbound::new(), setting).await;
    let signed = signed.map_err(|none| says(&none, site))?;
    let may = if signed.pass.may(WRITES_WORK) {
        "They may read and write. Brigade writes in a space once an owner of a team allows it.\n\
         If no team is to change anything in this Jira, give the server an id that may only read."
    } else {
        "They may only read. That is enough to bring a space here, and nothing that changes here goes to Jira."
    };
    let order = match signed.pass.may(WRITES_WORK) && !signed.pass.may(RANKS_WORK) {
        true => format!(
            "The order of work items stays as it is in Jira: that takes the right {RANKS_WORK} too, and another id.\n"
        ),
        false => String::new(),
    };
    Ok(format!(
        "Jira takes the id and the secret. They are of the account {}, for the Jira at {site}.\n{may}\n{order}\
         Somebody lets Brigade into a private space by this address: {}",
        signed.own.name, signed.own.address
    ))
}
