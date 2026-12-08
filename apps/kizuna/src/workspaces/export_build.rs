//! What goes in a person's data export (slice 14.1; docs/03 §12.3): each
//! module's rows about them, in the package's files ([`FILES`]), their
//! messages and uploads (`export_content.rs`), and `manifest.json` last.
//!
//! Each module reports its own tables (`personal_data`: every column
//! but ciphertexts, nonces, hashes and object keys); what is sealed the
//! app opens here: the status text on the profile, message bodies and
//! their edits, file names and bytes. [`TABLES`] is the DSR map (docs/03
//! §12.2) as built: a test holds it to the doc.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::export_store::Archive;
use super::{Error, Workspaces, unavailable};

/// The package's JSON files and the tables in each (by `schema.table`).
pub(super) const FILES: [(&str, &[&str]); 11] = [
    (
        "account.json",
        &[
            "identity.principals",
            "identity.external_identities",
            "identity.devices",
            "identity.sessions",
        ],
    ),
    ("profile.json", &["identity.profiles"]),
    ("preferences.json", &["identity.user_preferences"]),
    (
        "memberships.json",
        &[
            "directory.members",
            "directory.workspaces",
            "directory.invites",
            "access.member_roles",
            "access.roles",
            "access.channel_access",
            "access.rules_agreements",
            "access.bans",
            "access.timeouts",
            "access.channel_mutes",
            "conversation.channel_members",
            "conversation.channels",
            "conversation.dm_pairs",
            "conversation.hidden_channels",
        ],
    ),
    ("reactions.json", &["messaging.reactions"]),
    ("saved.json", &["messaging.saved_items", "messaging.pins"]),
    (
        "unsent.json",
        &[
            "messaging.drafts",
            "messaging.draft_updates",
            "messaging.scheduled_messages",
            "access.held_messages",
        ],
    ),
    (
        "notifications_prefs.json",
        &["readstate.notification_prefs", "readstate.digests"],
    ),
    (
        "read_state.json",
        &["readstate.read_states", "readstate.notifications"],
    ),
    ("files.json", &["media.attachments"]),
    ("security_log.json", &["audit.events"]),
];

/// Tables whose rows go elsewhere in the package.
pub(super) const ELSEWHERE: [(&str, &str); 3] = [
    ("messaging.messages", "messages/{workspace}/{channel}.jsonl"),
    (
        "messaging.message_revisions",
        "messages/{workspace}/{channel}.jsonl",
    ),
    ("media.objects", "files/"),
];

/// Tables in the DSR map kizuna doesn't keep yet: `consents.json` is in
/// the package, empty.
pub(super) const NOT_KEPT_YET: [(&str, &str); 3] = [
    ("compliance.consents", "consents (slice 14.7)"),
    ("integration.agent_grants", "agent grants (slice 19)"),
    ("integration.approvals", "agent approvals (slice 19)"),
];

fn parsed(json: &str) -> Result<Map<String, Value>, Error> {
    match serde_json::from_str(json) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(unavailable("a module's personal data isn't a JSON object")),
    }
}

fn pretty(v: &Value) -> Result<Vec<u8>, Error> {
    serde_json::to_vec_pretty(v).map_err(unavailable)
}

impl Workspaces {
    /// Every module's rows about `principal`, by table.
    async fn rows_about(&self, principal: Uuid) -> Result<Map<String, Value>, Error> {
        let mut all = Map::new();
        let reports = [
            self.identity
                .store()
                .personal_data(principal)
                .await
                .map_err(unavailable)?,
            self.directory
                .personal_data(principal)
                .await
                .map_err(unavailable)?,
            self.access
                .store()
                .personal_data(principal)
                .await
                .map_err(unavailable)?,
            self.conversation
                .personal_data(principal)
                .await
                .map_err(unavailable)?,
            self.messaging
                .personal_data(principal)
                .await
                .map_err(unavailable)?,
            self.readstate
                .personal_data(principal)
                .await
                .map_err(unavailable)?,
            self.media
                .personal_data(principal)
                .await
                .map_err(unavailable)?,
            self.audit
                .personal_data(principal)
                .await
                .map_err(unavailable)?,
        ];
        for report in reports {
            all.extend(parsed(&report)?);
        }
        Ok(all)
    }

