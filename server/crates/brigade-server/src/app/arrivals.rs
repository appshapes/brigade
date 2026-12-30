//! What the server does by itself for the boards of another tool that teams follow: it brings one here, or lets it go.
//!
//! The engine's state says which boards those are and how far each is, so a server that ended goes on with them when it is
//! started again. What is on the board already says itself which card it is from, so nothing comes twice, wherever the server
//! stopped.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use brigade_board::write::Refused;
use brigade_connect::arrive::Why;
use brigade_connect::trello::TRELLO as THERE;
use brigade_connect::{Answers, Arrival, arrive_among, let_go, settled};
use brigade_core::connections::Stage;
use brigade_core::error::{Code, Error};
use serde::Serialize;
use tokio::sync::{Notify, Semaphore, SemaphorePermit, watch};
use tokio::time::Instant;

use super::board::{Carrying, Coming, Folds, Looking, Settled};
use crate::engine::{AtWork, Client, ConnectionAsk};
use crate::note::note;
use crate::trello::{KEPT, Reading, Trouble};

/// How often the server looks whether there is something to do that nobody pressed for, which is what a stop left and what did
/// not go before.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How many boards are worked on at once.
const AT_ONCE: usize = 4;

/// How long the server leaves a board after it could not go on with it, twice as long each time.
const LEFT_FIRST: Duration = Duration::from_secs(60);
const LEFT_AT_MOST: Duration = Duration::from_secs(60 * 60);

/// How long a board waits at most before it is looked at again whether its connection may write.
const WAITS_AT_MOST: Duration = Duration::from_secs(60);

/// How often a board is written on until it is all here, before the server leaves it for a while.
const PASSES: usize = 1000;

/// After how many times that somebody else's change came between the team's own acts wait for one step of it.
const POLITE: usize = 3;

/// A board there, by its team and its id.
pub type Of = (String, String);

/// How far a board is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Far {
    /// Of how many cards how many are here.
    pub cards: usize,
    pub of: usize,
}

/// Why the server does not go on with a board now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// The server has no account at Trello any more.
    NoAccount,
    /// Trello did not answer with the board.
    By(Trouble),
    /// The account was taken off the board and added again. That can have been for another team, so this one's owner is asked.
    Again,
    /// The board is closed there.
    Closed,
    /// What is still to come of it does not fit.
    NoRoom,
    /// The connection has written its bytes of the hour.
    Hour,
    Fault,
}

impl Held {
    /// What the app calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::NoAccount => "no_account",
            Self::By(Trouble::Gone) => "gone",
            Self::By(trouble) => trouble.name(),
            Self::Again => "added_again",
            Self::Closed => "closed",
            Self::NoRoom => "no_room",
            Self::Hour => "hour",
            Self::Fault => "fault",
        }
    }
}

/// How a board that is worked on stands, as far as the server knows since it was started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stands {
    pub far: Option<Far>,
    pub held: Option<Held>,
}

/// A board that the server could not go on with.
struct Left {
    held: Held,
    times: u32,
    /// When it is tried again.
    until: Instant,
}

/// Why something of a board was not done: the server goes on with it later, unless it is not followed any more.
pub enum Stopped {
    NotFollowed,
    Held(Held),
}

impl From<Error> for Stopped {
    fn from(error: Error) -> Self {
        match error.code {
            Code::NotFound => Self::NotFollowed,
            _ => Self::Held(Held::Fault),
        }
    }
}

/// What the page that brought a board had: it is as it was shown there then, whatever is so by now.
struct Given {
    reading: Arc<Reading>,
    answers: Answers,
    at: Instant,
}

/// What the server is doing for the boards of other tools.
pub struct Arrivals {
    given: Mutex<HashMap<Of, Given>>,
    far: Mutex<HashMap<Of, Far>>,
    /// The boards that somebody works on now or waits to, with what is done for each.
    busy: Mutex<HashMap<Of, Stage>>,
    /// Those that could not go on, each for the stage it was in.
    left: Mutex<HashMap<(Of, Stage), Left>>,
    places: Semaphore,
    wake: Notify,
    came: Notify,
}

