//! What a release of another tool becomes here, with the project that it belongs to. The board's own rules for both are in
//! `brigade_board::releases` and `brigade_board::projects`.

use std::collections::{BTreeMap, BTreeSet};

use brigade_board::Board;
use brigade_board::change::{Fields, valid_id};
use brigade_board::elsewhere::{
    ARCHIVED, AddedLine, EPIC, MAX_LINE, ReleaseElsewhere, STANDS_DONE, STANDS_OPEN, VERSION, in_tool,
};
use brigade_board::item::Item;
use brigade_board::marks::MAX_RELEASES_NAMED;
use brigade_board::projects::{Links, MAX_PROJECT_NAME};
use brigade_board::releases::{MAX_NOTES, MAX_RELEASE, Release, ReleaseFields, valid_published};
use brigade_board::text::{block, line, same_without_case};
use brigade_board::time::Instant;
use brigade_board::write::{File, Refused};

use crate::apart::apart;
use crate::arrive::{Arrival, CardComes, Here, cut_at_a_word, id_of, known_cards, name_of};
use crate::follow::board_then;
use crate::source::{ReleasesAre, SourceBoard, SourceCard, SourceRelease, Tool};
use crate::withheld::clean_under;

/// What the project of a board is named after, beside the board's id there.
pub(crate) const PROJECT: &str = "project";

/// A project that is new here: a release belongs to one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectComes {
    /// The id of its board there.
    pub board: String,
    pub name: String,
    /// Whether that is another than the board's own, because a project here has that one or none can have it.
    pub is_another: bool,
}

/// A release that is new here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseComes {
    /// The release there. What it is stands in its id here: an epic and a version can have one id there.
    pub id: String,
    pub is: &'static str,
    pub set: ReleaseFields,
}

fn is(board: &SourceBoard) -> &'static str {
    match board.releases_are {
        Some(ReleasesAre::Epics) => EPIC,
        Some(ReleasesAre::Versions) | None => VERSION,
    }
}

/// What is new here of the projects and the releases of some boards. A release that was out before its board came makes none.
pub(crate) fn come(
    coming: &[&SourceBoard],
    tool: Tool,
    here: &Here<'_>,
) -> (Vec<ProjectComes>, Vec<ReleaseComes>) {
    let (mut projects, mut releases): (Vec<ProjectComes>, Vec<ReleaseComes>) = (Vec::new(), Vec::new());
    for board in coming {
        let Some(all) = &board.releases else { continue };
        let project = id_of(here.connection, PROJECT, &board.id);
        if here.board.project(&project).is_none() {
            let is_free = |name: &str| {
                let mut new = projects.iter();
                here.board.projects_named(name).is_empty()
                    && !new.any(|one| same_without_case(&one.name, name))
            };
            let own = name_of(&board.name, MAX_PROJECT_NAME, tool.name);
            let name = project_name(&own, tool, is_free);
            projects.push(ProjectComes {
                board: board.id.clone(),
                is_another: name != own,
                name,
            });
        }
        let had = here.board.releases().into_iter();
        let had = had.filter(|one| one.project == project && !one.dropped);
        let mut taken: Vec<String> = had.map(|one| one.name.clone()).collect();
        for one in all.iter().filter(|one| !one.is_out) {
            if here
                .board
                .release(&id_of(here.connection, is(board), &one.id))
                .is_none()
            {
                let name = fits(&one.name, front(one), &taken);
                taken.push(name.clone());
                releases.push(ReleaseComes {
                    id: one.id.clone(),
                    is: is(board),
                    set: fields(one, (is(board), name), &project, (tool, here.connection)),
                });
            }
        }
    }
    (projects, releases)
}

/// The name that the project of a board has here: the board's, and with the tool behind it where that is taken.
fn project_name(name: &str, tool: Tool, is_free: impl Fn(&str) -> bool) -> String {
    if !valid_id(name) && !same_without_case(name, "none") && is_free(name) {
        return name.to_owned();
    }
    let behind = |nth: usize| {
        let behind = match nth {
            1 => format!(" ({})", tool.name),
            nth => format!(" ({} {nth})", tool.name),
        };
        let room = MAX_PROJECT_NAME - behind.chars().count();
        format!("{}{behind}", cut_at_a_word(name, room))
    };
    (1..).map(behind).find(|name| is_free(name)).unwrap_or_default()
}

/// A day as a sentence has it: 2027-01-20 as "January 20, 2027". None of what is no day.
fn in_words(day: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    Instant::parse(&format!("{day}T00:00:00Z"))?;
    let (year, rest) = day.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    let month = MONTHS.get(month.parse::<usize>().ok()?.checked_sub(1)?)?;
    Some(format!("{month} {}, {year}", day.trim_start_matches('0')))
}

