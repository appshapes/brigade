//! The one thread that owns the state and the log.
//!
//! Every request is a job on this thread's queue. The thread answers the jobs in the order they arrive:
//! it runs each against the state, appends the records the batch made to the log, waits for the sync, and
//! only then sends the answers. So there is one order, the thread's own, and an answer is never ahead of the
//! disk. The jobs that are waiting when the thread looks share one sync.
//!
//! A team the operator takes in from another backend is a job too, of a kind of its own, and so are the
//! owner the operator names for a team, the team the operator takes back, the team the operator removes,
//! and the move of a team's members that the operator opens or closes: each changes the state through the
//! same queue, the same append and the same sync, and none of these kinds is reached by a request. A
//! request has its own way to three of them, as any request has (the contract's section 3b): it takes a
//! team in for the caller that then owns it, and opens and closes a move for the team's owner. Naming an
//! owner, taking a team back and removing a team are the operator's alone.
//!
//! A failed append ends the process: the state already holds what the log does not, and nothing may be
//! answered from it. So does a board's file that could not be written ([`Boards`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use brigade_connect::arrive::Numbered;
use brigade_connect::releases::ReleasesHere;
use brigade_connect::right::KnownAs;
use brigade_connect::source::Tool;
use brigade_core::access::{self, Act, Reader, SignIn};
use brigade_core::board::{BoardRequest, Change};
use brigade_core::connections::{
    self, Bringing, Connection, EndsGoTo, FilesSay, Followed, Found, Named, Stage, Told,
};
use brigade_core::hash::hex;
use brigade_core::people::{self, Carries, Gateways, Known, Seen};
use brigade_core::record::LONGEST_ENCODED_BYTES;
use brigade_core::state::{Sentence, Team};
use brigade_core::trials::{FILES, Trial};
use brigade_core::{
    Entropy, Entry, Error, JoinFailures, Outcome, Request, State, Timestamp, answer, board, close_move,
    import_team, open_move, remove_team, set_owner, take_back,
};
use brigade_log::{FileLog, KEY_BYTES, Log, LogError, Position, Sealer, disk};
use hyper::body::Bytes;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot, watch};

use crate::boards::{Boards, Stand, Unread};
use crate::note::{self, note};
use crate::options::LogKind;
use crate::said;
use crate::snapshot;
use crate::tool;

/// How many jobs wait for the engine at most before a request is made to wait for room.
const QUEUE: usize = 1024;

/// How many jobs share one sync at most.
const BATCH: usize = 256;

/// After how many bytes of requests no further job joins them. The log has a time for one append, and pushes of a
/// board's changes could give it hundreds of megabytes.
const BATCH_BYTES: usize = 4 << 20;

/// What the engine is started with.
// A build without the Cavalry feed reads none of the feed's settings.
#[cfg_attr(not(feature = "cavalry"), allow(dead_code))]
pub struct Settings {
    /// The directory everything is kept in.
    pub data: PathBuf,
    /// The ordered log.
    pub log: LogKind,
    /// The UDP address of the Cavalry feed.
    pub feed_control: String,
    /// The UDP address the server reads its own feed on.
    pub feed_self: String,
    /// Cavalry's driver directory, when the operator chose one.
    pub driver_dir: Option<PathBuf>,
    /// Records between two snapshots.
    pub snapshot_every: u64,
    /// How many bytes a recording of the feed holds before it is rolled.
    pub feed_roll_bytes: u64,
    /// The address of the server's app, where people sign in to one.
    pub app: Option<String>,
    /// Whether the server keeps the files of work items.
    pub keeps_files: bool,
}

/// What the app asks for a browser: `brigade_core::access` has the rules.
pub enum AppAsk {
    /// What a link's page says, by the hash of its secret.
    Look(String),
    /// To spend a link that its reader says is not theirs.
    Refuse(String),
    /// To sign in whom a provider vouched for.
    SignIn(Box<SignIn>),
    /// What somebody who is signed in asks for.
    Act {
        /// The hash of the browser's cookie.
        browser: Option<String>,
        /// What.
        act: Act,
    },
}

/// What the app asks of a team's board for a browser.
#[derive(Clone)]
pub struct BoardAsk {
    /// The hash of the browser's cookie.
    pub browser: Option<String>,
    pub team_ref: String,
    /// The cursor the browser goes on from, when it has one.
    pub after: Option<String>,
    /// The board that is folded already, by its name, and up to which position: the answer then has the changes
    /// after it. None when only the board's stand is asked for.
    pub folded: Option<(String, u64)>,
    /// The features in trial that this is a request of: whoever has none of them on is refused, where there is any.
    pub trials: Vec<&'static Trial>,
}

/// What a member's request about the files of a team's board asks of it.
#[derive(Clone)]
pub struct MemberAsk {
    /// The hash of the credential that the request presented.
    pub credential: Option<String>,
    pub team_ref: String,
    /// The board that is folded already, as in [`BoardAsk`].
    pub folded: Option<(String, u64)>,
}

/// A change that somebody's act in the app came to, made of the board as it stood at one position.
pub struct Put {
    /// The hash of the browser's cookie.
    pub browser: Option<String>,
    pub team_ref: String,
    /// The person the change says it is by.
    pub person_id: String,
    /// The board it was made of, by its name, and the position it stood at.
    pub made_of: (String, u64),
    pub change: Change,
}

