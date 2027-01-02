//! `brigade-server`: a Brigade backend that keeps a team on the file system.
//!
//! The server implements the backend REST contract (`docs/backend-rest-v1.md`), which the `rest` adapter
//! bundled in the `brigade` binary speaks. It is one process: the rules of `brigade-core`, the ordered log
//! of `brigade-log`, and this crate's HTTP layer, snapshots and wiring. The plan is
//! `.context/plans/brigade-server.md` (work item 89).

mod app;
mod boards;
mod bucket;
mod engine;
mod gateway;
mod http;
mod jira;
mod jwt;
mod note;
mod options;
mod outbound;
mod readings;
mod said;
mod shelf;
mod snapshot;
mod store;
mod tls;
mod tool;
mod trello;

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use brigade_connect::apart::is_apart;
use brigade_log::disk;
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;

use crate::note::note;
use crate::options::{
    Asked, CloseMove, Import, LogKind, OpenMove, Options, RemoveTeam, SetOwner, TakeBack, Tls,
};

/// What this build calls itself: the released version, or what a build of `master` for the development server was
/// given to say, `<version>-dev+<commit>`, so that it is never taken for a release (ADR 0111). Only
/// `.github/workflows/deploy-development.yml` sets the variable.
pub const VERSION: &str = match option_env!("BRIGADE_SERVER_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// How long the requests that are being answered are given once the server is told to stop.
const DRAIN: Duration = Duration::from_secs(5);

/// Has a panic end the process, whichever thread it is on: what is in memory cannot be trusted any more. Only one over a text
/// of another tool goes no farther than that text ([`brigade_connect::apart`]), and nothing of the text is said: a panic's own
/// words can have it in them.
fn end_at_a_panic() {
    let says = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        if is_apart() {
            let at = panic
                .location()
                .map(|at| format!("{}:{}", at.file(), at.line()))
                .unwrap_or_default();
            note(&format!(
                "a text of another tool could not be read: a fault at {at}"
            ));
        } else {
            says(panic);
            std::process::abort();
        }
    }));
}

fn main() -> ExitCode {
    end_at_a_panic();
    match options::parse(std::env::args().skip(1)) {
        Ok(Asked::Help) => {
            print!("{}", options::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Asked::Version) => {
            println!("{} {VERSION}", env!("CARGO_PKG_NAME"));
            ExitCode::SUCCESS
        }
        Ok(Asked::Run(options)) => ended(run(&options)),
        Ok(Asked::Import(import)) => ended(take_in(&import)),
        Ok(Asked::SetOwner(named)) => ended(name_owner(&named)),
        Ok(Asked::TakeBack(taken)) => ended(take_back(&taken)),
        Ok(Asked::RemoveTeam(removed)) => ended(remove_team(&removed)),
        Ok(Asked::OpenMove(opened)) => ended(open_move(&opened)),
        Ok(Asked::CloseMove(closed)) => ended(close_move(&closed)),
        Ok(Asked::CheckTrello(path)) => ended(check_trello(&path)),
        Ok(Asked::CheckJira(path)) => ended(check_jira(&path)),
        Ok(Asked::CheckFiles(at)) => ended(store::check(&at).map(|said| println!("{said}"))),
        Ok(Asked::MoveFiles(data, at)) => {
            ended(store::Store::move_to(&data, &at).map(|said| println!("{said}")))
        }
        Err(why) => {
            eprintln!("brigade-server: {why}\n\n{}", options::USAGE);
            ExitCode::from(2)
        }
    }
}

/// Says on standard output whether the server's account at Trello is set up well.
fn check_trello(path: &Path) -> Result<(), String> {
    let config = app::config::read(path)?;
    let setting = config
        .trello
        .ok_or_else(|| format!("{} has no trello in it", path.display()))?;
    checked(trello::check::check(setting))
}

/// The same of its account at Jira.
fn check_jira(path: &Path) -> Result<(), String> {
    let config = app::config::read(path)?;
    let setting = config
        .jira
        .ok_or_else(|| format!("{} has no jira in it", path.display()))?;
    checked(jira::check::check(&setting))
}

/// Writes what a check says on standard output.
fn checked(check: impl Future<Output = Result<String, String>>) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("the program could not start: {error}"))?;
    println!("{}", runtime.block_on(check)?);
    Ok(())
}

/// The status the process ends with, after the sentence that says why when it failed.
fn ended(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            note(&why);
            ExitCode::FAILURE
        }
    }
}

/// The token a file holds: its one line, without the line's end.
fn create_token(options: &Options) -> Result<Option<String>, String> {
    let Some(path) = &options.create_token_file else {
        return Ok(None);
    };
    let text =
        fs::read_to_string(path).map_err(|error| format!("{} could not be read: {error}", path.display()))?;
    let token = text.trim();
    if token.is_empty() {
        return Err(format!("{} holds no creation token", path.display()));
    }
    Ok(Some(token.to_owned()))
}

