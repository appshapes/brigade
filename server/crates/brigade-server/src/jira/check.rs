//! What the operator is told of the server's account at Jira. Who runs this server need not be who runs the Jira, so a sentence says whom
//! to ask where only the other can mend it.

use brigade_connect::jira::way::{self, READS_PEOPLE, READS_WORK, WRITES_WORK, Wrong};
use brigade_gateway::HttpRequest;

use super::Setting;
use crate::app::provider::form;
use crate::outbound::{Outbound, Reply};

fn unread(host: &str) -> String {
    format!(
        "{host} gave an answer that Brigade cannot read. Try again in a minute. If it stays so, something between this server and \
         Atlassian may be answering instead, such as a proxy. Ask whoever looks after your network."
    )
}

/// Asks one of the three hosts. That it cannot answer now is an error, and what it refuses is an answer.
async fn asked(outbound: &Outbound, request: HttpRequest, host: &str) -> Result<Reply, String> {
    let reply = outbound
        .request(&request)
        .await
        .map_err(|_| format!("{host} does not answer. This server has to reach it on port 443."))?;
    match reply.status {
        429 | 500.. => Err(unread(host)),
        _ => Ok(reply),
    }
}

/// Asks Jira, and says what is right.
///
/// # Errors
/// What is not right, and what to do. Neither has the secret or the pass in it.
pub async fn check(setting: &Setting) -> Result<String, String> {
    let outbound = Outbound::new();
    let site = &setting.site;
    let at = |host: &str, path: &str| match &setting.at {
        Some(stand_in) => format!("{stand_in}{path}"),
        None => format!("https://{host}{path}"),
    };
    let accept = || ("Accept", "application/json".to_owned());

    // The site's id, before the secret goes anywhere.
    let request = HttpRequest {
        method: "GET",
        url: at(site, way::SITE),
        headers: vec![accept()],
        body: None,
    };
    let reply = asked(&outbound, request, site).await?;
    let id = way::site(&reply.body)
        .filter(|_| reply.status == 200)
        .ok_or_else(|| {
            format!(
                "There is no Jira at {site}. Open your Jira in a browser and take the name from its address. It ends in .atlassian.net."
            )
        })?;

    let request = HttpRequest {
        method: "POST",
        url: at(way::PASSES_AT, way::PASS),
        headers: vec![
            ("Content-Type", "application/x-www-form-urlencoded".to_owned()),
            accept(),
        ],
        body: Some(form(&[
            ("grant_type", "client_credentials"),
            ("client_id", &setting.client_id),
            ("client_secret", setting.client_secret.reveal()),
        ])),
    };
    let reply = asked(&outbound, request, way::PASSES_AT).await?;
    if matches!(reply.status, 400 | 401 | 403) {
        return Err(match way::wrong(&reply.body) {
            Wrong::Id => "Atlassian does not know this id. Copy client_id again from where it was made.",
            Wrong::Secret => {
                "Atlassian knows the id and does not take the secret. See that the file holds all of it, and that it was made with \
                 this id. Atlassian shows a secret only once: if it is lost, ask whoever runs your Jira for a new one."
            }
            Wrong::Either => {
                "Atlassian does not take the id and the secret together. See that both were made together, and that the file holds \
                 the whole secret."
            }
        }
        .to_owned());
    }
    let pass = way::pass(&reply.body)
        .filter(|_| reply.status == 200)
        .ok_or_else(|| unread(way::PASSES_AT))?;
    // Before the account: Jira refuses that to an id without the right to read people as it refuses a wrong pass.
    let lacks = match (pass.may(READS_WORK), pass.may(READS_PEOPLE)) {
        (true, true) => None,
        (false, true) => Some("may not read work items"),
        (true, false) => Some("may not read people"),
        (false, false) => Some("may read neither work items nor people"),
    };
    if let Some(lacks) = lacks {
        return Err(format!(
            "The id {lacks}. That cannot be changed later. Ask whoever runs your Jira for a new id and secret of the same account, \
             with the rights {READS_WORK} and {READS_PEOPLE}."
        ));
    }

    let request = HttpRequest {
        method: "GET",
        url: at(way::AT, &way::whose(&id)),
        headers: vec![accept(), ("Authorization", format!("Bearer {}", pass.pass))],
        body: None,
    };
    let reply = asked(&outbound, request, way::AT).await?;
    if matches!(reply.status, 401 | 403 | 404) {
        return Err(format!(
            "Atlassian takes the id and the secret, but they do not open the Jira at {site}. Ask whoever runs your Jira to let the \
             account use Jira there, and see that the site is the right one."
        ));
    }
    let own = way::account(&reply.body)
        .filter(|_| reply.status == 200)
        .ok_or_else(|| unread(way::AT))?;
    let may = if pass.may(WRITES_WORK) {
        "They may read and write. This version of Brigade only reads."
    } else {
        "They may only read. That is enough to bring a space here."
    };
    Ok(format!(
        "Jira takes the id and the secret. They are of the account {}, for the Jira at {site}.\n{may}\n\
         Somebody lets Brigade into a private space by this address: {}",
        own.name, own.address
    ))
}
