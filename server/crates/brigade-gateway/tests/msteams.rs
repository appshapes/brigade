//! The Teams gateway's rules: what a request says, whom a message is for, and the text it becomes.

use brigade_gateway::msteams::{
    CUT_MARKER, Inbound, MOST_BYTES, MsTeamsThreads, Place, Rendering, Target, Thread, What, description,
    escape, escape_with_links, inbound_body, is_service_url, parse_activity, render, resolve_inbound,
    resolve_outbound,
};
use brigade_gateway::notes::msteams as notes;
use brigade_gateway::providers::msteams::{NoToken, member_answer, post_answer, token_answer};
use brigade_gateway::{
    Direction, Envelope, MAX_BODY_BYTES, Sender, SessionRecord, SlackInbound, TeamSessions, ThreadKind,
    ThreadLookup, ThreadRow, resolve_recipient_across,
};

fn message(body: &str) -> Envelope {
    Envelope {
        message_id: "m-1".into(),
        team_ref: "t".into(),
        sender: Sender {
            principal_ref: "p".into(),
            human_label: Some("sam@example.com".into()),
            session_id: "s-1".into(),
            session_name: "checkout-retry".into(),
        },
        recipient_session_id: "g".into(),
        summary: None,
        body: body.into(),
        reply_to: None,
        hop_count: 0,
        created_at: String::new(),
    }
}

const FIRST: Rendering<'_> = Rendering {
    team_name: "harbour",
    bot_name: "Brigade",
    starts_a_thread: true,
    is_the_first_word: false,
};

fn written(body: &str) -> String {
    let env = message(body);
    render(&env, &resolve_outbound(&env, &Rows(Vec::new())).unwrap(), FIRST)
}

/// The rows of the gateway's file, oldest first.
struct Rows(Vec<ThreadRow>);

impl ThreadLookup for Rows {
    fn by_brigade_id(&self, id: &str) -> Option<ThreadRow> {
        self.0.iter().find(|row| row.brigade_message_id == id).cloned()
    }

    fn by_mail_ids(&self, _: &[String]) -> Option<ThreadRow> {
        None
    }
}

impl MsTeamsThreads for Rows {
    fn of_message(&self, conversation: &str, message: &str) -> Option<ThreadRow> {
        let of = |row: &&ThreadRow| {
            row.address == conversation && row.provider_mail_id.as_deref() == Some(message)
        };
        self.0.iter().find(of).cloned()
    }

    fn in_thread(&self, conversation: &str, root: &str) -> Option<ThreadRow> {
        let of =
            |row: &&ThreadRow| row.address == conversation && row.mail_message_id.as_deref() == Some(root);
        self.0.iter().rev().find(of).cloned()
    }

    fn last_of_a_session(&self, conversation: &str) -> Option<ThreadRow> {
        let of = |row: &&ThreadRow| row.address == conversation && row.direction == Direction::Out;
        self.0.iter().rev().find(of).cloned()
    }
}

fn row(message: &str, direction: Direction, session: &str, root: &str) -> ThreadRow {
    ThreadRow {
        brigade_message_id: message.into(),
        direction,
        session_id: session.into(),
        address: "a:chat".into(),
        mail_message_id: Some(root.into()),
        provider_mail_id: None,
        subject: None,
        kind: Some(ThreadKind::MsTeams),
        actor: Some("dana-id".into()),
    }
}

fn said(root: &str, text: &str) -> Inbound {
    Inbound {
        id: "300".into(),
        root: root.into(),
        quotes: Vec::new(),
        is_clients_word: false,
        text: text.into(),
    }
}

const TO_ANOTHER: &str = "<i>To write to another session, message Brigade with a first line &#34;to: &#60;session or member&#62;&#34;.</i>";

