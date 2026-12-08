//! Outgoing mail (slice 13.4; docs/02 §9.51): the email digest is the
//! first. Plain text only, from the configured mailbox, over SMTP
//! ([`smtp`]; Mailpit in dev). The [`Mailer`] port lets tests keep what
//! would have gone ([`FakeMailer`]).
//!
//! Every mail carries a signed one-click unsubscribe link ([`Links`],
//! served by [`unsubscribe`]): an HMAC-SHA256 of the person's id with the
//! configured link key, so nobody can turn off someone else's mail and
//! nothing is stored per link.

pub mod smtp;
pub mod unsubscribe;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
#[cfg(test)]
use std::sync::{Mutex, PoisonError};

use ring::hmac;
use uuid::Uuid;

/// One mail to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    /// The address (verified at the identity server; never logged).
    pub to: String,
    pub subject: String,
    /// Plain text.
    pub text: String,
    /// The one-click unsubscribe link (`List-Unsubscribe`, RFC 8058).
    pub unsubscribe: Option<String>,
    /// A fixed left part for the `Message-ID` (`<id@from's domain>`), so
    /// the same mail sent again (a job retried after a crash) is the same
    /// message, which mailboxes show once. `None`: a new one each time.
    pub message_id: Option<String>,
}

pub type SendFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// Sends mail. `Err`: not sent (worth trying again).
pub trait Mailer: Send + Sync + 'static {
    fn send<'a>(&'a self, mail: &'a Outgoing) -> SendFuture<'a>;
}

/// What tests send: kept, never delivered.
#[cfg(test)]
#[derive(Default)]
pub struct FakeMailer {
    sent: Mutex<Vec<Outgoing>>,
    down: Mutex<bool>,
}

#[cfg(test)]
impl FakeMailer {
    /// Everything sent so far.
    #[must_use]
    pub fn sent(&self) -> Vec<Outgoing> {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Makes every send fail (the relay is down).
    pub fn set_down(&self, down: bool) {
        *self.down.lock().unwrap_or_else(PoisonError::into_inner) = down;
    }
}

#[cfg(test)]
impl Mailer for FakeMailer {
    fn send<'a>(&'a self, mail: &'a Outgoing) -> SendFuture<'a> {
        Box::pin(async move {
            if *self.down.lock().unwrap_or_else(PoisonError::into_inner) {
                return Err("the fake relay is down".to_owned());
            }
            self.sent
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(mail.clone());
            Ok(())
        })
    }
}

/// What the MAC covers before the person's id: one purpose per key use.
const UNSUBSCRIBE_PURPOSE: &[u8] = b"kizuna.mail.unsubscribe.digest.v1";

/// Signed links in mail.
#[derive(Clone)]
pub struct Links {
    /// The server's public address, without a trailing `/`.
    public_url: String,
    key: hmac::Key,
}

impl Links {
    #[must_use]
    pub fn new(public_url: &str, key: &[u8]) -> Self {
        Self {
            public_url: public_url.trim_end_matches('/').to_owned(),
            key: hmac::Key::new(hmac::HMAC_SHA256, key),
        }
    }

    fn signed(&self, principal: Uuid) -> hmac::Tag {
        let mut data = UNSUBSCRIBE_PURPOSE.to_vec();
        data.extend_from_slice(principal.as_bytes());
        hmac::sign(&self.key, &data)
    }

    /// `principal`'s unsubscribe token: their id and its MAC, in hex.
    #[must_use]
    pub fn token(&self, principal: Uuid) -> String {
        let mut raw = principal.as_bytes().to_vec();
        raw.extend_from_slice(self.signed(principal).as_ref());
        hex(&raw)
    }

    /// `principal`'s unsubscribe link.
    #[must_use]
    pub fn unsubscribe_url(&self, principal: Uuid) -> String {
        format!(
            "{}{}?t={}",
            self.public_url,
            kizuna_contract_readstate::UNSUBSCRIBE_PATH,
            self.token(principal)
        )
    }

    /// Whose token `token` is, if it is one this key signed.
    #[must_use]
    pub fn verify(&self, token: &str) -> Option<Uuid> {
        let raw = unhex(token)?;
        if raw.len() != 16 + 32 {
            return None;
        }
        let (id, tag) = raw.split_at(16);
        let principal = Uuid::from_slice(id).ok()?;
        let mut data = UNSUBSCRIBE_PURPOSE.to_vec();
        data.extend_from_slice(id);
        hmac::verify(&self.key, &data, tag).ok()?;
        Some(principal)
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 0xf)]));
    }
    out
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || text.len() > 256 {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    text.as_bytes()
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect()
}

/// Mail as the server sends it: the mailer and the links.
#[derive(Clone)]
pub struct Mail {
    pub mailer: Arc<dyn Mailer>,
    pub links: Links,
}

impl Mail {
    /// From `[mail]`; `None` when no relay is configured (nothing is sent).
    ///
    /// # Errors
    /// The relay's TLS settings can't be made.
    pub fn from_config(config: &kizuna_config::MailConfig) -> anyhow::Result<Option<Self>> {
        let Some(smtp) = &config.smtp else {
            return Ok(None);
        };
        Ok(Some(Self {
            mailer: Arc::new(smtp::Smtp::new(smtp)?),
            links: Links::new(&smtp.public_url, smtp.link_key.expose().as_bytes()),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsubscribe_links_are_signed_for_one_person() {
        let links = Links::new("https://kizuna.example.org/", &[7; 32]);
        let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
        let token = links.token(ada);
        assert_eq!(token.len(), 96);
        assert_eq!(links.verify(&token), Some(ada));
        assert!(
            links
                .unsubscribe_url(ada)
                .starts_with("https://kizuna.example.org/v1/email/unsubscribe?t=")
        );
        // Another person's id with Ada's MAC, a changed MAC, another key,
        // junk: refused.
        let forged = format!("{}{}", hex(bo.as_bytes()), &token[32..]);
        assert_eq!(links.verify(&forged), None);
        let mut flipped = token.clone().into_bytes();
        flipped[95] = if flipped[95] == b'0' { b'1' } else { b'0' };
        assert_eq!(links.verify(&String::from_utf8(flipped).unwrap()), None);
        assert_eq!(Links::new("https://x", &[8; 32]).verify(&token), None);
        for junk in ["", "zz", &token[..94], &token.to_uppercase()] {
            assert_eq!(links.verify(junk), None, "{junk}");
        }
        assert_eq!(unhex(&hex(&[0, 1, 254, 255])).unwrap(), [0, 1, 254, 255]);
    }
}
