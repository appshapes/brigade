//! Whom people sign in with: Google and Microsoft, as an ordinary web client of each (OpenID Connect's authorization
//! code flow, with PKCE, a state and a nonce).
//!
//! What a provider says of an account is a token it signed. [`Provider::read`] is the one place that says whose a
//! token is, and it takes nothing on trust: the signature against the provider's published keys, whom the token is
//! for, the nonce, the time and who issued it. The key of an account is the one the provider says never changes, and
//! never its address (the plan's section 5.2).

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use brigade_core::Timestamp;
use brigade_core::access::Identity;
use brigade_gateway::HttpRequest;
use ring::digest::{SHA256, digest};
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::gateway::client::Outbound;
use crate::gateway::config::Secret;

/// How long what a provider publishes about itself is taken for what it is.
const KNOWN_FOR: Duration = Duration::from_secs(12 * 60 * 60);

/// How soon it is read again at the earliest for a key that is not among those it published.
const READ_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// How far the provider's clock and this one may be apart, in seconds.
const CLOCKS_APART: i64 = 120;

/// The organization that every personal Microsoft account is in.
const PERSONAL_ACCOUNTS: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

/// A provider the server knows. Another one is one more entry here, and nothing that keeps an account changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Google.
    Google,
    /// Microsoft, for organizations and, where the operator says so, for personal accounts.
    Microsoft,
}

impl Kind {
    /// The provider of that name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [Self::Google, Self::Microsoft]
            .into_iter()
            .find(|kind| kind.name() == name)
    }

    /// Its name, in the configuration, in an address and in what the server keeps of an account.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
        }
    }

    /// Its name for a person.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Microsoft => "Microsoft",
        }
    }

    /// Where it is.
    fn origin(self) -> &'static str {
        match self {
            Self::Google => "https://accounts.google.com",
            Self::Microsoft => "https://login.microsoftonline.com",
        }
    }
}

/// A provider as the operator set it up.
pub struct Provider {
    /// Which one.
    pub kind: Kind,
    /// The server's name there.
    client_id: String,
    /// The server's secret there.
    client_secret: Secret,
    /// When that secret ends, where the operator said.
    pub secret_ends: Option<Timestamp>,
    /// The one organization whose accounts are taken.
    organization: Option<String>,
    /// Whether personal Microsoft accounts are.
    personal_accounts: bool,
    /// Where the provider is.
    origin: String,
    /// What it published about itself, when it was read last.
    published: Mutex<Option<(Instant, Published)>>,
}

/// What a provider publishes about itself.
#[derive(Clone)]
struct Published {
    endpoints: Endpoints,
    keys: Vec<Key>,
}

/// The members of a provider's discovery document that are used.
#[derive(Clone, Deserialize)]
struct Endpoints {
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
}

#[derive(Deserialize)]
struct Keys {
    keys: Vec<Key>,
}

/// One key that a provider signs with.
#[derive(Clone, Deserialize)]
struct Key {
    #[serde(default)]
    kid: String,
    #[serde(default)]
    kty: String,
    #[serde(default)]
    n: String,
    #[serde(default)]
    e: String,
    /// Microsoft's alone: whose tokens the key signs.
    #[serde(default)]
    issuer: String,
}

#[derive(Deserialize)]
struct Header {
    alg: String,
    #[serde(default)]
    kid: String,
}

/// What a token says.
#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    exp: i64,
    #[serde(default)]
    nonce: String,
    #[serde(default)]
    sub: String,
    #[serde(default)]
    tid: String,
    #[serde(default)]
    oid: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    preferred_username: String,
}

/// What the token endpoint answers.
#[derive(Deserialize)]
struct Tokens {
    #[serde(default)]
    id_token: String,
    #[serde(default)]
    error: String,
}

/// Why nobody was signed in.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The provider could not be asked, or its answer does not hold: for the operator, with nothing of the account.
    Failed(String),
    /// The provider does not take the server's secret, which has ended or was replaced.
    Secret,
    /// The account is one this server does not take: for whoever signs in.
    Account(&'static str),
}

fn failed(why: impl Into<String>) -> Refused {
    Refused::Failed(why.into())
}