fn fields(
    one: &SourceRelease,
    (is, name): (&str, String),
    project: &str,
    (tool, connection): (Tool, &str),
) -> ReleaseFields {
    let whole = name_of(&one.name, MAX_LINE, &name);
    let link = one.link.as_deref().unwrap_or_default();
    // A reader from before work item 832 shows the text and nothing of where it is from, so the text says it itself.
    let mut notes = format!("Written {}: {whole}", in_tool(tool.key));
    if !link.is_empty() {
        notes += &format!(", {link}");
    }
    if let Some(day) = one.day.as_deref().filter(|_| !one.is_out).and_then(in_words) {
        notes += &format!("\nPlanned {} for {day}.", in_tool(tool.key));
    }
    let text = apart(|| clean_under(&whole, &block(&one.text)).text).unwrap_or_default();
    if !text.is_empty() {
        notes += &format!("\n\n{text}");
    }
    ReleaseFields {
        project: Some(project.to_owned()),
        notes: Some(cut_at_a_word(&notes, MAX_NOTES)),
        elsewhere: Some(ReleaseElsewhere {
            tool: tool.key.to_owned(),
            connection: connection.to_owned(),
            id: one.id.clone(),
            is: is.to_owned(),
            key: one.key.clone(),
            name: if whole == name { String::new() } else { whole },
            link: link.to_owned(),
        }),
        name: Some(name),
        ..ReleaseFields::default()
    }
}

/// Puts a work item into the project of its board and into its releases, but for those that are out. Those past the most that it can
/// be in are a line beside its text.
pub(crate) fn put_in(into: &mut CardComes, card: &SourceCard, board: &SourceBoard, here: &Here<'_>) {
    let project = id_of(here.connection, PROJECT, &board.id);
    if board.releases.is_none() && here.board.project(&project).is_none() {
        return;
    }
    into.fields.project = Some(project);
    let id = |one: &str| id_of(here.connection, is(board), one);
    let ahead = card.releases.iter().filter_map(|one| {
        let mut read = board.releases.iter().flatten();
        match read.find(|release| release.id == *one) {
            Some(release) => (!release.is_out).then(|| (id(one), line(&release.name))),
            // It was not read this time.
            None => { here.board.release(&id(one)) }
                .filter(|had| had.published.is_empty() && !had.dropped)
                .map(|had| (id(one), had.name.clone())),
        }
    });
    let mut ahead: Vec<(String, String)> = ahead.collect();
    let more = ahead.split_off(ahead.len().min(MAX_RELEASES_NAMED));
    if !ahead.is_empty() {
        into.fields.releases = Some(Links {
            add: ahead.into_iter().map(|(id, _)| id).collect(),
            drop: Vec::new(),
        });
    }
    let more: Vec<String> = more.into_iter().map(|(_, name)| name).collect();
    if let Some((last, before)) = more.split_last() {
        let (name, all) = match before {
            [] => ("Version", last.clone()),
            before => ("Versions", format!("{} and {last}", before.join(", "))),
        };
        let added = into.elsewhere.added.get_or_insert_default();
        added.lines.push(AddedLine {
            name: name.to_owned(),
            text: format!("also {all}"),
            ..AddedLine::default()
        });
    }
}

/// What the board has of the releases of one connection: how finished work stands there turns on it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReleasesHere {
    versions: OfOneKind,
    epics: OfOneKind,
}

/// The same of those that are versions, or of those that are epics, by their ids there: one of each can have the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OfOneKind {
    /// Those that are still to come out, and never were.
    pub ahead: BTreeSet<String>,
    /// Those that are out here, or were before they were taken back.
    pub out_once: BTreeSet<String>,
    /// Those that each card is in here, by the card's id.
    pub of: BTreeMap<String, BTreeSet<String>>,
}

impl ReleasesHere {
    #[must_use]
    pub fn of(board: &Board, connection: &str) -> Self {
        let mut here = Self::default();
        let mut theirs: BTreeMap<&str, &ReleaseElsewhere> = BTreeMap::new();
        for release in board.releases() {
            let from = { release.elsewhere.as_ref() }.filter(|from| from.connection == connection);
            let Some(from) = from else { continue };
            theirs.insert(&release.record.id, from);
            let its = here.those(&from.is);
            if release.has_been_out() {
                its.out_once.insert(from.id.clone());
            } else if !release.dropped {
                its.ahead.insert(from.id.clone());
            }
        }
        for item in board.items() {
            let Some(from) = { item.elsewhere.as_ref() }.filter(|from| from.connection == connection) else {
                continue;
            };
            for one in item.releases.iter().filter_map(|id| theirs.get(id.as_str())) {
                let its = here.those(&one.is).of.entry(from.id.clone()).or_default();
                its.insert(one.id.clone());
            }
        }
        here
    }

