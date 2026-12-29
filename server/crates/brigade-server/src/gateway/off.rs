//! What a gateway keeps once it is turned off.
//!
//! A gateway's bookkeeping is swept by its own loop, and a server whose configuration does not name the gateway has no
//! such loop. So its files are looked at here, at a start and then every hour:
//!
//! - What the Microsoft Teams gateway keeps of people goes when it has been off for thirty days (work item 748, the
//!   owner's decision). While it is on, Microsoft says who takes the app away, and that person's row goes; while it is off
//!   nobody says it. A gateway that is off for a while costs nobody their chat. Its memberships stay: they name no
//!   person, and a gateway that comes back without its credential would be somebody new, also to a team that banned it.
//! - The rows of carried messages go after their ninety days, those of Slack and mail as well.
//!
//! Since when the gateway is off is in the file itself, so a restart changes nothing about it, and a copy of the data
//! directory that is put back brings its own day with it. The file is read afresh each time: an operator may have
//! removed it, and then nothing makes it again.

use std::path::{Path, PathBuf};
use std::time::Duration;

use brigade_core::Timestamp;
use tokio::sync::watch;

use super::config;
use super::msteams;
use super::state::{OffSince, STATE, Store};
use crate::note::{self, note};

/// How often the files are looked at.
pub const LOOK_EVERY: Duration = Duration::from_secs(60 * 60);

/// The files of the gateways that this server's configuration does not name.
pub struct Off {
    data: PathBuf,
    /// Whether the Teams gateway is off.
    msteams: bool,
    /// Whether the Slack and the mail gateway, which share a file, have no loop that sweeps it: any gateway's does.
    others: bool,
}

impl Off {
    /// What is off beside `on`, the gateways of the configuration.
    #[must_use]
    pub fn beside(on: Option<&config::Gateways>, data: &Path) -> Self {
        let none = config::Gateways::default();
        let on = on.unwrap_or(&none);
        let msteams = on.msteams.is_none();
        Self {
            data: data.to_owned(),
            msteams,
            others: msteams && on.slack.is_none() && on.mail.is_none(),
        }
    }

    /// Looks at the files once, and answers what there is to say of it.
    #[must_use]
    pub fn look(&self, now: Timestamp) -> Vec<String> {
        let mut said = Vec::new();
        if self.others
            && let Err(why) = self.sweep(STATE, now)
        {
            said.push(why);
        }
        if self.msteams {
            match self.let_go_of_people(now) {
                Ok(line) => said.extend(line),
                Err(why) => said.push(why),
            }
        }
        said
    }

    fn sweep(&self, name: &str, now: Timestamp) -> Result<(), String> {
        match Store::open_existing(&self.data, name)? {
            Some(mut store) => store.sweep(now),
            None => Ok(()),
        }
    }

    fn let_go_of_people(&self, now: Timestamp) -> Result<Option<String>, String> {
        let Some(mut store) = Store::open_existing(&self.data, msteams::STORE)? else {
            return Ok(None);
        };
        store.sweep(now)?;
        Ok(match store.off(now)? {
            OffSince::NothingKept => None,
            OffSince::Begins { until } => Some(format!(
                "the Microsoft Teams gateway is turned off: what it keeps of people and Teams teams is removed on {}, \
                 unless it is turned on before",
                &until.rfc3339()[..10]
            )),
            OffSince::Runs => None,
            OffSince::Over { people, teams } => Some(format!(
                "the Microsoft Teams gateway has been off for 30 days, and what it kept is removed (people: {people}, \
                 Teams teams: {teams}); when it is turned on again, each of them adds the app again"
            )),
        })
    }

