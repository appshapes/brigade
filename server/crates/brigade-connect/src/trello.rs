//! What Trello answers, as [`Source`]. Nothing outside this module knows a member of Trello's, or a word of its own.
//!
//! What was seen of the real Trello is in section 12 of the plan. A member that is missing or `null` is as good as empty,
//! and a kind that is not known is work: a card is rather shown than lost. An error names no text of an answer.
//!
//! [`asks`] is what Trello is asked for it, and [`way`] reads the answers of the way in.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::elsewhere::ARCHIVED;
use brigade_board::time::Instant;
use serde::{Deserialize, Deserializer};

use crate::back::Field;
use crate::made::{Made, Told};
use crate::source::{
    Attached, Checklist, Commenters, Deed, Does, Given, Gone, GoneFiles, Is, Kept, Label, NotHere, Row,
    Smaller, Source, SourceBoard, SourceCard, SourceList, SourceNote, SourcePerson, Stands, Takes, Tick,
    Tool, Uses, Was, Writers,
};

/// The longest text that a card or a comment takes, in characters.
const MOST: usize = 16_384;

pub const TRELLO: Tool = Tool {
    key: "trello",
    name: "Trello",
    takes: Takes {
        fields: &[
            Field::Title,
            Field::Text,
            Field::List,
            Field::Place,
            Field::Person,
            Field::Tags,
            Field::State,
        ],
        title: MOST,
        text: MOST,
        comment: Some(MOST),
        // Its texts are the Markdown that comes here.
        is_text_ours_to_write: true,
        people: Given::Several,
        shows: asks::shows,
        with_names: asks::with_names,
        comes_back: str::to_owned,
    },
    writers: Writers::OnTheBoard,
    was: Was::TheText,
    ended: ARCHIVED,
    gone_files: GoneFiles::CanComeBack,
};

/// How a card stands, by the two switches that Trello has for it: whether it is archived, and whether it is marked as complete.
#[must_use]
pub fn stands(is_archived: bool, is_complete: bool) -> Stands {
    match (is_archived, is_complete) {
        (false, _) => Stands::Open,
        (true, true) => Stands::Done,
        (true, false) => Stands::Away,
    }
}

/// The two switches of a card that is to stand so.
#[must_use]
pub fn switches(stands: Stands) -> (bool, bool) {
    match stands {
        Stands::Open => (false, false),
        Stands::Done => (true, true),
        Stands::Dropped | Stands::Away => (true, false),
    }
}

/// What Trello answered of one board.
#[derive(Clone, Copy, Debug, Default)]
pub struct Answered<'a> {
    /// The board with its lists, labels, members and memberships. It may have its cards and checklists too.
    pub board: &'a str,
    /// The cards that stand on it, with their checklists, in pages.
    pub cards: &'a [&'a str],
    /// All its cards, in pages, with no more than where each of them is: of those that are not among the ones before, the
    /// archived ones are counted.
    pub all_cards: &'a [&'a str],
    /// Its history: the comments, and the entries that say who made a card. The newest first, in pages.
    pub actions: &'a [&'a str],
}

/// One answer among those of a board; the number is the page's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Board,
    Cards(usize),
    AllCards(usize),
    History(usize),
}

/// Which answer does not read as one of Trello's, and where in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable {
    /// Which of the boards.
    pub board: usize,
    pub part: Part,
    pub line: usize,
    pub column: usize,
}

pub(crate) fn or_none<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    from: D,
) -> Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