    /// The profile's sealed status text, opened (`None`: none set).
    async fn status_text(&self, principal: Uuid) -> Result<Option<Value>, Error> {
        let rows = self
            .identity
            .store()
            .profile_rows(&[principal])
            .await
            .map_err(unavailable)?;
        let profiles = self.with_statuses(rows).await;
        Ok(profiles.into_iter().next().and_then(|p| p.status).map(|s| {
            json!({
                "emoji": s.emoji,
                "text": s.text,
                "expires_at": (s.expires_at_ms > 0).then(|| crate::zip::rfc3339(s.expires_at_ms)),
            })
        }))
    }

    /// Writes the JSON files of `principal`'s export into `archive`, and
    /// `consents.json`. `names`: their files' names, opened, by id.
    pub(super) async fn write_documents(
        &self,
        archive: &mut Archive,
        principal: Uuid,
        names: &Map<String, Value>,
    ) -> Result<(), Error> {
        let mut rows = self.rows_about(principal).await?;
        for (file, tables) in FILES {
            let mut doc = Map::new();
            for table in tables {
                let found = rows.remove(*table).unwrap_or(Value::Array(Vec::new()));
                doc.insert((*table).to_owned(), found);
            }
            match file {
                "profile.json" => {
                    let status = self.status_text(principal).await?;
                    doc.insert("status".into(), status.unwrap_or(Value::Null));
                }
                "files.json" => {
                    doc.insert("names".into(), Value::Object(names.clone()));
                }
                "unsent.json" => {
                    doc.insert("words".into(), self.unsent_words(principal).await?);
                }
                _ => {}
            }
            archive
                .whole(file, &pretty(&Value::Object(doc))?)
                .await
                .map_err(unavailable)?;
        }
        let consents = json!({ "compliance.consents": [] });
        archive
            .whole("consents.json", &pretty(&consents)?)
            .await
            .map_err(unavailable)
    }

    /// `manifest.json`, last: what the package is, and every file before
    /// it with its size and SHA-256. `unreadable`: the uploads left out
    /// because they don't open.
    pub(super) async fn write_manifest(
        archive: &mut Archive,
        (principal, request): (Uuid, Uuid),
        made_at_ms: i64,
        unreadable: &[String],
    ) -> Result<(), Error> {
        let mut tables = Map::new();
        for (file, ts) in FILES {
            for t in ts {
                tables.insert((*t).to_owned(), json!(file));
            }
        }
        for (t, place) in ELSEWHERE {
            tables.insert(t.to_owned(), json!(place));
        }
        let not_kept: Map<String, Value> = NOT_KEPT_YET
            .iter()
            .map(|(t, why)| ((*t).to_owned(), json!(why)))
            .collect();
        let manifest = json!({
            "format": "kizuna-data-export/1",
            "principal_id": principal.to_string(),
            "request_id": request.to_string(),
            "generated_at": crate::zip::rfc3339(made_at_ms),
            "notes": [
                "Times in table rows are as stored (UTC); message files use RFC 3339 UTC.",
                "Columns holding encrypted text are left out of table rows; the text is opened where it is yours: messages, edits, file names, your status, and in unsent.json's \"words\" your drafts, scheduled and held messages.",
                "An upload that doesn't open (damaged in storage) is left out: listed in unreadable_files and marked in files.json.",
                "A formatted message has its formatting in \"rich\" beside its plain text (Kizuna markdown AST v1: blocks of runs and mentions); a system message about you says what happened in \"event\"."
            ],
            "tables": tables,
            "not_kept_yet": not_kept,
            "unreadable_files": unreadable,
            "files": archive.listed,
        });
        archive
            .whole("manifest.json", &pretty(&manifest)?)
            .await
            .map_err(unavailable)
    }
}