/// The join secret a file holds: its text, without the white space around it.
///
/// The sentences name the option, and never the path or anything the file held: a secret that was typed
/// where the path belongs is not repeated.
fn join_secret(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("the file --join-secret-file names could not be read: {error}"))?;
    let secret = text.trim();
    if secret.is_empty() {
        return Err("the file --join-secret-file names holds no join secret".to_owned());
    }
    Ok(secret.to_owned())
}

/// Makes the data directory when it is not there, and locks it for as long as the lock is held.
///
/// One server on one directory: a second would write a second order into the same log, and so would a team
/// taken in, taken back or removed, an owner named, or a move opened or closed, beside a server that runs.
fn lock(options: &Options) -> Result<File, String> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&options.data)
        .map_err(|error| format!("{} could not be created: {error}", options.data.display()))?;
    let lock = File::create(options.data.join("lock"))
        .map_err(|error| format!("{} could not be locked: {error}", options.data.display()))?;
    lock.try_lock()
        .map_err(|_| format!("another server is running on {}", options.data.display()))?;
    Ok(lock)
}

/// Starts the engine on the data directory: its log opened, its newest snapshot read and the records after
/// it applied.
fn open(options: &Options, app: Option<String>, keeps_files: bool) -> Result<engine::Started, String> {
    if !disk::WAITS_FOR_THE_DRIVE {
        note(
            "this is a debug build, which on macOS does not wait until the drive has what is written: it is for tests, and \
             not for real data",
        );
    }
    if options.log == LogKind::File {
        note(
            "the log is one file, which is for tests: a server that holds a team's messages runs on the Cavalry feed",
        );
    }
    let started = engine::start(engine::Settings {
        data: options.data.clone(),
        log: options.log,
        feed_control: options.feed_control.clone(),
        feed_self: options.feed_self.clone(),
        driver_dir: options.driver_dir.clone(),
        snapshot_every: options.snapshot_every,
        feed_roll_bytes: options.feed_roll_bytes,
        app,
        keeps_files,
    })?;
    if started.replayed > 0 {
        note(&format!(
            "read {} records after the newest snapshot",
            started.replayed
        ));
    }
    Ok(started)
}

/// Runs one of the operator's commands that change the data directory and end.
///
/// Nothing is served: no address is bound and no gateway started. The directory is locked as a start locks
/// it, so the command is refused while a server runs there, and what it asks goes through the engine, which
/// appends and syncs its record before it answers. `ask` has the engine do it and says in one sentence what
/// came of it; the sentence is the server's own line when the command was not refused.
fn alone(
    options: &Options,
    ask: impl FnOnce(&tokio::runtime::Runtime, &engine::Client) -> Result<String, String>,
) -> Result<(), String> {
    let _lock = lock(options)?;
    let started = open(options, None, false)?;
    // One question and its answer need no more than this thread.
    let said = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| format!("the runtime could not be started: {error}"))
        .and_then(|runtime| ask(&runtime, &started.client));
    if let Ok(sentence) = &said {
        note(sentence);
    }
    // The engine ends when the way to it has gone, and writes its snapshot as it does at every stop.
    drop(started.client);
    let _ = started.thread.join();
    said.map(|_| ())
}

/// Takes in a team that exists elsewhere, keeping its join secret, and ends.
fn take_in(import: &Import) -> Result<(), String> {
    // The secret is read before anything is made: a file that is missing or empty ends the command with the
    // directory as it was.
    let join_secret = join_secret(&import.join_secret_file)?;
    alone(&import.options, |runtime, engine| {
        // A refusal is the rules' own fixed text: it names what is wrong and holds nothing of the secret.
        let result = runtime
            .block_on(engine.import_team(&import.team_name, &join_secret))
            .map_err(|error| format!("the team was not taken in: {error}"))?;
        let team_ref = result["team_ref"].as_str().unwrap_or_default();
        let team_name = result["team_name"].as_str().unwrap_or_default();
        // The name is written as a quoted string, so that one that holds the end of a line writes no second
        // line.
        Ok(if result["imported"].as_bool() == Some(true) {
            format!("took in team {team_name:?} ({team_ref})")
        } else {
            format!("team {team_name:?} ({team_ref}) is already here under this join secret: nothing changed")
        })
    })
}