    fn those(&mut self, is: &str) -> &mut OfOneKind {
        if is == VERSION {
            &mut self.versions
        } else {
            &mut self.epics
        }
    }

    pub(crate) fn that_are(&self, are: ReleasesAre) -> &OfOneKind {
        match are {
            ReleasesAre::Versions => &self.versions,
            ReleasesAre::Epics => &self.epics,
        }
    }
}

/// Puts each work item into the releases that its card is in by now, and takes it out of those that it left there, by what the tool said of it
/// last: what somebody here did with a release stays. What is not done is not put into one that is out, and what was carried by one stays in it.
fn turned(
    board: &SourceBoard,
    arrival: &Arrival,
    here: &Here<'_>,
    then: &Board,
) -> Result<Vec<File>, Refused> {
    let all = || board.releases.iter().flatten();
    let id = |one: &str| id_of(here.connection, is(board), one);
    let mut named: BTreeMap<&str, Vec<(String, bool)>> = BTreeMap::new();
    for one in all() {
        let of = id(&one.id);
        let Some(release) = then.release(&of) else {
            continue;
        };
        for card in &one.cards {
            let its = named.entry(card).or_default();
            // One that is out on both sides takes nothing in any more.
            its.push((of.clone(), !(one.is_out && release.is_out())));
        }
    }
    let goes: BTreeSet<String> = { all().map(|one| &one.id).chain(&board.releases_gone) }
        .map(|one| id(one))
        .filter(|one| then.release(one).is_some_and(|release| !release.is_out()))
        .collect();
    let out: BTreeSet<String> = { all().filter(|one| one.is_out) }
        .map(|one| id(&one.id))
        .collect();
    let project = id_of(here.connection, PROJECT, &board.id);
    let known = known_cards(arrival.tool, then);
    let its = known.iter().filter(|(_, item)| {
        item.elsewhere.as_ref().is_some_and(|from| {
            let stands = [STANDS_OPEN, STANDS_DONE, ARCHIVED].contains(&from.stands.as_str());
            stands && from.connection == here.connection && from.board_id == board.id
        })
    });
    let turns = its.filter_map(|(card, item)| {
        let (named, said) = (
            named.get(card).map_or(&[][..], Vec::as_slice),
            &item.said.releases,
        );
        // What is in this space now is in no release of the one that it left.
        let is_anothers = |one: &String| {
            let release = then.release(one).filter(|release| !release.is_out());
            release.is_some_and(|release| release.project != project)
        };
        let is_left = |one: &&String| {
            (goes.contains(*one) || is_anothers(one)) && !named.iter().any(|(its, _)| its == *one)
        };
        let drop: Vec<String> = said.iter().filter(is_left).cloned().collect();
        let stays = item.releases.iter().filter(|one| !drop.contains(one)).count();
        let is_new = |(one, takes): &&(String, bool)| {
            *takes && !said.contains(one) && (!out.contains(one) || !then.done_by(item).is_empty())
        };
        let new = named.iter().filter(is_new).map(|(one, _)| one.clone());
        let links = Links {
            add: new.take(MAX_RELEASES_NAMED.saturating_sub(stays)).collect(),
            drop,
        };
        (links != Links::default()).then_some((*item, links))
    });
    write(turns, arrival)
}