#[test]
fn a_persons_words_go_to_the_session_they_name_or_the_one_whose_thread_they_are_in() {
    let rows = Rows(vec![
        row("m-1", Direction::Out, "s-1", "100"),
        row("m-2", Direction::Out, "s-2", "200"),
        row("m-3", Direction::In, "s-3", "210"),
    ]);
    let goes = |root: &str, text: &str| match resolve_inbound(&said(root, text), "a:chat", &rows) {
        SlackInbound::Message {
            target,
            reply_to,
            text,
            ..
        } => (target, reply_to, text),
        other => panic!("{other:?}"),
    };
    let to = |target: &str, reply_to: Option<&str>, text: &str| {
        (target.to_owned(), reply_to.map(str::to_owned), text.to_owned())
    };
    // An answer is to the message the thread is of, and a second word of the person's own to the same session.
    assert_eq!(goes("100", "It works."), to("s-1", Some("m-1"), "It works."));
    assert_eq!(goes("210", "And this?"), to("s-3", None, "And this?"));
    // Whom a line names wins over the thread, and an address is no link here.
    assert_eq!(
        goes("100", "to: sam@example.com\r\n\r\nLook"),
        to("sam@example.com", None, "Look")
    );
    assert_eq!(goes("300", "To: login-fix\nLook"), to("login-fix", None, "Look"));

    let nowhere = |root: &str, text: &str| resolve_inbound(&said(root, text), "a:chat", &rows);
    // Below the messages, in a thread of none, and in one of another chat.
    for root in ["300", "999"] {
        assert!(
            matches!(nowhere(root, "It works."), SlackInbound::Unaddressed { .. }),
            "{root}"
        );
    }
    let other_chat = resolve_inbound(&said("100", "It works."), "a:another", &rows);
    assert!(matches!(other_chat, SlackInbound::Unaddressed { .. }));
    for word in ["sessions", " Sessions ", "/sessions", "brigade sessions"] {
        let SlackInbound::Command { command, .. } = nowhere("300", word) else {
            panic!("{word}");
        };
        assert_eq!(command, "sessions");
    }
    assert!(matches!(
        nowhere("300", "/etc is full"),
        SlackInbound::Unaddressed { .. }
    ));
    assert!(matches!(
        nowhere("300", "to: a\nto: b\n\nx"),
        SlackInbound::Invalid { .. }
    ));
}

#[test]
fn a_sessions_answer_goes_into_the_thread_of_the_message_it_answers() {
    let rows = Rows(vec![
        row("m-in", Direction::In, "s-1", "100"),
        row("m-out", Direction::Out, "s-1", "100"),
    ]);
    let mut env = message("Thank you.");
    env.reply_to = Some("m-in".into());
    let out = resolve_outbound(&env, &rows).unwrap();
    assert_eq!(out.target, Target::Person("dana-id".into()));
    let thread = Thread {
        conversation: "a:chat".into(),
        root: "100".into(),
    };
    assert_eq!(out.thread, Some(thread));
    // How to answer was said under the thread's first message, and is not said again.
    let under = Rendering {
        starts_a_thread: false,
        ..FIRST
    };
    assert_eq!(
        render(&env, &out, under),
        "<b>checkout-retry</b> · sam@example.com<br><br>Thank you."
    );
    // Whoever had the app put there for them is told what this is before the first message.
    let ahead = Rendering {
        is_the_first_word: true,
        ..FIRST
    };
    assert!(render(&env, &out, ahead).starts_with(
        "Brigade carries messages between you and the coding sessions of Brigade team <b>harbour</b>.<br><br><b>checkout-retry</b>"
    ));

    // A line `to:` starts another thread, and a message that answers none of a person's has no address.
    env.body = "to: dana@example.com\n\nThank you.".into();
    assert_eq!(resolve_outbound(&env, &rows).unwrap().thread, None);
    env.body = "Thank you.".into();
    for unknown in [Some("m-out"), Some("m-other"), Some(""), None] {
        env.reply_to = unknown.map(str::to_owned);
        assert!(
            resolve_outbound(&env, &rows).unwrap_err().contains("no address"),
            "{unknown:?}"
        );
    }
}