/// Names as a line has them: a member's words, each written as a quoted string so that it writes no second line.
fn names(of: &serde_json::Value) -> String {
    let names = of
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str);
    names
        .map(|name| format!("{name:?}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Names the one owner of a team, the member that may rotate its join secret, revoke a member and transfer it,
/// and ends. Whoever owned it beside or before that one does not any more, and the line says who that was.
///
/// It is for whoever can run the server on its data directory, and no request can do it: over the network
/// only a team's owner names another. The engine refuses a team the server does not hold and a principal
/// that is not an active member of it.
fn name_owner(named: &SetOwner) -> Result<(), String> {
    alone(&named.options, |runtime, engine| {
        // A refusal is the rules' own fixed text, and repeats nothing the command line held.
        let result = runtime
            .block_on(engine.set_owner(&named.team_ref, &named.principal_ref))
            .map_err(|error| format!("the owner was not named: {error}"))?;
        let text = |member: &str| result[member].as_str().unwrap_or_default();
        let (team_ref, team_name, principal_ref) =
            (text("team_ref"), text("team_name"), text("principal_ref"));
        // The references are the server's own, read back from the team it found. The name and the label are
        // a member's words, and are written as quoted strings so that neither writes a second line.
        let owner = match text("human_label") {
            "" => principal_ref.to_owned(),
            human_label => format!("{principal_ref} ({human_label:?})"),
        };
        let no_more = names(&result["no_owners_any_more"]);
        Ok(if result["changed"].as_bool() == Some(true) {
            let alone = match no_more.as_str() {
                "" => String::new(),
                no_more => format!(", and by nobody else: {no_more} owned it until now"),
            };
            format!("team {team_name:?} ({team_ref}) is now owned by {owner}{alone}")
        } else {
            format!("team {team_name:?} ({team_ref}) is already owned by {owner}: nothing changed")
        })
    })
}

/// Which of the operator's commands holds a place for a secret, in the words its refusals are told with.
#[derive(Clone, Copy)]
struct Asking {
    /// The option that names the file.
    option: &'static str,
    /// What was not done, when the place cannot be held.
    not_done: &'static str,
}

/// The new join secret of a team that is taken back.
const NEW_SECRET: Asking = Asking {
    option: "--secret-file",
    not_done: "the team was not taken back",
};

/// The ticket of a team's move.
const MOVE_TICKET: Asking = Asking {
    option: "--ticket-file",
    not_done: "the move was not opened",
};

/// The place of a secret that does not exist yet: the file the operator named for the new join secret of
/// a team that is taken back, or for the ticket of a team's move. It is held before the team is given the
/// secret, so that the secret is not made and then found to have nowhere to go.
///
/// What is held is a file beside the one that was named, which only its owner can read. The secret is
/// written to it, and it is moved to the name that was asked for once it is whole. A place that is let go
/// of without a secret leaves nothing behind.
struct SecretPlace {
    /// The file the operator named.
    named: PathBuf,
    /// The file beside it that the secret is written to first.
    unfinished: PathBuf,
    file: File,
}

impl SecretPlace {
    /// Holds the place for the file at `named`: an absolute path of a file that is not there, in a
    /// directory that is. Nothing that is there is ever written over.
    ///
    /// The sentences name the option and never the path: what was typed where a path belongs is not
    /// repeated.
    fn hold(named: &Path, asking: Asking) -> Result<Self, String> {
        let Asking { option, not_done } = asking;
        let refused = |why: &str| format!("{not_done}: {why}");
        if !named.is_absolute() {
            return Err(refused(&format!("{option} takes an absolute path")));
        }
        let (Some(directory), Some(name)) = (named.parent(), named.file_name()) else {
            return Err(refused(&format!("{option} names no file")));
        };
        if !directory.is_dir() {
            return Err(refused(&format!(
                "the directory of the file {option} names is not there"
            )));
        }
        // A link that leads nowhere is there as well: the secret would be written to where it points.
        if fs::symlink_metadata(named).is_ok() {
            return Err(refused(&format!(
                "the file {option} names is there already, and nothing is written over: name a file that \
                 is not there"
            )));
        }
        let unfinished = directory.join(format!(".{}.unfinished", name.to_string_lossy()));
        // What an earlier run that was cut short left is not a file anybody asked for.
        let _ = fs::remove_file(&unfinished);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&unfinished)
            .map_err(|error| {
                refused(&format!(
                    "no file can be made in the directory of the file {option} names: {}",
                    error.kind()
                ))
            })?;
        Ok(Self {
            named: named.to_path_buf(),
            unfinished,
            file,
        })
    }

    /// Writes the secret, and gives the file the name that was asked for once it is whole and on the disk.
    fn keep(mut self, join_secret: &str) -> std::io::Result<()> {
        self.file.write_all(format!("{join_secret}\n").as_bytes())?;
        disk::sync_all(&self.file)?;
        fs::rename(&self.unfinished, &self.named)?;
        // The rename is durable once the directory is.
        match self.named.parent() {
            Some(directory) => disk::sync_all(&File::open(directory)?),
            None => Ok(()),
        }
    }
}

impl Drop for SecretPlace {
    fn drop(&mut self) {
        // After the file has its name there is nothing left to remove, and this fails without harm.
        let _ = fs::remove_file(&self.unfinished);
    }
}

/// Takes a team back from whoever holds it, and ends.
///
/// The team gets a new join secret, every membership ends and the team has no owner, in one entry of the
/// log. The secret goes to the file the operator named and to nothing else: no line of the server's holds
/// it. The first member to join with it over HTTP owns the team, so the operator hands the file to the
/// team's admin and to nobody before.
fn take_back(taken: &TakeBack) -> Result<(), String> {
    // The file's place is held before anything is changed: a path that cannot be written to ends the
    // command with the team as it was.
    let place = SecretPlace::hold(&taken.secret_file, NEW_SECRET)?;
    alone(&taken.options, |runtime, engine| {
        // A refusal is the rules' own fixed text, and repeats nothing the command line held.
        let result = runtime
            .block_on(engine.take_back(&taken.team_ref))
            .map_err(|error| format!("the team was not taken back: {error}"))?;
        let text = |member: &str| result[member].as_str().unwrap_or_default();
        let (team_ref, team_name) = (text("team_ref"), text("team_name"));
        // From here on the team has the new secret and no member. A secret that does not reach its file
        // is lost with this process: the hash is all the server keeps, so the command is run again.
        place.keep(text("join_secret")).map_err(|error| {
            format!(
                "team {team_name:?} ({team_ref}) was taken back, but its new join secret could not be \
                 written to the file --secret-file names ({}): the secret is lost, so run the command again",
                error.kind()
            )
        })?;
        let ended = match result["revoked"].as_u64().unwrap_or_default() {
            1 => "1 membership".to_owned(),
            count => format!("{count} memberships"),
        };
        // A team that is taken back says nothing of a move any more: the record of where it went was its
        // owner's word, and the owner is who it is taken from.
        let cleared = if result["move_cleared"].as_bool().unwrap_or_default() {
            ", cleared the record of where it went"
        } else {
            ""
        };
        // The name and the path are written as quoted strings, so that neither writes a second line.
        Ok(format!(
            "took back team {team_name:?} ({team_ref}): ended {ended}{cleared}, and its new join secret is \
             in {:?}",
            taken.secret_file
        ))
    })
}

/// Removes a team from the server with everything the server holds of it, and ends.
///
/// It is the way to free a reference that was taken in by someone who is not the team: on a server that
/// asks for no creation token anyone can take a reference in with a join secret of their own, and the team
/// whose reference it is then finds it taken. The team, its memberships, its sessions with their messages,
/// its move and the record of where it went go in one entry of the log, and the reference is free. The
/// principals that were its members keep their credentials, and are members of that team no more.
///
/// It is for whoever can run the server on its data directory, and no request can do it. The line it
/// writes is the one account of what it removed, because the state holds nothing of the team afterwards:
/// the team's name, how many members its roster showed, and who owned it.
fn remove_team(removed: &RemoveTeam) -> Result<(), String> {
    // Every command here makes the data directory when it is not there, with a key and a log, as a first
    // start does. For a removal that would turn a path that was typed wrongly into a server's directory,
    // and then say that the server holds no such team, of a command that cannot be undone. So this one
    // makes nothing: it runs on a directory a server has run on, which its record key tells, or not at
    // all.
    let data = &removed.options.data;
    if !engine::holds_a_record_key(data) {
        return Err(format!(
            "the team was not removed: {} is not a server's data directory: it holds no record.key, which \
             a server makes on its first start",
            data.display()
        ));
    }
    alone(&removed.options, |runtime, engine| {
        // Where its files are is known before anything is removed: they would stay for good otherwise.
        let files = store::Store::of(data).map_err(|why| format!("the team was not removed: {why}"))?;
        // A refusal is the rules' own fixed text, and repeats nothing the command line held.
        let result = match (runtime.block_on(engine.remove_team(&removed.team_ref)), &files) {
            // A run before this one ended between the two, or a server that knows of no files removed the team.
            (Err(error), Some(files))
                if error.code == brigade_core::Code::NotFound && files.has_team(&removed.team_ref) =>
            {
                files.remove(&removed.team_ref)?;
                return Ok("the server holds no such team, and had files of it: they are deleted".to_owned());
            }
            (result, _) => result.map_err(|error| format!("the team was not removed: {error}"))?,
        };
        if let Some(files) = files {
            files
                .remove(&removed.team_ref)
                .map_err(|why| format!("the team was removed, but {why}"))?;
        }
        let text = |member: &str| result[member].as_str().unwrap_or_default();
        let (team_ref, team_name) = (text("team_ref"), text("team_name"));
        let members = match result["members"].as_u64().unwrap_or_default() {
            0 => "with no member".to_owned(),
            1 => "with its 1 member".to_owned(),
            count => format!("with its {count} members"),
        };
        // The record of where a team went is what its members' sessions follow it on: one that is gone
        // with the team is said.
        let moved = if result["move_recorded"].as_bool().unwrap_or_default() {
            " and the record of where it went"
        } else {
            ""
        };
        // The references are the server's own, read back from the team it found. The name and the label
        // are a member's words, and are written as quoted strings so that neither writes a second line.
        let owners = names(&result["owners"]);
        let owner = match (text("owner"), text("owner_label")) {
            _ if !owners.is_empty() => format!("it was owned by {owners}"),
            ("", _) => "it had no owner".to_owned(),
            (principal_ref, "") => format!("it was owned by {principal_ref}"),
            (principal_ref, human_label) => format!("it was owned by {principal_ref} ({human_label:?})"),
        };
        Ok(format!(
            "removed team {team_name:?} ({team_ref}) {members}{moved}: {owner}, and its reference is free"
        ))
    })
}

/// Opens the move of a team's members from another backend, and ends.
///
/// The team gets a move ticket: a second join secret that lets a member in until it ends, and never makes
/// the team's owner. The ticket goes to the file the operator named and to nothing else: no line of the
/// server's holds it. The operator hands the file to the team's admin, who records the ticket on the
/// backend the team leaves; a member's session reads it there and joins this server with it.
fn open_move(opened: &OpenMove) -> Result<(), String> {
    // The file's place is held before anything is changed: a path that cannot be written to ends the
    // command with the team as it was.
    let place = SecretPlace::hold(&opened.ticket_file, MOVE_TICKET)?;
    alone(&opened.options, |runtime, engine| {
        // A refusal is the rules' own fixed text, and repeats nothing the command line held.
        let result = runtime
            .block_on(engine.open_move(&opened.team_ref, opened.days))
            .map_err(|error| format!("the move was not opened: {error}"))?;
        let text = |member: &str| result[member].as_str().unwrap_or_default();
        let (team_ref, team_name, ends_at) = (text("team_ref"), text("team_name"), text("ends_at"));
        // From here on the team has the ticket. One that does not reach its file is lost with this
        // process: the hash is all the server keeps, so the command is run again, and the ticket it then
        // makes takes the place of the lost one.
        place.keep(text("ticket")).map_err(|error| {
            format!(
                "the move of team {team_name:?} ({team_ref}) was opened, but its ticket could not be written \
                 to the file --ticket-file names ({}): the ticket is lost, so run the command again",
                error.kind()
            )
        })?;
        let before = if result["replaced"].as_bool() == Some(true) {
            ", and the ticket of the move it had admits nobody from now on"
        } else {
            ""
        };
        // The name and the path are written as quoted strings, so that neither writes a second line. The
        // end is the server's own text, in UTC.
        Ok(format!(
            "opened the move of team {team_name:?} ({team_ref}): its ticket is in {:?} and admits until \
             {ends_at}{before}",
            opened.ticket_file
        ))
    })
}

/// Closes the move of a team, and ends: its ticket admits nobody from then on, and every member that came
/// in with it stays one.
fn close_move(closed: &CloseMove) -> Result<(), String> {
    alone(&closed.options, |runtime, engine| {
        // A refusal is the rules' own fixed text, and repeats nothing the command line held.
        let result = runtime
            .block_on(engine.close_move(&closed.team_ref))
            .map_err(|error| format!("the move was not closed: {error}"))?;
        let text = |member: &str| result[member].as_str().unwrap_or_default();
        let (team_ref, team_name) = (text("team_ref"), text("team_name"));
        Ok(if result["closed"].as_bool() == Some(true) {
            format!(
                "closed the move of team {team_name:?} ({team_ref}): its ticket admits nobody from now on"
            )
        } else {
            format!("team {team_name:?} ({team_ref}) has no move: nothing changed")
        })
    })
}

fn run(options: &Options) -> Result<(), String> {
    let _lock = lock(options)?;

    let create_token = create_token(options)?;
    // The gateways are read before the log is opened: a configuration that does not read ends the start.
    let configured = match &options.gateway_config {
        Some(path) => Some(gateway::config::read(path)?),
        None => None,
    };
    let off = gateway::off::Off::beside(configured.as_ref(), &options.data);
    let gateways = match configured {
        Some(configured) => gateway::ready(configured, &options.data)?,
        None => None,
    };
    let tls = match &options.tls {
        Some(Tls::Files(certificate, key)) => Some(tls::serving(certificate, key)?),
        Some(Tls::SelfSigned) => {
            let (certificate, key, made) = tls::own_certificate(&options.data)?;
            if made {
                note(&format!(
                    "made the server's own certificate, {}",
                    certificate.display()
                ));
            }
            Some(tls::serving(&certificate, &key)?)
        }
        None => None,
    };
    let app = match &options.app_config {
        Some(path) => {
            // Without an app no team can turn them on, for its sessions neither.
            let store = options.files.as_ref();
            let store = store
                .map(|files| store::Store::open(&options.data, files))
                .transpose()?;
            note(&store.as_ref().map_or_else(
                || "the server keeps no files on the work items: --files is off".to_owned(),
                store::Store::says,
            ));
            let app = app::App::new(app::config::read(path)?, store.map(Arc::new))?;
            Some(Arc::new(app))
        }
        None => None,
    };
    let started = open(
        options,
        app.as_ref().map(|app| app.address.clone()),
        app.as_ref().is_some_and(|app| app.keeps_files()),
    )?;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("the runtime could not be started: {error}"))?;
    let (stop, stopping) = watch::channel(false);
    let gateways = gateways.map(|ready| Arc::new(ready.on(started.client.clone())));
    let shared = Arc::new(http::Shared {
        engine: started.client,
        create_token,
        stopping,
        times: http::Times::SERVED,
        long_bodies: tokio::sync::Semaphore::new(http::LONG_BODIES),
        gateways,
        had_files: store::Store::had_any(&options.data),
        app,
    });
    let served = runtime.block_on(async {
        // A stop is listened for before anything says that the server is up. The address file and the
        // `listening on` line are what a unit, a script and a test wait for, and a stop may follow either at
        // once. Until work item 374 the two streams were made after both: a SIGTERM in between met no handler
        // and ended the process by the signal's default action, with no last snapshot and the status "signal:
        // 15".
        let mut terminate =
            signal(SignalKind::terminate()).map_err(|error| format!("signals cannot be heard: {error}"))?;
        let mut interrupt =
            signal(SignalKind::interrupt()).map_err(|error| format!("signals cannot be heard: {error}"))?;
        // The rest of the start runs unless a stop comes first. A stop that comes while the gateways take
        // their places or the listener binds ends the start there, and nothing says that the server is up:
        // a stream keeps its signal, so without this the server would finish the start, write the address
        // file and the `listening on` line, and only then stop.
        let start = async {
            // The boards say which of the people are gateways, and of one that the configuration no longer names that it is gone.
            // It is said of all of them before any takes its place: a word about one cannot know the others' installations.
            let members = gateway::turns::Turns::members(shared.gateways.as_deref(), &options.data).await;
            let said = shared.engine.gateways(engine::Running::All(members)).await;
            said.map_err(|error| format!("the gateways could not be said on the boards: {}", error.message))?;
            // Every gateway is a member with a session before anything can be asked of it: a request that
            // came before that could not be carried.
            let turns = match &shared.gateways {
                Some(gateways) => {
                    let mut turns = gateway::turns::Turns::new(gateways);
                    turns.take_places(gateways).await;
                    Some(turns)
                }
                None => None,
            };
            let listener = TcpListener::bind(options.listen)
                .await
                .map_err(|error| format!("{} could not be listened on: {error}", options.listen))?;
            Ok::<_, String>((turns, listener))
        };
        let stop_asked = async {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
        };
        let Some(started) = before_a_stop(stop_asked, start).await else {
            note("stopping: the stop came before the server was up");
            return Ok(());
        };
        let (turns, listener) = started?;
        let address = listener
            .local_addr()
            .map_err(|error| format!("the listening address is not known: {error}"))?;
        let scheme = if tls.is_some() { "https" } else { "http" };
        let base = format!("{scheme}://{address}");
        if let Some(path) = &options.address_file {
            fs::write(path, format!("{base}\n"))
                .map_err(|error| format!("{} could not be written: {error}", path.display()))?;
        }
        let how = match (&tls, options.tls_in_front) {
            // What a team file pins when no authority signed the certificate.
            (Some(tls), _) => format!(" (certificate {})", tls.fingerprint),
            (None, true) => " (plain HTTP: TLS ends in front of the server)".to_owned(),
            (None, false) => " (plain HTTP on loopback)".to_owned(),
        };
        note(&format!("listening on {base}{how}"));
        if let Some(app) = &shared.app {
            note(&format!(
                "the board's app is at {}/app/, and people sign in to it with {}",
                app.address,
                app.with_whom()
            ));
            let (app, stopping) = (Arc::clone(app), shared.stopping.clone());
            let data = options.data.clone();
            tokio::spawn(Arc::clone(&app).nights(shared.engine.clone(), stopping.clone()));
            tokio::spawn(Arc::clone(&app).bring(shared.engine.clone(), data, stopping.clone()));
            tokio::spawn(async move { app.watch(stopping).await });
        }

        let acceptor = tls.map(|tls| tls.acceptor);
        let serving = tokio::spawn(http::serve(listener, acceptor, Arc::clone(&shared), DRAIN));
        // What a gateway that is turned off keeps is looked at now, and every hour.
        let said = off.look(note::now());
        for line in &said {
            note(line);
        }
        tokio::spawn(off.run(gateway::off::LOOK_EVERY, said, shared.stopping.clone()));
        // The gateways' turns begin with the listener: each goes to work on what waits for it.
        let turning = shared.gateways.as_ref().zip(turns).map(|(gateways, turns)| {
            tokio::spawn(gateway::turns::run(
                Arc::clone(gateways),
                turns,
                shared.stopping.clone(),
            ))
        });
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        note("stopping");
        // No new connection is taken; the requests that are being answered are answered, a receive that
        // waits at once, and then the listener's task ends.
        let _ = stop.send(true);
        let _ = serving.await;
        // A gateway's turn ends after the message it is carrying; one that Slack or a mail provider holds
        // up for longer is dropped with the runtime, and what it had not acknowledged waits in its inbox.
        if let Some(turning) = turning {
            let _ = tokio::time::timeout(DRAIN, turning).await;
        }
        Ok::<(), String>(())
    });
    // The engine ends when the last holder of a way to it has gone: what is still running is dropped, and
    // the engine writes its last snapshot.
    drop(shared);
    runtime.shutdown_timeout(Duration::from_secs(1));
    let _ = started.thread.join();
    served
}