impl Default for Arrivals {
    fn default() -> Self {
        Self {
            given: Mutex::default(),
            far: Mutex::default(),
            busy: Mutex::default(),
            left: Mutex::default(),
            places: Semaphore::new(AT_ONCE),
            wake: Notify::new(),
            came: Notify::new(),
        }
    }
}

/// What a lock holds. Nothing here is half done when its holder ends.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The board that is worked on, until this ends.
struct Busy<'a>(&'a Arrivals, Of);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        held(&self.0.busy).remove(&self.1);
    }
}

/// Reads a board there for a team that follows it.
pub trait Reads: Send + Sync {
    /// The board.
    ///
    /// # Errors
    /// Why it cannot be read now.
    fn read(&self, of: &AtWork) -> impl Future<Output = Result<Arc<Reading>, Held>> + Send;
}

impl Arrivals {
    /// Brings a board with what its page had. That is here before anybody can go to work on the board, and is kept only for one that
    /// is on its way then, as `brings` says.
    ///
    /// # Errors
    /// Those of `brings`.
    pub async fn bring(
        &self,
        of: Of,
        (reading, answers): (Arc<Reading>, Answers),
        brings: impl Future<Output = Result<bool, Error>>,
    ) -> Result<(), Error> {
        let at = Instant::now();
        let given = Given { reading, answers, at };
        let before = held(&self.given).insert(of.clone(), given);
        let brought = brings.await;
        if !matches!(brought, Ok(true)) {
            let mut given = held(&self.given);
            match before {
                Some(before) => given.insert(of, before),
                None => given.remove(&of),
            };
        }
        self.wake.notify_one();
        brought.map(drop)
    }

    /// Goes to work on what the engine says that there is to do.
    pub fn look(&self) {
        self.wake.notify_one();
    }

    /// Waits until the server is through with a board.
    pub async fn came(&self) {
        self.came.notified().await;
    }

    /// How the boards of a team stand that are on their way, by their ids there.
    pub fn stand(&self, team_ref: &str) -> HashMap<String, Stands> {
        let mut all: HashMap<String, Stands> = HashMap::new();
        for ((_, board), far) in held(&self.far).iter().filter(|((team, _), _)| team == team_ref) {
            all.entry(board.clone()).or_default().far = Some(*far);
        }
        let left = held(&self.left);
        let arriving = left
            .iter()
            .filter(|(((team, _), is), _)| team == team_ref && *is == Stage::Arriving);
        for (((_, board), _), left) in arriving {
            all.entry(board.clone()).or_default().held = Some(left.held);
        }
        all
    }

    /// Forgets what is of no use any more: of boards that nobody waits for, and what a page had and nobody took.
    fn forget(&self, all: &[AtWork], now: Instant) {
        let is_waited_for = |of: &Of, is: Stage| {
            let mut all = all.iter();
            all.any(|work| work.followed.is == is && work.team_ref == of.0 && work.board == of.1)
        };
        held(&self.left).retain(|(of, is), _| is_waited_for(of, *is));
        held(&self.far).retain(|of, _| is_waited_for(of, Stage::Arriving));
        held(&self.given).retain(|_, given| now < given.at + KEPT);
    }

    fn is_left(&self, of: &Of, is: Stage, now: Instant) -> bool {
        let left = held(&self.left);
        left.get(&(of.clone(), is)).is_some_and(|left| now < left.until)
    }

    /// Leaves a board for a while, longer each time, and says so in the log the first time.
    fn leave(&self, of: Of, is: Stage, why: Held) {
        let mut left = held(&self.left);
        let had = left.get(&(of.clone(), is));
        let times = had.map_or(0, |had| had.times + 1);
        if had.is_none_or(|had| had.held != why) {
            note(&format!(
                "a board of another tool waits and is tried again: {}",
                why.name()
            ));
        }
        let wait = LEFT_FIRST.saturating_mul(2_u32.saturating_pow(times));
        let until = Instant::now() + wait.min(LEFT_AT_MOST);
        left.insert(
            (of, is),
            Left {
                held: why,
                times,
                until,
            },
        );
    }