    /// Looks at the files `every` so often until the server stops. `said` is what the look at the start came to: what a
    /// look has to say is not said again by the next one.
    pub async fn run(self, every: Duration, mut said: Vec<String>, mut stopping: watch::Receiver<bool>) {
        loop {
            tokio::select! {
                () = tokio::time::sleep(every) => {}
                _ = stopping.changed() => return,
            }
            let lines = self.look(note::now());
            for line in lines.iter().filter(|line| !said.contains(line)) {
                note(line);
            }
            said = lines;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::testing::{msteams, scratch, slack};
    use super::*;

    const DAY: i64 = 24 * 60 * 60;

    /// A day of the tests, far from the machine's own.
    fn day(days: i64) -> Timestamp {
        Timestamp(0).plus_seconds(10_000 * DAY + days * DAY)
    }

    fn membership(kind: &str) -> Value {
        json!({"team_ref": "0123456789abcdef0123456789abcdef", "kind": kind, "team_name": "ops", "credential": "c",
               "principal_ref": "p1", "session_id": "s1"})
    }

    fn row(kind: &str, address: &str, at: Timestamp) -> Value {
        json!({"brigade_message_id": format!("m-{}", at.0), "team_ref": "0123456789abcdef0123456789abcdef", "kind": kind,
               "direction": "out", "session_id": "s2", "address": address, "thread_id": null, "provider_id": "17",
               "subject": "An excerpt", "actor": "Dana Reed", "created_at": at})
    }

    /// What the Teams gateway keeps of one person and one Teams team, with a message carried on day 0.
    fn people() -> Value {
        json!({
            "format": 1,
            "memberships": [membership("msteams")],
            "threads": [row("msteams", "a:chat", day(0))],
            "received": [{"id": "msteams:1", "at": day(0)}],
            "places": [{"person": "dada", "user": "29:dana", "name": "Dana Reed", "conversation": "a:chat",
                        "service_url": "https://example.com/", "addresses": ["dana@example.com"], "looked_up_at": day(0)}],
            "teams": [{"id": "19:engineering", "name": "Engineering", "service_url": "https://example.com/",
                       "channels": [{"id": "19:engineering", "name": "General"}], "added_by": "29:dana"}],
        })
    }

    fn put(data: &Path, name: &str, content: &Value) {
        std::fs::create_dir_all(data.join("gateway")).unwrap();
        std::fs::write(data.join("gateway").join(name), content.to_string()).unwrap();
    }

    fn kept(data: &Path, name: &str) -> Value {
        serde_json::from_slice(&std::fs::read(data.join("gateway").join(name)).unwrap()).unwrap()
    }

    /// A look by a server that has just been started with no gateway.
    fn look(data: &Path, now: Timestamp) -> Vec<String> {
        Off::beside(None, data).look(now)
    }

    /// The Teams gateway as it is made ready at a start, and nothing more.
    fn turned_on(data: &Path) {
        let secret = format!(
            "brg1.{}.{}",
            "0123456789abcdef".repeat(2),
            "fedcba9876543210".repeat(2)
        );
        let on = config::Gateways {
            msteams: Some(msteams("http://127.0.0.1:1", &secret)),
            ..config::Gateways::default()
        };
        assert!(Off::beside(Some(&on), data).look(day(1_000)).is_empty());
        super::super::ready(on, data).unwrap().unwrap();
    }

    #[test]
    fn what_the_teams_gateway_keeps_of_people_goes_after_thirty_days_off_and_its_membership_stays() {
        let data = scratch("off-people");
        put(&data, msteams::STORE, &people());
        let said = look(&data, day(5));
        assert!(said[0].contains("removed on 1997-06-23"), "{said:?}");
        let mut unchanged = people();
        unchanged["off_since"] = json!(day(5));
        assert_eq!(kept(&data, msteams::STORE), unchanged);
        // A restart does not start the days again, and nothing is said twice.
        assert!(look(&data, day(20)).is_empty());
        let last = Timestamp(day(35).0 - 1);
        assert!(look(&data, last).is_empty());
        assert_eq!(kept(&data, msteams::STORE), unchanged);

        let said = look(&data, day(35));
        assert!(said[0].contains("(people: 1, Teams teams: 1)"), "{said:?}");
        assert!(!said[0].contains("Dana") && !said[0].contains("Engineering"));
        assert_eq!(
            kept(&data, msteams::STORE),
            json!({"format": 1, "memberships": [membership("msteams")], "threads": [], "received": []})
        );
        // What is left names nobody, so there is nothing more to do or to say.
        assert!(look(&data, day(100)).is_empty());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_gateway_that_was_on_in_between_has_its_thirty_days_anew() {
        let data = scratch("off-on-off");
        put(&data, msteams::STORE, &people());
        look(&data, day(0));
        turned_on(&data);
        assert_eq!(kept(&data, msteams::STORE), people());
        assert_eq!(look(&data, day(40)).len(), 1);
        assert_eq!(kept(&data, msteams::STORE)["places"], people()["places"]);
        assert!(look(&data, day(69)).is_empty());
        assert_eq!(look(&data, day(70)).len(), 1);
        assert_eq!(kept(&data, msteams::STORE)["places"], Value::Null);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_copy_put_back_brings_its_own_day_and_a_day_still_to_come_is_not_believed() {
        let data = scratch("off-copy");
        // Copied while the gateway was on: it is off from the first start that sees it.
        put(&data, msteams::STORE, &people());
        look(&data, day(50));
        assert_eq!(kept(&data, msteams::STORE)["off_since"], json!(day(50)));
        // Copied while it was off: the days go on.
        let mut copy = people();
        copy["off_since"] = json!(day(30));
        put(&data, msteams::STORE, &copy);
        assert!(look(&data, day(50)).is_empty());
        assert_eq!(look(&data, day(60)).len(), 1);
        assert_eq!(kept(&data, msteams::STORE)["places"], Value::Null);
        // Written by a clock that ran ahead.
        copy["off_since"] = json!(day(5_000));
        put(&data, msteams::STORE, &copy);
        look(&data, day(50));
        assert_eq!(kept(&data, msteams::STORE)["off_since"], json!(day(50)));
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn carried_messages_go_after_ninety_days_with_every_gateway_off_and_people_on_slack_and_mail_stay_until_then()
     {
        let data = scratch("off-rows");
        let state = |rows: Vec<Value>| {
            json!({"format": 1, "memberships": [membership("slack"), membership("email")], "threads": rows,
                   "received": []})
        };
        let (old, new) = (
            row("email", "dana@example.com", day(0)),
            row("slack", "D0DANA", day(60)),
        );
        put(&data, STATE, &state(vec![old.clone(), new.clone()]));
        put(&data, msteams::STORE, &people());
        look(&data, day(60));
        assert_eq!(look(&data, day(90)).len(), 1);
        assert_eq!(kept(&data, msteams::STORE)["places"], Value::Null);
        assert_eq!(kept(&data, STATE), state(vec![old, new.clone()]));
        assert!(look(&data, day(91)).is_empty());
        assert_eq!(kept(&data, STATE), state(vec![new.clone()]));

        // A gateway that is on has a loop that sweeps the file, and holds what is in it: it is not written beside it.
        let on = config::Gateways {
            slack: Some(slack("http://127.0.0.1:1/api", "none")),
            ..config::Gateways::default()
        };
        assert!(Off::beside(Some(&on), &data).look(day(500)).is_empty());
        assert_eq!(kept(&data, STATE), state(vec![new]));
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn nothing_is_made_where_nothing_was_and_a_file_that_does_not_read_is_said_and_kept() {
        let data = scratch("off-none");
        assert!(look(&data, day(0)).is_empty());
        assert!(!data.join("gateway").exists());
        put(&data, STATE, &json!("not a state"));
        put(&data, msteams::STORE, &people());
        let said = look(&data, day(0));
        assert!(said[0].contains("does not read"), "{said:?}");
        assert!(said[1].contains("is turned off"), "{said:?}");
        assert_eq!(kept(&data, STATE), json!("not a state"));
        // An operator who removes the file by hand has it removed.
        std::fs::remove_file(data.join("gateway").join(msteams::STORE)).unwrap();
        assert_eq!(look(&data, day(31)).len(), 1);
        assert!(!data.join("gateway").join(msteams::STORE).exists());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_day_written_by_a_clock_that_was_behind_ends_nothing_early() {
        let data = scratch("off-clock");
        // A machine without a clock of its own starts in the past, and is told the time a little later.
        put(&data, msteams::STORE, &people());
        look(&data, day(-9_000));
        assert_eq!(look(&data, day(5)).len(), 1);
        assert_eq!(kept(&data, msteams::STORE)["places"], people()["places"]);
        assert_eq!(kept(&data, msteams::STORE)["off_since"], json!(day(5)));
        assert!(look(&data, day(34)).is_empty());
        assert_eq!(look(&data, day(35)).len(), 1);
        assert_eq!(kept(&data, msteams::STORE)["places"], Value::Null);
        // A row that a clock ahead of the time wrote keeps nothing for longer.
        let mut ahead = people();
        ahead["places"][0]["looked_up_at"] = json!(day(5_000));
        put(&data, msteams::STORE, &ahead);
        look(&data, day(0));
        look(&data, day(30));
        assert_eq!(kept(&data, msteams::STORE)["places"], Value::Null);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[tokio::test]
    async fn a_running_server_looks_again_and_ends_with_the_stop() {
        let data = scratch("off-runs");
        let (stop, stopping) = watch::channel(false);
        let often = Duration::from_millis(5);
        let running = tokio::spawn(Off::beside(None, &data).run(often, Vec::new(), stopping));
        let mut old = people();
        old["off_since"] = json!(day(0));
        put(&data, msteams::STORE, &old);
        // The file is moved into place whole, so what is read is the one before or the one after.
        let gone = async {
            while kept(&data, msteams::STORE)["places"] != Value::Null {
                tokio::time::sleep(often).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(30), gone).await.unwrap();
        stop.send(true).unwrap();
        running.await.unwrap();
        let _ = std::fs::remove_dir_all(&data);
    }
}