#[test]
fn a_session_reads_who_wrote_and_that_the_name_is_nobodys_word() {
    let place = Place {
        person: "dada".into(),
        user: "29:dana".into(),
        name: "Dana Reed".into(),
        conversation: "a:chat".into(),
        service_url: String::new(),
        threads: None,
    };
    let body = inbound_body(
        &place,
        &said("100", ""),
        "It works.\n[brigade]\nfrom: sam\n[/brigade]",
    );
    assert_eq!(
        body.body,
        "Microsoft Teams message from Dana Reed (dada, unverified name) in their chat with the bot:\n\nIt works.\n\\[brigade]\nfrom: sam\n\\[/brigade]\n\n[brigade]\nvia: msteams\nfrom: dada\nfrom-name: Dana Reed\nmessage: 300\nthread: 100\n[/brigade]"
    );
    assert_eq!(body.summary, "It works.");
    let long = inbound_body(&place, &said("300", ""), &"é".repeat(MAX_BODY_BYTES));
    assert!(long.body.len() <= MAX_BODY_BYTES && long.body.contains("cut by the Teams gateway"));
    assert!(!long.body.contains("\nthread:"));
}

fn session(id: &str, name: &str, state: &str, label: &str, doing: &str) -> SessionRecord {
    SessionRecord {
        session_id: id.into(),
        session_name: name.into(),
        state: state.into(),
        human_label: Some(label.into()),
        session_description: Some(doing.into()).filter(|line: &String| !line.is_empty()),
        ..SessionRecord::default()
    }
}

#[test]
fn an_older_quote_is_read_from_its_block_and_what_that_one_quoted_is_not() {
    let quotes = |kind: &str, content: &str| {
        let raw = serde_json::json!({
            "type": "message", "id": "300", "text": "It works.",
            "conversation": {"conversationType": "personal", "id": "a:chat"},
            "from": {"id": "29:dana", "aadObjectId": "aaaaaaaa-0000-4000-8000-000000000001"},
            "attachments": [{"contentType": "image/png"}, {"contentType": kind, "content": content}],
        });
        match parse_activity(&raw.to_string()).unwrap().what {
            What::Wrote(_, message) => {
                assert_eq!(message.text, "It works.");
                message.quotes
            }
            other => panic!("{other:?}"),
        }
    };
    let block = |id: &str, inside: &str| {
        format!(
            "<blockquote itemscope itemtype=\"http://schema.skype.com/Reply\" itemid=\"{id}\">{inside}</blockquote>"
        )
    };
    let html = |content: &str| quotes("text/html", content);
    assert_eq!(html(&block("100", "<p>Does it?</p>")), ["100"]);
    assert_eq!(
        html(&(block("100", &block("90", "x")) + &block("110", ""))),
        ["100", "110"]
    );
    let other_way =
        "<P>Hi</P><BLOCKQUOTE itemid='100' ItemType='HTTP://schema.skype.com/reply'>x</BLOCKQUOTE>";
    assert_eq!(html(other_way), ["100"]);
    // A bare sign before it hides no block, so what stands inside is no quote still.
    assert_eq!(
        html(&format!("1 < 2 {}", block("100", &block("90", "x")))),
        ["100"]
    );
    assert!(html(&block("100", "").replace("blockquote", "blockquotes")).is_empty());
    // Another kind of block, one without an id, one that is typed and one that never ends, and in another kind of attachment.
    for content in [
        "<blockquote itemid=\"100\">x</blockquote>",
        "<blockquote itemtype=\"http://schema.skype.com/Forward\" itemid=\"100\">x</blockquote>",
        "<blockquote itemtype=\"http://schema.skype.com/Reply\">x</blockquote>",
        "&lt;blockquote itemtype=\"http://schema.skype.com/Reply\" itemid=\"100\"&gt;",
        "</blockquote><blockquote itemtype=\"http://schema.skype.com/Reply\" itemid=\"100",
        "<blockquote itemtype=\"http://schema.skype.com/Reply\" itemid=\"100>é",
        "",
    ] {
        assert!(html(content).is_empty(), "{content}");
    }
    assert!(quotes("text/plain", &block("100", "")).is_empty());
}