/// Text as it is written in a query or a form.
#[must_use]
pub fn encoded(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            written.push(char::from(byte));
        } else {
            written.push_str(&format!("%{byte:02X}"));
        }
    }
    written
}

/// The members of a form, or of a query.
fn form(members: &[(&str, &str)]) -> String {
    let members: Vec<String> = members
        .iter()
        .map(|(name, value)| format!("{name}={}", encoded(value)))
        .collect();
    members.join("&")
}

/// The code challenge of a verifier (PKCE, RFC 7636).
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest(&SHA256, verifier.as_bytes()))
}

/// One part of a token.
fn part<T: DeserializeOwned>(text: &str) -> Option<T> {
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(text).ok()?).ok()
}

/// An error's name as a provider sends one, for the server's own line: a word of the protocol's and nothing else.
fn error_name(text: &str) -> &str {
    let is_name = !text.is_empty()
        && text.len() <= 40
        && text.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_');
    if is_name {
        text
    } else {
        "an error it does not name"
    }
}

impl Provider {
    /// Whether it takes an account of somebody's work or school alone.
    #[must_use]
    pub fn is_for_work_only(&self) -> bool {
        self.kind == Kind::Microsoft && !self.personal_accounts
    }

    /// A provider with nothing read of it yet.
    #[must_use]
    pub fn new(
        kind: Kind,
        client_id: String,
        client_secret: Secret,
        secret_ends: Option<Timestamp>,
        organization: Option<String>,
        personal_accounts: bool,
        stand_in: Option<String>,
    ) -> Self {
        Self {
            kind,
            client_id,
            client_secret,
            secret_ends,
            organization,
            personal_accounts,
            origin: stand_in.unwrap_or_else(|| kind.origin().to_owned()),
            published: Mutex::new(None),
        }
    }

    /// Where the provider says what it is. Microsoft has one for each organization, one for all of them and one for
    /// personal accounts too, and refuses the accounts of the others itself.
    fn discovery(&self) -> String {
        let of = match (self.kind, &self.organization) {
            (Kind::Google, _) => String::new(),
            (Kind::Microsoft, Some(organization)) => format!("/{organization}/v2.0"),
            (Kind::Microsoft, None) if self.personal_accounts => "/common/v2.0".to_owned(),
            (Kind::Microsoft, None) => "/organizations/v2.0".to_owned(),
        };
        format!("{}{of}/.well-known/openid-configuration", self.origin)
    }

    async fn fetched<T: DeserializeOwned>(&self, outbound: &Outbound, url: String) -> Result<T, Refused> {
        let request = HttpRequest {
            method: "GET",
            url,
            headers: vec![("Accept", "application/json".to_owned())],
            body: None,
        };
        let reply = outbound.request(&request).await.map_err(failed)?;
        if reply.status != 200 {
            return Err(failed(format!(
                "it answered {} to what it publishes",
                reply.status
            )));
        }
        serde_json::from_str(&reply.body).map_err(|_| failed("what it publishes does not read"))
    }

    /// What the provider publishes, read again when it is old, or when it has no key named `kid`.
    async fn published(&self, outbound: &Outbound, kid: Option<&str>) -> Result<Published, Refused> {
        // Held while it is read, so that many sign-ins at once read it once.
        let mut published = self.published.lock().await;
        if let Some((read_at, known)) = &*published
            && still_holds(&known.keys, read_at.elapsed(), kid)
        {
            return Ok(known.clone());
        }
        let endpoints: Endpoints = self.fetched(outbound, self.discovery()).await?;
        let keys: Keys = self.fetched(outbound, endpoints.jwks_uri.clone()).await?;
        let read = Published {
            endpoints,
            keys: keys.keys,
        };
        *published = Some((Instant::now(), read.clone()));
        Ok(read)
    }

    /// The address a browser is sent to, to sign in.
    ///
    /// # Errors
    /// [`Refused::Failed`] when the provider cannot be read.
    pub async fn address(
        &self,
        outbound: &Outbound,
        redirect: &str,
        (state, nonce, verifier): (&str, &str, &str),
    ) -> Result<String, Refused> {
        let published = self.published(outbound, None).await?;
        let members = form(&[
            ("client_id", &self.client_id),
            ("response_type", "code"),
            ("redirect_uri", redirect),
            ("scope", "openid profile email"),
            ("state", state),
            ("nonce", nonce),
            ("code_challenge", &challenge(verifier)),
            ("code_challenge_method", "S256"),
            // Someone with several accounts is asked which, and not signed in with the wrong one.
            ("prompt", "select_account"),
        ]);
        let endpoint = &published.endpoints.authorization_endpoint;
        let and = if endpoint.contains('?') { '&' } else { '?' };
        Ok(format!("{endpoint}{and}{members}"))
    }

