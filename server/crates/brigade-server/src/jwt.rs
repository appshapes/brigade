//! A token somebody signed, checked against the keys they publish (RFC 7519, with RS256).
//!
//! Two things in the server stand on it: whose account a person signs in with ([`crate::app`]), and whether a request
//! is Microsoft's ([`crate::gateway::msteams`]). What a token has to say beyond its signature is each one's own.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// How long what somebody publishes about themselves is taken for what it is.
const KNOWN_FOR: Duration = Duration::from_secs(12 * 60 * 60);

/// How soon it is read again at the earliest for a key that is not among those they published.
pub const READ_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// The keys somebody publishes.
#[derive(Deserialize)]
pub struct Keys {
    /// Each of them.
    pub keys: Vec<Key>,
}

/// One key that somebody signs with.
#[derive(Clone, Deserialize)]
pub struct Key {
    /// Its name.
    #[serde(default)]
    pub kid: String,
    /// Its kind.
    #[serde(default)]
    pub kty: String,
    /// Its modulus.
    #[serde(default)]
    pub n: String,
    /// Its exponent.
    #[serde(default)]
    pub e: String,
    /// Microsoft's alone, for people who sign in: whose tokens the key signs.
    #[serde(default)]
    pub issuer: String,
    /// Microsoft's alone, for its bot service: the channels whose requests the key signs.
    #[serde(default)]
    pub endorsements: Vec<String>,
}

#[derive(Deserialize)]
struct Header {
    alg: String,
    #[serde(default)]
    kid: String,
}

/// One part of a token.
pub fn part<T: DeserializeOwned>(text: &str) -> Option<T> {
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(text).ok()?).ok()
}

/// The name of the key a token says it is signed with; empty when it does not say.
pub fn kid(token: &str) -> String {
    let header = token.split('.').next().and_then(part::<Header>);
    header.map(|header| header.kid).unwrap_or_default()
}

/// The key of `keys` that signed a token, and the part of it that holds what it says.
///
/// # Errors
/// What is wrong with the token, as the end of a sentence about it.
pub fn signed<'k, 't>(keys: &'k [Key], token: &'t str) -> Result<(&'k Key, &'t str), &'static str> {
    const UNREAD: &str = "does not read";
    let parts: Vec<&str> = token.split('.').collect();
    let [header, claims, signature] = parts[..] else {
        return Err(UNREAD);
    };
    let text = &token[..header.len() + 1 + claims.len()];
    let header: Header = part(header).ok_or(UNREAD)?;
    // The one algorithm they all sign with. A token does not choose how it is checked.
    if header.alg != "RS256" {
        return Err("is not signed with RS256");
    }
    let key = keys
        .iter()
        .find(|key| key.kid == header.kid && key.kty == "RSA")
        .ok_or("is signed with a key it does not publish")?;
    let decoded = |text: &str| URL_SAFE_NO_PAD.decode(text).map_err(|_| UNREAD);
    let (modulus, exponent, signature) = (decoded(&key.n)?, decoded(&key.e)?, decoded(signature)?);
    RsaPublicKeyComponents {
        n: &modulus,
        e: &exponent,
    }
    .verify(&RSA_PKCS1_2048_8192_SHA256, text.as_bytes(), &signature)
    .map_err(|_| "has a signature that does not hold")?;
    Ok((key, claims))
}

/// Whether keys that were read that long ago do for a token signed with the key `kid`. Whoever signs changes their
/// keys, so one that is not among them has them read again.
pub fn still_holds(keys: &[Key], age: Duration, kid: Option<&str>) -> bool {
    let has_key = kid.is_none_or(|kid| keys.iter().any(|key| key.kid == kid));
    age < READ_AGAIN_AFTER || has_key && age < KNOWN_FOR
}

#[cfg(test)]
pub mod testing {
    use ring::rand::SystemRandom;
    use ring::rsa::PublicKeyComponents;
    use ring::signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair};
    use serde_json::Value;

    use super::*;

    /// A key of `testdata/app`, which signs for nobody.
    pub fn key(of: &str) -> RsaKeyPair {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testdata/app")
            .join(of);
        RsaKeyPair::from_pkcs8(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The key as whoever signs with it publishes it, under the name `k1`.
    pub fn published_key(of: &RsaKeyPair) -> Key {
        let public = PublicKeyComponents::<Vec<u8>>::from(of.public_key());
        Key {
            kid: "k1".into(),
            kty: "RSA".into(),
            n: URL_SAFE_NO_PAD.encode(public.n),
            e: URL_SAFE_NO_PAD.encode(public.e),
            issuer: String::new(),
            endorsements: Vec::new(),
        }
    }

    /// A token signed with the key.
    pub fn token(of: &RsaKeyPair, header: &Value, claims: &Value) -> String {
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
}
