//! What a team that follows a whole workspace is told of a board that came there later.

use brigade_connect::Answers;

use super::*;

const WORKSPACE: &str = "cccccccccccccccccccccccc";

/// A team that an owner brought a workspace for, with one of its two boards.
async fn of_a_workspace<T: AtTool>(name: &str) -> Site<T> {
    Site::with_rig(
        name,
        |there| {
            there.writes = true;
            there.add_to_workspace(KIM, &[KIM]);
            there.in_workspace("no-work", "Quays and signs", true);
            there.in_workspace("ferry-app", "Ferry app", true)
        },
        async |rig, trello, board| {
            let reading = T::reading(trello, &rig.team_ref, board).await;
            let asking = Asking {
                team_ref: &rig.team_ref,
                team_name: "ops",
                is_alone: true,
                follows: None,
            };
            let whole = T::trello(trello).followed_whole(WORKSPACE, asking);
            let brings = rig.brings_of(reading, Answers::default(), whole);
            brings.await.unwrap();
        },
    )
    .await
}

/// The boards that the page has beside those that are followed, each with whether it waits for an owner.
async fn others<T: AtTool>(site: &Site<T>) -> Vec<(String, bool)> {
    let followed = site.followed().await;
    let others = followed["others"].as_array().into_iter().flatten();
    let others = others.map(|one| (one["name"].as_str().unwrap().to_owned(), one["left"].is_null()));
    others.collect()
}

fn left(name: &str, waits: bool) -> (String, bool) {
    (name.to_owned(), waits)
}

/// A private board is none of it: not even its name comes here. Who was told is not told again, also after a start.
#[tokio::test]
async fn a_later_board_of_the_workspace_waits_for_an_owner() {
    let mut site: Site = of_a_workspace("later").await;
    site.looks(true).await;
    assert_eq!(others(&site).await, [left("Quays and signs", false)]);

    let made = site.at.with(|there| {
        let private = there.in_workspace("no-work", "Pay", false);
        there.boards.get_mut(&private).unwrap()["prefs"]["permissionLevel"] = json!("private");
        there.in_workspace("no-work", "Crew rota", true)
    });
    site.after(1).await;
    let told = [left("Quays and signs", false), left("Crew rota", true)];
    let mut now = others(&site).await;
    now.sort_by_key(|(_, waits)| *waits);
    assert_eq!(now, told);
    assert!(!site.followed().await.to_string().contains("\"Pay\""));
    assert_eq!(
        site.at.count(&format!("boards/{made}")),
        0,
        "nothing of it is read"
    );

    let before = site.cursor().await;
    let asked = site.at.count(WORKSPACE);
    site.after(1).await;
    // Which boards there are, and no more: how the account came into it was said, and they are the same.
    let each_minute = site.at.count(WORKSPACE) - asked;
    assert_eq!(each_minute, 1);
    site.starts_again();
    site.after(1).await;
    assert_eq!(site.cursor().await, before);
}

/// The account was taken out of the workspace and added again since an owner brought it: that is another yes, and nobody gave it.
#[tokio::test]
async fn of_a_workspace_that_it_was_added_to_anew_nobody_is_told() {
    let site: Site = of_a_workspace("anew").await;
    site.looks(true).await;
    site.at.with(|there| {
        there.add_to_workspace(KIM, &[KIM]);
        there.in_workspace("no-work", "Crew rota", true);
    });
    site.after(1).await;
    assert_eq!(others(&site).await, [left("Quays and signs", false)]);

    // An owner takes a board of it back, and with that the workspace.
    let work = site.rig.engine.here().await.unwrap().remove(0);
    let had = (work.workspace.as_str(), work.followed.added.as_str());
    let asking = Asking {
        team_ref: &site.rig.team_ref,
        team_name: "ops",
        is_alone: true,
        follows: None,
    };
    let trello = Trello::trello(&site.with.trello);
    let added = trello.taken_back(asking, &site.board, had).await.unwrap();
    let whole = trello.whole_since(WORKSPACE, &site.board, asking).await.unwrap();
    assert_eq!(whole.as_ref(), Some(&added));
    site.owner(|browser, team, tool, board| {
        ConnectionAsk::TakeAgain(browser, team, tool, board, (added, whole))
    })
    .await;
    site.after(1).await;
    let mut now = others(&site).await;
    now.sort_by_key(|(_, waits)| *waits);
    assert_eq!(now, [left("Quays and signs", false), left("Crew rota", true)]);
}

/// A pause is of what is read: a later board is told of all the same. One that is let go of, and is closed there then, is offered no more.
#[tokio::test]
async fn while_its_boards_are_paused_a_later_one_waits_all_the_same() {
    let site: Site = of_a_workspace("paused").await;
    site.looks(true).await;
    site.owner(|browser, team, tool, board| ConnectionAsk::Pause(browser, team, tool, board, true))
        .await;
    let made = site
        .at
        .with(|there| there.in_workspace("no-work", "Crew rota", true));
    let read = site.at.count("/cards");
    site.after(1).await;
    assert_eq!(others(&site).await.len(), 2);
    assert_eq!(site.at.count("/cards"), read);
    site.at.with(|there| there.closes(&made, true, KIM));
    site.after(1).await;
    assert_eq!(others(&site).await, [left("Quays and signs", false)]);
}

/// Only the tool can say which boards there are, and this one does not.
#[tokio::test]
async fn a_tool_that_does_not_say_tells_nobody_and_what_stands_stays() {
    let site = of_a_workspace::<Slate>("later").await;
    site.looks(true).await;
    let before = (others(&site).await, site.cursor().await);
    assert_eq!(before.0, [left("Quays and signs", false)]);
    site.at
        .with(|there| _ = there.in_workspace("no-work", "Crew rota", true));
    site.after(1).await;
    assert_eq!((others(&site).await, site.cursor().await), before);
}
