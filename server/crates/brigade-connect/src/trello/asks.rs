//! What Trello is asked: the path and the query of each question. All of them only read, but [`call`] and [`call_no_more`], which
//! have it call this server and change nothing on a board. What changes one is in [`super::writes`].
//!
//! No key and no token is in one of them, but in [`allowance`]'s and [`calls`]'s: Trello has no other way to ask what a token may
//! do, and what it was told with it.

use std::fmt::Write as _;

use brigade_board::time::Instant;

/// Where Trello answers.
pub const AT: &str = "https://api.trello.com";

/// The most cards, or entries of a history, that Trello gives in one answer.
pub const MOST_ON_A_PAGE: usize = 1000;

/// Whether a text has the form of an id of Trello's: only such a one goes into an address.
#[must_use]
pub fn is_id(text: &str) -> bool {
    text.len() == 24 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn before(id: Option<&str>) -> String {
    id.filter(|id| is_id(id))
        .map(|id| format!("&before={id}"))
        .unwrap_or_default()
}

/// Whose key and token these are.
#[must_use]
pub fn account() -> String {
    "/1/members/me?fields=id,username,fullName".to_owned()
}

/// What the token may do, and until when.
#[must_use]
pub fn allowance(token: &str) -> String {
    format!("/1/tokens/{token}?fields=permissions,dateExpires&webhooks=false")
}

/// Where Trello calls for a token, and for which boards.
#[must_use]
pub fn calls(token: &str) -> String {
    format!("/1/tokens/{token}/webhooks")
}

/// To have Trello call an address when something on a board changes.
#[must_use]
pub fn call(board: &str, address: &str) -> String {
    let mut plain = String::with_capacity(address.len() * 2);
    for byte in address.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            plain.push(char::from(byte));
        } else {
            let _ = write!(plain, "%{byte:02X}");
        }
    }
    format!("/1/webhooks?idModel={board}&description=Brigade&callbackURL={plain}")
}

/// To have it call for that no more.
#[must_use]
pub fn call_no_more(id: &str) -> String {
    format!("/1/webhooks/{id}")
}

/// The boards that the account is on, closed ones too, with their lists and when each was changed last, and the workspaces that it
/// is in. Trello answers this one a hundred times in fifteen minutes, so it is one question and not two.
#[must_use]
pub fn boards() -> String {
    "/1/members/me?fields=id&boards=all\
     &board_fields=id,name,shortUrl,idOrganization,idMemberCreator,closed,dateLastActivity,memberships,prefs\
     &board_lists=all&board_organization=true&board_organization_fields=displayName&organizations=all\
     &organization_fields=id,displayName,url,idMemberCreator,premiumFeatures,memberships"
        .to_owned()
}

/// The boards of a workspace that the account is in, closed ones too, as [`boards`] has those that it is on. One that it may not see
/// is not among them.
#[must_use]
pub fn boards_of(workspace: &str) -> String {
    format!(
        "/1/organizations/{workspace}/boards?filter=all\
         &fields=id,name,shortUrl,idOrganization,idMemberCreator,closed,dateLastActivity,memberships,prefs\
         &lists=all&list_fields=id,name,closed,pos&organization=true&organization_fields=displayName"
    )
}

/// One board, as [`boards_of`] has it.
#[must_use]
pub fn one(board: &str) -> String {
    format!(
        "/1/boards/{board}?fields=id,name,shortUrl,idOrganization,closed,dateLastActivity,prefs&memberships=all\
         &organization=true&organization_fields=displayName"
    )
}

/// What each member of a workspace may do there.
#[must_use]
pub fn members_of(workspace: &str) -> String {
    format!("/1/organizations/{workspace}/memberships")
}

/// Who added somebody to a workspace, the newest first.
#[must_use]
pub fn adding_to_workspace(workspace: &str) -> String {
    format!(
        "/1/organizations/{workspace}/actions?filter=addMemberToOrganization&limit={MOST_ON_A_PAGE}\
         &fields=id,type,date,data,idMemberCreator&member=false&memberCreator=true&memberCreator_fields=fullName,username"
    )
}

/// Who added somebody to a board, the newest first.
#[must_use]
pub fn adding(board: &str) -> String {
    format!(
        "/1/boards/{board}/actions?filter=addMemberToBoard&limit={MOST_ON_A_PAGE}&fields=id,type,date,data,idMemberCreator\
         &member=false&memberCreator=true&memberCreator_fields=fullName,username"
    )
}

/// Who gave the lists of a board their names, the newest first.
#[must_use]
pub fn naming(board: &str) -> String {
    format!(
        "/1/boards/{board}/actions?filter=createList,updateList&limit=200&fields=id,type,date,data,idMemberCreator\
         &member=false&memberCreator=true&memberCreator_fields=fullName,username"
    )
}