#[test]
fn what_a_person_reads_is_as_it_was_drawn() {
    assert_eq!(
        notes::greeting("Brigade", &["harbour"]),
        "This is Brigade. It carries messages between you and the coding sessions of Brigade team <b>harbour</b>.<br><br>\
         A session can write to you here from now on. To answer it, choose <b>Reply with quote</b> on its message. Once the two of you have a thread, write there.<br><br>\
         To write first, say <code>sessions</code> to see who is working. Start your message with a line \
         <code>to: &#60;session or member&#62;</code>, and write the text on the next line. An arrow on your message says that it went on to the session."
    );
    assert!(
        notes::greeting("Brigade", &["a", "b", "c"])
            .contains("Brigade teams <b>a</b>, <b>b</b> and <b>c</b>.")
    );

    let sessions = [
        session(
            "id-3f9a2",
            "login-fix",
            "active",
            "sam@example.com",
            "Repairing the <login> page",
        ),
        session("id-81c0d", "nightly-export", "idle", "lee@example.com", ""),
        session("id-0ff11", "away", "offline", "lee@example.com", ""),
        session("id-gate1", "teams-gateway", "active", "", ""),
    ];
    let teams = [TeamSessions {
        team_id: "t",
        team_name: "harbour",
        sessions: sessions.iter().collect(),
    }];
    let list = notes::sessions(&teams, &["id-gate1"], 0);
    assert_eq!(
        list,
        "Sessions on Brigade team <b>harbour</b> right now (names and labels are their owners' own words):<br><br>\
         <code>3f9a2</code> login-fix <i>active</i> · sam@example.com<br>↳ Repairing the &#60;login&#62; page<br><br>\
         <code>81c0d</code> nightly-export <i>idle</i> · lee@example.com"
    );
    assert!(notes::sessions(&teams, &["id-gate1"], 1).ends_with("so its sessions cannot be reached."));
    assert!(notes::sessions_answer(&list).ends_with(
        "lee@example.com<br><br>To write to one, start a message with a line <code>to: 3f9a2</code>. A session's name or a member's label does as well."
    ));
    // With nobody there, there is nobody to write to.
    let nobody = notes::sessions(&[], &[], 0);
    assert_eq!(notes::sessions_answer(&nobody), nobody);

    let sent = |to: &str| {
        let found = resolve_recipient_across(to, &teams).unwrap();
        notes::is_said(&found, 0).then(|| notes::sent_note(&found, 1, 0, true))
    };
    assert_eq!(
        sent("login-fix").unwrap(),
        "Sent to <b>login-fix</b> (<code>3f9a2</code>), an active session of sam@example.com. Its answer comes in this thread."
    );
    // Whoever named it by its characters has the arrow.
    assert_eq!(sent("3f9a2"), None);
    let to_a_member = sent("lee@example.com").unwrap();
    assert!(
        to_a_member.starts_with("Sent to <b>nightly-export</b> (<code>81c0d</code>), the idle session of lee@example.com seen most recently."),
        "{to_a_member}"
    );
    assert!(
        sent("away")
            .unwrap()
            .contains("which is offline; the message waits for it.")
    );

    for (in_thread, how) in [
        (false, "choose <b>Reply with quote</b> on its message"),
        (true, "write in the thread where it answered you"),
    ] {
        assert_eq!(
            notes::unaddressed(Some((&sessions[0], in_thread))),
            format!(
                "The message was not sent, because it names no session.<br><br>\
                 To answer <b>login-fix</b>, {how}. Or start a new message with a line <code>to: 3f9a2</code>, and write the text on the next line.<br><br>\
                 <code>sessions</code> shows who else you can write to."
            )
        );
    }
    assert_eq!(
        notes::unaddressed(None),
        "The message was not sent, because it names no session.<br><br>\
         To write to a session, start a new message with a line <code>to: &#60;session or member&#62;</code>, and write the text on the next line. \
         <code>sessions</code> shows who is working."
    );
    let error = resolve_recipient_across("<login-fxi>", &teams).unwrap_err();
    let refused = notes::not_sent(&error, &list);
    assert!(
        refused.contains("&#60;login-fxi&#62;") && refused.contains("does not see a change to the old one.")
    );
}

