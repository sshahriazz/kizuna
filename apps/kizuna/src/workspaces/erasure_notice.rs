//! The email that tells a person their account was deleted (follow-up to
//! slice 14.2; docs/02 §9.53), sent through the 13.4 mail path.
//!
//! Their address lives at the identity server, and the erasure's first
//! step deletes their account there; so the job asks for it before that
//! step ([`Workspaces::erasure_notice_to`]) and holds it in memory only,
//! for the one attempt: kizuna never stores it. The mail goes once the
//! erasure is done ([`Workspaces::send_erasure_notice`]), and what became
//! of it is part of the evidence (`notice`): `sent`, `no_mail` (no relay
//! configured), `no_address` (none verified, no identity server to ask,
//! or the account already gone on a retry after the first step),
//! `unreachable` (the identity server didn't answer) or `failed` (the
//! relay refused it). A notice that didn't go never holds the erasure up.

use kizuna_contract_compliance::GRACE_DAYS;
use uuid::Uuid;

use super::Workspaces;
use crate::mail::Outgoing;

/// Where the notice goes, as asked before the account is deleted.
pub(super) enum NoticeTo {
    /// Their verified address (never logged).
    Address(String),
    /// Nothing to send: the evidence's word for why.
    Not(&'static str),
}

/// The notice's subject and plain text. No link to unsubscribe: it is
/// the last mail, and the account it would turn off is gone.
pub(super) fn compose() -> (String, String) {
    (
        "Your Kizuna account was deleted".to_owned(),
        format!(
            "Hello,\n\n\
         Your Kizuna account was deleted, as you asked {GRACE_DAYS} days ago.\n\n\
         Your profile, sign-in, files, drafts and settings are gone, and the \
         keys that protected what you wrote were destroyed: your messages \
         stay in their conversations as \"Deleted user\", and nobody can \
         read them any more. Copies in backups become unreadable the same \
         way and expire within 35 days.\n\n\
         This is the last email Kizuna sends you. If you didn't ask for \
         this, contact your Kizuna server's administrator.\n"
        ),
    )
}

impl Workspaces {
    /// Before the account is deleted: where `principal`'s notice will go.
    pub(super) async fn erasure_notice_to(&self, principal: Uuid) -> NoticeTo {
        if self.mail.is_none() {
            tracing::info!("no [mail] relay: an erased person gets no notice");
            return NoticeTo::Not("no_mail");
        }
        match self.identity.emails(&[principal]).await {
            Ok(Some(mut found)) => found
                .remove(&principal)
                .map_or(NoticeTo::Not("no_address"), NoticeTo::Address),
            Ok(None) => {
                tracing::warn!("no identity server to ask for addresses: erasure notice not sent");
                NoticeTo::Not("no_address")
            }
            Err(e) => {
                tracing::warn!(error = %e, "an erased person's address wasn't found: no notice");
                NoticeTo::Not("unreachable")
            }
        }
    }

    /// Once the erasure is done: sends the notice; what became of it.
    pub(super) async fn send_erasure_notice(&self, to: NoticeTo) -> &'static str {
        let (address, mail) = match (to, &self.mail) {
            (NoticeTo::Address(address), Some(mail)) => (address, mail),
            (NoticeTo::Not(why), _) => return why,
            (NoticeTo::Address(_), None) => return "no_mail",
        };
        let (subject, text) = compose();
        let outgoing = Outgoing {
            to: address,
            subject,
            text,
            unsubscribe: None,
            // A retry finds the account gone at the identity server: no
            // address, so no second notice to make the same.
            message_id: None,
        };
        match mail.mailer.send(&outgoing).await {
            Ok(()) => "sent",
            Err(e) => {
                tracing::warn!(error = %e, "an erased person's notice wasn't sent");
                "failed"
            }
        }
    }
}
