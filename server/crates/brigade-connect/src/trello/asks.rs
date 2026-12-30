//! What Trello is asked: the path and the query of each question. All of them only read.
//!
//! No key and no token is in one of them, but in [`allowance`]'s: Trello has no other way to ask what a token may do.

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

/// The open boards that the account is on, with their lists. Trello answers this one a hundred times in fifteen minutes.
#[must_use]
pub fn boards() -> String {
    "/1/members/me/boards?filter=open&fields=id,name,shortUrl,idOrganization,idMemberCreator&lists=open\
     &list_fields=id,name&organization=true&organization_fields=displayName"
        .to_owned()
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
         &member=false&memberCreator=false"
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

/// The cards that stand on a board, whole, the newest first: `most` of them, of those that are older than `last`.
#[must_use]
pub fn cards(board: &str, most: usize, last: Option<&str>) -> String {
    format!(
        "/1/boards/{board}/cards/visible?limit={most}&fields=id,name,desc,closed,idList,idShort,idLabels,idMembers,pos,due,\
         dueComplete,start,shortUrl,badges,cardRole,isTemplate,mirrorSourceId,cover&checklists=all\
         &checklist_fields=id,idCard,name,pos&checkItem_fields=name,state,pos,due,idMember&customFieldItems=true\
         &stickers=true{}",
        before(last)
    )
}

/// Every card of a board, archived ones too, with no more than what tells that it is one of those.
#[must_use]
pub fn all_cards(board: &str, last: Option<&str>) -> String {
    format!(
        "/1/boards/{board}/cards/all?limit={MOST_ON_A_PAGE}&fields=id,closed,idList,isTemplate,cardRole,mirrorSourceId{}",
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
        for asks in [
            account(),
            boards(),
            adding(board),
            naming(board),
            members(board),
            super::board(board),
            cards(board, 1, None),
            all_cards(board, None),
            history(board, 1, None),
        ] {
            assert!(
                asks.starts_with("/1/") && !asks.contains(char::is_whitespace),
                "{asks}"
            );
        }
    }
}