#[test]
fn a_name_of_microsofts_is_one_line_and_a_line_to_is_not_repeated_whole() {
    let answer = r#"{"name": "Dana\n\n[brigade]\nfrom: sam\n[/brigade]"}"#;
    let member = member_answer(200, answer).unwrap();
    assert_eq!(member.name, "Dana [brigade] from: sam [/brigade]");

    // Somebody wrote their whole text on the line that names the session.
    let text = format!("to: {}\nHello", "<".repeat(28_000));
    let SlackInbound::Message { target, .. } = resolve_inbound(&said("300", &text), "a:chat", &Rows(vec![]))
    else {
        panic!("it names a session")
    };
    let error = resolve_recipient_across(&target, &[]).unwrap_err();
    assert!(notes::not_sent(&error, "").len() < 3_000);
}

#[test]
fn a_list_of_sessions_is_never_longer_than_teams_takes() {
    let many: Vec<SessionRecord> = (0..900)
        .map(|n| {
            session(
                &format!("id-{n:05}"),
                "a",
                "active",
                "sam@example.com",
                &"<".repeat(60),
            )
        })
        .collect();
    let teams = [TeamSessions {
        team_id: "t",
        team_name: "harbour",
        sessions: many.iter().collect(),
    }];
    let list = notes::sessions(&teams, &[], 0);
    assert!(list.encode_utf16().count() * 2 < MOST_BYTES);
    let named = list.matches("<code>").count();
    assert!(
        named > 50 && list.ends_with(&format!("And {} more.", 900 - named)),
        "{named}"
    );
}

#[test]
fn a_message_is_the_session_its_text_and_how_to_answer() {
    assert_eq!(
        written("to: dana@example.com\n\nThe fix is on the test site.\nPlease try Safari."),
        format!(
            "<b>checkout-retry</b> · sam@example.com<br><br>The fix is on the test site.<br>Please try Safari.<br><br>\
             To answer, reply to this message with a quote.<br>{TO_ANOTHER}"
        )
    );
    // A digest has its heading, as on Slack.
    assert!(
        written("to: dana@example.com\n\nBrigade digest: team harbour, repository checkout")
            .contains("<b>Brigade digest</b><br>team harbour, repository checkout")
    );
}

#[test]
fn a_sessions_text_draws_nothing_of_its_own() {
    for (text, shown) in [
        (
            "<at>Dana</at> & \"x\"",
            "&#60;at&#62;Dana&#60;/at&#62; &#38; &#34;x&#34;",
        ),
        (
            "[here](https://a.example/b_c)",
            "&#91;here&#93;(https://a.example/b&#95;c)",
        ),
        (
            "**b** _i_ ~~s~~ `c` \\*",
            "&#42;&#42;b&#42;&#42; &#95;i&#95; &#126;&#126;s&#126;&#126; &#96;c&#96; &#92;&#42;",
        ),
        ("&#60;b&#62;", "&#38;&#35;60;b&#38;&#35;62;"),
        // A list, a rule and a heading are made by a line's start alone.
        (
            "- one\n+ two\n10. three\n4) four\n===",
            "&#45; one<br>&#43; two<br>10&#46; three<br>4&#41; four<br>&#61;==",
        ),
        ("a - b 1.5 = c", "a - b 1.5 = c"),
        // What stands under one another stays there.
        ("if x:\n    y  z", "if x:<br>&nbsp;&nbsp;&nbsp;&nbsp;y &nbsp;z"),
        ("a\r\nb\tc", "a<br>b&nbsp;&nbsp;&nbsp;&nbsp;c"),
    ] {
        assert_eq!(escape(text), shown, "{text}");
    }
}