/// The changes of the releases that are here already: another name, another text, out, not out after all, and one that will not come out.
/// `then` is the board with all else that this look found, because a release goes out with the work that is done by then.
///
/// # Errors
/// As [`crate::follow::follow`]'s.
pub(crate) fn turn(
    board: &SourceBoard,
    arrival: &Arrival,
    here: &Here<'_>,
    mut then: Board,
) -> Result<Vec<File>, Refused> {
    let Some(all) = &board.releases else {
        return Ok(Vec::new());
    };
    let (is, project) = (is(board), id_of(here.connection, PROJECT, &board.id));
    let its = |one: &&Release| {
        let from = one.elsewhere.as_ref();
        one.project == project && from.is_some_and(|from| from.connection == here.connection && from.is == is)
    };
    let known: Vec<String> = { then.releases().into_iter().filter(its) }
        .map(|one| one.record.id.clone())
        .collect();
    let mut files = turned(board, arrival, here, &then)?;
    then = board_then(&then, &files);
    for id in known {
        let Some((release, from)) =
            { then.release(&id) }.and_then(|one| Some((one, one.elsewhere.as_ref()?)))
        else {
            continue;
        };
        let set = match all.iter().find(|one| one.id == from.id) {
            Some(one) => is_now(&then, release, (one, is), arrival),
            // What went out in it went out. An epic that is merely missing has no open work. One that is out here and is known to come out no
            // more was taken back there first, in the same look.
            None => ReleaseFields {
                published: (!release.dropped && release.is_out() && board.releases_gone.contains(&from.id))
                    .then(String::new),
                dropped: (!release.dropped
                    && (board.releases_gone.contains(&from.id) || is == VERSION && !release.is_out()))
                .then_some(true),
                ..ReleaseFields::default()
            },
        };
        if set == ReleaseFields::default() {
            continue;
        }
        let says = |one: Option<&Release>| {
            one.map(|one| {
                let (name, notes, from) = (one.name.clone(), one.notes.text.clone(), one.elsewhere.clone());
                (name, notes, from, one.published.clone(), one.dropped)
            })
        };
        let had = says(Some(release));
        let (made, after) =
            match set.published.as_ref().is_some_and(|day| !day.is_empty()) && !release.is_out() {
                true => comes_out(then.clone(), &id, set, arrival)?,
                false => said(&then, &id, set, arrival)?,
            };
        // The board keeps some texts in a form of its own.
        if says(after.release(&id)) != had {
            files.extend(made);
            then = after;
        }
    }
    Ok(files)
}

/// What is another by now of a release that is there.
fn is_now(
    then: &Board,
    release: &Release,
    (one, is): (&SourceRelease, &str),
    arrival: &Arrival,
) -> ReleaseFields {
    let id = &release.record.id;
    let others = then.releases().into_iter();
    let others =
        others.filter(|other| other.project == release.project && !other.dropped && other.record.id != *id);
    let taken: Vec<String> = others.map(|other| other.name.clone()).collect();
    let whole = fields(
        one,
        (is, fits(&one.name, front(one), &taken)),
        &release.project,
        (arrival.tool, &arrival.connection),
    );
    // Of an epic Jira has the day for which it is planned, and not the one on which it was finished.
    let day = { one.day.as_ref() }.filter(|day| is == VERSION && valid_published(day));
    let published = match (one.is_out, release.is_out()) {
        (true, false) => {
            Some(day.map_or_else(|| then.next_out(&release.project, arrival.read_at), Clone::clone))
        }
        (true, true) => day.filter(|day| **day != release.published).cloned(),
        (false, true) => Some(String::new()),
        (false, false) => None,
    };
    ReleaseFields {
        name: whole.name.filter(|name| *name != release.name),
        notes: whole.notes.filter(|notes| *notes != release.notes.text),
        elsewhere: whole
            .elsewhere
            .filter(|from| Some(from) != release.elsewhere.as_ref()),
        published,
        dropped: release.dropped.then_some(false),
        ..ReleaseFields::default()
    }
}

/// One change of a release, and the board with it. One that takes no more changes stays as it is.
fn said(
    then: &Board,
    id: &str,
    set: ReleaseFields,
    arrival: &Arrival,
) -> Result<(Vec<File>, Board), Refused> {
    let Some(release) = then.release(id) else {
        return Ok((Vec::new(), then.clone()));
    };
    let of = format!("{id}:{}", release.record.changes());
    let at = arrival.read_at;
    let files = arrival.write(("", ""), at, ("change", &of), |who| {
        match who.say_of_release(release, set, arrival.theirs("", "", at)) {
            (files, Ok(()) | Err(Refused::Full)) => Ok(files),
            (_, Err(refused)) => Err(refused),
        }
    })?;
    let after = board_then(then, &files);
    Ok((files, after))
}

/// A release comes out, as `brigade release publish` has it come out: what is done and in it is written down as carried, because work that is
/// in it for its roadmap item alone is that no more once it is out. Then what is not done is taken out of it, and then it is out.
fn comes_out(
    then: Board,
    id: &str,
    set: ReleaseFields,
    arrival: &Arrival,
) -> Result<(Vec<File>, Board), Refused> {
    let Some(release) = then.release(id) else {
        return Ok((Vec::new(), then));
    };
    let contents = then.contents();
    let (done, left): (Vec<&Item>, Vec<&Item>) =
        { contents.within(id).iter().copied() }.partition(|item| !then.done_by(item).is_empty());
    let carried: BTreeMap<String, String> = { done.iter() }
        .map(|item| (item.id.clone(), then.done_by(item).to_owned()))
        .collect();
    // It can have been out before, with other work.
    let without = then.carried(release).0.into_iter().map(|item| item.id.clone());
    let without = without.filter(|item| !carried.contains_key(item)).collect();
    let mut files = Vec::new();
    let goes = ReleaseFields {
        carried,
        without,
        ..ReleaseFields::default()
    };
    if goes != ReleaseFields::default() {
        files = said(&then, id, goes, arrival)?.0;
    }
    let goes = |item| {
        let links = Links {
            add: Vec::new(),
            drop: vec![id.to_owned()],
        };
        (item, links)
    };
    let left = { left.into_iter() }.filter(|item| item.releases.iter().any(|one| one == id));
    files.extend(write(left.map(goes), arrival)?);
    let (more, after) = said(&board_then(&then, &files), id, set, arrival)?;
    files.extend(more);
    Ok((files, after))
}