/// What each member of a board may do there.
#[must_use]
pub fn members(board: &str) -> String {
    format!("/1/boards/{board}/memberships")
}

/// A board with everything but its cards and its history.
#[must_use]
pub fn board(board: &str) -> String {
    format!(
        "/1/boards/{board}?fields=id,name,desc,closed,idOrganization,prefs,shortUrl&organization=true\
         &organization_fields=displayName&lists=all&list_fields=id,name,closed,pos&labels=all&label_fields=id,name,color\
         &labels_limit=1000&members=all&member_fields=fullName,username&memberships=all&pluginData=true"
    )
}

/// What is asked of a card that is read whole.
const WHOLE: &str = "fields=id,name,desc,closed,dateLastActivity,idBoard,idList,idShort,idLabels,idMembers,pos,due,dueComplete,start,\
                     shortUrl,badges,cardRole,isTemplate,mirrorSourceId,cover&checklists=all\
                     &checklist_fields=id,idCard,name,pos&checkItem_fields=name,state,pos,due,idMember\
                     &customFieldItems=true&stickers=true&attachments=true\
                     &attachment_fields=id,name,fileName,url,bytes,date,idMember,isUpload,isMalicious";

/// The cards that stand on a board, whole, the newest first: `most` of them, of those that are older than `last`.
#[must_use]
pub fn cards(board: &str, most: usize, last: Option<&str>) -> String {
    format!(
        "/1/boards/{board}/cards/visible?limit={most}&{WHOLE}{}",
        before(last)
    )
}

/// The bytes of a file on a card, or of a smaller version of it. None for what is no id of Trello's.
#[must_use]
pub fn file(card: &str, attachment: &str, preview: Option<&str>) -> Option<String> {
    if !is_id(card) || !is_id(attachment) || !preview.is_none_or(is_id) {
        return None;
    }
    let preview = preview.map(|id| format!("/previews/{id}")).unwrap_or_default();
    // It wants a name at the end, and any will do.
    Some(format!(
        "/1/cards/{card}/attachments/{attachment}{preview}/download/file"
    ))
}

/// What hangs on one card.
#[must_use]
pub fn attachments(card: &str) -> Option<String> {
    is_id(card).then(|| {
        format!(
            "/1/cards/{card}?fields=idBoard,closed&attachments=true\
             &attachment_fields=id,name,fileName,url,bytes,date,idMember,isUpload,isMalicious"
        )
    })
}

/// Where a file is put on a card.
#[must_use]
pub fn gives(card: &str) -> Option<String> {
    is_id(card).then(|| format!("/1/cards/{card}/attachments"))
}

/// The address by which a text there shows a file that hangs on the same card, and by which a person who can read the board opens it.
/// Trello takes any name at its end, so this one is made of the file's own, of letters that every address can have.
#[must_use]
pub fn shows(card: &str, attachment: &str, name: &str) -> Option<String> {
    let plain = |letter: char| match letter {
        'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '-' => letter,
        _ => '_',
    };
    let name: String = name.chars().map(plain).collect();
    let name = if name.is_empty() { "file" } else { &name };
    let is_good = is_id(card) && is_id(attachment);
    is_good.then(|| format!("https://trello.com/1/cards/{card}/attachments/{attachment}/download/{name}"))
}

/// A text that went to a card, with the name alone of each picture that it shows by its address on that card.
#[must_use]
pub fn with_names(card: &str, text: &str) -> String {
    let hangs = format!("](https://trello.com/1/cards/{card}/attachments/");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(&hangs) {
        let (before, from) = rest.split_at(at);
        let name = before.rfind("![").map(|from| (from, &before[from + 2..]));
        let name = name.filter(|(_, name)| !name.contains([']', '\n']));
        let end = from
            .find(')')
            .filter(|end| !from[..*end].contains(char::is_whitespace));
        match name.zip(end) {
            Some(((from_, name), end)) => {
                out.extend([&before[..from_], name]);
                rest = &from[end + 1..];
            }
            None => {
                out.extend([before, &hangs]);
                rest = &from[hangs.len()..];
            }
        }
    }
    out + rest
}

/// The smaller versions of a picture on a card. Each has an address of its own, so of a whole board they are a long answer.
#[must_use]
pub fn smaller(card: &str, attachment: &str) -> Option<String> {
    let is_good = is_id(card) && is_id(attachment);
    is_good.then(|| format!("/1/cards/{card}/attachments/{attachment}?fields=previews"))
}

/// One card, whole, with its comments and who made it, wherever it is by now.
#[must_use]
pub fn card(card: &str) -> String {
    format!(
        "/1/cards/{card}?{WHOLE}&actions=commentCard,copyCommentCard,createCard,copyCard,\
         convertToCardFromCheckItem&actions_limit={MOST_ON_A_PAGE}\
         &action_fields=id,type,date,data,idMemberCreator&action_memberCreator=true\
         &action_memberCreator_fields=fullName,username"
    )
}