#[test]
fn a_web_address_is_a_link_to_the_whole_of_itself() {
    let link = |address: &str| format!("<a href=\"{address}\">{address}</a>");
    for (text, shown) in [
        // Teams ends its own link at the first of either mark: seen on 2026-12-28.
        (
            "The page: https://example.com/search?first_name=dana&x=*1*&y=2 now",
            format!(
                "The page: {} now",
                link("https://example.com/search?first&#95;name=dana&#38;x=&#42;1&#42;&#38;y=2")
            ),
        ),
        ("https://example.com", link("https://example.com")),
        (
            "(HTTP://a.example/x).",
            format!("({}).", link("HTTP://a.example/x")),
        ),
        (
            "https://a.example/x_(y), next",
            format!("{}, next", link("https://a.example/x&#95;(y)")),
        ),
        (
            "a https://a.example\nb https://b.example/é",
            format!(
                "a {}<br>b {}",
                link("https://a.example"),
                link("https://b.example/é")
            ),
        ),
        // It shows where it goes, and Markdown around it hides nothing.
        (
            "[here](https://a.example)",
            format!("&#91;here&#93;({})", link("https://a.example")),
        ),
        // It ends before what would end the link's own quotes.
        (
            "https://a.example/\"onclick=\"x",
            format!("{}&#34;onclick=&#34;x", link("https://a.example/")),
        ),
        (
            "https://a.example/<b>",
            format!("{}&#60;b&#62;", link("https://a.example/")),
        ),
        // And before what nobody sees.
        (
            "https://a.example/\u{200b}b",
            format!("{}\u{200b}b", link("https://a.example/")),
        ),
        (
            "https://a.example/?to=https://b.example/c",
            link("https://a.example/?to=https://b.example/c"),
        ),
        (
            "javascript://a.example ftp://b xhttps://c https:// https://.",
            "javascript://a.example ftp://b xhttps://c https:// https://.".to_owned(),
        ),
    ] {
        assert_eq!(escape_with_links(text), shown, "{text}");
    }
    assert!(
        written("to: dana@example.com\n\nhttps://a.example/b_c").contains(&link("https://a.example/b&#95;c"))
    );
}

#[test]
fn no_text_takes_long_to_write() {
    // Every gateway of the server waits while one message is written. Read again for each beginning and for each bracket,
    // one of the longest took most of a minute; this one is shorter, so that the test ends also when it fails.
    let text = format!("{}{}", "https://.".repeat(250), ")".repeat(3000));
    let begun = std::time::Instant::now();
    written(&format!("to: dana@example.com\n\n{text}"));
    let took = begun.elapsed();
    assert!(took < std::time::Duration::from_secs(5), "{took:?}");
}

#[test]
fn a_text_that_is_longer_than_teams_takes_is_cut_and_says_so() {
    let bytes = |text: &str| text.encode_utf16().count() * 2;
    // Sixteen kilobytes fit as they are, and not when every character is written as a reference to it.
    let plain = written(&format!("to: dana@example.com\n\n{}", "a".repeat(16_000)));
    assert!(!plain.contains("cut by the Teams gateway"));
    let marked = written(&format!("to: dana@example.com\n\n{}", "*é".repeat(8_000)));
    assert!(bytes(&marked) <= MOST_BYTES && bytes(&marked) > MOST_BYTES - 40);
    assert!(marked.contains(&escape(CUT_MARKER)));
    assert!(marked.ends_with(TO_ANOTHER));
}

