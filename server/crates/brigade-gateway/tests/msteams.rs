//! The Teams gateway's rules: what a request says, whom a message is for, and the text it becomes.

use brigade_gateway::msteams::{
    CUT_MARKER, MOST_BYTES, Target, What, description, escape, escape_with_links, is_service_url,
    parse_activity, render, resolve_outbound,
};
use brigade_gateway::providers::msteams::{NoToken, member_answer, post_answer, token_answer};
use brigade_gateway::{Envelope, Sender};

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

fn written(body: &str) -> String {
    let env = message(body);
    render(&env, &resolve_outbound(&env).unwrap(), "harbour")
}

#[test]
fn a_message_is_the_session_its_text_and_that_an_answer_goes_nowhere_yet() {
    assert_eq!(
        written("to: dana@example.com\n\nThe fix is on the test site.\nPlease try Safari."),
        "<b>checkout-retry</b> · sam@example.com<br><br>The fix is on the test site.<br>Please try Safari.<br><br>\
         <i>An answer here does not reach the session yet.</i>"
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
    assert!(marked.ends_with("does not reach the session yet.</i>"));
}

#[test]
fn a_message_is_for_an_address_or_an_id() {
    let id = "DADA0000-0000-4000-8000-000000000003";
    let to = |line: &str| resolve_outbound(&message(&format!("to: {line}\n\nhi"))).map(|out| out.target);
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