/// What the owner of a team asks of its connection to another tool, and what the server says itself of how far it is.
pub enum ConnectionAsk {
    /// Bring a board there: the hash of the browser's cookie, and what is brought.
    Bring(Option<String>, Box<Bringing>),
    /// Let go of one: the browser, the team, the tool and the board's id there.
    LetGo(Option<String>, String, &'static str, String),
    /// The server is through with one, which was at that stage: the team, the connection, the board there and the list here that
    /// each list there went to, and how many work items are here from it.
    Done(String, String, String, Stage, (BTreeMap<String, String>, usize)),
    /// Stop reading one for a while, or go on: as for letting go of one.
    Pause(Option<String>, String, &'static str, String, bool),
    /// Have what is changed here go to one too, or no more, and the files that are added here with it where that was said: as for letting
    /// go of one. Last, since when the server's account stands on that board, where the tool says.
    WriteBack(
        Option<String>,
        String,
        &'static str,
        String,
        (bool, bool),
        Option<String>,
    ),
    /// Have what is changed here go to a space of Jira, and work that ends here to these statuses of it: as for letting go of one.
    WriteBackTo(Option<String>, String, &'static str, String, EndsGoTo),
    /// Have new work go to one too, or no more, or as it does now, and get that type there from now on: as for letting go of one.
    NewWork(
        Option<String>,
        String,
        &'static str,
        String,
        (Option<bool>, Option<String>),
    ),
    /// Take one back that the server's account was added to again, and when that was; and since when it is in the workspace, where the whole
    /// of it is the team's.
    TakeAgain(
        Option<String>,
        String,
        &'static str,
        String,
        (String, Option<String>),
    ),
    /// Have the archived cards of one come too: as for letting go of one, with how many of them are here and how many more come.
    Past(Option<String>, String, &'static str, String, (usize, usize)),
    /// Have the files of one come too, or stay, or go there, or say that an owner saw that they will come: as for letting go of one.
    Files(Option<String>, String, &'static str, String, FilesSay),
    /// Right before those go that are added here: which are on the team's board already and bear a date that lies ahead. The browser, the
    /// team and the tool.
    Before(Option<String>, String, &'static str, BTreeSet<String>),
    /// So many of them have come: the team, the connection and the board there.
    PastCame(String, String, String, (usize, usize)),
    /// What the server found out about one that is here: the team, the connection and the board there.
    Found(String, String, String, Found),
    /// Who somebody there is here: the browser, the team, the tool, their id there and the person, empty for nobody of the team.
    IsHere(Option<String>, String, &'static str, String, String),
    /// Who is on it there now.
    Meet(String, String, String, Vec<Known>),
    /// Leave boards there that wait for an owner: the browser, the team, the tool and the boards.
    Leave(Option<String>, String, &'static str, BTreeSet<String>),
    /// The open boards of a workspace that is followed whole: the team, the connection and the boards.
    Sees(String, String, Vec<Named>),
}

/// Changes that come from another tool, made of the board as it stood at one position.
#[derive(Clone, Debug)]
pub struct Carried {
    pub team_ref: String,
    /// The connection's id, and the board's there with what the server is doing for it.
    pub connection: String,
    pub board: String,
    pub is: Stage,
    /// The board they were made of, by its name, and the position it stood at.
    pub made_of: (String, u64),
    /// Whether they are what the owner said here, and nothing of the tool's: a pause holds none of it.
    pub is_ours: bool,
    /// Whether they are archived cards that the owner asked for. They have an hour of their own, so that however many come, the team's
    /// boards stay in step meanwhile.
    pub is_past: bool,
    pub changes: Vec<Change>,
}

/// A board of another tool that the server has something to do for.
#[derive(Clone, Debug)]
pub struct AtWork {
    pub team_ref: String,
    pub tool: Tool,
    pub connection: String,
    pub board: String,
    /// The workspace that the team is tied to there.
    pub workspace: String,
    /// Whether the team has the tool on: nothing is read or written where it does not.
    pub is_on: bool,
    /// Whether it has files on, which those of this board come to.
    pub has_files: bool,
    /// The position that the team's board stands at.
    pub stands_at: Option<u64>,
    pub followed: Followed,
    /// Whether the cards of another board of the team keep their numbers.
    pub is_beside: bool,
    /// The other boards that the team follows there or has on their way, by their ids, each with its name.
    pub others: BTreeMap<String, String>,
    /// Where the team follows the whole workspace, since when the account is in it.
    pub whole: Option<String>,
    /// From when until when the server's account wrote to it for another team.
    pub for_others: Vec<(Timestamp, Option<Timestamp>)>,
    /// What came of its releases on the team's board, which the engine does not read: a look does, before it begins.
    pub releases: ReleasesHere,
    /// The cards of which a look asks who wrote in them, whether they were changed or not. The follower knows them, and the engine does not.
    pub texts: BTreeSet<String>,
    /// The cards that the server made there and that no work item knows yet, each with since when. They are the follower's as well.
    pub made: BTreeMap<String, brigade_board::time::Instant>,
}

impl AtWork {
    /// Which numbers its cards get here.
    #[must_use]
    pub fn numbers(&self) -> Numbered {
        match (self.followed.anew, self.is_beside) {
            (false, _) => Numbered::Kept,
            (true, true) => Numbered::Beside,
            (true, false) => Numbered::Anew,
        }
    }
}

/// What a browser that is let in is told of a team's board, all of it as of one moment.
pub struct Board {
    pub reader: Reader,
    /// None while no member has pushed one.
    pub stand: Option<Stand>,
    pub unread: Option<Unread>,
    /// What the sessions on the team's roster say of their work.
    pub sentences: Vec<Sentence>,
    /// The persons of the team who can read the board no more.
    pub gone: Vec<String>,
    /// The team's connection to another tool.
    pub connected: Option<Connection>,
    /// What happened last to the boards of that tool, by their ids there.
    pub told: BTreeMap<String, Told>,
    /// Who somebody of another tool is here, for a connection alone.
    pub known: KnownAs,
    /// Whether the reader, or their installation, is an owner's, and whether the team is moving here.
    pub owns: (bool, bool),
}

/// What a piece of work comes to.
enum Done {
    Result(Value),
    Board(Box<Board>),
    /// Where the board stands after changes of a connection were put on it; none when it was another than they were made of.
    Carried(Option<(String, u64)>),
    AtWork(Vec<AtWork>),
    Teams(BTreeSet<String>),
    /// As [`board::owns`]'s.
    Owns((bool, bool)),
}

/// Which boards of other tools the server asks the engine for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    /// Those on their way or being let go of.
    Unfinished,
    /// Every one.
    Followed,
    /// Those that are here.
    Here,
}

/// What the engine is asked to do.
enum Work {
    /// To answer one request of the contract, as it arrived.
    Request {
        /// The SHA-256 of the credential the request presented, when it presented one.
        caller: Option<String>,
        /// Whether the request may put a team on the server, by creating one or by taking one in.
        may_create: bool,
        /// Whether the request may make its caller the owner of a team: by a join of one that has no
        /// owner, or by taking one in.
        may_own: bool,
        /// What the gateway carries whose own join it is.
        carries: Option<Carries>,
        path: String,
        body: Bytes,
    },
    /// To take the changes that a member pushes, with the files that they may say are gone for good.
    Push {
        /// The SHA-256 of the credential, as above.
        caller: Option<String>,
        body: Bytes,
        not_here: BTreeSet<String>,
    },
    /// To answer the app.
    App(AppAsk),
    /// To answer the app about a team's board.
    Board(BoardAsk),
    /// To put the change of an act on it.
    Put(Put),
    /// To answer about a connection to another tool.
    Connection(ConnectionAsk),
    /// To read a team's board for its connection: the team, and what is folded already.
    ForConnection(String, Option<(String, u64)>),
    /// To read a team's board for a member's request about its files.
    ForMember(MemberAsk),
    /// Whether a member is an owner of a team, and whether that is moving here, also where it has files off.
    Owns(MemberAsk),
    /// To put changes on it that come from there.
    Carry(Carried),
    /// To say which boards of other tools the teams follow.
    Boards(Which),
    /// To say which teams have that tool on.
    With(Tool),
    /// To say which installations are gateways of the server's own.
    Gateways(Running),
    /// To take in a team that exists elsewhere, with the join secret it has there, and with no owner. It is
    /// a kind of its own and not a request, so no path of the contract reaches it: only the operator's
    /// command line asks it. A request that takes a team in is a request like any other.
    Import {
        /// The name the team gets here.
        team_name: String,
        /// The team's whole join secret, as its file held it.
        join_secret: String,
    },
    /// To name the owner of a team. Like the import it is the operator's alone, and no path reaches it:
    /// over the network only a team's owner names another, by a transfer.
    SetOwner {
        /// The team.
        team_ref: String,
        /// The active member that is to own it.
        principal_ref: String,
    },
    /// To take a team back from whoever holds it: a new join secret, no member and no owner. It is the
    /// operator's alone, as the two before it are.
    TakeBack {
        /// The team.
        team_ref: String,
    },
    /// To remove a team with everything the server holds of it: its members, their sessions and messages,
    /// its move and the record of where it went. The reference is free from then on. It is the operator's
    /// alone, as the three before it are.
    RemoveTeam {
        /// The team.
        team_ref: String,
    },
    /// To open the move of a team's members from another backend: a ticket that a join is let in with for
    /// a number of days. It is the operator's alone, as the four before it are.
    OpenMove {
        /// The team.
        team_ref: String,
        /// How many days the ticket admits for.
        days: u32,
    },
    /// To close the move of a team. It is the operator's alone.
    CloseMove {
        /// The team.
        team_ref: String,
    },
}

/// The gateways that the server runs, by their installations.
pub enum Running {
    /// All there are, by team: where a team had another, that one is no more.
    All(BTreeMap<String, Gateways>),
    /// One of a team.
    One(String, String, Carries),
}

/// One piece of work for the engine, and where its answer goes.
struct Job {
    work: Work,
    reply: oneshot::Sender<Result<Done, Error>>,
}

impl Job {
    /// How long its request is, which is about what it can add to the log.
    fn bytes(&self) -> usize {
        match &self.work {
            Work::Request { body, .. } | Work::Push { body, .. } => body.len(),
            Work::Carry(carried) => carried.changes.iter().map(|change| change.content.len()).sum(),
            _ => 0,
        }
    }
}

/// The way to the engine: from the HTTP side, from the gateways, and from the operator's commands.
#[derive(Clone)]
pub struct Client {
    jobs: mpsc::Sender<Job>,
    changes: watch::Receiver<u64>,
}

impl Client {
    /// Has the engine answer one request. The body goes to the engine as it arrived, and the engine reads
    /// it in one order for every caller: that it is within the cap and is one JSON object, then the
    /// credential, then the team the request names and, for a request only a team's owner is answered,
    /// that the caller owns it, and only then the rest of the request. So a body over the cap and one
    /// that is not one JSON object are `invalid_input` to every caller, with a credential or without, and
    /// a `team_ref` that is missing, empty or no string is `invalid_input` to every caller the server
    /// knows, before its membership is looked at: none of the three says anything about any team.
    ///
    /// `may_create` says whether the request may put a team on the server, by creating one or by taking
    /// one in, and `may_own` whether it may make the caller the owner of a team: by a join of one that has
    /// none, or by taking one in. A request that came over HTTP may own; one a gateway makes inside the
    /// server never does.
    ///
    /// # Errors
    /// The failure the request is answered with; `unavailable` when the server is stopping.
    pub async fn ask(
        &self,
        caller: Option<String>,
        may_create: bool,
        may_own: bool,
        path: &str,
        body: Bytes,
    ) -> Result<Value, Error> {
        let request = Work::Request {
            caller,
            may_create,
            may_own,
            carries: None,
            path: path.to_owned(),
            body,
        };
        self.hand(request).await
    }

    /// Pushes changes of a board for a member, who may say of the files of `not_here` that they are gone for good.
    ///
    /// # Errors
    /// The failure the push is refused with; `unavailable` when the server is stopping.
    pub async fn push_with(
        &self,
        caller: Option<String>,
        body: Bytes,
        not_here: BTreeSet<String>,
    ) -> Result<Value, Error> {
        let pushes = Work::Push {
            caller,
            body,
            not_here,
        };
        self.hand(pushes).await
    }

    /// Has a gateway of the server's own join a team: it is the gateway of its kind there with the entry that makes it a member.
    ///
    /// # Errors
    /// The failure the join is refused with; `unavailable` when the server is stopping.
    pub async fn join_as(
        &self,
        caller: Option<String>,
        carries: Carries,
        body: Bytes,
    ) -> Result<Value, Error> {
        let request = Work::Request {
            caller,
            may_create: false,
            may_own: false,
            carries: Some(carries),
            path: "/v1/team/join".to_owned(),
            body,
        };
        self.hand(request).await
    }

    /// Has the engine answer the app.
    ///
    /// # Errors
    /// The failure the rules answer with; `unavailable` when the server is stopping.
    pub async fn app(&self, ask: AppAsk) -> Result<Value, Error> {
        self.hand(Work::App(ask)).await
    }

    /// Asks for a team's board as a browser may read it. The engine reads nothing of the board for it: what is to be
    /// read and folded is the caller's to read, on a thread of its own.
    ///
    /// # Errors
    /// `unauthenticated` and `unauthorized` for a browser that is not let in, and `unavailable` when the server is
    /// stopping.
    pub async fn board(&self, ask: BoardAsk) -> Result<Board, Error> {
        match self.done(Work::Board(ask)).await? {
            Done::Board(board) => Ok(*board),
            _ => Err(Error::internal("the server could not read the team's board")),
        }
    }

    /// Puts the change of an act on a team's board, if the board still stands where the change was made of it and the
    /// person is still let in: both are asked, and the change taken, in one step of the engine. False when the board
    /// went on meanwhile, and nothing was written then. The answer comes once the log holds the change.
    ///
    /// # Errors
    /// `unauthenticated` and `unauthorized` for a browser that is not let in any more, `rate_limited` for an account
    /// that has pushed its bytes of the hour, and `unavailable` when the server is stopping.
    pub async fn put(&self, put: Put) -> Result<bool, Error> {
        Ok(self.hand(Work::Put(put)).await? == true)
    }

    /// Asks something of a team's connection to another tool.
    ///
    /// # Errors
    /// What the rules refuse it with; `unavailable` when the server is stopping.
    pub async fn connection(&self, ask: ConnectionAsk) -> Result<Value, Error> {
        self.hand(Work::Connection(ask)).await
    }

    /// Asks for a team's board for its connection, as [`Client::board`] does for a browser. Its reader is nobody.
    ///
    /// # Errors
    /// `not_member` for a team that the server does not have; `unavailable` when it is stopping.
    pub async fn board_for_connection(
        &self,
        team_ref: &str,
        folded: Option<(String, u64)>,
    ) -> Result<Board, Error> {
        match self
            .done(Work::ForConnection(team_ref.to_owned(), folded))
            .await?
        {
            Done::Board(board) => Ok(*board),
            _ => Err(Error::internal("the server could not read the team's board")),
        }
    }

    /// Asks for a team's board for a member's request about its files, as [`Client::board`] does for a browser. Of its reader it
    /// says the account alone, and that is the member's principal.
    ///
    /// # Errors
    /// `unauthenticated` and `unauthorized` for whoever is no member; `not_on` in a team that has the files not on; `unavailable`
    /// when the server is stopping.
    pub async fn board_for_member(&self, ask: MemberAsk) -> Result<Board, Error> {
        match self.done(Work::ForMember(ask)).await? {
            Done::Board(board) => Ok(*board),
            _ => Err(Error::internal("the server could not read the team's board")),
        }
    }

    /// Whether whoever asks is an owner of a team, and whether the team is moving here.
    ///
    /// # Errors
    /// `unauthenticated` and `unauthorized` for whoever is no member of it; `unavailable` when the server is stopping.
    pub async fn owns(&self, ask: MemberAsk) -> Result<(bool, bool), Error> {
        match self.done(Work::Owns(ask)).await? {
            Done::Owns(owns) => Ok(owns),
            _ => Err(Error::internal("the server answered another question")),
        }
    }

    /// Puts changes of another tool on a team's board, all of them or none, if the team follows that board there and has the
    /// feature on, and if its own still stands where they were made of it: where it stands then, or none when it went on
    /// meanwhile. One that is there already is passed over. The answer comes once the log holds them.
    ///
    /// # Errors
    /// `not_on` when it is not followed any more, or turned off; `rate_limited` when the connection has written its bytes of
    /// the hour; `unavailable` when the server is stopping.
    pub async fn carry(&self, carried: Carried) -> Result<Option<(String, u64)>, Error> {
        match self.done(Work::Carry(carried)).await? {
            Done::Carried(stands) => Ok(stands),
            _ => Err(Error::internal("the server answered another question")),
        }
    }

    /// The boards of other tools that are on their way or are being let go of, of every team, and those whose archived cards come.
    ///
    /// # Errors
    /// `unavailable` when the server is stopping.
    pub async fn at_work(&self) -> Result<Vec<AtWork>, Error> {
        self.boards_of(Which::Unfinished).await
    }

    /// The boards of other tools that are here, of every team.
    ///
    /// # Errors
    /// `unavailable` when the server is stopping.
    pub async fn here(&self) -> Result<Vec<AtWork>, Error> {
        self.boards_of(Which::Here).await
    }

    /// The boards of other tools that teams follow, whatever becomes of them now and whether the tool is on.
    ///
    /// # Errors
    /// `unavailable` when the server is stopping.
    pub async fn followed(&self) -> Result<Vec<AtWork>, Error> {
        self.boards_of(Which::Followed).await
    }

    /// The teams that have that tool on, also where no board of it is here.
    ///
    /// # Errors
    /// `unavailable` when the server is stopping.
    pub async fn teams_with(&self, tool: Tool) -> Result<BTreeSet<String>, Error> {
        match self.done(Work::With(tool)).await? {
            Done::Teams(all) => Ok(all),
            _ => Err(Error::internal("the server answered another question")),
        }
    }

    async fn boards_of(&self, which: Which) -> Result<Vec<AtWork>, Error> {
        match self.done(Work::Boards(which)).await? {
            Done::AtWork(all) => Ok(all),
            _ => Err(Error::internal("the server answered another question")),
        }
    }

    /// Has the engine take in a team that exists elsewhere, under `team_name`, keeping `join_secret`. The
    /// record it makes is appended and synced before the answer comes, as a request's is.
    ///
    /// # Errors
    /// The failure the rules refuse it with, which holds nothing of the secret; `unavailable` when the
    /// server is stopping.
    pub async fn import_team(&self, team_name: &str, join_secret: &str) -> Result<Value, Error> {
        let import = Work::Import {
            team_name: team_name.to_owned(),
            join_secret: join_secret.to_owned(),
        };
        self.hand(import).await
    }

    /// Has the engine name `principal_ref` the owner of the team `team_ref`. The record it makes is
    /// appended and synced before the answer comes, as a request's is.
    ///
    /// # Errors
    /// The failure the rules refuse it with: a team the server does not hold, or a principal that is not an
    /// active member of it; `unavailable` when the server is stopping.
    pub async fn set_owner(&self, team_ref: &str, principal_ref: &str) -> Result<Value, Error> {
        let named = Work::SetOwner {
            team_ref: team_ref.to_owned(),
            principal_ref: principal_ref.to_owned(),
        };
        self.hand(named).await
    }

    /// Has the engine say on the teams' boards which of their installations are gateways of the server's own.
    ///
    /// # Errors
    /// `unavailable` when the server is stopping.
    pub async fn gateways(&self, running: Running) -> Result<(), Error> {
        self.hand(Work::Gateways(running)).await.map(|_| ())
    }

    /// Has the engine take the team `team_ref` back: it gets a new join secret, every membership ends and
    /// it has no owner. The entry it makes is appended and synced before the answer comes. The answer's
    /// `join_secret` is the one place the new secret is, so the caller writes it where the operator said
    /// and nowhere else.
    ///
    /// # Errors
    /// The failure the rules refuse it with, a team the server does not hold; `unavailable` when the
    /// server is stopping.
    pub async fn take_back(&self, team_ref: &str) -> Result<Value, Error> {
        let taken = Work::TakeBack {
            team_ref: team_ref.to_owned(),
        };
        self.hand(taken).await
    }

    /// Has the engine remove the team `team_ref` with everything the server holds of it. The record it
    /// makes is appended and synced before the answer comes, as a request's is. The answer says what was
    /// removed: the team's name, how many members its roster showed and who owned it.
    ///
    /// # Errors
    /// The failure the rules refuse it with, a team the server does not hold; `unavailable` when the
    /// server is stopping.
    pub async fn remove_team(&self, team_ref: &str) -> Result<Value, Error> {
        let removed = Work::RemoveTeam {
            team_ref: team_ref.to_owned(),
        };
        self.hand(removed).await
    }

    /// Has the engine open the move of the team `team_ref` for `days` days. The record it makes is appended
    /// and synced before the answer comes. The answer's `ticket` is the one place the move ticket is, so
    /// the caller writes it where the operator said and nowhere else.
    ///
    /// # Errors
    /// The failure the rules refuse it with: a team the server does not hold, or a number of days a ticket
    /// is not given; `unavailable` when the server is stopping.
    pub async fn open_move(&self, team_ref: &str, days: u32) -> Result<Value, Error> {
        let opened = Work::OpenMove {
            team_ref: team_ref.to_owned(),
            days,
        };
        self.hand(opened).await
    }

    /// Has the engine close the move of the team `team_ref`: its ticket admits nobody from then on. The
    /// record it makes, when the team had a move, is appended and synced before the answer comes.
    ///
    /// # Errors
    /// The failure the rules refuse it with, a team the server does not hold; `unavailable` when the
    /// server is stopping.
    pub async fn close_move(&self, team_ref: &str) -> Result<Value, Error> {
        let closed = Work::CloseMove {
            team_ref: team_ref.to_owned(),
        };
        self.hand(closed).await
    }

    /// Puts one piece of work on the engine's queue and waits for its answer.
    async fn hand(&self, work: Work) -> Result<Value, Error> {
        match self.done(work).await? {
            Done::Result(result) => Ok(result),
            _ => Err(Error::internal("the server answered another question")),
        }
    }

    async fn done(&self, work: Work) -> Result<Done, Error> {
        let stopping = || Error::unavailable("the server is stopping");
        let (reply, answered) = oneshot::channel();
        self.jobs
            .send(Job { work, reply })
            .await
            .map_err(|_| stopping())?;
        answered.await.map_err(|_| stopping())?
    }

    /// A signal that moves every time the state has changed and the change is on the disk. A receive that
    /// waits listens to it.
    #[must_use]
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.clone()
    }
}

/// A team's connection to another tool: the first of those that the server knows.
fn connected(team: &Team) -> Option<Connection> {
    let mut all = tool::all().filter_map(|tool| team.connected(tool.key));
    all.next().map(|(_, connection)| connection.clone())
}

/// A stand-in for an engine whose board goes on under every change that is made of it: it takes none. Its thread ends
/// with the last client, and says how many it was offered.
#[cfg(test)]
pub fn never_still(reader: impl Fn() -> Reader + Send + 'static) -> (Client, JoinHandle<usize>) {
    let (jobs, mut asked) = mpsc::channel::<Job>(1);
    let (_, changes) = watch::channel(0);
    let thread = std::thread::spawn(move || {
        let mut offered = 0;
        // An act that tries for ever is told that the server stops, and does not hang its test.
        while offered < 1000
            && let Some(Job { work, reply }) = asked.blocking_recv()
        {
            let done = if matches!(work, Work::Put(_)) {
                offered += 1;
                Done::Result(Value::Bool(false))
            } else {
                let stand = Stand {
                    board: "1".into(),
                    position: 1 + offered as u64,
                    cursor: format!("c{offered}"),
                    from: None,
                };
                Done::Board(Box::new(Board {
                    reader: reader(),
                    stand: Some(stand),
                    unread: None,
                    sentences: Vec::new(),
                    gone: Vec::new(),
                    connected: None,
                    told: BTreeMap::new(),
                    known: KnownAs::new(),
                    owns: (false, false),
                }))
            };
            let _ = reply.send(Ok(done));
        }
        offered
    });
    (Client { jobs, changes }, thread)
}

/// A stand-in for an engine that writes nothing any more, with one session that says a sentence until its lease is over.
#[cfg(test)]
pub fn that_says(reader: impl Fn() -> Reader + Send + 'static, said: Sentence) -> Client {
    let (jobs, mut asked) = mpsc::channel::<Job>(1);
    let (writes, changes) = watch::channel(0);
    std::thread::spawn(move || {
        while let Some(Job { reply, .. }) = asked.blocking_recv() {
            let board = Board {
                reader: reader(),
                stand: Some(Stand {
                    board: "1".into(),
                    position: 1,
                    cursor: "c".into(),
                    from: Some(1),
                }),
                unread: None,
                sentences: Vec::from_iter((crate::note::now() <= said.until).then(|| said.clone())),
                gone: Vec::new(),
                connected: None,
                told: BTreeMap::new(),
                known: KnownAs::new(),
                owns: (false, false),
            };
            let _ = reply.send(Ok(Done::Board(Box::new(board))));
        }
        drop(writes);
    });
    Client { jobs, changes }
}

/// A running engine.
pub struct Started {
    /// The way to it.
    pub client: Client,
    /// Its thread, which ends once every client is gone.
    pub thread: JoinHandle<()>,
    /// How many records the start applied after the snapshot.
    pub replayed: u64,
}

/// Opens the log, reads the newest snapshot and the records after it, and starts the engine's thread.
///
/// # Errors
/// A sentence for the operator, when the server cannot start on this directory.
pub fn start(settings: Settings) -> Result<Started, String> {
    let (jobs, queue) = mpsc::channel(QUEUE);
    let (moved, changes) = watch::channel(0_u64);
    let (ready, opened) = std::sync::mpsc::channel();
    // The log is opened on the thread that will own it: a Cavalry client stays on the thread it was made on.
    let thread = std::thread::Builder::new()
        .name("engine".to_owned())
        .spawn(move || match Engine::open(&settings) {
            Ok(mut engine) => {
                let _ = ready.send(Ok(engine.replayed));
                engine.run(queue, &moved);
                engine.close();
            }
            Err(why) => {
                let _ = ready.send(Err(why));
            }
        })
        .map_err(|error| format!("the engine's thread could not be started: {error}"))?;
    let replayed = opened
        .recv()
        .map_err(|_| "the engine ended before it was ready".to_owned())??;
    Ok(Started {
        client: Client { jobs, changes },
        thread,
        replayed,
    })
}

/// The operating system's randomness, for every new identifier, credential and join secret.
struct SystemEntropy(SystemRandom);

impl Entropy for SystemEntropy {
    fn fill(&mut self, buffer: &mut [u8]) {
        if self.0.fill(buffer).is_err() {
            // An identifier that is not random would be guessable; there is nothing to answer with.
            note("the operating system gave no randomness; stopping");
            std::process::exit(1);
        }
    }
}

/// Ends the process, because what it holds in memory is no longer what a file holds: a start reads both again.
fn stop(why: &str) -> ! {
    note(&format!("{why}; the server stops"));
    end()
}

#[cfg(not(test))]
fn end() -> ! {
    std::process::exit(1);
}
/// A test's folder may be gone while its engine still closes: then its thread ends, and not the process with every other
/// test in it.
#[cfg(test)]
fn end() -> ! {
    std::panic::resume_unwind(Box::new("the engine stops"));
}

/// A place between two steps of the engine's work. A test looks at the directory there, as a kill would leave it.
#[cfg(not(test))]
fn step(_: &str) {}
#[cfg(test)]
use tests::step;

/// How far a test has moved the clock of the engine whose snapshots are in this directory: nowhere, outside one.
#[cfg(not(test))]
fn clock_moved(_: &Path) -> i64 {
    0
}
#[cfg(test)]
use tests::clock_moved;

struct Engine {
    state: State,
    /// The changes of the teams' boards, of which the state holds only how far they go.
    boards: Boards,
    log: Box<dyn Log>,
    sealer: Sealer,
    entropy: SystemEntropy,
    /// The joins each principal failed lately: counted in memory, because a refusal makes no record.
    join_failures: JoinFailures,
    /// The address of the server's app.
    app: Option<String>,
    keeps_files: bool,
    snapshots: PathBuf,
    snapshot_every: u64,
    /// The position after the last record applied.
    position: Position,
    /// Records appended since the last snapshot.
    since_snapshot: u64,
    /// What the server said of its gateways in a team that has no people yet. It is said again in the moment that they are made.
    unsaid: BTreeMap<String, Gateways>,
    /// Entries the start applied after the snapshot.
    replayed: u64,
}

/// A directory only its owner can enter.
fn private_dir(path: &Path) -> Result<(), String> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|error| format!("{} could not be created: {error}", path.display()))
}

/// The file of the data directory that holds the record key.
const RECORD_KEY: &str = "record.key";

/// Whether `data` holds a record key, which is what tells a server's data directory from any other: a
/// server makes the key on its first start, before it makes anything else, and never starts without it.
/// A command that must not make a directory into a server's asks this before it opens anything.
#[must_use]
pub fn holds_a_record_key(data: &Path) -> bool {
    data.join(RECORD_KEY).is_file()
}

/// A key of the server's own for something else than its log, which a server started on the same directory has too. None before
/// the server's first start there.
#[must_use]
pub fn key_for(data: &Path, what: &str) -> Option<[u8; 32]> {
    let key = holds_a_record_key(data).then(|| record_key(data).ok())??;
    let key = ring::hmac::sign(
        &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &key),
        what.as_bytes(),
    );
    key.as_ref().try_into().ok()
}

/// The key every entry is sealed under: read from `record.key` in the data directory, and made there on
/// the first start. A second instance is given a copy of the file.
///
/// A key is made only in a directory that holds nothing of a server's yet. A directory with a log and no
/// key has lost it, and a new key would open nothing that is there.
fn record_key(data: &Path) -> Result<[u8; KEY_BYTES], String> {
    let path = data.join(RECORD_KEY);
    let malformed = || {
        format!(
            "{} is not a record key: it holds {} hexadecimal digits",
            path.display(),
            KEY_BYTES * 2
        )
    };
    match fs::read_to_string(&path) {
        Ok(text) => {
            let digits = text.trim().as_bytes();
            if digits.len() != KEY_BYTES * 2 {
                return Err(malformed());
            }
            let mut key = [0_u8; KEY_BYTES];
            for (byte, pair) in key.iter_mut().zip(digits.chunks(2)) {
                let pair = std::str::from_utf8(pair).map_err(|_| malformed())?;
                *byte = u8::from_str_radix(pair, 16).map_err(|_| malformed())?;
            }
            Ok(key)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if ["snapshots", "feed", "log", "boards"]
                .iter()
                .any(|name| data.join(name).exists())
            {
                return Err(format!(
                    "{} holds a server's log and no record.key: put the key back, because nothing in the log \
                     can be read without it",
                    data.display()
                ));
            }
            let mut key = [0_u8; KEY_BYTES];
            SystemRandom::new()
                .fill(&mut key)
                .map_err(|_| "the operating system gave no randomness for the record key")?;
            // Written beside its name and moved into place, so a file with the key's name is always whole.
            let unfinished = data.join("record.key.unfinished");
            let failed = |error: std::io::Error| format!("{} could not be written: {error}", path.display());
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&unfinished)
                .map_err(failed)?;
            file.write_all(format!("{}\n", hex(&key)).as_bytes())
                .map_err(failed)?;
            disk::sync_all(&file).map_err(failed)?;
            drop(file);
            fs::rename(&unfinished, &path).map_err(failed)?;
            File::open(data)
                .and_then(|directory| disk::sync_all(&directory))
                .map_err(failed)?;
            Ok(key)
        }
        Err(error) => Err(format!("{} could not be read: {error}", path.display())),
    }
}

fn open_log(settings: &Settings) -> Result<Box<dyn Log>, String> {
    match settings.log {
        LogKind::File => {
            let dir = settings.data.join("log");
            private_dir(&dir)?;
            Ok(Box::new(
                FileLog::open(&dir.join("records.log")).map_err(|error| error.to_string())?,
            ))
        }
        LogKind::Cavalry => open_feed(settings),
    }
}

#[cfg(feature = "cavalry")]
fn open_feed(settings: &Settings) -> Result<Box<dyn Log>, String> {
    let log_dir = settings.data.join("feed");
    private_dir(&log_dir)?;
    let options = brigade_log::FeedOptions {
        log_dir,
        driver_dir: settings.driver_dir.clone(),
        data_dir: settings.data.clone(),
        control: settings.feed_control.clone(),
        own_endpoint: settings.feed_self.clone(),
        roll_bytes: settings.feed_roll_bytes,
    };
    Ok(Box::new(
        brigade_log::CavalryLog::open(&options).map_err(|error| error.to_string())?,
    ))
}

#[cfg(not(feature = "cavalry"))]
fn open_feed(_: &Settings) -> Result<Box<dyn Log>, String> {
    Err("this build has no Cavalry feed".to_owned())
}

/// Who somebody of another tool is in a team, as `known_elsewhere` finds them.
fn known_as(team: &Team) -> KnownAs {
    let mut known = KnownAs::new();
    for (id, person) in &team.people.persons {
        for one in &person.elsewhere {
            known
                .entry((one.tool.clone(), one.id.clone()))
                .or_insert_with(|| team.people.now(id).to_owned());
        }
    }
    known
}

impl Engine {
    fn open(settings: &Settings) -> Result<Self, String> {
        // The key first: it is what says whether this directory already holds a server's log.
        let key = record_key(&settings.data)?;
        let sealer = Sealer::new(&key).map_err(|error| error.to_string())?;
        let snapshots = settings.data.join("snapshots");
        private_dir(&snapshots)?;
        snapshot::tidy(&snapshots);
        let mut log = open_log(settings)?;
        // The arithmetic is checked on the running thing: an entry the log cannot take would end the process
        // in the middle of a request.
        let longest = LONGEST_ENCODED_BYTES + Sealer::overhead();
        if log.max_record_bytes() < longest {
            return Err(format!(
                "the log takes entries of {} bytes and the longest entry is {longest}",
                log.max_record_bytes()
            ));
        }
        let found = snapshot::newest(&snapshots, &mut |path, why| {
            note(&format!("the snapshot {} is passed over: {why}", path.display()));
        })?;
        let (from, mut state) = found.unwrap_or_default();
        let dir = settings.data.join("boards");
        private_dir(&dir)?;
        let mut boards = Boards::open(&dir, &state)?;
        let mut replayed = 0_u64;
        let end = log
            .read_from(from, &mut |sealed, _| {
                let entry = Entry::decode(&sealer.open(sealed)?).map_err(LogError::new)?;
                // An entry that is not the next one is a log read wrongly: refused here, never believed.
                state.replay(&entry).map_err(LogError::new)?;
                boards.follow(&entry).map_err(LogError::new)?;
                replayed += 1;
                Ok(())
            })
            .map_err(|error| {
                format!("the log could not be read from the snapshot's position, {from}: {error}")
            })?;
        boards.find_the_gone()?;
        let mut engine = Self {
            state,
            boards,
            log,
            sealer,
            entropy: SystemEntropy(SystemRandom::new()),
            join_failures: JoinFailures::new(),
            app: settings.app.clone(),
            keeps_files: settings.keeps_files,
            snapshots,
            snapshot_every: settings.snapshot_every,
            position: end,
            since_snapshot: replayed,
            unsaid: BTreeMap::new(),
            replayed,
        };
        engine.make_people()?;
        // The next start then reads only what comes after this one.
        if engine.since_snapshot > 0 {
            engine.snapshot();
            engine.release();
        } else {
            engine.let_boards_go();
        }
        Ok(engine)
    }

    /// Makes the persons of each team whose board came here before the server knew people, or while it ended in
    /// the middle of making them: what a push does for any other team, from the whole board.
    fn make_people(&mut self) -> Result<(), String> {
        let unmade = |team: &&Team| team.board.is_some() && !team.people.made;
        let teams = self.state.teams.values().filter(unmade);
        for team_ref in teams.map(|team| team.team_ref.clone()).collect::<Vec<_>>() {
            let mut seen = Seen::default();
            self.boards.each(&team_ref, &mut |change| seen.take(change))?;
            let now = self.now();
            let events = people::push(&self.state.teams[&team_ref], &seen, now, &mut self.entropy);
            let entries = board::pack(&mut self.state, events, now);
            let mut sealed = Vec::with_capacity(entries.len());
            for entry in &entries {
                self.boards.follow(entry)?;
                sealed.push(
                    self.sealer
                        .seal(&entry.encode())
                        .map_err(|error| error.to_string())?,
                );
            }
            self.position = self.log.append(&sealed).map_err(|error| error.to_string())?;
            self.since_snapshot += sealed.len() as u64;
        }
        Ok(())
    }

    fn snapshot(&mut self) {
        // Whether or not it was written, the next one is due after as many entries again: a disk with no
        // room is not helped by a snapshot after every request.
        self.since_snapshot = 0;
        // The log lets go of what a snapshot covers, and the boards are not in it: their files are on the disk
        // first. A sync that failed leaves nobody knowing what is, and the next start writes it again.
        if let Err(why) = self.boards.sync() {
            stop(&why);
        }
        step("the boards are synced");
        if let Err(why) = snapshot::write(&self.snapshots, self.position, &self.state) {
            // The log is the record of truth; a snapshot that was not written costs the next start time.
            note(&why);
        }
        step("the snapshot is written");
        self.let_boards_go();
        step("the boards nobody has are gone");
    }

    /// Removes the files of the boards that neither a team nor a kept snapshot has.
    fn let_boards_go(&mut self) {
        let named = |name: &str| snapshot::any_names(&self.snapshots, name);
        if let Err(why) = self.boards.let_go(&named) {
            note(&why);
        }
    }

    /// Lets the log go of what every snapshot the server keeps already stands for.
    fn release(&mut self) {
        let before = match snapshot::oldest(&self.snapshots) {
            Ok(Some(before)) => before,
            Ok(None) => return,
            Err(why) => {
                // Nothing is let go of this time; the next snapshot asks again.
                note(&why);
                return;
            }
        };
        if let Err(error) = self.log.release(before) {
            // The log could not go on after it began to let go, and nothing more can be appended to it.
            note(&format!(
                "the log could not be shortened, and the server stops: {error}"
            ));
            end();
        }
        for sentence in self.log.notes() {
            note(&sentence);
        }
        step("the log is let go of");
    }

    /// Answers one of the two requests about a board. What a push adds comes back as entries for the log, a
    /// change that is longer than an entry as several.
    fn board(
        &mut self,
        request: Request<'_>,
        not_here: &BTreeSet<String>,
        now: Timestamp,
    ) -> Result<(Value, Vec<Entry>), Error> {
        match board::read(&self.state, request)? {
            BoardRequest::Push {
                team_ref,
                principal_ref,
                changes,
            } => {
                let pushed = self
                    .boards
                    .push(&team_ref, &principal_ref, changes, Some(not_here), now)?;
                let entries = self.commit(&team_ref, &principal_ref, pushed.fresh, now);
                Ok((pushed.result, entries))
            }
            BoardRequest::Changes {
                team_ref,
                after,
                limit,
            } => Ok((
                self.boards.changes(&team_ref, after.as_deref(), limit)?,
                Vec::new(),
            )),
        }
    }

    fn commit(&mut self, team_ref: &str, by: &str, fresh: Vec<Change>, now: Timestamp) -> Vec<Entry> {
        let mut name = [0_u8; 16];
        self.entropy.fill(&mut name);
        let (state, entropy) = (&mut self.state, &mut self.entropy);
        board::commit(state, team_ref, by, &hex(&name), fresh, now, entropy)
    }

    /// Puts the change of an act on the board, or nothing when the board or the person is another than it was made of.
    fn put(&mut self, put: &Put, now: Timestamp) -> Result<(bool, Vec<Entry>), Error> {
        let reader = access::reader(&self.state, put.browser.as_deref(), &put.team_ref, now)?;
        let stand = self
            .boards
            .stand(&put.team_ref, None)
            .ok_or_else(Error::no_board)?;
        if (stand.board, stand.position) != put.made_of || reader.person_id != put.person_id {
            return Ok((false, Vec::new()));
        }
        // The bytes of an hour are the account's, as they are an installation's that pushes.
        let changes = vec![put.change.clone()];
        let pushed = self
            .boards
            .push(&put.team_ref, &reader.account, changes, None, now)?;
        if pushed.fresh.is_empty() {
            return Err(Error::internal("the server made a change that it does not take"));
        }
        Ok((true, self.commit(&put.team_ref, "", pushed.fresh, now)))
    }

    /// Puts the changes of a connection on the board, or nothing when the board is another than they were made of.
    fn carry(&mut self, carried: &Carried, now: Timestamp) -> Result<(bool, Vec<Entry>), Error> {
        let Carried {
            team_ref,
            connection,
            board,
            is,
            made_of,
            is_ours,
            is_past,
            changes,
        } = carried;
        let team = self.state.teams.get(team_ref);
        // Nothing of the tool's is written on one that is here from the moment that it is paused or cut, though it was read before.
        let is_followed = |team: &Team| {
            let connection_to = team.connections.get(connection);
            connection_to.is_some_and(|to| tool::is_on(team, &to.tool))
                && team.follows(connection, board).is_some_and(|had| {
                    let goes_on = had.paused.is_none() && had.cut.is_none();
                    had.is == *is && (*is != Stage::Here || goes_on || *is_ours)
                })
        };
        if !team.is_some_and(is_followed) {
            return Err(Error::not_on());
        }
        if self.stands(team_ref).ok_or_else(Error::no_board)? != *made_of {
            return Ok((false, Vec::new()));
        }
        // The bytes of an hour are the connection's own: it keeps no member from writing.
        let whose = if *is_past {
            format!("{connection} archived")
        } else {
            connection.clone()
        };
        let pushed = self.boards.push(team_ref, &whose, changes.clone(), None, now)?;
        let result = &pushed.result;
        if ["refused", "differs"]
            .iter()
            .any(|what| result[what].as_array().is_some_and(|all| !all.is_empty()))
        {
            return Err(Error::internal("the server made a change that it does not take"));
        }
        Ok((true, self.commit(team_ref, "", pushed.fresh, now)))
    }

    /// Which board a team has, and the position it stands at.
    fn stands(&self, team_ref: &str) -> Option<(String, u64)> {
        let stand = self.boards.stand(team_ref, None)?;
        Some((stand.board, stand.position))
    }

    /// A team's board as its connection reads it.
    fn board_for_connection(&self, team_ref: &str, folded: Option<&(String, u64)>) -> Result<Board, Error> {
        let team = self.state.teams.get(team_ref).ok_or_else(Error::not_member)?;
        Ok(Board {
            sentences: Vec::new(),
            gone: team.gone(),
            connected: connected(team),
            told: BTreeMap::new(),
            known: known_as(team),
            owns: (false, false),
            reader: Reader::default(),
            stand: self.boards.stand(team_ref, None),
            unread: folded.and_then(|(name, at)| self.boards.unread(team_ref, (name.as_str(), *at))),
        })
    }

    fn board_for_member(&self, ask: &MemberAsk) -> Result<Board, Error> {
        let account = board::member(&self.state, ask.credential.as_deref(), &ask.team_ref)?;
        let board = self.board_for_connection(&ask.team_ref, ask.folded.as_ref())?;
        let team = self.state.teams.get(&ask.team_ref);
        // It is on for a whole team or for nobody, so it is asked for no person.
        if !team.is_some_and(|team| team.is_on(&FILES, "")) {
            return Err(Error::files_not_on());
        }
        let owns = board::owns(&self.state, &account, &ask.team_ref, self.now());
        let reader = Reader {
            account,
            ..Reader::default()
        };
        Ok(Board {
            reader,
            owns,
            ..board
        })
    }

    fn asked_of_connection(&mut self, ask: &ConnectionAsk, now: Timestamp) -> Result<Outcome, Error> {
        let (state, entropy) = (&mut self.state, &mut self.entropy);
        match ask {
            ConnectionAsk::Bring(browser, bringing) => {
                connections::bring(state, browser.as_deref(), bringing, now, entropy)
            }
            ConnectionAsk::LetGo(browser, team_ref, tool, board) => {
                connections::let_go(state, browser.as_deref(), (team_ref, tool, board), now)
            }
            ConnectionAsk::Done(team_ref, connection, board, was, goes) => Ok(connections::done(
                state,
                (team_ref, connection, board),
                *was,
                goes.clone(),
                now,
            )),
            ConnectionAsk::Pause(browser, team_ref, tool, board, is_paused) => {
                let of = (team_ref.as_str(), *tool, board.as_str());
                connections::pause(state, browser.as_deref(), of, *is_paused, now)
            }
            ConnectionAsk::WriteBack(browser, team_ref, tool, board, is_on, stands) => {
                let of = (team_ref.as_str(), *tool, board.as_str());
                let how = (*is_on, stands.as_deref(), None);
                connections::write_back(state, browser.as_deref(), of, how, now)
            }
            ConnectionAsk::WriteBackTo(browser, team_ref, tool, board, ends) => {
                let of = (team_ref.as_str(), *tool, board.as_str());
                let how = ((true, false), None, Some(ends));
                connections::write_back(state, browser.as_deref(), of, how, now)
            }
            ConnectionAsk::NewWork(browser, team_ref, tool, board, (is_on, new_as)) => {
                let of = (team_ref.as_str(), *tool, board.as_str());
                connections::new_work(state, browser.as_deref(), of, (*is_on, new_as.as_deref()), now)
            }
            ConnectionAsk::Past(browser, team_ref, tool, board, cards) => {
                let of = (team_ref.as_str(), *tool, board.as_str());
                connections::bring_past(state, browser.as_deref(), of, *cards, now)
            }
            ConnectionAsk::Files(browser, team_ref, tool, board, says) => {
                let of = (team_ref.as_str(), *tool, board.as_str());
                connections::files_come(state, browser.as_deref(), of, *says, now)
            }
            ConnectionAsk::Before(browser, team_ref, tool, ahead) => {
                connections::were_before(state, browser.as_deref(), (team_ref, tool), ahead, now)
            }
            ConnectionAsk::PastCame(team_ref, connection, board, items) => {
                let of = (team_ref.as_str(), connection.as_str(), board.as_str());
                Ok(connections::past_came(state, of, *items, now))
            }
            ConnectionAsk::TakeAgain(browser, team_ref, tool, board, added) => {
                let of = (team_ref.as_str(), *tool, board.as_str());
                connections::take_again(state, browser.as_deref(), of, (&added.0, added.1.as_ref()), now)
            }
            ConnectionAsk::IsHere(browser, team_ref, tool, member, person_id) => {
                let of = (team_ref.as_str(), *tool, member.as_str());
                connections::is_here(state, browser.as_deref(), of, person_id, now, entropy)
            }
            ConnectionAsk::Found(team_ref, connection, board, found) => Ok(connections::found(
                state,
                (team_ref, connection, board),
                found,
                now,
            )),
            ConnectionAsk::Meet(team_ref, connection, board, people) => Ok(connections::meet(
                state,
                (team_ref, connection, board),
                people,
                now,
                entropy,
            )),
            ConnectionAsk::Leave(browser, team_ref, tool, boards) => {
                connections::leave(state, browser.as_deref(), (team_ref, tool), boards, now)
            }
            ConnectionAsk::Sees(team_ref, connection, boards) => {
                Ok(connections::sees(state, (team_ref, connection), boards, now))
            }
        }
    }

    /// Says of the installations that they are gateways: the entries that it takes, none where the boards say so already.
    fn gateways(&mut self, running: &Running, now: Timestamp) -> Vec<Entry> {
        let asked: Vec<(String, Gateways)> = match running {
            Running::All(running) => { self.state.teams.keys() }
                .map(|team_ref| {
                    let of_team = running.get(team_ref).cloned().unwrap_or_default();
                    (team_ref.clone(), Gateways { all: true, ..of_team })
                })
                .collect(),
            Running::One(team_ref, principal_ref, carries) => {
                let one = Gateways {
                    running: BTreeMap::from([(principal_ref.clone(), *carries)]),
                    ..Gateways::default()
                };
                vec![(team_ref.clone(), one)]
            }
        };
        for (team_ref, of_team) in &asked {
            let team = self.state.teams.get(team_ref);
            if team.is_some_and(|team| !team.people.made)
                && !(of_team.running.is_empty() && of_team.had.is_empty())
            {
                let unsaid = self.unsaid.entry(team_ref.clone()).or_default();
                unsaid.running.extend(of_team.running.clone());
                unsaid.had.extend(of_team.had.clone());
                unsaid.all |= of_team.all;
            }
        }
        self.say(asked, now)
    }

    /// Says of the gateways of the teams whose people were made meanwhile what was said of them before.
    fn say_late(&mut self, now: Timestamp) -> Vec<Entry> {
        let has_people = |team_ref: &String| {
            let team = self.state.teams.get(team_ref);
            team.is_none_or(|team| team.people.made)
        };
        let late: Vec<String> = self.unsaid.keys().filter(|of| has_people(of)).cloned().collect();
        let late = late.into_iter().filter_map(|of| self.unsaid.remove_entry(&of));
        let late: Vec<_> = late.collect();
        self.say(late, now)
    }

    fn say(&mut self, asked: Vec<(String, Gateways)>, now: Timestamp) -> Vec<Entry> {
        let said = asked.into_iter().flat_map(|(team_ref, of_team)| {
            let said = access::gateways(&mut self.state, &team_ref, &of_team, now, &mut self.entropy);
            said.entry.into_iter().chain(said.more)
        });
        said.collect()
    }

    /// Those boards of other tools. One of a tool that this server does not know is none of them.
    fn at_work(&self, which: Which) -> Vec<AtWork> {
        let mut all = Vec::new();
        for team in self.state.teams.values() {
            for (id, connection) in &team.connections {
                let Some(tool) = tool::named(&connection.tool) else {
                    continue;
                };
                let is_on = tool::is_on(team, tool.key);
                for (board, followed) in &connection.boards {
                    let followed = followed.at_work(tool.key);
                    let is_wanted = match which {
                        Which::Unfinished => is_on && followed.is_unfinished(),
                        Which::Here => followed.is == Stage::Here,
                        Which::Followed => true,
                    };
                    if is_wanted {
                        all.push(AtWork {
                            team_ref: team.team_ref.clone(),
                            tool,
                            connection: id.clone(),
                            board: board.clone(),
                            workspace: connection.workspace.clone(),
                            is_on,
                            has_files: team.trials.contains_key(FILES.name),
                            stands_at: self.stands(&team.team_ref).map(|(_, position)| position),
                            followed,
                            is_beside: !connection.is_all_anew(),
                            others: { connection.boards.iter() }
                                .filter(|(other, its)| *other != board && its.is != Stage::Leaving)
                                .map(|(other, its)| (other.clone(), its.name.clone()))
                                .collect(),
                            whole: connection.whole.clone(),
                            for_others: connections::written_for_others(
                                &self.state,
                                &team.team_ref,
                                &connection.tool,
                                board,
                            ),
                            releases: ReleasesHere::default(),
                            texts: BTreeSet::new(),
                            made: BTreeMap::new(),
                        });
                    }
                }
            }
        }
        all
    }

    fn asked_by_app(&mut self, ask: &AppAsk, now: Timestamp) -> Result<Outcome, Error> {
        let (state, entropy) = (&mut self.state, &mut self.entropy);
        match ask {
            AppAsk::Look(link) => access::look(state, link, now).map(Outcome::read),
            AppAsk::Refuse(link) => access::refuse(state, link, now),
            AppAsk::SignIn(who) => access::sign_in(state, who, now, entropy),
            AppAsk::Act { browser, act } => {
                let mut outcome = access::act(state, browser.as_deref(), act, now, entropy)?;
                if let Some(address) = &self.app {
                    access::say_link(&mut outcome.result, address);
                }
                Ok(outcome)
            }
        }
    }

    fn board_for_app(&self, ask: &BoardAsk, now: Timestamp) -> Result<Board, Error> {
        let reader = access::reader(&self.state, ask.browser.as_deref(), &ask.team_ref, now)?;
        let folded = ask.folded.as_ref();
        let team = self.state.teams.get(&ask.team_ref);
        let is_on = |trial: &&Trial| team.is_some_and(|team| team.is_on(trial, &reader.person_id));
        if !ask.trials.is_empty() && !ask.trials.iter().any(is_on) {
            return Err(Error::not_on());
        }
        let mut its = team.and_then(connected);
        let is_owner = team.is_some_and(|team| team.is_owner_person(&reader.person_id));
        // That there is another board there, and what it is called, is for the owners alone until one of them brings it.
        if let Some(its) = &mut its
            && !is_owner
        {
            its.others.clear();
        }
        Ok(Board {
            sentences: team.map(|team| team.sentences(now)).unwrap_or_default(),
            gone: team.map(Team::gone).unwrap_or_default(),
            connected: its,
            told: team.map(|team| team.told.clone()).unwrap_or_default(),
            known: KnownAs::new(),
            owns: (is_owner, false),
            reader,
            stand: self.boards.stand(&ask.team_ref, ask.after.as_deref()),
            unread: folded.and_then(|(name, at)| self.boards.unread(&ask.team_ref, (name.as_str(), *at))),
        })
    }

    /// The time to stamp a request with: the machine's clock, and never earlier than a record before it,
    /// whatever the clock did while the server ran or was down.
    fn now(&self) -> Timestamp {
        let now = note::now().plus_seconds(clock_moved(&self.snapshots));
        self.state.latest_at.max(now)
    }

    fn run(&mut self, mut queue: mpsc::Receiver<Job>, moved: &watch::Sender<u64>) {
        while let Some(first) = queue.blocking_recv() {
            let mut bytes = first.bytes();
            let mut batch = vec![first];
            while batch.len() < BATCH
                && bytes < BATCH_BYTES
                && let Ok(job) = queue.try_recv()
            {
                bytes += job.bytes();
                batch.push(job);
            }
            let mut sealed = Vec::new();
            let mut lines = Vec::new();
            let mut answers = Vec::with_capacity(batch.len());
            for job in &batch {
                let now = self.now();
                let one = |outcome: Outcome| {
                    let entries: Vec<Entry> = outcome.entry.into_iter().chain(outcome.more).collect();
                    (outcome.result, entries)
                };
                let outcome = match &job.work {
                    Work::Request {
                        caller,
                        may_create,
                        may_own,
                        carries,
                        path,
                        body,
                    } => {
                        let request = Request {
                            caller: caller.as_deref(),
                            may_create: *may_create,
                            may_own: *may_own,
                            carries: *carries,
                            app: None,
                            keeps_files: self.keeps_files,
                            path,
                            body,
                        };
                        if board::known_path(path) {
                            self.board(request, &BTreeSet::new(), now)
                        } else {
                            let app = self.app.as_deref();
                            answer(
                                &mut self.state,
                                &mut self.join_failures,
                                Request { app, ..request },
                                now,
                                &mut self.entropy,
                            )
                            .map(one)
                        }
                    }
                    Work::Push {
                        caller,
                        body,
                        not_here,
                    } => {
                        let request = Request {
                            caller: caller.as_deref(),
                            may_create: false,
                            may_own: false,
                            carries: None,
                            app: None,
                            keeps_files: self.keeps_files,
                            path: board::PUSH_PATH,
                            body,
                        };
                        self.board(request, not_here, now)
                    }
                    Work::App(ask) => self.asked_by_app(ask, now).map(one),
                    Work::Put(put) => self.put(put, now).map(|(put, entries)| (put.into(), entries)),
                    Work::Connection(ask) => self.asked_of_connection(ask, now).map(one),
                    Work::Carry(carried) => self
                        .carry(carried, now)
                        .map(|(carried, entries)| (carried.into(), entries)),
                    Work::Board(ask) => {
                        let board = self.board_for_app(ask, now);
                        answers.push(board.map(|board| Done::Board(Box::new(board))));
                        continue;
                    }
                    Work::ForConnection(team_ref, folded) => {
                        let board = self.board_for_connection(team_ref, folded.as_ref());
                        answers.push(board.map(|board| Done::Board(Box::new(board))));
                        continue;
                    }
                    Work::Owns(ask) => {
                        let account = board::member(&self.state, ask.credential.as_deref(), &ask.team_ref);
                        let owns = |account: String| board::owns(&self.state, &account, &ask.team_ref, now);
                        answers.push(account.map(|account| Done::Owns(owns(account))));
                        continue;
                    }
                    Work::ForMember(ask) => {
                        let board = self.board_for_member(ask);
                        answers.push(board.map(|board| Done::Board(Box::new(board))));
                        continue;
                    }
                    Work::Boards(which) => {
                        answers.push(Ok(Done::AtWork(self.at_work(*which))));
                        continue;
                    }
                    Work::With(tool) => {
                        let teams = self.state.teams.values();
                        let teams = teams.filter(|team| tool::is_on(team, tool.key));
                        let teams = teams.map(|team| team.team_ref.clone()).collect();
                        answers.push(Ok(Done::Teams(teams)));
                        continue;
                    }
                    Work::Gateways(running) => Ok((Value::Null, self.gateways(running, now))),
                    Work::Import {
                        team_name,
                        join_secret,
                    } => import_team(&mut self.state, team_name, join_secret, now).map(one),
                    Work::SetOwner {
                        team_ref,
                        principal_ref,
                    } => set_owner(&mut self.state, team_ref, principal_ref, now).map(one),
                    Work::TakeBack { team_ref } => {
                        take_back(&mut self.state, team_ref, now, &mut self.entropy).map(one)
                    }
                    Work::RemoveTeam { team_ref } => remove_team(&mut self.state, team_ref, now).map(one),
                    Work::OpenMove { team_ref, days } => {
                        open_move(&mut self.state, team_ref, *days, now, &mut self.entropy).map(one)
                    }
                    Work::CloseMove { team_ref } => close_move(&mut self.state, team_ref, now).map(one),
                };
                let outcome = outcome.map(|(result, mut entries)| {
                    entries.extend(self.say_late(now));
                    (result, entries)
                });
                // A request that may make its caller an owner came over HTTP and is a member's own. What it
                // changed about a team is said once the log holds it. A gateway's turns say what the
                // gateway did, and an operator's command prints its own line.
                let members_own = matches!(&job.work, Work::Request { may_own: true, .. } | Work::App(_));
                answers.push(outcome.map(|(result, entries)| {
                    // The records of one request are one entry: the log holds all of them or none. A push of a
                    // board's changes alone may be several, and each holds changes that stand by themselves,
                    // or a piece of one that is none until its last, or changes of a work item that is none until its first.
                    for entry in &entries {
                        if let Err(why) = self.boards.follow(entry) {
                            stop(&why);
                        }
                        sealed.push(self.sealer.seal(&entry.encode()));
                        if members_own {
                            lines.extend(said::of_entry(&self.state, entry));
                        }
                        lines.extend(said::of_gateways(&self.state, entry));
                    }
                    match &job.work {
                        Work::Carry(carried) => {
                            let stands = (result == true).then(|| self.stands(&carried.team_ref));
                            Done::Carried(stands.flatten())
                        }
                        _ => Done::Result(result),
                    }
                }));
                step("a request is run");
            }
            if !sealed.is_empty() {
                let appended = sealed
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .and_then(|sealed| {
                        let count = sealed.len() as u64;
                        self.log.append(&sealed).map(|position| (position, count))
                    });
                match appended {
                    Ok((position, count)) => {
                        self.position = position;
                        self.since_snapshot += count;
                    }
                    Err(error) => {
                        // The state holds what the log does not. Nothing may be answered from it.
                        note(&format!("an append failed, and the server stops: {error}"));
                        end();
                    }
                }
                for sentence in self.log.notes() {
                    note(&sentence);
                }
                for line in &lines {
                    note(line);
                }
                step("the log holds it");
                moved.send_modify(|version| *version += 1);
            }
            for (job, answer) in batch.into_iter().zip(answers) {
                // A caller that has gone has no use for the answer.
                let _ = job.reply.send(answer);
            }
            if self.since_snapshot >= self.snapshot_every {
                self.snapshot();
                self.release();
            }
        }
    }

    fn close(mut self) {
        if self.since_snapshot > 0 {
            self.snapshot();
        }
        note(&format!("stopped at position {}", self.position));
    }
}

#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use brigade_core::access::{self, Identity, SignIn};
    use brigade_core::board::{BEGINNING, CHANGES_PATH, Change, PUSH_PATH};
    use brigade_core::hash::sha256_hex;
    use brigade_core::limits::PUSHED_BYTES_PER_HOUR;
    use brigade_core::people::{Carries, Gateways};
    use brigade_core::record::{Event, Record};
    use brigade_scratch::Scratch;
    use serde_json::{Value, json};
    use tokio::sync::{mpsc, oneshot, watch};

    use super::{AppAsk, Done, Engine, Job, Put, Settings, Work};
    use crate::boards::tests::ON_DISK;
    use crate::options::LogKind;

    /// What a test does at each step of the engine's work.
    type AtEachStep = Box<dyn FnMut(&str)>;

    thread_local! {
        static AT_EACH_STEP: RefCell<Option<AtEachStep>> = const { RefCell::new(None) };
    }

    pub fn step(name: &str) {
        let taken = AT_EACH_STEP.take();
        if let Some(mut at_each_step) = taken {
            at_each_step(name);
            AT_EACH_STEP.set(Some(at_each_step));
        }
    }

    static CLOCKS: Mutex<BTreeMap<PathBuf, i64>> = Mutex::new(BTreeMap::new());

    pub fn clock_moved(snapshots: &Path) -> i64 {
        CLOCKS.lock().unwrap().get(snapshots).copied().unwrap_or(0)
    }

    /// Moves the clock of the engine of this data directory `seconds` ahead of the machine's.
    pub fn move_clock(data: &Path, seconds: i64) {
        CLOCKS.lock().unwrap().insert(data.join("snapshots"), seconds);
    }

    fn scratch(test: &str) -> Scratch {
        Scratch::new(&format!("engine-{test}"))
    }

    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let to = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &to);
            } else {
                fs::copy(entry.path(), to).unwrap();
            }
        }
    }

    fn open(data: &Path, snapshot_every: u64) -> Result<Engine, String> {
        Engine::open(&Settings {
            data: data.to_owned(),
            log: LogKind::File,
            feed_control: String::new(),
            feed_self: String::new(),
            driver_dir: None,
            snapshot_every,
            feed_roll_bytes: 0,
            app: None,
            keeps_files: false,
        })
    }

    fn request(credential: Option<&str>, path: &str, body: &Value) -> Work {
        Work::Request {
            caller: credential.map(sha256_hex),
            may_create: true,
            may_own: true,
            carries: None,
            path: path.to_owned(),
            body: body.to_string().into(),
        }
    }

    /// Has the engine do one piece of work.
    fn ask(engine: &mut Engine, work: Work) -> Value {
        let (jobs, queue) = mpsc::channel(1);
        let (reply, mut answered) = oneshot::channel();
        jobs.try_send(Job { work, reply }).ok().unwrap();
        drop(jobs);
        engine.run(queue, &watch::channel(0).0);
        match answered.try_recv().unwrap() {
            Ok(Done::Result(result)) => json!({"ok": result}),
            Ok(_) => panic!("a board, and nobody asked for one"),
            Err(error) => error.object(),
        }
    }

    fn change(directory: &str, n: usize, content: String) -> Change {
        Change {
            path: format!("{directory}/{n:09}-1767225600000-0000000a.json"),
            content,
        }
    }

    /// Everything a board has, as it is read in pages, and the cursor at its end.
    fn all(engine: &mut Engine, credential: &str, team: &str, limit: usize) -> (Vec<Change>, String) {
        let (mut changes, mut after) = (Vec::new(), BEGINNING.to_owned());
        loop {
            let body = json!({"team_ref": team, "after": after, "limit": limit});
            let page = ask(engine, request(Some(credential), CHANGES_PATH, &body))["ok"].clone();
            assert_eq!(page["reset"], false, "{page}");
            changes.extend(serde_json::from_value::<Vec<Change>>(page["changes"].clone()).unwrap());
            page["cursor"].as_str().unwrap().clone_into(&mut after);
            if page["more"] == false {
                return (changes, after);
            }
        }
    }

    fn create(engine: &mut Engine) -> (String, String) {
        let made = ask(
            engine,
            request(None, "/v1/team/create", &json!({"team_name": "ops"})),
        );
        let text = |member: &str| made["ok"][member].as_str().unwrap().to_owned();
        (text("credential"), text("team_ref"))
    }

    fn push(credential: &str, team: &str, changes: &[Change]) -> Work {
        request(
            Some(credential),
            PUSH_PATH,
            &json!({"team_ref": team, "changes": changes}),
        )
    }

    /// A gateway can be there before the team's board, and be turned off before it: nothing says it again then. Whom the board's making
    /// made of its label stands beside its entry, and an owner is asked: a colleague may have had that label, and their work can come later.
    #[test]
    fn a_gateway_is_one_from_the_moment_that_the_board_is_made() {
        let data = scratch("gateway-before-board");
        let mut engine = open(&data, 1000).unwrap();
        let (owner, team) = create(&mut engine);
        let secret = ask(
            &mut engine,
            request(Some(&owner), "/v1/team/rotate-secret", &json!({"team_ref": team})),
        );
        let body = json!({"join_secret": secret["ok"]["join_secret"], "human_label": "mail gateway"});
        let join = Work::Request {
            caller: None,
            may_create: false,
            may_own: false,
            carries: Some(Carries::Email),
            path: "/v1/team/join".into(),
            body: body.to_string().into(),
        };
        let gate = ask(&mut engine, join)["ok"]["principal_ref"].clone();
        let had = BTreeMap::from([(gate.as_str().unwrap().to_owned(), Carries::Email)]);
        let of_team = Gateways {
            had,
            ..Gateways::default()
        };
        let all = super::Running::All(BTreeMap::from([(team.clone(), of_team)]));
        ask(&mut engine, Work::Gateways(all));
        let first = change(
            "items/00000000000000a1",
            1,
            json!({
                "v": 1, "item": "00000000000000a1", "seq": 1, "at": "2026-01-01T00:00:00Z", "by": "dana",
                "set": {"number": 1, "title": "First", "list": "todo"},
            })
            .to_string(),
        );
        ask(&mut engine, push(&owner, &team, &[first]));
        let listed = ask(
            &mut engine,
            request(Some(&owner), "/v1/board/people", &json!({"team_ref": team})),
        );
        let people = listed["ok"]["people"].as_array().unwrap();
        let its: Vec<_> = { people.iter() }
            .filter(|person| person["installations"][0]["principal_ref"] == gate)
            .collect();
        assert_eq!(its.len(), 1, "{listed}");
        assert_eq!(its[0]["gateway"]["ended"], json!(true), "{listed}");
        let called: Vec<_> = { people.iter() }
            .filter(|person| person["name"] == "mail gateway")
            .collect();
        assert_eq!(called.len(), 1, "{listed}");
        assert_eq!(called[0]["installations"], json!([]), "{listed}");
        assert_eq!(
            its[0]["gateway"]["before"][0]["person_id"], called[0]["person_id"],
            "{listed}"
        );
    }

    /// Lets somebody in by an invitation, in a browser of their name, and says which person they are.
    fn let_in(engine: &mut Engine, credential: &str, team: &str, name: &str) -> String {
        let invite = request(
            Some(credential),
            "/v1/board/invite",
            &json!({"team_ref": team, "name": name}),
        );
        engine.app = Some("https://board.example.com".to_owned());
        let made = ask(engine, invite);
        let link = made["ok"]["link"].as_str().unwrap_or_else(|| panic!("{made}"));
        let secret = link.split_once('#').unwrap().1;
        let who = SignIn {
            identity: Identity::new("google", name, name, &format!("{name}@example.com")),
            link: Some(sha256_hex(secret)),
            added_to: None,
            had: None,
            browser: name.to_owned(),
        };
        let signed = ask(engine, Work::App(AppAsk::SignIn(Box::new(who))));
        assert!(signed.get("ok").is_some(), "{signed}");
        let now = engine.now();
        access::reader(&engine.state, Some(name), team, now)
            .unwrap()
            .person_id
    }

    /// An act is judged beside the engine, so the board can go on meanwhile. Its change was made of a board that is not
    /// there any more then, and could be written over a text that nobody read: the engine does not take it.
    #[test]
    fn a_change_made_of_a_board_that_went_on_is_not_taken() {
        let data = scratch("put");
        let mut engine = open(&data, 1000).unwrap();
        let (credential, team) = create(&mut engine);
        let written = |n: usize| change("items/00000000000000a1", n, format!("{{\"n\":{n}}}"));
        ask(&mut engine, push(&credential, &team, &[written(1)]));
        let person_id = let_in(&mut engine, &credential, &team, "Kim");
        let stand = |engine: &Engine| {
            let stand = engine.boards.stand(&team, None).unwrap();
            (stand.board, stand.position)
        };
        let put = |made_of: (String, u64), n: usize| Put {
            browser: Some("Kim".to_owned()),
            team_ref: team.clone(),
            person_id: person_id.clone(),
            made_of,
            change: written(n),
        };
        let judged = stand(&engine);
        // A member's push comes between the judging and the engine.
        ask(&mut engine, push(&credential, &team, &[written(2)]));
        let moved = stand(&engine);
        assert!(moved.1 > judged.1);
        assert_eq!(
            ask(&mut engine, Work::Put(put(judged.clone(), 3))),
            json!({"ok": false})
        );
        let another = ("another".to_owned(), moved.1);
        assert_eq!(ask(&mut engine, Work::Put(put(another, 3))), json!({"ok": false}));
        // Nor is one by somebody the browser is not, or not any more.
        let not_theirs = Put {
            person_id: "00000000000000ff".to_owned(),
            ..put(moved.clone(), 3)
        };
        assert_eq!(ask(&mut engine, Work::Put(not_theirs)), json!({"ok": false}));
        assert_eq!(stand(&engine), moved, "nothing was written");
        // Made of the board as it stands now, it is taken, and once: the board went on with it.
        assert_eq!(
            ask(&mut engine, Work::Put(put(moved.clone(), 3))),
            json!({"ok": true})
        );
        assert_eq!(ask(&mut engine, Work::Put(put(moved, 4))), json!({"ok": false}));
        let paths: Vec<String> = all(&mut engine, &credential, &team, 100)
            .0
            .into_iter()
            .map(|change| change.path)
            .filter(|path| path.starts_with("items/"))
            .collect();
        assert_eq!(paths, [1, 2, 3].map(|n| written(n).path));
    }

    /// The bytes of an hour are each account's own: somebody who used theirs up keeps nobody else from writing.
    #[test]
    fn the_bytes_of_an_hour_are_each_accounts_own() {
        let data = scratch("hour");
        let mut engine = open(&data, 1000).unwrap();
        let (credential, team) = create(&mut engine);
        ask(
            &mut engine,
            push(&credential, &team, &[change("lists", 1, "{}".to_owned())]),
        );
        let [kim, lee] = ["Kim", "Lee"].map(|name| (name, let_in(&mut engine, &credential, &team, name)));
        let mut writes = |(name, person_id): &(&str, String), n: usize, content: String| {
            let stand = engine.boards.stand(&team, None).unwrap();
            let put = Put {
                browser: Some((*name).to_owned()),
                team_ref: team.clone(),
                person_id: person_id.clone(),
                made_of: (stand.board, stand.position),
                change: change("items/00000000000000a1", n, content),
            };
            ask(&mut engine, Work::Put(put))
        };
        let mebibyte = format!("\"{}\"", "x".repeat((1 << 20) - 200));
        let most = PUSHED_BYTES_PER_HOUR >> 20;
        for n in 1..=most {
            assert_eq!(writes(&kim, n, mebibyte.clone()), json!({"ok": true}), "{n}");
        }
        let refused = writes(&kim, most + 1, mebibyte.clone());
        assert!(refused.to_string().contains("board_bytes"), "{refused}");
        assert_eq!(writes(&lee, most + 1, mebibyte), json!({"ok": true}));
    }

    /// The directory as each step of the engine's work leaves it is what a kill there leaves. A start on every one
    /// of them has every change that was answered for, each once and whole; so has a start on it with what the
    /// disk may lose at a power cut: the end of a board's file that was not synced.
    #[test]
    fn a_server_killed_at_any_step_has_every_change_it_answered_for() {
        let root = scratch("killed");
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();
        // A snapshot after every third entry: a change in pieces has more entries than that.
        let mut engine = open(&data, 3).unwrap();
        let (credential, team) = create(&mut engine);

        // A step's copy, the pushes answered by then, the pushes made by then, and how much of each board's file the
        // disk was told to hold.
        type Taken = (PathBuf, String, usize, usize, BTreeMap<PathBuf, u64>);
        let taken: std::rc::Rc<RefCell<Vec<Taken>>> = std::rc::Rc::default();
        let progress = std::rc::Rc::new(RefCell::new((0_usize, 0_usize)));
        {
            let (taken, progress, data, root) =
                (taken.clone(), progress.clone(), data.clone(), root.to_path_buf());
            AT_EACH_STEP.set(Some(Box::new(move |name| {
                let to = root.join(format!("copy-{}", taken.borrow().len()));
                copy(&data, &to);
                let (answered, made) = *progress.borrow();
                taken.borrow_mut().push((
                    to,
                    name.to_owned(),
                    answered,
                    made,
                    ON_DISK.with_borrow(Clone::clone),
                ));
            })));
        }
        let mut pushes: Vec<Vec<Change>> = Vec::new();
        for n in 0..7 {
            pushes.push(vec![
                change("items/00000000000000aa", n * 2, format!("{{\"n\":{n}}}")),
                change("lists", n * 2, "{}".to_owned()),
            ]);
            if n % 3 == 1 {
                pushes.push(vec![
                    change(
                        "later/kind",
                        n * 2 + 1,
                        format!("\"{}\"", "\\u0001".repeat(60_000)),
                    ),
                    change("later/kind", n * 2 + 2, format!("\"{}\"", "é".repeat(100_000))),
                ]);
            }
        }
        for changes in &pushes {
            progress.borrow_mut().1 += 1;
            let answer = ask(&mut engine, push(&credential, &team, changes));
            assert_eq!(answer["ok"]["accepted"].as_array().unwrap().len(), 2, "{answer}");
            progress.borrow_mut().0 += 1;
        }
        AT_EACH_STEP.set(None);
        drop(engine);

        let taken = taken.take();
        let names: std::collections::BTreeSet<&str> = taken.iter().map(|taken| taken.1.as_str()).collect();
        assert_eq!(names.len(), 6, "a step was not reached: {names:?}");
        for (dir, name, answered, made, synced) in &taken {
            let cut = dir.with_extension("cut");
            copy(dir, &cut);
            for entry in fs::read_dir(cut.join("boards")).unwrap() {
                let entry = entry.unwrap();
                let file = fs::OpenOptions::new().write(true).open(entry.path()).unwrap();
                let length = synced
                    .get(&data.join("boards").join(entry.file_name()))
                    .unwrap_or(&0);
                // Not at a line's end, where there is more than was synced.
                let more = (entry.metadata().unwrap().len() - length).min(7);
                file.set_len(length + more).unwrap();
            }
            for dir in [dir, &cut] {
                let mut engine =
                    open(dir, 3).unwrap_or_else(|why| panic!("{}: {name}: {why}", dir.display()));
                let (has, cursor) = all(&mut engine, &credential, &team, 500);
                let (least, most) = (pushes[..*answered].concat(), pushes[..*made].concat());
                assert!(has.len() >= least.len() && has[..] == most[..has.len()], "{name}");
                // What was not answered for is pushed again, and it all ends as one board.
                for changes in &pushes {
                    ask(&mut engine, push(&credential, &team, changes));
                }
                assert!(
                    all(&mut engine, &credential, &team, 3).0 == pushes.concat(),
                    "{name}"
                );
                assert_ne!(all(&mut engine, &credential, &team, 500).1, BEGINNING);
                drop(cursor);
            }
        }
    }

    /// The boards of a server's last release have nobody made for them. The next start makes the persons from the
    /// whole of each, once, and writes them into the board like any other change.
    #[test]
    fn a_board_from_before_there_were_people_has_its_persons_at_the_next_start() {
        let data = scratch("before-people");
        let mut engine = open(&data, 1000).unwrap();
        let secret = ["brg1", "a-team-from-before", "a-secret-part-that-is-long-enough"].join(".");
        let taken = Work::Import {
            team_name: "ops".to_owned(),
            join_secret: secret.clone(),
        };
        ask(&mut engine, taken);
        let join = |label: &str| json!({"join_secret": secret, "human_label": label});
        let joined = ask(&mut engine, request(None, "/v1/team/join", &join("Owner")));
        ask(&mut engine, request(None, "/v1/team/join", &join("sam")));
        let credential = joined["ok"]["credential"].as_str().unwrap().to_owned();
        let team = "a-team-from-before".to_owned();
        let item = |n: usize, by: &str, assignee: &str| {
            let set = json!({"number": n, "title": "T", "list": "todo", "assignee": assignee});
            let content = json!({
                "v": 1, "item": "00000000000000aa", "seq": n, "at": "2026-01-01T00:00:00Z", "by": by, "set": set,
            });
            change("items/00000000000000aa", n, content.to_string())
        };
        // What the release before wrote for two pushes.
        let changed = |changes: Vec<Change>| Event::BoardChanged {
            team_ref: team.clone(),
            principal_ref: "p".to_owned(),
            changes,
        };
        let opened = Event::BoardOpened {
            team_ref: team.clone(),
            file: "0123456789abcdef0123456789abcdef".to_owned(),
        };
        for events in [
            vec![opened, changed(vec![item(1, "dana", "owner")])],
            vec![changed(vec![item(2, "DANA", "kim"), item(3, "", "sam")])],
        ] {
            let records = events
                .into_iter()
                .map(|event| Record::new(crate::note::now(), event));
            let entry = engine.state.enter(records.collect());
            engine.boards.follow(&entry).unwrap();
            let sealed = engine.sealer.seal(&entry.encode()).unwrap();
            engine.log.append(&[sealed]).unwrap();
        }
        assert!(engine.state.teams[&team].people.is_empty());
        drop(engine);

        let mut engine = open(&data, 1000).unwrap();
        let people = engine.state.teams[&team].people.clone();
        let names: Vec<&str> = people
            .persons
            .values()
            .map(|person| person.name.as_str())
            .collect();
        assert!(people.made);
        for name in ["dana", "Owner", "sam", "kim"] {
            assert!(names.iter().any(|is| is.eq_ignore_ascii_case(name)), "{names:?}");
        }
        assert_eq!(names.len(), 4);
        // Nobody is tied but the owner: a team that was here before is one that moved in.
        assert_eq!(people.ties.len(), 1);
        let (files, _) = all(&mut engine, &credential, &team, 500);
        let written = files
            .iter()
            .filter(|file| file.path.starts_with("people/"))
            .count();
        assert!(written >= 4 && files.len() == written + 3, "{files:?}");
        let entries = engine.state.entries;
        drop(engine);
        let engine = open(&data, 1000).unwrap();
        assert_eq!(engine.state.entries, entries);
        assert!(engine.state.teams[&team].people == people);
    }

    /// Boards with no key are what is left of a server: no new key is made beside them.
    #[test]
    fn boards_without_the_record_key_stop_the_start() {
        let data = scratch("keyless");
        fs::create_dir(data.join("boards")).unwrap();
        assert!(open(&data, 1).err().unwrap().contains("no record.key"));
        assert!(!data.join("record.key").exists());
    }

    #[test]
    fn a_board_that_is_not_what_the_snapshot_says_stops_the_start() {
        let root = scratch("damaged");
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();
        let mut engine = open(&data, 1).unwrap();
        let (credential, team) = create(&mut engine);
        let changes: Vec<Change> = (0..5)
            .map(|n| change("lists", n, format!("{{\"n\":{n}}}")))
            .collect();
        ask(&mut engine, push(&credential, &team, &changes));
        drop(engine);
        let file = fs::read_dir(data.join("boards"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let whole = fs::read(&file).unwrap();
        let mut other = whole.clone();
        let at = other.iter().rposition(|byte| *byte == b'4').unwrap();
        other[at] = b'5';
        for damaged in [&whole[..whole.len() - 3], &other[..], &[][..]] {
            fs::write(&file, damaged).unwrap();
            let why = open(&data, 1).err().unwrap();
            assert!(why.contains(file.to_str().unwrap()), "{why}");
        }
        fs::remove_file(&file).unwrap();
        assert!(open(&data, 1).err().unwrap().contains(file.to_str().unwrap()));
        // What follows the snapshot's position is not looked at.
        fs::write(&file, [&whole[..], &b"{\"path\": \"x"[..]].concat()).unwrap();
        let mut engine = open(&data, 1).unwrap();
        assert!(all(&mut engine, &credential, &team, 500).0 == changes);
        assert_eq!(fs::read(&file).unwrap(), whole);
    }

    /// A start from an older snapshot, which still names the board of a team that was removed since, finds the
    /// file; and once no kept snapshot names it, the file is gone.
    #[test]
    fn a_removed_teams_board_stays_until_no_kept_snapshot_names_it() {
        let root = scratch("removed");
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();
        let boards = |data: &Path| fs::read_dir(data.join("boards")).unwrap().count();
        let stray = |data: &Path| data.join("boards").join("an-operators-note");
        let snapshots = |data: &Path| {
            let mut names: Vec<PathBuf> = fs::read_dir(data.join("snapshots"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
            names.sort();
            names
        };
        let mut engine = open(&data, 1).unwrap();
        let (credential, team) = create(&mut engine);
        let (other_credential, other) = create(&mut engine);
        ask(
            &mut engine,
            push(&credential, &team, &[change("lists", 1, "{}".into())]),
        );
        ask(
            &mut engine,
            push(&other_credential, &other, &[change("lists", 1, "{}".into())]),
        );
        let removed = ask(
            &mut engine,
            Work::RemoveTeam {
                team_ref: team.clone(),
            },
        );
        assert_eq!(removed["ok"]["team_ref"], json!(team));
        assert_eq!(boards(&data), 2);

        // The newest snapshot cannot be read: the start is from the one before, which names the board.
        let older = root.join("older");
        copy(&data, &older);
        fs::write(snapshots(&older).last().unwrap(), "damaged").unwrap();
        let mut from_older = open(&older, 1).unwrap();
        assert_eq!(all(&mut from_older, &other_credential, &other, 500).0.len(), 1);
        assert!(!from_older.state.teams.contains_key(&team));

        // The server goes on, once without a restart and once with one, until every snapshot is of later.
        for again in [false, true] {
            let to = root.join(format!("on-{again}"));
            copy(&data, &to);
            let mut engine = open(&to, 1).unwrap();
            for n in 2..9 {
                if again {
                    drop(engine);
                    engine = open(&to, 1).unwrap();
                }
                let kept = snapshots(&to)
                    .iter()
                    .any(|path| fs::read_to_string(path).unwrap().contains(&team));
                assert!(
                    boards(&to) == 2 || !kept,
                    "a kept snapshot names a file that is gone"
                );
                ask(
                    &mut engine,
                    push(&other_credential, &other, &[change("lists", n, "{}".into())]),
                );
            }
            // A file that has no board's name is nobody's to remove.
            fs::write(stray(&to), "").unwrap();
            drop(engine);
            engine = open(&to, 1).unwrap();
            ask(
                &mut engine,
                push(&other_credential, &other, &[change("lists", 9, "{}".into())]),
            );
            assert!(stray(&to).exists());
            assert_eq!(boards(&to), 2);
            assert_eq!(all(&mut engine, &other_credential, &other, 2).0.len(), 9);
        }
    }
}
