//! A person's unsent words in their data export (slice 14.1 follow-up;
//! docs/03 §12.3), opened for `unsent.json` beside the tables' rows:
//!
//! - **Drafts:** each conversation's stored updates (sealed by the app,
//!   [`draft_aad`]) opened and merged into one Loro document as the apps
//!   do; its text is the `body` text, a mention as "@name" / "#channel".
//! - **Scheduled:** every message they scheduled whose words are still
//!   kept (a sent or cancelled one's are not), with `rich` as messages.
//! - **Held:** every message of theirs automod held whose words are
//!   still kept (a rejected one's are not).
//!
//! What doesn't open is listed with `"text": null` (its key is gone, or
//! it isn't what it should be), never left out silently.

use std::collections::HashMap;

use kizuna_module_messaging::draft_aad;
use loro::{LoroDoc, LoroValue, TextDelta};
use serde_json::{Value, json};
use uuid::Uuid;

use super::export_rich;
use super::messages::CANT_READ_NOW;
use super::{Error, Workspaces, unavailable};
use crate::zip::rfc3339;

/// The draft documents' text (the apps' `kizuna-rich-text` layout).
const BODY: &str = "body";
/// The mark a mention carries: `kind \u{1f} id \u{1f} label`.
const MENTION: &str = "mention";
/// The character a mention stands on.
const OBJECT: char = '\u{FFFC}';
/// Drafts read: more conversations than anyone keeps drafts in.
const DRAFTS_MAX: i64 = 100_000;

/// "@Mei Chen" or "#design" for a mention mark's value.
fn mention_shown(value: &LoroValue) -> Option<String> {
    let LoroValue::String(s) = value else {
        return None;
    };
    let mut parts = s.splitn(3, '\u{1f}');
    let sigil = match parts.next()? {
        "user" => '@',
        "channel" => '#',
        _ => return None,
    };
    let _id = parts.next()?;
    Some(format!("{sigil}{}", parts.next()?))
}

/// A draft's text from its updates, in order; `None` if one isn't a Loro
/// update.
pub(super) fn draft_text(updates: &[Vec<u8>]) -> Option<String> {
    let doc = LoroDoc::new();
    for u in updates {
        doc.import(u).ok()?;
    }
    let mut out = String::new();
    for item in doc.get_text(BODY).to_delta() {
        let TextDelta::Insert { insert, attributes } = item else {
            continue;
        };
        let mention = attributes
            .as_ref()
            .and_then(|a| a.get(MENTION))
            .and_then(mention_shown);
        for c in insert.chars() {
            match (c, &mention) {
                (OBJECT, Some(m)) => out.push_str(m),
                (OBJECT, None) => {}
                (c, _) => out.push(c),
            }
        }
    }
    Some(out.trim_end_matches('\n').to_owned())
}

impl Workspaces {
    /// `principal`'s unsent words, opened: `{drafts, scheduled, held}`.
    pub(super) async fn unsent_words(&self, principal: Uuid) -> Result<Value, Error> {
        Ok(json!({
            "drafts": self.draft_words(principal).await?,
            "scheduled": self.scheduled_words(principal).await?,
            "held": self.held_words(principal).await?,
        }))
    }

    async fn draft_words(&self, principal: Uuid) -> Result<Vec<Value>, Error> {
        let heads = self
            .messaging
            .draft_heads(principal, DRAFTS_MAX)
            .await
            .map_err(unavailable)?;
        let mut drafts = Vec::new();
        for head in heads.into_iter().filter(|h| h.updates > 0) {
            let Some((_, rows)) = self
                .messaging
                .draft(principal, head.channel, 0)
                .await
                .map_err(unavailable)?
            else {
                continue;
            };
            drafts.push((head, rows));
        }
        let mut ids: Vec<Uuid> = drafts
            .iter()
            .flat_map(|(_, rows)| rows.iter().map(|r| r.key_id))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let keys = if ids.is_empty() {
            HashMap::new()
        } else {
            let vault = self
                .keys
                .as_ref()
                .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
            vault.load(&ids).await.map_err(|e| match e {
                kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
                other => unavailable(other),
            })?
        };
        Ok(drafts
            .into_iter()
            .map(|(head, rows)| {
                let opened: Option<Vec<Vec<u8>>> = rows
                    .iter()
                    .map(|r| {
                        let aad = draft_aad(principal, head.channel, r.key_id);
                        keys.get(&r.key_id)?
                            .open(&r.update_ct, &r.update_nonce, &aad)
                            .ok()
                    })
                    .collect();
                let text = opened.as_deref().and_then(draft_text);
                if text.is_none() {
                    tracing::warn!("a draft didn't open for an export");
                }
                json!({
                    "channel_id": head.channel.to_string(),
                    "workspace_id": head.workspace.map(|w| w.to_string()),
                    "updated_at": rfc3339(head.updated_at_ms),
                    "text": text,
                })
            })
            .collect())
    }

    async fn scheduled_words(&self, principal: Uuid) -> Result<Vec<Value>, Error> {
        let all = self
            .messaging
            .scheduled_by(principal)
            .await
            .map_err(unavailable)?;
        let mut out = Vec::new();
        for s in all.iter().filter(|s| !s.body_ct.is_empty()) {
            let body = self.open_scheduled(s).await?;
            out.push(json!({
                "id": s.id.to_string(),
                "channel_id": s.channel.to_string(),
                "send_at": rfc3339(s.send_at_ms),
                "text": body.as_ref().map(|b| &b.text),
                "rich": body.as_ref().and_then(|b| b.rich.as_ref()).map(export_rich::rich),
            }));
        }
        Ok(out)
    }

    async fn held_words(&self, principal: Uuid) -> Result<Vec<Value>, Error> {
        let rows = self
            .access
            .store()
            .held_by(principal)
            .await
            .map_err(unavailable)?;
        let kept: Vec<_> = rows.into_iter().filter(|r| !r.body_ct.is_empty()).collect();
        let opened = self.opened_held(&kept).await?;
        Ok(kept
            .iter()
            .zip(opened)
            .map(|(r, m)| {
                json!({
                    "id": r.id.to_string(),
                    "channel_id": r.channel.to_string(),
                    "status": r.status,
                    "text": m.body.as_ref().map(|b| &b.text),
                    "rich": m.body.as_ref().and_then(|b| b.rich.as_ref()).map(export_rich::rich),
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use kizuna_rich_text::{Document, Marks, Mention};

    use super::*;

    #[test]
    fn a_draft_reads_as_its_apps_wrote_it() {
        // Two devices' updates to one draft, as the apps store them.
        let mut a = Document::new();
        a.insert_text(0, "hi ", &Marks::default());
        a.insert_mention(3, &Mention::user("u1", "Mei Chen"));
        a.commit();
        let first = a.export().unwrap();
        let mut b = Document::import(&first).unwrap();
        let end = b.text().len() - 1;
        b.insert_text(end, " and ", &Marks::default());
        b.insert_mention(b.text().len() - 1, &Mention::channel("c1", "design"));
        b.commit();
        let second = b.export().unwrap();
        assert_eq!(
            draft_text(&[first, second]).as_deref(),
            Some("hi @Mei Chen and #design")
        );
        assert_eq!(draft_text(&[]).as_deref(), Some(""));
        assert_eq!(draft_text(&[b"loro:hi".to_vec()]), None);
    }
}