    /// Asks the provider whose a code is.
    ///
    /// # Errors
    /// [`Refused`], as it names.
    pub async fn identity(
        &self,
        outbound: &Outbound,
        redirect: &str,
        (code, nonce, verifier): (&str, &str, &str),
        now: Timestamp,
    ) -> Result<Identity, Refused> {
        let published = self.published(outbound, None).await?;
        // A secret that the operator has replaced in its file is used without a restart. One that cannot be read is
        // the operator's to mend, and not the provider's word on the one before.
        let kept = self.client_secret.read_again().transpose();
        let kept = kept.map_err(|kind| {
            failed(format!(
                "the file of the server's client secret could not be read: {kind}"
            ))
        })?;
        let secret = kept.as_ref().unwrap_or(&self.client_secret);
        if secret.reveal().is_empty() {
            return Err(failed(
                "the file of the server's client secret holds nothing".to_owned(),
            ));
        }
        let request = HttpRequest {
            method: "POST",
            url: published.endpoints.token_endpoint.clone(),
            headers: vec![
                ("Content-Type", "application/x-www-form-urlencoded".to_owned()),
                ("Accept", "application/json".to_owned()),
            ],
            body: Some(form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect),
                ("client_id", &self.client_id),
                ("client_secret", secret.reveal()),
                ("code_verifier", verifier),
            ])),
        };
        let reply = outbound.request(&request).await.map_err(failed)?;
        let tokens: Tokens = serde_json::from_str(&reply.body)
            .map_err(|_| failed(format!("its answer to a code does not read ({})", reply.status)))?;
        if tokens.error == "invalid_client" {
            return Err(Refused::Secret);
        }
        if reply.status != 200 || tokens.id_token.is_empty() {
            return Err(failed(format!(
                "it refused a code ({}): {}",
                reply.status,
                error_name(&tokens.error)
            )));
        }
        let kid = tokens.id_token.split('.').next().and_then(part::<Header>);
        let kid = kid.map(|header| header.kid).unwrap_or_default();
        let published = self.published(outbound, Some(&kid)).await?;
        self.read(&published.keys, &tokens.id_token, nonce, now)
    }

    /// Whose a token is.
    fn read(&self, keys: &[Key], token: &str, nonce: &str, now: Timestamp) -> Result<Identity, Refused> {
        let wrong = |what: &str| failed(format!("its token {what}"));
        let parts: Vec<&str> = token.split('.').collect();
        let [header, claims, signature] = parts[..] else {
            return Err(wrong("does not read"));
        };
        let signed = &token[..header.len() + 1 + claims.len()];
        let header: Header = part(header).ok_or_else(|| wrong("does not read"))?;
        // The one algorithm both sign with. A token does not choose how it is checked.
        if header.alg != "RS256" {
            return Err(wrong("is not signed with RS256"));
        }
        let key = keys
            .iter()
            .find(|key| key.kid == header.kid && key.kty == "RSA")
            .ok_or_else(|| wrong("is signed with a key it does not publish"))?;
        let decoded = |text: &str| URL_SAFE_NO_PAD.decode(text).map_err(|_| wrong("does not read"));
        let (modulus, exponent, signature) = (decoded(&key.n)?, decoded(&key.e)?, decoded(signature)?);
        RsaPublicKeyComponents {
            n: &modulus,
            e: &exponent,
        }
        .verify(&RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &signature)
        .map_err(|_| wrong("has a signature that does not hold"))?;
        let claims: Claims = part(claims).ok_or_else(|| wrong("does not say what a sign-in needs"))?;
        if claims.aud != self.client_id {
            return Err(wrong("is for somebody else"));
        }
        if claims.exp.saturating_add(CLOCKS_APART) <= now.0.div_euclid(1_000_000_000) {
            return Err(wrong("has ended"));
        }
        if nonce.is_empty() || claims.nonce != nonce {
            return Err(wrong("is of another sign-in"));
        }
        let key = match self.kind {
            Kind::Google => self.google_key(&claims).ok_or_else(|| wrong("is not Google's"))?,
            Kind::Microsoft => {
                let issuer = |of: &str| of.replace("{tenantid}", &claims.tid);
                let theirs = format!("{}/{}/v2.0", self.origin, claims.tid);
                // The key says whose tokens it signs: any organization's, or one's.
                if claims.tid.is_empty()
                    || claims.oid.is_empty()
                    || claims.iss != theirs
                    || issuer(&key.issuer) != claims.iss
                {
                    return Err(wrong("is not Microsoft's"));
                }
                let of = |organization: &String| !organization.eq_ignore_ascii_case(&claims.tid);
                if self.organization.as_ref().is_some_and(of) {
                    return Err(Refused::Account(
                        "This server takes the accounts of one organization at Microsoft, and yours is in another.",
                    ));
                }
                if claims.tid == PERSONAL_ACCOUNTS && !self.personal_accounts {
                    return Err(Refused::Account(
                        "This server takes no personal Microsoft account. Sign in with one from work or school, or \
                         with Google where that is offered.",
                    ));
                }
                format!("{}/{}", claims.tid, claims.oid)
            }
        };
        // An organization at Microsoft can write any address into `email`. The name its member signs in with is under a
        // domain that Microsoft had it prove, so that one is shown where there is one.
        let (first, second) = match self.kind {
            Kind::Google => (&claims.email, &claims.preferred_username),
            Kind::Microsoft => (&claims.preferred_username, &claims.email),
        };
        let address = if first.is_empty() { second } else { first };
        Ok(Identity::new(self.kind.name(), &key, &claims.name, address))
    }

    fn google_key(&self, claims: &Claims) -> Option<String> {
        let host = self.origin.split_once("://").map_or("", |(_, host)| host);
        let theirs = claims.iss == self.origin || claims.iss == host;
        (theirs && !claims.sub.is_empty()).then(|| claims.sub.clone())
    }
}