    /// Does what there is to do, until the server stops.
    pub async fn run(
        self: Arc<Self>,
        folds: Arc<Folds>,
        engine: Client,
        reads: Arc<impl Reads + 'static>,
        mut stopping: watch::Receiver<bool>,
    ) {
        let mut every = tokio::time::interval(LOOK_EVERY);
        loop {
            tokio::select! {
                _ = every.tick() => {}
                () = self.wake.notified() => {}
                _ = stopping.wait_for(|stopping| *stopping) => return,
            }
            let Ok(all) = engine.at_work().await else { return };
            let now = Instant::now();
            self.forget(&all, now);
            for work in all {
                let (of, is) = ((work.team_ref.clone(), work.board.clone()), work.followed.is);
                if self.is_left(&of, is, now) || !self.begins(&of, is) {
                    continue;
                }
                let (this, folds) = (Arc::clone(&self), Arc::clone(&folds));
                let (engine, reads, mut stopping) = (engine.clone(), Arc::clone(&reads), stopping.clone());
                tokio::spawn(async move {
                    let busy = Busy(&this, of.clone());
                    let done = tokio::select! {
                        done = this.work(&folds, &engine, reads.as_ref(), &work) => done,
                        _ = stopping.wait_for(|stopping| *stopping) => return,
                    };
                    match done {
                        Err(Stopped::Held(why)) => this.leave(of, is, why),
                        // One that was let go of meanwhile, or turned off, is no trouble. What there is to do then is looked for.
                        Ok(()) | Err(Stopped::NotFollowed) => {
                            held(&this.given).remove(&of);
                            held(&this.far).remove(&of);
                            held(&this.left).remove(&(of, is));
                        }
                    }
                    // It is free before it is looked for what there is to do now: that can be this board again, or the team's next.
                    drop(busy);
                    this.wake.notify_one();
                    this.came.notify_one();
                });
            }
        }
    }

    /// Whether somebody may go to work on a board now. Of a team's boards that arrive, one does at a time: they are read one after
    /// another, and those that wait take no place from another team.
    fn begins(&self, of: &Of, is: Stage) -> bool {
        let mut busy = held(&self.busy);
        let of_team = |(other, does): (&Of, &Stage)| other.0 == of.0 && *does == Stage::Arriving;
        if busy.contains_key(of) || is == Stage::Arriving && busy.iter().any(of_team) {
            return false;
        }
        busy.insert(of.clone(), is);
        true
    }