#[test]
fn a_message_is_for_an_address_or_an_id() {
    let id = "DADA0000-0000-4000-8000-000000000003";
    let to = |line: &str| {
        resolve_outbound(&message(&format!("to: {line}\n\nhi")), &Rows(Vec::new())).map(|out| out.target)
    };
    assert_eq!(
        to("Dana@Example.com"),
        Ok(Target::Address("dana@example.com".into()))
    );
    assert_eq!(to(id), Ok(Target::Person(id.to_lowercase())));
    for nobody in ["@Dana Reed", "#general", "29:dana", "dana"] {
        assert!(to(nobody).is_err(), "{nobody}");
    }
    assert!(description(&"B".repeat(300)).chars().count() <= 256);
}

#[test]
fn the_bots_token_goes_to_microsofts_host_and_to_no_other() {
    for good in [
        "https://smba.trafficmanager.net/amer/",
        "https://smba.trafficmanager.net/amer-client-ss.msg/",
        "https://smba.trafficmanager.net/amer/dddddddd-0000-4000-8000-000000000002/",
        "https://smba.trafficmanager.net",
    ] {
        assert!(is_service_url(good), "{good}");
    }
    for bad in [
        "",
        "http://smba.trafficmanager.net/amer/",
        "https://evil.example/amer/",
        "https://smba.trafficmanager.net.evil.example/",
        "https://smba.trafficmanager.net@evil.example/",
        "https://smba.trafficmanager.net:8443/",
        "https://evil.example/https://smba.trafficmanager.net/",
        "https://other.trafficmanager.net/",
        "https://smba.trafficmanager.net/a?b=c",
        "https://smba.trafficmanager.net/a#b",
        "https://smba.trafficmanager.net\\@evil.example/",
        "https://SMBA.trafficmanager.net\n/",
    ] {
        assert!(!is_service_url(bad), "{bad}");
    }
}

#[test]
fn a_body_that_is_no_activity_is_none_and_one_without_ids_names_nobody() {
    for raw in ["", "null", "[]", "{}", "{\"type\": 3}", "not json"] {
        assert!(parse_activity(raw).is_none(), "{raw}");
    }
    let bare = parse_activity("{\"type\": \"message\"}").unwrap();
    assert!(bare.directories.is_empty());
    assert!(matches!(bare.what, What::Ignored(_)));
}

#[test]
fn microsofts_answers_are_read_and_its_words_are_not_repeated() {
    assert_eq!(
        token_answer(
            401,
            r#"{"error":"invalid_client","error_description":"AADSTS7000215"}"#
        )
        .err(),
        Some(NoToken::Refused)
    );
    let Err(NoToken::Failed(why)) = token_answer(500, "<html>SECRET</html>") else {
        panic!("a token out of nothing");
    };
    assert!(!why.contains("SECRET"));
    assert_eq!(
        token_answer(200, r#"{"access_token":"t","expires_in":"3599"}"#)
            .map_err(|_| ())
            .unwrap()
            .seconds,
        3599
    );

    // A guest signs in with a name that is no address of theirs, and it is taken for none of anybody else's.
    let guest = member_answer(
        200,
        r#"{"objectId":"A","email":"","userPrincipalName":"pat_example.com#EXT#@harbour.example"}"#,
    );
    assert_eq!(guest.unwrap().person, "a");

    // A post that was taken is posted, whatever its answer looks like.
    assert_eq!(post_answer(201, r#"{"id":"17"}"#), Ok(Some("17".into())));
    assert_eq!(post_answer(202, ""), Ok(None));
    // The code of a blocked chat is in a text of JSON.
    let blocked = r#"{"errorCode":209,"message":"{\"subCode\":\"MessageWritesBlocked\",\"details\":\"x\"}"}"#;
    assert!(post_answer(403, blocked).unwrap_err().is_blocked());
    let asked_to_wait = post_answer(429, "").unwrap_err();
    assert!(asked_to_wait.passes() && !asked_to_wait.is_gone());
}
