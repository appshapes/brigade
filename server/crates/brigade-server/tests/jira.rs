//! What the operator is told of the server's account at Jira, by the program itself, with a stand-in for Atlassian beside it: for the
//! site, for what gives a pass, and for what answers one. It answers as the real ones did
//! (`.context/plans/jira-sync.md`, section 12).
//!
//! Every secret here is an obvious fake.

use std::process::Command;

use serde_json::{Value, json};

#[allow(dead_code, reason = "each test uses a part of it")]
mod common;
#[allow(dead_code, reason = "each test uses a part of it")]
#[path = "common/standin.rs"]
mod standin;

use common::Scratch;
use standin::{Asked, Said, StandIn};

const SITE: &str = "00000000-0000-4000-8000-000000000001";
const SECRET: &str = "FAKE+SECRET/MUST=NOT-LEAK";
/// As it is written in a form.
const SECRET_SENT: &str = "FAKE%2BSECRET%2FMUST%3DNOT-LEAK";
const PASS: &str = "FAKE.PASS-MUST-NOT-LEAK";

/// What it answers to each of the three questions: for the site's id, for a pass, and whose the pass is.
type There = [(u16, Value); 3];

fn there(rights: &str) -> There {
    let pass = json!({"access_token": PASS, "expires_in": 3600, "scope": rights, "token_type": "Bearer"});
    let own = json!({"accountId": "712020:a", "accountType": "app", "active": true, "displayName": "Brigade",
        "emailAddress": "brigade-4k2m9x7qpd@serviceaccount.example"});
    [(200, json!({"cloudId": SITE})), (200, pass), (200, own)]
}

/// Runs the check, and gives back whether it went well, all that it wrote, and what was asked.
fn checked(name: &str, there: There) -> (bool, String, Vec<Asked>) {
    let at = StandIn::start(move |asked| {
        let own = format!("GET /ex/jira/{SITE}/rest/api/3/myself");
        let questions = ["GET /_edge/tenant_info", "POST /oauth/token", own.as_str()];
        let which = questions.iter().position(|one| *one == asked.named());
        let (status, body) = &there[which.expect("this is not to be asked")];
        Said::json(*status, body)
    });
    let (is_right, wrote) = run(name, &at.url);
    (is_right, wrote, at.asked())
}