    /// One of the places at which boards are worked on, whoever has waited longest first.
    pub async fn place(&self) -> Option<SemaphorePermit<'_>> {
        self.places.acquire().await.ok()
    }

    /// Does what one board waits for, to its end.
    async fn work(
        &self,
        folds: &Folds,
        engine: &Client,
        reads: &impl Reads,
        work: &AtWork,
    ) -> Result<(), Stopped> {
        // It is one place from the reading to the end. Whoever waits for the hour gives it back and keeps the reading. Held are,
        // beside those that are worked on, that one of each team, and what its owner looked at last and pressed for (`given`).
        let place = self.place().await;
        let goes = match work.followed.is {
            Stage::Here => return Ok(()),
            Stage::Leaving => {
                held(&self.given).remove(&(work.team_ref.clone(), work.board.clone()));
                let (connection, board) = (work.connection.clone(), work.board.clone());
                self.write(folds, engine, (work, place), move |here, at| {
                    let files = let_go(&here.board, (THERE, &connection, &board), at)?;
                    Ok(Coming {
                        files,
                        goes: BTreeMap::new(),
                        is: Far::default(),
                    })
                })
                .await?
                .0
            }
            Stage::Arriving => self.arrives(folds, engine, reads, (work, place)).await?,
        };
        let done = ConnectionAsk::Done(
            work.team_ref.clone(),
            work.connection.clone(),
            work.board.clone(),
            work.followed.is,
            goes,
        );
        engine.connection(done).await?;
        Ok(())
    }

    async fn arrives(
        &self,
        folds: &Folds,
        engine: &Client,
        reads: &impl Reads,
        (work, place): (&AtWork, Option<SemaphorePermit<'_>>),
    ) -> Result<BTreeMap<String, String>, Stopped> {
        let of = (work.team_ref.clone(), work.board.clone());
        let given = held(&self.given).remove(&of);
        let (reading, answers) = match given {
            Some(Given { reading, answers, .. }) => (reading, Some(answers)),
            None => (reads.read(work).await.map_err(Stopped::Held)?, None),
        };
        if reading.added != work.followed.added {
            return Err(Stopped::Held(Held::Again));
        }
        let stopped = Arc::new(Mutex::new(None));
        let says = Arc::clone(&stopped);
        let (connection, board, followed) =
            (work.connection.clone(), work.board.clone(), work.followed.clone());
        // Where each list went, by the pass that wrote the lists.
        let went = Arc::new(Mutex::new(followed.goes.clone()));
        let written = self.write(folds, engine, (work, place), move |here, _| {
            let mut went = held(&went);
            let mut lists = settled(&went, &here.board);
            // What the owner said is so until the lists are there, and from then on what is there.
            let is_there = went
                .values()
                .all(|key| here.board.lists.current.iter().any(|list| list.key == *key));
            if let Some(answers) = answers.as_ref().filter(|_| !is_there) {
                lists.clone_from(&answers.lists);
            }
            let answers = Answers {
                boards: Some([board.clone()].into()),
                lists,
                people: BTreeMap::new(),
            };
            let people = here.people();
            let arrival: Arrival = arrive_among(
                &reading.source,
                &here.here(&people, &connection, reading.read_at),
                &answers,
            );
            // It comes whole or not at all, and is judged anew with each step: what is here stays, and nothing ends as if all of it
            // had come.
            if !arrival.boards.iter().any(|board| board.comes) {
                let is_closed = arrival.left.iter().any(|left| left.why == Why::ClosedBoard);
                *held(&says) = Some(if is_closed { Held::Closed } else { Held::NoRoom });
                return Err(Refused::Full);
            }
            *went = arrival.goes();
            let by = here.board.people.now(&followed.by);
            let by = by.map_or(("", ""), |person| (person.name.as_str(), person.id.as_str()));
            let files = if by.0.is_empty() {
                arrival.files(&here.board)
            } else {
                arrival.files_by(&here.board, by)
            }?;
            let new = arrival.cards.iter().filter(|card| card.item.is_none()).count();
            let of = arrival.cards.len();
            Ok(Coming {
                files,
                goes: went.clone(),
                is: Far { cards: of - new, of },
            })
        });
        let written = written.await;
        let why = *held(&stopped);
        written
            .map(|(goes, _)| goes)
            .map_err(|stopped| why.map_or(stopped, Stopped::Held))
    }

    /// Writes what `made` makes of the team's board as it stands, a step at a time, and makes it anew each time that the
    /// board went on under it. What was written is not made again.
    pub async fn write(
        &self,
        folds: &Folds,
        engine: &Client,
        (work, mut place): (&AtWork, Option<SemaphorePermit<'_>>),
        made: impl Fn(&Looking, brigade_board::time::Instant) -> Result<Coming, Refused> + Send + Sync + 'static,
    ) -> Result<Settled, Stopped> {
        let of = (work.team_ref.clone(), work.board.clone());
        let made = Arc::new(made);
        let mut between = 0;
        for _ in 0..PASSES {
            let made = Arc::clone(&made);
            let carrying = Carrying {
                of: work,
                is_alone: between >= POLITE,
                far: &|far| {
                    if work.followed.is == Stage::Arriving {
                        held(&self.far).insert(of.clone(), far);
                    }
                },
            };
            match folds
                .carry(engine, carrying, move |here, at| made(here, at))
                .await
            {
                Ok((Some(written), _)) => return Ok(written),
                Ok((None, wrote)) => {
                    held(&self.left).remove(&(of.clone(), work.followed.is));
                    between = if wrote { 0 } else { between + 1 };
                }
                Err(error) => match error.retry_after_ms {
                    // The place is another board's meanwhile, and whether this one is still followed is asked again soon.
                    Some(wait) => {
                        drop(place.take());
                        self.leave(of.clone(), work.followed.is, Held::Hour);
                        tokio::time::sleep(Duration::from_millis(wait).min(WAITS_AT_MOST)).await;
                        place = self.place().await;
                    }
                    None => return Err(error.into()),
                },
            }
        }
        Err(Stopped::Held(Held::Fault))
    }
}

#[cfg(test)]
pub mod tests {
    use std::path::PathBuf;

    use brigade_connect::source::{Is, Source, SourceBoard, SourceCard, SourceList};
    use brigade_core::access::{Act, Identity, SignIn};
    use brigade_core::hash::sha256_hex;
    use brigade_core::trials::{For, TRELLO};
    use hyper::body::Bytes;
    use serde_json::{Value, json};

    use super::*;
    use crate::engine::{self, AppAsk, Settings};
    use crate::options::LogKind;

    const ADDED: &str = "2026-12-30T08:00:00Z";
    pub const DANA: &str = "dana";

    fn source(board: &str, cards: usize) -> Source {
        let at = brigade_board::time::Instant::parse(ADDED).unwrap();
        let card = |nth: usize| SourceCard {
            id: format!("{board}-{nth}"),
            number: i64::try_from(nth).unwrap() + 1,
            link: String::new(),
            is: Is::Work,
            title: format!("Card {nth}"),
            text: String::new(),
            list: format!("{board}-list"),
            order: 0,
            is_archived: false,
            active: String::new(),
            people: Vec::new(),
            labels: Vec::new(),
            unknown_labels: 0,
            checklists: Vec::new(),
            due: None,
            is_complete: false,
            files: 0,
            comments: 0,
            made_at: at,
            made_by: None,
        };
        let of = SourceBoard {
            id: board.to_owned(),
            name: format!("Board {board}"),
            workspace: "w1".to_owned(),
            lists: vec![SourceList {
                id: format!("{board}-list"),
                name: "Ideas".to_owned(),
                is_archived: false,
            }],
            cards: (0..cards).map(card).collect(),
            ..SourceBoard::default()
        };
        Source {
            tool: THERE,
            boards: vec![of],
        }
    }

    fn reading(team_ref: &str, source: Source, added: &str) -> Arc<Reading> {
        Arc::new(Reading {
            id: "1".to_owned(),
            team_ref: team_ref.to_owned(),
            board: source.boards[0].id.clone(),
            source: Arc::new(source),
            read_at: brigade_board::time::Instant::parse(ADDED).unwrap(),
            added: added.to_owned(),
            words: std::collections::BTreeSet::new(),
        })
    }

    /// What is there of each board, by its id. Of any other the account was taken off.
    #[derive(Default)]
    struct There(HashMap<String, Arc<Reading>>);

    impl Reads for There {
        async fn read(&self, of: &AtWork) -> Result<Arc<Reading>, Held> {
            let there = self.0.get(&of.board).map(Arc::clone);
            there.ok_or(Held::By(Trouble::Gone))
        }
    }

    /// A team with a board, whose owner is signed in and has Trello on.
    pub struct Rig {
        pub engine: Client,
        pub folds: Arc<Folds>,
        pub arrivals: Arc<Arrivals>,
        pub team_ref: String,
        /// The server's directory.
        pub data: PathBuf,
    }

    impl Rig {
        pub async fn new(name: &str) -> Self {
            let data: PathBuf =
                std::env::temp_dir().join(format!("brigade-arrivals-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&data);
            std::fs::create_dir_all(&data).unwrap();
            let engine = engine::start(Settings {
                data: data.clone(),
                log: LogKind::File,
                feed_control: String::new(),
                feed_self: String::new(),
                driver_dir: None,
                snapshot_every: 2000,
                feed_roll_bytes: 16 << 20,
                app: Some("https://board.example.com".to_owned()),
            })
            .unwrap()
            .client;
            let ask = async |owner: Option<String>, path: &str, body: Value| {
                let body = Bytes::from(body.to_string());
                engine.ask(owner, true, true, path, body).await.unwrap()
            };
            let made = ask(
                None,
                "/v1/team/create",
                json!({"team_name": "ops", "human_label": DANA}),
            )
            .await;
            let team_ref = made["team_ref"].as_str().unwrap().to_owned();
            let owner = Some(sha256_hex(made["credential"].as_str().unwrap()));
            let first = json!({"v": 1, "item": "00000000000000aa", "seq": 1, "at": ADDED, "by": DANA,
                "set": {"number": 900, "title": "Paint the boathouse", "list": "todo"}});
            let path = "items/00000000000000aa/000000001-1767225600000-0000000a.json";
            let push =
                json!({"team_ref": team_ref, "changes": [{"path": path, "content": first.to_string()}]});
            ask(owner.clone(), "/v1/board/push", push).await;
            let open = ask(owner, "/v1/board/open", json!({"team_ref": team_ref})).await;
            let secret = open["link"].as_str().unwrap().split_once('#').unwrap().1;
            let who = SignIn {
                identity: Identity::new("google", DANA, DANA, "dana@example.com"),
                link: Some(sha256_hex(secret)),
                browser: DANA.to_owned(),
                ..SignIn::default()
            };
            engine.app(AppAsk::SignIn(Box::new(who))).await.unwrap();
            let act = Act::Trial(team_ref.clone(), TRELLO.name.to_owned(), Some(For::Everybody));
            let browser = Some(DANA.to_owned());
            engine.app(AppAsk::Act { browser, act }).await.unwrap();
            Self {
                engine,
                folds: Arc::new(Folds::new("app")),
                arrivals: Arc::default(),
                team_ref,
                data,
            }
        }

        fn of(&self, board: &str) -> Of {
            (self.team_ref.clone(), board.to_owned())
        }

        /// The owner presses for a board of so many cards.
        async fn brings(&self, board: &str, cards: usize) {
            self.brings_it(reading(&self.team_ref, source(board, cards), ADDED))
                .await;
        }

        /// The owner presses for a board as it was read.
        pub async fn brings_it(&self, reading: Arc<Reading>) {
            let board = reading.board.clone();
            let brought = (Arc::clone(&reading), Answers::default());
            let brings = self
                .folds
                .bring(&self.engine, Some(DANA.to_owned()), &self.team_ref, brought);
            let given = (reading, Answers::default());
            self.arrivals.bring(self.of(&board), given, brings).await.unwrap();
        }

        /// The server was started again: what a page had is gone.
        fn starts_again(&mut self) {
            self.arrivals = Arc::default();
        }

        async fn at_work(&self, board: &str) -> Option<AtWork> {
            let all = self.engine.at_work().await.unwrap();
            all.into_iter().find(|work| work.board == board)
        }

        pub async fn works(&self, board: &str, there: &impl Reads) -> Option<Held> {
            let work = self.at_work(board).await.unwrap();
            let done = self.arrivals.work(&self.folds, &self.engine, there, &work).await;
            match done {
                Ok(()) => None,
                Err(Stopped::Held(why)) => Some(why),
                Err(Stopped::NotFollowed) => panic!("it is followed"),
            }
        }

        /// How many of the board's work items are from another tool.
        async fn cards(&self) -> usize {
            let question = super::super::board::Question::Followed(HashMap::new(), HashMap::new());
            let answer = self
                .folds
                .answer(&self.engine, Some(DANA.to_owned()), &self.team_ref, question);
            let answer: Value = serde_json::from_str(&answer.await.unwrap()).unwrap();
            let boards = answer["boards"].as_array().unwrap().iter();
            boards
                .map(|board| usize::try_from(board["cards"].as_u64().unwrap()).unwrap())
                .sum()
        }
    }

    /// A board that the server cannot go on with stays on its way, says why, and is all here once it can.
    #[tokio::test]
    async fn a_board_that_cannot_come_whole_is_never_said_to_be_here() {
        let mut rig = Rig::new("whole").await;
        rig.brings("b1", 3).await;
        rig.starts_again();
        let of = |source: Source, added: &str| {
            There(HashMap::from([(
                "b1".to_owned(),
                reading(&rig.team_ref, source, added),
            )]))
        };
        let mut closed = source("b1", 3);
        closed.boards[0].is_closed = true;
        let tries = [
            (There::default(), Held::By(Trouble::Gone)),
            (of(closed, ADDED), Held::Closed),
            (of(source("b1", 10_001), ADDED), Held::NoRoom),
            (of(source("b1", 3), "2026-12-30T09:00:00Z"), Held::Again),
        ];
        for (there, why) in tries {
            assert_eq!(rig.works("b1", &there).await, Some(why));
            assert_eq!(rig.cards().await, 0, "{why:?}");
        }
        let there = of(source("b1", 3), ADDED);
        assert_eq!(rig.works("b1", &there).await, None);
        assert!(rig.at_work("b1").await.is_none());
        assert_eq!(rig.cards().await, 3);
        // A press for a board that is here keeps nothing of what the page had.
        rig.brings("b1", 3).await;
        assert!(held(&rig.arrivals.given).is_empty());
    }

    /// Boards that cannot go on hold up no other, however many they are, and are left alone for a while.
    #[tokio::test]
    async fn boards_that_cannot_go_on_hold_up_no_other() {
        let mut rig = Rig::new("others").await;
        let stuck: Vec<String> = (0..=AT_ONCE).map(|nth| format!("a{nth}")).collect();
        for board in &stuck {
            rig.brings(board, 1).await;
        }
        rig.brings("z", 2).await;
        rig.starts_again();
        let there = There(HashMap::from([(
            "z".to_owned(),
            reading(&rig.team_ref, source("z", 2), ADDED),
        )]));
        let (stop, stopping) = watch::channel(false);
        let run = tokio::spawn(Arc::clone(&rig.arrivals).run(
            Arc::clone(&rig.folds),
            rig.engine.clone(),
            Arc::new(there),
            stopping,
        ));
        let deadline = Instant::now() + Duration::from_secs(120);
        let is_left = |rig: &Rig| {
            let stand = rig.arrivals.stand(&rig.team_ref);
            let gone = Some(Held::By(Trouble::Gone));
            stuck
                .iter()
                .all(|board| stand.get(board).is_some_and(|one| one.held == gone))
        };
        while rig.at_work("z").await.is_some() || !is_left(&rig) {
            assert!(Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(rig.cards().await, 2);
        let now = Instant::now();
        assert!(rig.arrivals.is_left(&rig.of("a0"), Stage::Arriving, now));
        assert!(
            !rig.arrivals.is_left(&rig.of("a0"), Stage::Leaving, now),
            "letting go of it waits for nothing"
        );
        stop.send_replace(true);
        run.await.unwrap();
    }

    /// However many boards a team brings, another team's finds a place, and what a team lets go of waits for no arrival.
    #[test]
    fn one_board_of_a_team_arrives_at_a_time() {
        let arrivals = Arrivals::default();
        let of = |team: &str, board: &str| (team.to_owned(), board.to_owned());
        assert!(arrivals.begins(&of("a", "1"), Stage::Arriving));
        assert!(!arrivals.begins(&of("a", "2"), Stage::Arriving));
        assert!(!arrivals.begins(&of("a", "1"), Stage::Leaving), "one does it");
        assert!(arrivals.begins(&of("a", "3"), Stage::Leaving));
        assert!(arrivals.begins(&of("b", "1"), Stage::Arriving));
        drop(Busy(&arrivals, of("a", "1")));
        assert!(arrivals.begins(&of("a", "2"), Stage::Arriving));
    }

    #[test]
    fn the_app_has_a_name_for_each_reason() {
        let shapes = include_str!("../../../../app/src/shapes.ts");
        let of = shapes.split("export type Held = ").nth(1).unwrap();
        let mut theirs: Vec<&str> = of.split(';').next().unwrap().split(" | ").collect();
        let by = [
            Trouble::Gone,
            Trouble::Refused,
            Trouble::Busy,
            Trouble::Late,
            Trouble::Down,
            Trouble::TooLarge,
        ];
        let others = [
            Held::NoAccount,
            Held::Again,
            Held::Closed,
            Held::NoRoom,
            Held::Hour,
            Held::Fault,
        ];
        let all = by.into_iter().map(Held::By).chain(others);
        let mut ours: Vec<String> = all.map(|why| format!("{:?}", why.name())).collect();
        theirs.sort_unstable();
        ours.sort_unstable();
        assert_eq!(theirs, ours);
    }

    #[test]
    fn a_board_is_left_longer_each_time_and_an_hour_at_most() {
        let arrivals = Arrivals::default();
        let of = ("t".to_owned(), "b".to_owned());
        for minutes in [1, 2, 4, 8, 16, 32, 60, 60] {
            let now = Instant::now();
            arrivals.leave(of.clone(), Stage::Arriving, Held::Fault);
            let wait = held(&arrivals.left)[&(of.clone(), Stage::Arriving)].until - now;
            assert_eq!((wait.as_secs() + 30) / 60, minutes);
        }
    }
}
