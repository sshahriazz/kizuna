//! A person's own content in their data export (slice 14.1; docs/03
//! §12.3): what they wrote, opened, one JSON line per message in
//! `messages/{workspace}/{channel}.jsonl` (`dms` for direct messages)
//! with its earlier words (edits), and the files they uploaded in
//! `files/`, their bytes opened as they stream into the archive (a file
//! is never held whole).

use std::collections::HashMap;
use std::io::ErrorKind;

use futures_util::{StreamExt as _, TryStreamExt as _};
use kizuna_contract_messaging as contract;
use kizuna_module_media::pieces::Pieces;
use kizuna_module_messaging::{Kind, body_aad};
use prost::Message as _;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::export_rich;
use super::export_store::Archive;
use super::messages::CANT_READ_NOW;
use super::{Error, Workspaces, unavailable};
use crate::zip::rfc3339;

/// Messages read (and opened) at a time.
const PAGE: i64 = 500;
/// Files read at a time.
const FILES_AT_ONCE: usize = 100;

fn id_of(bytes: &[u8]) -> String {
    Uuid::from_slice(bytes)
        .map(|u| u.to_string())
        .unwrap_or_default()
}

/// A file's name in the archive: its id, then its name made safe (no
/// folders, no control characters, not hidden, at most 100 characters).
pub(super) fn archive_name(id: Uuid, name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .take(100)
        .collect();
    let safe = safe.trim_start_matches('.').trim();
    if safe.is_empty() {
        format!("files/{id}")
    } else {
        format!("files/{id}-{safe}")
    }
}

/// One message as its JSON line.
fn line(m: &contract::ChatMessage, revisions: Vec<Value>) -> Value {
    let kind = match m.kind() {
        contract::MessageKind::Reply => "reply",
        contract::MessageKind::System => "system",
        _ => "message",
    };
    let mut out = json!({
        "id": id_of(&m.id),
        "seq": m.seq,
        "kind": kind,
        "sent_at": rfc3339(m.created_at_ms),
    });
    let o = out.as_object_mut().expect("an object");
    let mut put = |k: &str, v: Value| {
        o.insert(k.to_owned(), v);
    };
    if m.edited_at_ms > 0 {
        put("edited_at", json!(rfc3339(m.edited_at_ms)));
    }
    if !m.reply_to_id.is_empty() {
        put("reply_to", json!(id_of(&m.reply_to_id)));
    }
    if !m.thread_id.is_empty() {
        put("thread", json!(id_of(&m.thread_id)));
    }
    if m.deleted {
        put("deleted", json!(true));
    } else if m.unreadable {
        put("unreadable", json!(true));
    }
    if let Some(body) = &m.body {
        put("text", json!(body.text));
        if let Some(r) = &body.rich {
            put("rich", export_rich::rich(r));
        }
    }
    if let Some(e) = &m.system {
        put("event", export_rich::event(e));
    }
    if !m.attachments.is_empty() {
        let files: Vec<Value> = m
            .attachments
            .iter()
            .map(|a| json!({ "id": id_of(&a.id), "name": a.filename }))
            .collect();
        put("files", Value::Array(files));
    }
    if !revisions.is_empty() {
        put("earlier_versions", Value::Array(revisions));
    }
    out
}

impl Workspaces {
    /// `principal`'s messages in `channel`, as JSON lines, oldest first.
    async fn channel_lines(&self, channel: Uuid, principal: Uuid) -> Result<Vec<u8>, Error> {
        let vault = self
            .keys
            .as_ref()
            .ok_or_else(|| Error::Down(CANT_READ_NOW, "no [openbao] transit_key".into()))?;
        let mut out = Vec::new();
        let mut after = 0;
        loop {
            let page = self
                .messaging
                .authored_page(channel, principal, after, PAGE)
                .await
                .map_err(unavailable)?;
            let Some(last) = page.last() else { break };
            after = last.seq;
            let full = page.len() as i64 == PAGE;
            let edited: Vec<Uuid> = page
                .iter()
                .filter(|m| m.edited_at_ms.is_some())
                .map(|m| m.id)
                .collect();
            let kinds: HashMap<Uuid, Kind> = page.iter().map(|m| (m.id, m.kind)).collect();
            let revisions = if edited.is_empty() {
                Vec::new()
            } else {
                self.messaging
                    .revisions_of(channel, &edited)
                    .await
                    .map_err(unavailable)?
            };
            let mut ids: Vec<Uuid> = revisions.iter().map(|(_, r)| r.key_id).collect();
            ids.sort_unstable();
            ids.dedup();
            let keys = vault.load(&ids).await.map_err(|e| match e {
                kizuna_module_crypto::Error::Kek(why) => Error::Down(CANT_READ_NOW, why),
                other => unavailable(other),
            })?;
            let mut earlier: HashMap<Uuid, Vec<Value>> = HashMap::new();
            for (message, r) in revisions {
                let kind = kinds.get(&message).copied().unwrap_or(Kind::Default);
                let aad = body_aad(channel, message, principal, kind, r.key_id);
                let body = keys
                    .get(&r.key_id)
                    .and_then(|k| k.open(&r.body_ct, &r.body_nonce, &aad).ok())
                    .and_then(|plain| contract::Body::decode(plain.as_slice()).ok());
                let mut version = json!({
                    "revision": r.revision,
                    "replaced_at": rfc3339(r.replaced_at_ms),
                    "text": body.as_ref().map(|b| &b.text),
                });
                if let Some(r) = body.as_ref().and_then(|b| b.rich.as_ref()) {
                    version["rich"] = export_rich::rich(r);
                }
                earlier.entry(message).or_default().push(version);
            }
            for m in self.open_all(page).await? {
                let id = Uuid::from_slice(&m.id).unwrap_or_default();
                let v = line(&m, earlier.remove(&id).unwrap_or_default());
                serde_json::to_writer(&mut out, &v).map_err(unavailable)?;
                out.push(b'\n');
            }
            if !full {
                break;
            }
        }
        Ok(out)
    }