/// Where each card that stands on a board is, and when it was changed last, the newest first.
#[must_use]
pub fn rows(board: &str, last: Option<&str>) -> String {
    format!(
        "/1/boards/{board}/cards/visible?limit={MOST_ON_A_PAGE}&fields=id,idList,pos,dateLastActivity{}",
        before(last)
    )
}

/// Every card of a board, archived ones too, with no more than what tells that it is one of those, and when it was changed last.
#[must_use]
pub fn all_cards(board: &str, last: Option<&str>) -> String {
    format!(
        "/1/boards/{board}/cards/all?limit={MOST_ON_A_PAGE}&fields=id,closed,idList,dateLastActivity,isTemplate,cardRole,mirrorSourceId{}",
        before(last)
    )
}

/// The comments of a board and who made its cards, the newest first.
#[must_use]
pub fn history(board: &str, most: usize, last: Option<&str>) -> String {
    format!(
        "/1/boards/{board}/actions?filter=commentCard,copyCommentCard,createCard,copyCard,convertToCardFromCheckItem\
         &limit={most}&fields=id,type,date,data,idMemberCreator&member=false&memberCreator=true\
         &memberCreator_fields=fullName,username{}",
        before(last)
    )
}

/// Who did what to the cards of a board after a moment, the newest first.
#[must_use]
pub fn deeds(board: &str, since: Instant, last: Option<&str>) -> String {
    format!(
        "/1/boards/{board}/actions?filter=createCard,copyCard,convertToCardFromCheckItem,updateCard,addMemberToCard,\
         removeMemberFromCard,updateCheckItemStateOnCard,addChecklistToCard,removeChecklistFromCard,deleteCard,\
         moveCardFromBoard,moveCardToBoard,addAttachmentToCard,deleteAttachmentFromCard&since={}&limit={MOST_ON_A_PAGE}\
         &fields=id,type,date,data,idMemberCreator&member=false&memberCreator=true\
         &memberCreator_fields=fullName,username{}",
        since.rfc3339(),
        before(last)
    )
}

/// What can hide a card of a board since a moment, the newest first: cards and lists that were taken off it, whoever came onto it, and what the
/// board itself was changed to. Beside that, who made its cards.
#[must_use]
pub fn left(board: &str, since: Instant, last: Option<&str>) -> String {
    format!(
        "/1/boards/{board}/actions?filter=createCard,copyCard,convertToCardFromCheckItem,moveCardFromBoard,deleteCard,\
         moveListFromBoard,addMemberToBoard,updateBoard&since={}\
         &limit={MOST_ON_A_PAGE}&fields=id,type,date,data,idMemberCreator&member=false&memberCreator=false{}",
        since.rfc3339(),
        before(last)
    )
}

/// The cards that the account made since a moment, on whatever board each of them is, the newest first.
#[must_use]
pub fn own_cards(since: Instant, last: Option<&str>) -> String {
    format!(
        "/1/members/me/actions?filter=createCard&since={}&limit={MOST_ON_A_PAGE}\
         &fields=id,type,date,data,idMemberCreator&member=false&memberCreator=false{}",
        since.rfc3339(),
        before(last)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_only_reads_and_takes_nothing_but_an_id_into_its_address() {
        let board = "6b3444be92b17fd20739d7ca";
        assert!(is_id(board));
        for not in [
            "",
            "6b3444be92b17fd20739d7c",
            "6b3444be92b17fd20739d7c/",
            "6b3444be92b17fd20739d7cé",
        ] {
            assert!(!is_id(not), "{not}");
        }
        assert!(cards(board, 250, Some(board)).ends_with(&format!("&before={board}")));
        for not in [None, Some("x&key=y")] {
            assert!(!cards(board, 250, not).contains("before"));
        }
        assert_eq!(
            call(board, "https://b.example:8443/app/heard/trello"),
            format!(
                "/1/webhooks?idModel={board}&description=Brigade\
                 &callbackURL=https%3A%2F%2Fb.example%3A8443%2Fapp%2Fheard%2Ftrello"
            )
        );
        for asks in [
            account(),
            boards(),
            adding(board),
            naming(board),
            members(board),
            super::board(board),
            cards(board, 1, None),
            all_cards(board, None),
            own_cards(Instant::default(), None),
            left(board, Instant::default(), None),
            history(board, 1, None),
            card(board),
            rows(board, None),
            deeds(board, Instant::default(), None),
        ] {
            assert!(
                asks.starts_with("/1/") && !asks.contains(char::is_whitespace),
                "{asks}"
            );
        }
    }
}
