//! What a release of another tool becomes here, with the project that it belongs to. The board's own rules for both are in
//! `brigade_board::releases` and `brigade_board::projects`.

use brigade_board::change::valid_id;
use brigade_board::elsewhere::{AddedLine, EPIC, MAX_LINE, ReleaseElsewhere, VERSION, in_tool};
use brigade_board::marks::MAX_RELEASES_NAMED;
use brigade_board::projects::{Links, MAX_PROJECT_NAME};
use brigade_board::releases::{MAX_NOTES, MAX_RELEASE, ReleaseFields};
use brigade_board::text::{block, line, same_without_case};
use brigade_board::time::Instant;

use crate::apart::apart;
use crate::arrive::{CardComes, Here, cut_at_a_word, id_of, name_of};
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
        let ahead: Vec<SourceRelease> = all.iter().filter(|one| !one.is_out).cloned().collect();
        for (one, name) in ahead.iter().zip(names(&ahead)) {
            if here
                .board
                .release(&id_of(here.connection, is(board), &one.id))
                .is_none()
            {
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
fn said(day: &str) -> Option<String> {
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
    if let Some(day) = one.day.as_deref().and_then(said) {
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

/// The names, in the order of the releases. Where two would have one name, the epic's key goes in front, or the version's id.
#[must_use]
pub fn names(all: &[SourceRelease]) -> Vec<String> {
    let mut names = Vec::new();
    for one in all {
        let front = if one.key.is_empty() { &one.id } else { &one.key };
        names.push(fits(&one.name, front, &names));
    }
    names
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
        assert_eq!(said("2027-01-20").as_deref(), Some("January 20, 2027"));
        assert_eq!(said("2028-02-09").as_deref(), Some("February 9, 2028"));
        for day in ["", "soon", "2027-02-30", "2027-13-01", "2027-01-20T09:00:00Z"] {
            assert_eq!(said(day), None, "{day}");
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
