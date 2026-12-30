//! The calls with which Trello says that something on a board changed.
//!
//! A call is believed no further than that something changed, and where: the server asks Trello itself what is so. Its signature
//! is checked all the same, so that nobody else has the server ask. Trello lets a call fall that is not answered, and
//! forgets them all when a token is taken back, so nothing waits for one.

use std::collections::BTreeSet;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use brigade_connect::apart::apart;
use brigade_connect::trello::{asks, way};
use ring::hmac;

use super::Trello;
use super::calls::Trouble;

/// The path under the server's address at which it is called.
pub const PATH: &str = "/app/heard/trello";

/// The most of a call that is read: it has a card's texts in it, as they were and as they are.
pub const MOST_BYTES: usize = 512 << 10;

/// What a call said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub board: String,
    /// The card that something was done to, where it was one.
    pub card: Option<String>,
}

impl Trello {
    /// Whether the operator gave what tells Trello's calls from others.
    #[must_use]
    pub fn is_called(&self) -> bool {
        self.calls.setting().secret.is_some()
    }

    fn called_at(&self) -> String {
        format!("{}{PATH}", self.calls.setting().address)
    }

    /// Has Trello call when something on one of these boards changes, and on no other. Nothing without the operator's secret.
    ///
    /// # Errors
    /// What became of a question that was not answered. What was done until then stays.
    pub async fn is_called_for(&self, boards: &BTreeSet<String>) -> Result<(), Trouble> {
        if !self.is_called() {
            return Ok(());
        }
        let at = self.called_at();
        let mut wanted = boards.clone();
        for one in self
            .calls
            .webhooks()
            .await?
            .into_iter()
            .filter(|one| one.calls == at)
        {
            // Of two for one board one goes, and so does one that Trello has given up on.
            if !(one.is_active && wanted.remove(&one.board)) {
                self.calls.changes("DELETE", &asks::call_no_more(&one.id)).await?;
            }
        }
        let mut trouble = None;
        for board in wanted.iter().filter(|board| asks::is_id(board)) {
            // Trello calls the address once before it takes it. One board that it does not take keeps none of the others back.
            match self.calls.changes("POST", &asks::call(board, &at)).await {
                Ok(()) => {}
                Err(of_all) if of_all.is_of_all() => return Err(of_all),
                Err(of_one) => trouble = Some(of_one),
            }
        }
        trouble.map_or(Ok(()), Err)
    }

    /// What a call says that has Trello's signature; none for any other.
    #[must_use]
    pub fn heard(&self, body: &[u8], signature: &str) -> Option<Heard> {
        let secret = self.calls.setting().secret.as_ref()?;
        let signature = STANDARD.decode(signature).ok()?;
        // SHA-1 is what Trello signs with.
        let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret.reveal().as_bytes());
        let signed = [body, self.called_at().as_bytes()].concat();
        hmac::verify(&key, &signed, &signature).ok()?;
        let text = std::str::from_utf8(body).ok()?;
        let (board, card) = apart(|| way::called(text)).flatten()?;
        Some(Heard { board, card })
    }
}