/// Puts each of these into releases, and takes it out of others. One that takes no more changes stays as it is.
fn write<'a>(
    turns: impl Iterator<Item = (&'a Item, Links)>,
    arrival: &Arrival,
) -> Result<Vec<File>, Refused> {
    let (mut files, at) = (Vec::new(), arrival.read_at);
    for (item, links) in turns {
        let ids: Vec<&str> = { links.add.iter() }
            .chain(&links.drop)
            .map(String::as_str)
            .collect();
        let of = format!("{}:{}:{}", item.id, ids.join(" "), item.changes());
        let set = Fields {
            releases: Some(links),
            ..Fields::default()
        };
        let file = arrival.write(("", ""), at, ("change", &of), |who| {
            who.change_there(item, 0, set, arrival.theirs("", "", at))
        });
        match file {
            Ok(file) => files.push(file),
            Err(Refused::Full) => {}
            Err(refused) => return Err(refused),
        }
    }
    Ok(files)
}

fn front(one: &SourceRelease) -> &str {
    if one.key.is_empty() { &one.id } else { &one.key }
}

/// A name that a release here can have, and none of `taken` has. `front` tells it from another of the same name there.
fn fits(whole: &str, front: &str, taken: &[String]) -> String {
    let is_day = |name: &str| {
        let is_right = |(at, byte): (usize, u8)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        };
        name.len() == 10 && name.bytes().enumerate().all(is_right)
    };
    let is_free = |name: &String| !name.is_empty() && !taken.iter().any(|had| same_without_case(had, name));
    let name = name_of(&whole.replace(',', " "), usize::MAX, "");
    let is_word = ["none", "before"]
        .iter()
        .any(|word| same_without_case(word, &name));
    let name = match is_day(&name) || is_word || valid_id(&name) {
        true => format!("Release {name}"),
        false => name,
    };
    let cut = |name: &str| cut_at_a_word(name, MAX_RELEASE);
    let with_front = || cut(line(&format!("{front} {name}")).as_str());
    let numbered = (2..).map(|nth| cut(&format!("Release {front} {nth}")));
    let mut all = Some(cut(&name)).into_iter().chain([with_front()]).chain(numbered);
    all.find(is_free).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_planned_day_is_said_with_its_year_and_what_is_no_day_is_not() {
        assert_eq!(in_words("2027-01-20").as_deref(), Some("January 20, 2027"));
        assert_eq!(in_words("2028-02-09").as_deref(), Some("February 9, 2028"));
        for day in ["", "soon", "2027-02-30", "2027-13-01", "2027-01-20T09:00:00Z"] {
            assert_eq!(in_words(day), None, "{day}");
        }
    }

    #[test]
    fn a_release_has_a_name_that_the_board_takes() {
        let taken = ["1.8".to_owned(), "QUAY-9 1.8".to_owned()];
        let long = "Nobody has to call the harbour for their money any more";
        for (whole, front, name) in [
            ("1.9", "QUAY-9", "1.9"),
            ("  Tickets,  prams, and vans ", "QUAY-9", "Tickets prams and vans"),
            ("2026-10-17", "QUAY-9", "Release 2026-10-17"),
            ("None", "QUAY-9", "Release None"),
            ("0123456789abcdef", "QUAY-9", "Release 0123456789abcdef"),
            ("1.8", "10041", "10041 1.8"),
            ("1.8", "QUAY-9", "Release QUAY-9 2"),
            (",", "QUAY-9", "QUAY-9"),
            (long, "QUAY-9", "Nobody has to call the harbour for their money…"),
        ] {
            assert_eq!(fits(whole, front, &taken), name, "{whole}");
        }
        let had = [fits(long, "QUAY-9", &[])];
        let next = fits(long, "QUAY-12", &had);
        assert_eq!(next, "QUAY-12 Nobody has to call the harbour for…");
        assert!(next.chars().count() <= MAX_RELEASE);
    }
}
