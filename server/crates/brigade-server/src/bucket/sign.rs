//! The signature of a request to S3, version 4: a request says who makes it by a hash that only whoever has the secret key can
//! make, and the key itself is never sent.

use std::fmt::Write as _;

use brigade_core::Timestamp;
use brigade_core::hash::{hex, sha256_hex};
use ring::hmac;

/// What the machine's role signs with, until it ends.
#[derive(Clone, PartialEq, Eq)]
pub struct Pass {
    pub key_id: String,
    pub secret: String,
    /// A role's pass has one.
    pub token: Option<String>,
}

/// What of a request is signed, beside its headers.
pub struct Signed<'a> {
    pub method: &'a str,
    pub host: &'a str,
    /// The path and the query, encoded as [`encoded`] does; the query's members in the order of their names.
    pub path: &'a str,
    pub query: &'a str,
    /// The hash of the body, in hexadecimal digits.
    pub body: &'a str,
}

/// A text as it stands in a path or a query: every byte but these is `%` and two digits. The `/` of a path stays.
pub fn encoded(text: &str, is_path: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) || (is_path && byte == b'/') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// A time as AWS writes it: `20130524T000000Z`.
pub fn stamp(at: Timestamp) -> String {
    let mut text: String = at.rfc3339().chars().filter(|c| !matches!(c, '-' | ':')).collect();
    text.truncate(15);
    text + "Z"
}

fn mac(key: &[u8], text: &str) -> hmac::Tag {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), text.as_bytes())
}

/// The headers that a request is sent with beside its host: `more`, which are part of what is signed, their names in small letters,
/// and those of the signature.
pub fn headers(
    request: &Signed<'_>,
    mut more: Vec<(&'static str, String)>,
    region: &str,
    pass: &Pass,
    at: Timestamp,
) -> Vec<(&'static str, String)> {
    more.push(("x-amz-content-sha256", request.body.to_owned()));
    of(request, more, (region, "s3"), pass, at)
}

fn of(
    request: &Signed<'_>,
    mut more: Vec<(&'static str, String)>,
    (region, service): (&str, &str),
    pass: &Pass,
    at: Timestamp,
) -> Vec<(&'static str, String)> {
    let at = stamp(at);
    more.push(("x-amz-date", at.clone()));
    if let Some(token) = &pass.token {
        more.push(("x-amz-security-token", token.clone()));
    }
    let mut all: Vec<(&str, &str)> = more.iter().map(|(name, value)| (*name, value.as_str())).collect();
    all.push(("host", request.host));
    all.sort_unstable();
    let named = all.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(";");
    let lines: String = all
        .iter()
        .map(|(name, value)| format!("{name}:{}\n", value.trim()))
        .collect();
    let canonical = [
        request.method,
        request.path,
        request.query,
        &lines,
        &named,
        request.body,
    ]
    .join("\n");
    let day = &at[..8];
    let scope = format!("{day}/{region}/{service}/aws4_request");
    let signed = format!("AWS4-HMAC-SHA256\n{at}\n{scope}\n{}", sha256_hex(&canonical));
    let mut key = mac(format!("AWS4{}", pass.secret).as_bytes(), day);
    for part in [region, service, "aws4_request"] {
        key = mac(key.as_ref(), part);
    }
    let signature = hex(mac(key.as_ref(), &signed).as_ref());
    let id = &pass.key_id;
    more.push((
        "authorization",
        format!("AWS4-HMAC-SHA256 Credential={id}/{scope},SignedHeaders={named},Signature={signature}"),
    ));
    more
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signature(headers: &[(&'static str, String)]) -> String {
        let (_, value) = headers.iter().find(|(name, _)| *name == "authorization").unwrap();
        value.rsplit_once("Signature=").unwrap().1.to_owned()
    }

    /// The four examples of S3's own page, "Signature Calculations for the Authorization Header".
    #[test]
    fn a_request_is_signed_as_the_examples_of_s3_are() {
        let pass = Pass {
            key_id: "AKIAIOSFODNN7EXAMPLE".to_owned(),
            secret: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_owned(),
            token: None,
        };
        let nothing = sha256_hex("");
        let text = sha256_hex("Welcome to Amazon S3.");
        let file = encoded("/test$file.text", true);
        for (method, path, query, more, body, is) in [
            (
                "GET",
                "/test.txt",
                "",
                vec![("range", "bytes=0-9".to_owned())],
                &nothing,
                "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41",
            ),
            (
                "PUT",
                &file,
                "",
                vec![
                    ("date", "Fri, 24 May 2013 00:00:00 GMT".to_owned()),
                    ("x-amz-storage-class", "REDUCED_REDUNDANCY".to_owned()),
                ],
                &text,
                "98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd",
            ),
            (
                "GET",
                "/",
                "lifecycle=",
                Vec::new(),
                &nothing,
                "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543",
            ),
            (
                "GET",
                "/",
                "max-keys=2&prefix=J",
                Vec::new(),
                &nothing,
                "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7",
            ),
        ] {
            let request = Signed {
                method,
                host: "examplebucket.s3.amazonaws.com",
                path,
                query,
                body,
            };
            let at = Timestamp(1_369_353_600 * 1_000_000_000);
            let sent = headers(&request, more, "us-east-1", &pass, at);
            assert_eq!(signature(&sent), is, "{method} {path}?{query}");
        }
    }

    /// Of AWS's own test suite, `get-vanilla-with-session-token`: none of the four above has a role's token.
    #[test]
    fn a_roles_token_is_signed_with_the_rest() {
        let pass = Pass {
            key_id: "AKIDEXAMPLE".to_owned(),
            secret: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".to_owned(),
            token: Some("6e86291e8372ff2a2260956d9b8aae1d763fbf315fa00fa31553b73ebf194267".to_owned()),
        };
        let request = Signed {
            method: "GET",
            host: "example.amazonaws.com",
            path: "/",
            query: "",
            body: &sha256_hex(""),
        };
        let at = Timestamp(1_440_938_160 * 1_000_000_000);
        assert_eq!(stamp(at), "20150830T123600Z");
        let sent = of(&request, Vec::new(), ("us-east-1", "service"), &pass, at);
        assert_eq!(
            signature(&sent),
            "07ec1639c89043aa0e3e2de82b96708f198cceab042d4a97044c66dd9f74e7f8"
        );
        assert!(sent.contains(&("x-amz-security-token", pass.token.unwrap())));
    }

    #[test]
    fn a_text_is_encoded_byte_by_byte() {
        assert_eq!(encoded("a b/c+é~", false), "a%20b%2Fc%2B%C3%A9~");
        assert_eq!(encoded("a b/c", true), "a%20b/c");
    }
}