/// Whether what was read of a provider that long ago does for a token signed with the key `kid`. A provider changes its
/// keys, so one that is not among them has them read again.
fn still_holds(keys: &[Key], age: Duration, kid: Option<&str>) -> bool {
    let has_key = kid.is_none_or(|kid| keys.iter().any(|key| key.kid == kid));
    age < READ_AGAIN_AFTER || has_key && age < KNOWN_FOR
}

#[cfg(test)]
mod tests {
    use ring::rand::SystemRandom;
    use ring::rsa::PublicKeyComponents;
    use ring::signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair};
    use serde_json::{Value, json};

    use super::*;

    const NOW: Timestamp = Timestamp(1_800_000_000_000_000_000);
    const TENANT: &str = "11111111-1111-1111-1111-111111111111";

    fn key(of: &str) -> RsaKeyPair {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testdata/app")
            .join(of);
        RsaKeyPair::from_pkcs8(&std::fs::read(path).unwrap()).unwrap()
    }

    fn published(of: &RsaKeyPair, issuer: &str) -> Vec<Key> {
        let public = PublicKeyComponents::<Vec<u8>>::from(of.public_key());
        vec![Key {
            kid: "k1".into(),
            kty: "RSA".into(),
            n: URL_SAFE_NO_PAD.encode(public.n),
            e: URL_SAFE_NO_PAD.encode(public.e),
            issuer: issuer.into(),
        }]
    }

    fn token(of: &RsaKeyPair, header: &Value, claims: &Value) -> String {
        let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let signed = format!("{}.{}", part(header), part(claims));
        let mut signature = vec![0; of.public_key().modulus_len()];
        of.sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            signed.as_bytes(),
            &mut signature,
        )
        .unwrap();
        format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature))
    }

    fn provider(kind: Kind, organization: Option<&str>, personal: bool) -> Provider {
        let organization = organization.map(str::to_owned);
        Provider::new(
            kind,
            "us".into(),
            Secret::of("s"),
            None,
            organization,
            personal,
            None,
        )
    }

    fn with(claims: &Value, member: &str, value: Value) -> Value {
        let mut claims = claims.clone();
        claims[member] = value;
        claims
    }

    fn googles() -> Value {
        json!({"iss": "https://accounts.google.com", "aud": "us", "exp": 1_800_000_100, "nonce": "n", "sub": "1",
               "name": "Dana Li", "email": "dana@example.com"})
    }

    #[test]
    fn a_key_that_was_not_published_before_has_the_keys_read_again() {
        let keys = published(&key("signing-key.der"), "");
        for (seconds, kid, holds) in [
            (59, Some("k2"), true),
            (60, Some("k2"), false),
            (60, Some("k1"), true),
            (60, None, true),
            (12 * 60 * 60 - 1, Some("k1"), true),
            (12 * 60 * 60, Some("k1"), false),
            (12 * 60 * 60, None, false),
        ] {
            let age = Duration::from_secs(seconds);
            assert_eq!(still_holds(&keys, age, kid), holds, "{seconds} s, {kid:?}");
        }
    }

    #[test]
    fn a_microsoft_account_is_shown_by_the_name_it_signs_in_with() {
        let theirs = key("signing-key.der");
        let microsoft = provider(Kind::Microsoft, None, false);
        let keys = published(&theirs, "https://login.microsoftonline.com/{tenantid}/v2.0");
        let header = json!({"alg": "RS256", "kid": "k1"});
        let mut claims = microsofts("11111111-1111-1111-1111-111111111111");
        claims["email"] = json!("somebody.else@example.org");
        let shown = |claims: &Value| {
            let token = token(&theirs, &header, claims);
            microsoft.read(&keys, &token, "n", NOW).unwrap().address
        };
        assert_eq!(shown(&claims), "dana@example.com");
        claims["preferred_username"] = json!("");
        assert_eq!(shown(&claims), "somebody.else@example.org");
    }

    fn microsofts(tenant: &str) -> Value {
        json!({"iss": format!("https://login.microsoftonline.com/{tenant}/v2.0"), "aud": "us", "exp": 1_800_000_100,
               "nonce": "n", "sub": "pairwise", "tid": tenant, "oid": "o", "preferred_username": "dana@example.com"})
    }

    #[test]
    fn a_token_is_whose_it_says_only_when_all_of_it_holds() {
        let (theirs, other) = (key("signing-key.der"), key("another-key.der"));
        let (google, keys) = (provider(Kind::Google, None, false), published(&theirs, ""));
        let header = json!({"alg": "RS256", "kid": "k1"});
        let read =
            |header: &Value, claims: &Value| google.read(&keys, &token(&theirs, header, claims), "n", NOW);
        let dana = Identity::new("google", "1", "Dana Li", "dana@example.com");
        assert_eq!(read(&header, &googles()).unwrap(), dana);
        assert_eq!(
            read(&header, &with(&googles(), "iss", json!("accounts.google.com"))).unwrap(),
            dana
        );
        assert!(
            read(&header, &with(&googles(), "exp", json!(1_799_999_881))).is_ok(),
            "the clocks are apart"
        );
        let wrong = [
            (
                header.clone(),
                with(&googles(), "aud", json!("somebody else")),
                "for somebody else",
            ),
            (
                header.clone(),
                with(&googles(), "aud", json!(["us", "them"])),
                "needs",
            ),
            (
                header.clone(),
                with(&googles(), "nonce", json!("m")),
                "another sign-in",
            ),
            (
                header.clone(),
                with(&googles(), "nonce", json!("")),
                "another sign-in",
            ),
            (
                header.clone(),
                with(&googles(), "exp", json!(1_799_999_880)),
                "has ended",
            ),
            (
                header.clone(),
                with(&googles(), "iss", json!("https://accounts.google.com.example")),
                "not Google's",
            ),
            (header.clone(), with(&googles(), "sub", json!("")), "not Google's"),
            (json!({"alg": "none", "kid": "k1"}), googles(), "RS256"),
            (json!({"alg": "HS256", "kid": "k1"}), googles(), "RS256"),
            (json!({"alg": "RS256", "kid": "k2"}), googles(), "not publish"),
        ];
        for (header, claims, why) in wrong {
            match read(&header, &claims) {
                Err(Refused::Failed(said)) => assert!(said.contains(why), "{claims}: {said}"),
                other => panic!("{claims}: {other:?}"),
            }
        }
        // Signed by somebody else, and changed after it was signed.
        let forged = token(&other, &header, &googles());
        assert!(google.read(&keys, &forged, "n", NOW).is_err());
        let good = token(&theirs, &header, &googles());
        let bad = token(&theirs, &header, &with(&googles(), "sub", json!("2")));
        let (head, rest) = good.split_once('.').unwrap();
        let (_, signature) = rest.split_once('.').unwrap();
        let claims = bad.split('.').nth(1).unwrap();
        assert!(
            google
                .read(&keys, &format!("{head}.{claims}.{signature}"), "n", NOW)
                .is_err()
        );
        for not_one in ["", "a.b", "a.b.c", "a.b.c.d"] {
            assert!(google.read(&keys, not_one, "n", NOW).is_err(), "{not_one}");
        }
    }

    #[test]
    fn a_microsoft_account_is_its_organization_and_its_id_there() {
        let theirs = key("signing-key.der");
        let any = published(&theirs, "https://login.microsoftonline.com/{tenantid}/v2.0");
        let header = json!({"alg": "RS256", "kid": "k1"});
        let read = |provider: &Provider, keys: &[Key], claims: &Value| {
            provider.read(keys, &token(&theirs, &header, claims), "n", NOW)
        };
        let microsoft = provider(Kind::Microsoft, None, false);
        let dana = Identity::new("microsoft", &format!("{TENANT}/o"), "", "dana@example.com");
        assert_eq!(read(&microsoft, &any, &microsofts(TENANT)).unwrap(), dana);
        // The key that is a client's own is none.
        assert_eq!(
            read(&microsoft, &any, &with(&microsofts(TENANT), "sub", json!("x"))).unwrap(),
            dana
        );
        let elsewhere = "22222222-2222-2222-2222-222222222222";
        for (keys, claims) in [
            (&any, with(&microsofts(TENANT), "tid", json!(elsewhere))),
            (&any, with(&microsofts(TENANT), "tid", json!(""))),
            (&any, with(&microsofts(TENANT), "oid", json!(""))),
            // A key that signs for one organization signs for no other.
            (
                &published(
                    &theirs,
                    &format!("https://login.microsoftonline.com/{elsewhere}/v2.0"),
                ),
                microsofts(TENANT),
            ),
            (&published(&theirs, ""), microsofts(TENANT)),
        ] {
            assert!(
                matches!(read(&microsoft, keys, &claims), Err(Refused::Failed(why)) if why.contains("Microsoft's")),
                "{claims}"
            );
        }
        let one = provider(Kind::Microsoft, Some(TENANT), false);
        assert!(read(&one, &any, &microsofts(TENANT)).is_ok());
        assert!(matches!(
            read(&one, &any, &microsofts(elsewhere)),
            Err(Refused::Account(_))
        ));
        let personal = microsofts(PERSONAL_ACCOUNTS);
        assert!(matches!(
            read(&microsoft, &any, &personal),
            Err(Refused::Account(_))
        ));
        assert!(read(&provider(Kind::Microsoft, None, true), &any, &personal).is_ok());
    }

    #[test]
    fn each_provider_is_read_where_its_accounts_are() {
        let of = |kind, organization, personal| provider(kind, organization, personal).discovery();
        assert_eq!(
            of(Kind::Google, None, false),
            "https://accounts.google.com/.well-known/openid-configuration"
        );
        for (organization, personal, at) in [
            (None, false, "organizations"),
            (None, true, "common"),
            (Some(TENANT), false, TENANT),
        ] {
            assert_eq!(
                of(Kind::Microsoft, organization, personal),
                format!("https://login.microsoftonline.com/{at}/v2.0/.well-known/openid-configuration")
            );
        }
    }

    #[test]
    fn a_challenge_is_the_one_of_the_standards_example() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(form(&[("a", "b c"), ("d", "é/&")]), "a=b%20c&d=%C3%A9%2F%26");
        assert_eq!(error_name("invalid_client"), "invalid_client");
        assert_eq!(error_name("dana@example.com"), "an error it does not name");
    }
}