fn run(name: &str, at: &str) -> (bool, String) {
    let scratch = Scratch::new(&format!("check-jira-{name}"));
    let (secret, file) = (scratch.join("secret"), scratch.join("app.json"));
    std::fs::write(&secret, format!("{SECRET}\n")).unwrap();
    let config = json!({
        "address": "https://board.example.com",
        "providers": [{"name": "google", "client_id": "a", "client_secret_file": secret}],
        // As somebody copies it from a browser.
        "jira": {"site": "https://Strait-Ferries.example/jira/projects?page=1", "client_id": "an id",
            "client_secret_file": secret, "stand_in": at},
    });
    std::fs::write(&file, config.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_brigade-server"))
        .args(["--check-jira", "--app-config"])
        .arg(&file)
        .output()
        .unwrap();
    let wrote = [output.stdout, output.stderr].map(|bytes| String::from_utf8(bytes).unwrap());
    let wrote = wrote.concat();
    assert!(!wrote.contains("NOT-LEAK"), "{wrote}");
    (output.status.success(), wrote)
}

#[test]
fn the_operator_is_told_which_site_it_is_whose_the_id_is_and_what_it_may_do() {
    let (is_right, wrote, asked) = checked("right", there("read:jira-user read:jira-work"));
    assert!(is_right, "{wrote}");
    assert_eq!(
        wrote,
        "Jira takes the id and the secret. They are of the account Brigade, for the Jira at strait-ferries.example.\n\
         They may only read. That is enough to bring a space here, and nothing that changes here goes to Jira.\n\
         Somebody lets Brigade into a private space by this address: brigade-4k2m9x7qpd@serviceaccount.example\n"
    );
    assert_eq!(asked.len(), 3);
    assert_eq!(
        asked[1].body(),
        format!("grant_type=client_credentials&client_id=an%20id&client_secret={SECRET_SENT}")
    );
    let pass = format!("Bearer {PASS}");
    assert_eq!(asked[2].header("authorization"), Some(pass.as_str()));
    // The secret goes to what gives the pass and the pass to Jira, and the site gets neither.
    for (at, asked) in asked.iter().enumerate() {
        let whole = format!("{asked:?}");
        assert_eq!(whole.contains(SECRET) || whole.contains(SECRET_SENT), at == 1);
        assert_eq!(whole.contains(PASS), at == 2);
    }

    let all = "read:jira-work write:jira-work read:jira-user write:issue:jira-software";
    for (rights, lacks) in [(all, false), (all.rsplit_once(' ').unwrap().0, true)] {
        let (is_right, wrote, _) = checked("writes", there(rights));
        let may = "\nThey may read and write. Brigade writes in a space once an owner of a team allows it.\n\
                   If no team is to change anything in this Jira, give the server an id that may only read.\n";
        assert!(is_right && wrote.contains(may), "{wrote}");
        let order = "\nThe order of work items stays as it is in Jira: that takes the right write:issue:jira-software too, and another id.\n";
        assert_eq!(wrote.contains(order), lacks, "{wrote}");
    }
}

#[test]
fn the_operator_is_told_what_is_wrong_and_whom_to_ask() {
    let but = |which: usize, status: u16, body: Value| {
        let mut there = there("read:jira-work read:jira-user");
        there[which] = (status, body);
        there
    };
    let no_pass = |status: u16, error: &str| {
        but(
            1,
            status,
            json!({"error": error, "error_description": "MUST-NOT-LEAK"}),
        )
    };
    let no_jira = "There is no Jira at strait-ferries.example. Open your Jira in a browser and take the name from its address. It \
                   ends in .atlassian.net.";
    let rights = "That cannot be changed later. Ask whoever runs your Jira for a new id and secret of the same account, with the \
                  rights read:jira-work and read:jira-user.";
    let unread = "auth.atlassian.com gave an answer that Brigade cannot read. Try again in a minute. If it stays so, something between \
                  this server and Atlassian may be answering instead, such as a proxy. Ask whoever looks after your network.";
    for (at, (there, says, questions)) in [
        (but(0, 404, json!("no page")), no_jira.to_owned(), 1),
        (but(0, 200, json!({"cloudId": "../../MUST-NOT-LEAK"})), no_jira.to_owned(), 1),
        (
            no_pass(400, "invalid_client"),
            "Atlassian does not know this id. Copy client_id again from where it was made.".to_owned(),
            2,
        ),
        (
            no_pass(401, "access_denied"),
            "Atlassian knows the id and does not take the secret. See that the file holds all of it, and that it was made with this \
             id. Atlassian shows a secret only once: if it is lost, ask whoever runs your Jira for a new one."
                .to_owned(),
            2,
        ),
        (
            no_pass(403, "MUST-NOT-LEAK"),
            "Atlassian does not take the id and the secret together. See that both were made together, and that the file holds the \
             whole secret."
                .to_owned(),
            2,
        ),
        (
            but(1, 503, json!({})),
            unread.to_owned(),
            2,
        ),
        (
            but(1, 200, json!("hello")),
            unread.to_owned(),
            2,
        ),
        (there("read:jira-user write:jira-work"), format!("The id may not read work items. {rights}"), 2),
        (there("read:jira-work"), format!("The id may not read people. {rights}"), 2),
        (there(""), format!("The id may read neither work items nor people. {rights}"), 2),
        (
            but(2, 401, json!({})),
            "Atlassian takes the id and the secret, but they do not open the Jira at strait-ferries.example. Ask whoever runs your \
             Jira to let the account use Jira there, and see that the site is the right one."
                .to_owned(),
            3,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (is_right, wrote, asked) = checked(&format!("wrong-{at}"), there);
        assert!(!is_right && wrote.contains(&says), "{says}: {wrote}");
        assert_eq!(asked.len(), questions, "{says}");
    }
    let (is_right, wrote) = run("down", "http://127.0.0.1:1");
    let says = "strait-ferries.example does not answer. This server has to reach it on port 443.";
    assert!(!is_right && wrote.contains(says), "{wrote}");
}