/// A struct of members that may each be missing or `null`.
macro_rules! members {
    ($name:ident { $($member:ident $(= $theirs:literal)?: $type:ty),* $(,)? }) => {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct $name {
            $($(#[serde(rename = $theirs)])? #[serde(deserialize_with = "or_none")] $member: $type,)*
        }
    };
}

pub mod asks;
pub mod places;
pub mod requests;
pub mod way;
pub mod writes;

members!(Board {
    id: String,
    name: String,
    workspace = "idOrganization": String,
    organization: Workspace,
    desc: String,
    closed: bool,
    prefs: Prefs,
    link = "shortUrl": String,
    lists: Vec<List>,
    cards: Vec<Card>,
    checklists: Vec<Checks>,
    labels: Vec<Tag>,
    members: Vec<Member>,
    memberships: Vec<Membership>,
    plugins = "pluginData": Vec<serde::de::IgnoredAny>,
});
members!(Workspace { name = "displayName": String });
members!(Prefs { sees = "permissionLevel": String, comments: String });
members!(List {
    id: String,
    name: String,
    closed: bool,
    pos: f64
});
members!(Tag {
    id: String,
    name: String,
    color: String
});
members!(Member { id: String, name = "fullName": String, username: String });
members!(Membership { member = "idMember": String, deactivated: bool });
members!(Checks { id: String, card = "idCard": String, name: String, pos: f64, items = "checkItems": Vec<Check> });
members!(Check {
    name: String,
    state: String,
    pos: f64,
    due: String,
    member = "idMember": String,
});
members!(Card {
    id: String,
    name: String,
    desc: String,
    closed: bool,
    list = "idList": String,
    number = "idShort": i64,
    labels = "idLabels": Vec<String>,
    members = "idMembers": Vec<String>,
    pos: f64,
    due: String,
    complete = "dueComplete": bool,
    start: String,
    link = "shortUrl": String,
    badges: Badges,
    role = "cardRole": String,
    template = "isTemplate": bool,
    mirrors = "mirrorSourceId": String,
    cover: Cover,
    stickers: Vec<serde::de::IgnoredAny>,
    fields = "customFieldItems": Vec<serde::de::IgnoredAny>,
    checklists: Vec<Checks>,
    attached = "attachments": Vec<Attachment>,
    board = "idBoard": String,
    active = "dateLastActivity": String,
    // Its comments, where it was asked for by itself.
    actions: Vec<Action>,
});
members!(Attachment {
    id: String,
    name: String,
    file = "fileName": String,
    link = "url": String,
    bytes: Option<u64>,
    date: String,
    by = "idMember": String,
    is_file = "isUpload": bool,
    is_harmful = "isMalicious": bool,
});
members!(Previews { all = "previews": Vec<Preview> });
members!(Preview {
    id: String,
    bytes: u64
});
members!(Standing { id: String, list = "idList": String, pos: f64, active = "dateLastActivity": String });
members!(Badges {
    attachments: usize,
    comments: usize,
    votes: usize,
    start: String,
    location: bool
});
members!(Cover { color: String, attachment = "idAttachment": String, background = "idUploadedBackground": String });
members!(Action {
    id: String,
    is = "type": String,
    date: String,
    by = "idMemberCreator": String,
    creator = "memberCreator": Member,
    data: Data,
});
members!(Data {
    text: String,
    changed = "dateLastEdited": String,
    card: OfCard,
    // What it was, by the names of what changed.
    old: BTreeMap<String, serde_json::Value>,
    to = "boardTarget": OfBoard,
    // Where it was moved to on its board, and where it is.
    then = "listAfter": OfList,
    list: OfList,
    // Whoever was added.
    member = "idMemberAdded": String,
    // Where it was done.
    board: OfBoard,
    attachment: OfAttachment,
});
members!(OfCard {
    id: String,
    closed: bool,
    name: String,
    number = "idShort": i64,
    link = "shortLink": String
});
members!(OfList { id: String });
members!(OfAttachment { id: String });
members!(OfBoard {
    id: String,
    name: String
});

/// The smaller versions of one picture, as [`asks::smaller`] has them; none where the answer is not to be read.
#[must_use]
pub fn smaller(answer: &str) -> Option<Vec<Smaller>> {
    let all = serde_json::from_str::<Previews>(answer).ok()?.all.into_iter();
    let good = all.filter(|small| asks::is_id(&small.id) && small.bytes > 0);
    let good = good.map(|small| Smaller {
        id: small.id,
        size: Some(small.bytes),
    });
    Some(good.collect())
}

/// One card as it is right before something of its files is changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hung {
    /// The board that it is on by now.
    pub board: String,
    pub is_open: bool,
    pub all: Vec<Attached>,
    /// The files that stay because the tool says so, by their ids. None of them is among `all`.
    pub told: Vec<(String, NotHere)>,
}

/// What hangs on one card, as [`asks::attachments`] has it; none where the answer is not to be read.
#[must_use]
pub fn attachments(answer: &str, account: &str) -> Option<Hung> {
    #[derive(Deserialize)]
    struct Card {
        #[serde(rename = "idBoard")]
        board: String,
        closed: bool,
        attachments: Vec<Attachment>,
    }
    let card: Card = serde_json::from_str(answer).ok()?;
    let good = card.attachments.into_iter().filter(|one| asks::is_id(&one.id));
    Some(Hung {
        board: card.board,
        is_open: !card.closed,
        all: good.map(|one| attached(one, account)).collect(),
        told: Vec::new(),
    })
}

/// What hangs on a card since a file of ours was put there, as Trello answers that; none where the answer is not to be read.
#[must_use]
pub fn given(answer: &str, account: &str) -> Option<Attached> {
    let one: Attachment = serde_json::from_str(answer).ok()?;
    asks::is_id(&one.id).then(|| Attached {
        // Whoever puts it there is told the rest in the same answer, and this one is ours whatever it says.
        is_own: true,
        ..attached(one, account)
    })
}

fn attached(one: Attachment, account: &str) -> Attached {
    Attached {
        is_own: one.by == account,
        at: Instant::parse(&one.date)
            .or_else(|| made_at(&one.id))
            .unwrap_or_default(),
        is: match one.is_file {
            true => Kept::There {
                size: one.bytes,
                is_harmful: one.is_harmful,
            },
            false => Kept::Elsewhere(one.link),
        },
        name: match one.name.is_empty() {
            true => one.file,
            false => one.name,
        },
        id: one.id,
        by: one.by,
    }
}

/// When something of Trello's was made: the first eight digits of an id are the second.
#[must_use]
pub fn made_at(id: &str) -> Option<Instant> {
    let seconds = i64::from_str_radix(id.get(..8)?, 16).ok()?;
    Some(Instant { seconds, nanos: 0 })
}

/// Where a card is, by the short name that the history has of it.
fn link_of(short: &str) -> String {
    let is_one = !short.is_empty() && short.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if is_one {
        format!("https://trello.com/c/{short}")
    } else {
        String::new()
    }
}

/// In their order there. Two of one place stand in the order in which they were made, as at Trello.
fn in_order<T>(all: &mut [T], pos: impl Fn(&T) -> f64, id: impl Fn(&T) -> &str) {
    all.sort_by(|a, b| pos(a).total_cmp(&pos(b)).then_with(|| id(a).cmp(id(b))));
}

impl From<Member> for SourcePerson {
    fn from(member: Member) -> Self {
        Self {
            id: member.id,
            name: member.name,
            username: member.username,
            ..Self::default()
        }
    }
}

/// Reads what Trello answered, of one board or of several. `account` is the id of the account that asked, which is a member
/// of each board and nobody of the team.
///
/// # Errors
/// For an answer that is none of Trello's.
pub fn read(answers: &[Answered<'_>], account: &str) -> Result<Source, Unreadable> {
    let boards = answers.iter().enumerate().map(|(board, answered)| {
        let unread = |part| {
            move |error: serde_json::Error| Unreadable {
                board,
                part,
                line: error.line(),
                column: error.column(),
            }
        };
        let mut of: Board = serde_json::from_str(answered.board).map_err(unread(Part::Board))?;
        for (page, text) in answered.cards.iter().enumerate() {
            let more: Vec<Card> = serde_json::from_str(text).map_err(unread(Part::Cards(page)))?;
            of.cards.extend(more);
        }
        // Between two answers a card is moved, archived or made: the first that names it counts, and one that is on the board
        // now and was not yet when those were asked for waits for the next look.
        let mut seen: BTreeSet<String> = BTreeSet::new();
        of.cards.retain(|card| seen.insert(card.id.clone()));
        let open: BTreeSet<&String> = of
            .lists
            .iter()
            .filter(|list| !list.closed)
            .map(|list| &list.id)
            .collect();
        let mut archived: Vec<Card> = Vec::new();
        for (page, text) in answered.all_cards.iter().enumerate() {
            let more: Vec<Card> = serde_json::from_str(text).map_err(unread(Part::AllCards(page)))?;
            let more = more
                .into_iter()
                .filter(|card| card.closed || !open.contains(&card.list));
            archived.extend(more.filter(|card| seen.insert(card.id.clone())));
        }
        let in_part: BTreeSet<String> = archived.iter().map(|card| card.id.clone()).collect();
        of.cards.extend(archived);
        let mut actions = Vec::new();
        for card in &mut of.cards {
            of.checklists.append(&mut card.checklists);
            actions.append(&mut card.actions);
        }
        for (page, text) in answered.actions.iter().enumerate() {
            let more: Vec<Action> = serde_json::from_str(text).map_err(unread(Part::History(page)))?;
            actions.extend(more);
        }
        let mut board = board_of(of, actions, account);
        for card in &mut board.cards {
            card.is_in_part = in_part.contains(&card.id);
        }
        Ok(board)
    });
    Ok(Source {
        tool: TRELLO,
        boards: boards.collect::<Result<_, _>>()?,
    })
}

/// The cards that the account made, of one page of its own acts.
#[must_use]
pub fn own_cards(text: &str) -> Option<Vec<Told>> {
    let all: Vec<Action> = serde_json::from_str(text).ok()?;
    let all = all.into_iter().filter(|action| action.is == "createCard");
    let one = |action: Action| {
        let card = action.data.card;
        Told {
            // By the card itself: what is said of the act can be of when it was moved.
            at: made_at(&card.id).unwrap_or_default(),
            board: action.data.board.id,
            list: action.data.list.id,
            card: Made {
                link: link_of(&card.link),
                id: card.id,
                number: card.number,
            },
        }
    };
    Some(all.map(one).filter(|told| asks::is_id(&told.card.id)).collect())
}

/// What of a board's history can hide a card that was made on it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// The cards that somebody took to another board: none that somebody else than the account made there, as far as it tells, and none that
    /// was deleted there.
    pub cards: BTreeSet<String>,
    /// A whole list was taken to another one. Nothing says which cards were in it.
    pub list: bool,
    /// The account was added, so it was not on the board before.
    pub was_off: bool,
    /// The board was closed.
    pub was_closed: bool,
}

/// The same, of all pages of what [`asks::left`] asks. What was done before `since` hides no card that was made then.
#[must_use]
pub fn left(pages: &[String], account: &str, since: Instant) -> Option<Left> {
    let pages: Result<Vec<Vec<Action>>, _> = pages.iter().map(|page| serde_json::from_str(page)).collect();
    let (mut left, mut others) = (Left::default(), BTreeSet::new());
    for action in pages.ok()?.into_iter().flatten() {
        // One without a time can be of any.
        let is_since = Instant::parse(&action.date).is_none_or(|at| at >= since);
        let all = match action.is.as_str() {
            "moveCardFromBoard" => &mut left.cards,
            "deleteCard" => &mut others,
            "moveListFromBoard" => {
                left.list |= is_since;
                continue;
            }
            "addMemberToBoard" => {
                left.was_off |= is_since && action.data.member == account;
                continue;
            }
            "updateBoard" => {
                left.was_closed |= is_since && action.data.old.contains_key("closed");
                continue;
            }
            _ if action.by != account => &mut others,
            _ => continue,
        };
        all.insert(action.data.card.id);
    }
    left.cards.retain(|card| !others.contains(card));
    Some(left)
}

/// Where the cards of a page stand that says no more of them.
#[must_use]
pub fn rows(text: &str) -> Option<Vec<Row>> {
    let all: Vec<Standing> = serde_json::from_str(text).ok()?;
    let row = |card: Standing| Row {
        id: card.id,
        list: card.list,
        // Trello's are greater than nothing, and of two such numbers the greater one has the greater bits.
        order: card.pos.to_bits(),
        active: card.active,
        ..Row::default()
    };
    Some(
        all.into_iter()
            .filter(|card| asks::is_id(&card.id))
            .map(row)
            .collect(),
    )
}

fn board_of(mut of: Board, mut actions: Vec<Action>, account: &str) -> SourceBoard {
    // One that was asked for by itself can be on another board by now.
    let (on_it, elsewhere): (Vec<Card>, Vec<Card>) = of
        .cards
        .into_iter()
        .partition(|card| card.board.is_empty() || card.board == of.id);
    of.cards = on_it;
    let uses = uses(&of);
    in_order(&mut of.lists, |list| list.pos, |list| &list.id);
    in_order(&mut of.cards, |card| card.pos, |card| &card.id);
    let nth: BTreeMap<&str, usize> = of.lists.iter().map(|list| list.id.as_str()).zip(0..).collect();
    of.cards.sort_by_key(|card| nth.get(card.list.as_str()).copied());
    in_order(&mut of.checklists, |one| one.pos, |one| &one.id);
    let mut checklists: BTreeMap<String, Vec<Checklist>> = BTreeMap::new();
    for mut one in of.checklists {
        one.items.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        let ticks = one.items.into_iter().map(|item| Tick {
            is_done: item.state == "complete",
            text: item.name,
        });
        let items = ticks.collect();
        let name = one.name;
        checklists
            .entry(one.card)
            .or_default()
            .push(Checklist { name, items });
    }
    let labels: BTreeMap<String, Label> = of
        .labels
        .into_iter()
        .map(|tag| {
            (
                tag.id,
                Label {
                    name: tag.name,
                    colour: tag.color,
                },
            )
        })
        .collect();
    let gone: BTreeSet<String> = of
        .memberships
        .into_iter()
        .filter(|one| one.deactivated)
        .map(|one| one.member)
        .collect();
    let (former, people): (Vec<SourcePerson>, Vec<SourcePerson>) = of
        .members
        .into_iter()
        .filter(|member| member.id != account)
        .map(SourcePerson::from)
        .partition(|person| gone.contains(&person.id));

    // Two pages overlap when somebody writes between them.
    let mut seen = BTreeSet::new();
    actions.retain(|action| seen.insert(action.id.clone()));
    let at = |action: &Action| Instant::parse(&action.date).or_else(|| made_at(&action.id));
    actions.sort_by_cached_key(|action| (at(action).unwrap_or_default(), action.id.clone()));
    let (mut makers, mut own, mut notes) = (BTreeMap::new(), BTreeSet::new(), Vec::new());
    let (mut deeds, mut gone) = (Vec::new(), BTreeMap::new());
    for action in actions {
        let at = at(&action).unwrap_or_default();
        let by = SourcePerson {
            id: action.by,
            ..action.creator.into()
        };
        if let Some(does) = does(&action.is, &action.data).filter(|_| !by.id.is_empty()) {
            let was = match does {
                Does::Titles => action.data.old.get("name"),
                Does::Describes => action.data.old.get("desc"),
                _ => None,
            };
            let list = match action.is.as_str() {
                "moveCardToBoard" => &action.data.list.id,
                _ => &action.data.then.id,
            };
            deeds.push(Deed {
                card: action.data.card.id.clone(),
                does,
                list: list.clone(),
                is_own: by.id == account,
                by: by.clone(),
                at,
                was: was.and_then(|was| was.as_str()).map(str::to_owned),
                off: (action.is == "deleteAttachmentFromCard").then(|| action.data.attachment.id.clone()),
            });
        }
        match action.is.as_str() {
            // One that came by mail has the name of the member whose address it went to, and anybody can have written it.
            "createCard" if by.id == account => {
                own.insert(action.data.card.id);
            }
            "createCard" | "copyCard" | "convertToCardFromCheckItem" if by.id != account => {
                makers.entry(action.data.card.id).or_insert(by);
            }
            "commentCard" | "copyCommentCard" => notes.push(SourceNote {
                id: action.id,
                card: action.data.card.id,
                is_own: by.id == account,
                by,
                at,
                changed_at: Instant::parse(&action.data.changed),
                text: action.data.text,
            }),
            "deleteCard" => {
                gone.insert(action.data.card.id, None);
            }
            "moveCardFromBoard" => {
                let to = (action.data.to.id, action.data.to.name);
                gone.insert(action.data.card.id, Some(to));
            }
            // One that came back is on the board again, also where it was archived since and is on no list of its cards.
            "moveCardToBoard" => {
                gone.remove(&action.data.card.id);
            }
            _ => {}
        }
    }

    for card in elsewhere {
        let to = gone.entry(card.id).or_default();
        if to.is_none() {
            *to = Some((card.board, String::new()));
        }
    }
    let is_there: BTreeSet<&str> = of.cards.iter().map(|card| card.id.as_str()).collect();
    gone.retain(|card, _| !is_there.contains(card.as_str()));
    let gone = gone
        .into_iter()
        .map(|(card, to)| Gone {
            card,
            to,
            ..Gone::default()
        })
        .collect();
    let cards = of.cards.into_iter().map(|card| SourceCard {
        is: kind(&card),
        number: card.number,
        link: card.link,
        title: card.name,
        text: card.desc,
        list: card.list,
        order: card.pos.to_bits(),
        stands: stands(card.closed, card.complete),
        is_in_part: false,
        active: card.active,
        people: card.members.into_iter().filter(|id| id != account).collect(),
        labels: card
            .labels
            .iter()
            .filter_map(|id| labels.get(id).cloned())
            .collect(),
        unknown_labels: card.labels.iter().filter(|id| !labels.contains_key(*id)).count(),
        checklists: checklists.remove(&card.id).unwrap_or_default(),
        due: Instant::parse(&card.due),
        says_done: card.complete,
        because: "",
        files: match card.attached.is_empty() {
            true => card.badges.attachments,
            false => card.attached.iter().filter(|one| one.is_file).count(),
        },
        attached: { card.attached.into_iter() }
            .map(|one| attached(one, account))
            .collect(),
        comments: card.badges.comments,
        made_at: made_at(&card.id).unwrap_or_default(),
        made_by: makers.remove(&card.id),
        is_own: own.contains(&card.id),
        id: card.id,
        ..SourceCard::default()
    });
    let cards: Vec<SourceCard> = cards.collect();
    // A list that has our word for its name shows whose the board is. With a card that is open somebody works in it: then it is one of theirs.
    let used: BTreeSet<&str> = cards
        .iter()
        .filter(|card| card.stands.is_open())
        .map(|card| card.list.as_str())
        .collect();
    let (ours, lists): (Vec<List>, Vec<List>) = of
        .lists
        .into_iter()
        .partition(|list| way::has_our_form(&list.name) && !used.contains(list.id.as_str()));
    SourceBoard {
        ours: ours
            .into_iter()
            .filter(|list| !list.closed)
            .map(|list| list.name)
            .collect(),
        cards,
        others: Vec::new(),
        labels: Vec::new(),
        id: of.id,
        name: of.name,
        link: of.link,
        workspace: of.workspace,
        workspace_name: of.organization.name,
        is_closed: of.closed,
        is_public: of.prefs.sees == "public",
        commenters: match of.prefs.comments.as_str() {
            "public" => Commenters::Anybody,
            "org" => Commenters::Workspace,
            _ => Commenters::Members,
        },
        lists: lists
            .into_iter()
            .map(|list| SourceList {
                id: list.id,
                name: list.name,
                is_archived: list.closed,
                ..SourceList::default()
            })
            .collect(),
        people,
        former,
        notes,
        uses,
        gone,
        deeds,
        ..SourceBoard::default()
    }
}

/// What an entry of the history says that somebody did to a card.
fn does(is: &str, data: &Data) -> Option<Does> {
    match is {
        "updateCard" => {
            let is_old = |name: &str| data.old.contains_key(name);
            if is_old("closed") {
                Some(if data.card.closed {
                    Does::Archives
                } else {
                    Does::Opens
                })
            } else if is_old("idList") || is_old("pos") {
                Some(Does::Moves)
            } else if is_old("name") {
                Some(Does::Titles)
            } else if is_old("desc") {
                Some(Does::Describes)
            } else {
                (is_old("due") || is_old("dueComplete")).then_some(Does::Dates)
            }
        }
        "addMemberToCard" | "removeMemberFromCard" => Some(Does::Gives),
        "updateCheckItemStateOnCard" | "addChecklistToCard" | "removeChecklistFromCard" => Some(Does::Ticks),
        "addAttachmentToCard" | "deleteAttachmentFromCard" => Some(Does::Attaches),
        "deleteCard" | "moveCardFromBoard" => Some(Does::Removes),
        "moveCardToBoard" => Some(Does::Moves),
        _ => None,
    }
}

fn kind(card: &Card) -> Is {
    if card.template {
        return Is::Template;
    }
    match card.role.as_str() {
        "separator" => Is::Line,
        "mirror" => Is::Mirror,
        "link" | "board" => Is::Link,
        _ if !card.mirrors.is_empty() => Is::Mirror,
        _ => Is::Work,
    }
}

/// What the cards that stand on the board use and that has no place here.
fn uses(board: &Board) -> Vec<Uses> {
    let any = |has: &dyn Fn(&Card) -> bool| board.cards.iter().filter(|card| !card.closed).any(has);
    let open: BTreeSet<&str> = board
        .cards
        .iter()
        .filter(|card| !card.closed)
        .map(|card| card.id.as_str())
        .collect();
    let any_tick = |has: &dyn Fn(&Check) -> bool| {
        let lists = board
            .checklists
            .iter()
            .filter(|list| open.contains(list.card.as_str()));
        lists.flat_map(|list| &list.items).any(has)
    };
    let has_cover =
        |of: &Cover| !of.color.is_empty() || !of.attachment.is_empty() || !of.background.is_empty();
    [
        (
            Uses::StartDates,
            any(&|card| !card.start.is_empty() || !card.badges.start.is_empty()),
        ),
        (Uses::Votes, any(&|card| card.badges.votes > 0)),
        (Uses::Covers, any(&|card| has_cover(&card.cover))),
        (Uses::Stickers, any(&|card| !card.stickers.is_empty())),
        (Uses::Places, any(&|card| card.badges.location)),
        (Uses::CustomFields, any(&|card| !card.fields.is_empty())),
        (Uses::PowerUps, !board.plugins.is_empty()),
        (Uses::TickDates, any_tick(&|tick| !tick.due.is_empty())),
        (Uses::TickPeople, any_tick(&|tick| !tick.member.is_empty())),
        (Uses::About, !board.desc.trim().is_empty()),
    ]
    .into_iter()
    .filter_map(|(uses, is)| is.then_some(uses))
    .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Every pair of the two switches, in a list that is open and in one that was archived: how the card stands, and which switches it
    /// gets when it is told to stand so.
    #[test]
    fn the_two_switches_say_how_a_card_stands() {
        let stands_in = |card: &SourceCard, open: &[&str]| {
            let open: BTreeSet<&str> = open.iter().copied().collect();
            card.stands_in(&open)
        };
        // Archived, complete; how it stands; how it stands in an archived list; the switches of the first.
        let all = [
            ((false, false), Stands::Open, Stands::Away, (false, false)),
            // One that is marked as complete and not archived is open work, and is done once its list is archived.
            ((false, true), Stands::Open, Stands::Done, (false, false)),
            ((true, false), Stands::Away, Stands::Away, (true, false)),
            ((true, true), Stands::Done, Stands::Done, (true, true)),
        ];
        for ((is_archived, is_complete), alone, in_archived, back) in all {
            let answer = json!({
                "id": "board", "name": "Ferry", "closed": false,
                "lists": [{"id": "list", "name": "Doing", "closed": false, "pos": 1}],
                "cards": [{
                    "id": "6b34512c7bd0d77a891018e1", "name": "Paint it", "desc": "", "idList": "list", "pos": 1,
                    "closed": is_archived, "dueComplete": is_complete, "idShort": 1,
                    "shortUrl": "https://trello.com/c/a", "dateLastActivity": "2026-12-01T10:00:00.000Z",
                }],
            });
            let answered = Answered {
                board: &answer.to_string(),
                ..Answered::default()
            };
            let source = read(&[answered], "me").unwrap();
            let card = &source.boards[0].cards[0];
            assert_eq!(card.stands, alone, "{is_archived} {is_complete}");
            assert_eq!(card.says_done, is_complete);
            assert_eq!(stands_in(card, &["list"]), alone);
            assert_eq!(stands_in(card, &[]), in_archived);
            assert_eq!(switches(alone), back);
        }
        // What ends here without being done is archived and not marked, and reads as ended in no way that Trello says.
        assert_eq!(switches(Stands::Dropped), (true, false));
        for one in [Stands::Open, Stands::Done, Stands::Away] {
            let (is_archived, is_complete) = switches(one);
            assert_eq!(stands(is_archived, is_complete), one);
        }
    }
}