    /// Writes what `principal` wrote into `archive`, a file per channel.
    pub(super) async fn write_messages(
        &self,
        archive: &mut Archive,
        principal: Uuid,
    ) -> Result<(), Error> {
        let mut channels = self
            .messaging
            .authored_channels(principal)
            .await
            .map_err(unavailable)?;
        channels.sort_unstable();
        let places = self
            .conversation
            .places(&channels)
            .await
            .map_err(unavailable)?;
        for channel in channels {
            let folder = places
                .get(&channel)
                .and_then(|l| l.place.workspace())
                .map_or_else(|| "dms".to_owned(), |w| w.to_string());
            let lines = self.channel_lines(channel, principal).await?;
            archive
                .whole(&format!("messages/{folder}/{channel}.jsonl"), &lines)
                .await
                .map_err(unavailable)?;
        }
        Ok(())
    }

    /// Writes the files `principal` uploaded into `archive`, opened as they
    /// stream: their names (by id) for `files.json`. A file that doesn't
    /// open (altered or damaged: reading it again won't help) is left out
    /// and listed as `unreadable`, so it can't fail every retry of the
    /// export; object storage failing fails the export (tried again).
    pub(super) async fn write_files(
        &self,
        archive: &mut Archive,
        principal: Uuid,
    ) -> Result<Map<String, Value>, Error> {
        let files = self
            .files
            .as_ref()
            .ok_or_else(|| Error::Down(CANT_READ_NOW, "no object storage".into()))?;
        let ids = self
            .media
            .uploaded_by(principal)
            .await
            .map_err(unavailable)?;
        let mut names = Map::new();
        for batch in ids.chunks(FILES_AT_ONCE) {
            let rows = self.media.get(batch).await.map_err(unavailable)?;
            let keys = self.file_keys(&rows).await?;
            for row in rows {
                let (Some(object), Some(key)) = (row.object_key.as_ref(), keys.get(&row.key_id))
                else {
                    continue;
                };
                let name = super::files::shown(&row, Some(key)).filename;
                let path = archive_name(row.id, &name);
                let size = u64::try_from(row.size_bytes).unwrap_or(0);
                let body = || async move {
                    let frames = files.blobs.read(object).await.map_err(unavailable)?;
                    Ok::<_, Error>(
                        super::transfer::opened(frames, Pieces::frames(size), key.clone(), row.id)
                            .boxed(),
                    )
                };
                // Small files are read once, whole; a larger one is read
                // through first, so a broken one never starts its entry.
                let whole = if size <= WHOLE_MAX {
                    let read = body()
                        .await?
                        .try_fold(Vec::new(), |mut all, b| async move {
                            all.extend_from_slice(&b);
                            Ok(all)
                        })
                        .await;
                    match read {
                        Ok(bytes) => Some(bytes),
                        Err(e) if e.kind() == ErrorKind::InvalidData => {
                            names.insert(row.id.to_string(), unreadable(&name));
                            continue;
                        }
                        Err(e) => return Err(unavailable(e)),
                    }
                } else {
                    let checked = body()
                        .await?
                        .try_for_each(|_| std::future::ready(Ok(())))
                        .await;
                    match checked {
                        Ok(()) => None,
                        Err(e) if e.kind() == ErrorKind::InvalidData => {
                            names.insert(row.id.to_string(), unreadable(&name));
                            continue;
                        }
                        Err(e) => return Err(unavailable(e)),
                    }
                };
                if let Some(bytes) = whole {
                    archive.whole(&path, &bytes).await.map_err(unavailable)?;
                } else {
                    let mut body = body().await?;
                    archive.begin(&path).await.map_err(unavailable)?;
                    while let Some(chunk) = body.next().await {
                        let chunk = chunk.map_err(unavailable)?;
                        archive.data(&chunk).await.map_err(unavailable)?;
                    }
                    archive.end(size).await.map_err(unavailable)?;
                }
                names.insert(row.id.to_string(), json!({ "name": name, "path": path }));
            }
        }
        Ok(names)
    }
}

/// Files up to this size are read once, whole, into memory.
const WHOLE_MAX: u64 = 8 * 1024 * 1024;

/// A file left out because it doesn't open, in `files.json`.
fn unreadable(name: &str) -> Value {
    json!({ "name": name, "unreadable": true })
}

/// The ids of the files left out (`files.json`'s `names`), for the
/// manifest.
pub(super) fn unreadable_ids(names: &Map<String, Value>) -> Vec<String> {
    names
        .iter()
        .filter(|(_, v)| v["unreadable"] == true)
        .map(|(id, _)| id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_stay_in_their_folder() {
        let id = Uuid::nil();
        assert_eq!(
            archive_name(id, "../../etc/passwd"),
            format!("files/{id}-_.._etc_passwd")
        );
        assert_eq!(archive_name(id, ".hidden"), format!("files/{id}-hidden"));
        assert_eq!(
            archive_name(id, "a\u{0}b.txt"),
            format!("files/{id}-a_b.txt")
        );
        assert_eq!(archive_name(id, ""), format!("files/{id}"));
        assert_eq!(archive_name(id, "写真.png"), format!("files/{id}-写真.png"));
    }
}