/// Runs `start` unless `stop` comes first, and answers `None` when it did.
///
/// The stop is looked at first each time: a stop that had come before the start began, or that is there in
/// the moment the start is done, is a stop. What `start` was doing is dropped where it stood.
async fn before_a_stop<T>(stop: impl Future<Output = ()>, start: impl Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        () = stop => None,
        started = start => Some(started),
    }
}

#[cfg(test)]
mod tests {
    use std::future::{pending, ready};
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};

    use brigade_scratch::Scratch;

    use super::{Asking, MOVE_TICKET, NEW_SECRET, SecretPlace, before_a_stop};

    fn now<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    /// The one thing that ends the server at a fault, now that the build does not: without it an engine that is gone
    /// leaves the server listening.
    #[test]
    fn a_panic_ends_the_process_on_whichever_thread_it_is() {
        use std::os::unix::process::ExitStatusExt;
        // It is of no use to a `main` that does something else first.
        assert!(include_str!("main.rs").contains("\nfn main() -> ExitCode {\n    end_at_a_panic();\n"));
        const AT: &str = "BRIGADE_TEST_PANIC_AT";
        let name = "tests::a_panic_ends_the_process_on_whichever_thread_it_is";
        if let Ok(at) = std::env::var(AT) {
            super::end_at_a_panic();
            let fault = || panic!("a fault on purpose");
            assert_eq!(brigade_connect::apart::apart(fault), None::<()>);
            match at.as_str() {
                "apart" => {}
                "here" => fault(),
                "thread" => drop(std::thread::spawn(fault).join()),
                "task" => now(async { drop(tokio::spawn(async move { fault() }).await) }),
                "beside" => drop(brigade_connect::apart::apart(|| {
                    drop(std::thread::spawn(fault).join())
                })),
                _ => drop(now(async move { tokio::task::spawn_blocking(fault).await })),
            }
            return;
        }
        for (at, signal) in [
            ("apart", None),
            ("here", Some(6)),
            ("thread", Some(6)),
            ("task", Some(6)),
            ("beside", Some(6)),
            ("blocking", Some(6)),
        ] {
            let mut ends = std::process::Command::new(std::env::current_exe().unwrap());
            ends.args(["--exact", name]).env(AT, at);
            ends.stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            let ended = brigade_scratch::start(&mut ends)
                .unwrap()
                .wait_with_output()
                .unwrap();
            assert_eq!(
                (ended.status.signal(), ended.status.success()),
                (signal, signal.is_none()),
                "{at}"
            );
        }
    }

    #[test]
    fn a_start_runs_to_its_end_when_no_stop_comes() {
        assert_eq!(now(before_a_stop(pending(), ready("started"))), Some("started"));
    }

    #[test]
    fn a_stop_that_had_come_already_ends_the_start_before_it_begins() {
        let began = AtomicBool::new(false);
        let start = async {
            began.store(true, Ordering::SeqCst);
            "started"
        };
        assert_eq!(now(before_a_stop(ready(()), start)), None);
        assert!(
            !began.load(Ordering::SeqCst),
            "the start ran although the stop had come"
        );
    }

    #[test]
    fn a_stop_that_comes_while_the_start_waits_ends_it_where_it_stood() {
        let (finished, went_on) = (AtomicBool::new(false), AtomicBool::new(false));
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let start = async {
            // The start is on its way, and what it waits for never comes.
            stop.send(()).unwrap();
            pending::<()>().await;
            went_on.store(true, Ordering::SeqCst);
        };
        let stop_asked = async {
            stopped.await.unwrap();
            finished.store(true, Ordering::SeqCst);
        };
        assert_eq!(now(before_a_stop(stop_asked, start)), None);
        assert!(finished.load(Ordering::SeqCst) && !went_on.load(Ordering::SeqCst));
    }

    fn scratch(test: &str) -> Scratch {
        Scratch::new(&format!("secret-place-{test}"))
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    /// Why a place was not held for a team's new join secret, without the words every refusal begins
    /// with.
    fn refused(path: &Path) -> String {
        refused_for(path, NEW_SECRET)
    }

    /// Why a place was not held for `asking`, without the words every refusal of its command begins with.
    fn refused_for(path: &Path, asking: Asking) -> String {
        let Err(why) = SecretPlace::hold(path, asking) else {
            panic!("held a place at {}", path.display());
        };
        why.strip_prefix(&format!("{}: ", asking.not_done))
            .unwrap_or_else(|| panic!("{why}"))
            .to_owned()
    }

    #[test]
    fn a_secret_is_written_whole_to_a_file_of_its_owners_alone_and_over_nothing() {
        let dir = scratch("kept");
        let (named, unfinished) = (dir.join("ops.secret"), dir.join(".ops.secret.unfinished"));
        // What an earlier run that was cut short left behind is not in the way.
        std::fs::write(&unfinished, "half of something").unwrap();
        let place = SecretPlace::hold(&named, NEW_SECRET).unwrap();
        // The place is held beside the name, by a file only its owner reads, and the name is not there
        // until the secret is whole.
        assert!(!named.exists());
        assert_eq!(mode(&unfinished), 0o600);
        assert_eq!(std::fs::read_to_string(&unfinished).unwrap(), "");
        place.keep("the-secret-of-the-test").unwrap();
        assert_eq!(
            std::fs::read_to_string(&named).unwrap(),
            "the-secret-of-the-test\n"
        );
        assert_eq!(mode(&named), 0o600);
        assert!(!unfinished.exists());

        // A file that is there is never written over: not the one just written, and not a link that
        // leads nowhere, which a write would follow.
        let there = "the file --secret-file names is there already, and nothing is written over: name a file \
                     that is not there";
        assert_eq!(refused(&named), there);
        let link = dir.join("link");
        std::os::unix::fs::symlink(dir.join("nowhere"), &link).unwrap();
        assert_eq!(refused(&link), there);
        assert!(!dir.join("nowhere").exists());
        assert_eq!(
            std::fs::read_to_string(&named).unwrap(),
            "the-secret-of-the-test\n"
        );
    }

    #[test]
    fn a_place_that_cannot_be_held_is_refused_by_the_options_name_and_never_by_the_path() {
        let dir = scratch("refused");
        for (path, why) in [
            (
                PathBuf::from("PATH-MUST-NOT-LEAK/ops.secret"),
                "--secret-file takes an absolute path",
            ),
            (
                dir.join("PATH-MUST-NOT-LEAK").join("ops.secret"),
                "the directory of the file --secret-file names is not there",
            ),
            (PathBuf::from("/"), "--secret-file names no file"),
        ] {
            let refusal = refused(&path);
            assert_eq!(refusal, why);
            assert!(!refusal.contains("MUST-NOT-LEAK"));
        }
        // A directory where the file is to be is there already, like any file.
        assert!(refused(&dir).contains("is there already"));
    }

    #[test]
    fn the_place_of_a_move_ticket_is_held_and_refused_in_its_own_commands_words() {
        let dir = scratch("ticket");
        let named = dir.join("ops.move-ticket");
        SecretPlace::hold(&named, MOVE_TICKET)
            .unwrap()
            .keep("the-ticket-of-the-test")
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&named).unwrap(),
            "the-ticket-of-the-test\n"
        );
        assert_eq!(mode(&named), 0o600);
        for (path, why) in [
            (
                PathBuf::from("PATH-MUST-NOT-LEAK/ops.move-ticket"),
                "--ticket-file takes an absolute path",
            ),
            (
                dir.join("PATH-MUST-NOT-LEAK").join("ops.move-ticket"),
                "the directory of the file --ticket-file names is not there",
            ),
            (PathBuf::from("/"), "--ticket-file names no file"),
            (
                named.clone(),
                "the file --ticket-file names is there already, and nothing is written over: name a file \
                 that is not there",
            ),
        ] {
            // The words are the command's own: a refusal of one command never names the other's option.
            let refusal = refused_for(&path, MOVE_TICKET);
            assert_eq!(refusal, why);
            assert!(!refusal.contains("MUST-NOT-LEAK") && !refusal.contains("--secret-file"));
        }
        assert_eq!(
            std::fs::read_to_string(&named).unwrap(),
            "the-ticket-of-the-test\n"
        );
    }

    #[test]
    fn a_place_let_go_of_or_one_that_cannot_be_kept_leaves_nothing_behind() {
        let dir = scratch("let-go");
        let (named, unfinished) = (dir.join("ops.secret"), dir.join(".ops.secret.unfinished"));
        // The command was refused after the place was held: nothing was made.
        drop(SecretPlace::hold(&named, NEW_SECRET).unwrap());
        assert!(!named.exists() && !unfinished.exists());

        // The secret could not be given its name, here because a directory took the name meanwhile: the
        // failure is told, and the file that held the secret is gone.
        let place = SecretPlace::hold(&named, NEW_SECRET).unwrap();
        std::fs::create_dir(&named).unwrap();
        assert!(place.keep("the-secret-of-the-test").is_err());
        assert!(!unfinished.exists());
        assert!(named.is_dir());
    }
}
