//! "Export my data" (slice 14.1) end to end against a real PostgreSQL and
//! SpiceDB, files in memory: asked for, built by its job, downloaded by
//! its owner only, everything in the DSR map in it, then expired.

use std::collections::HashMap;

use aws_lc_rs::digest;
use futures_util::TryStreamExt as _;
use kizuna_contract_compliance::{DataRequestStatus, EXPORT_DAYS};
use kizuna_contract_conversation as conv;
use kizuna_contract_messaging as contract;
use serde_json::Value;
use uuid::Uuid;

use super::super::Error;
use super::super::files::tests::Team;
use super::super::tests::relay_all;
use crate::zip::tests::read;

/// The DSR map (docs/03 §12.2): every table with ✓ in its export column,
/// as named there (`schema.*` for a whole schema).
fn dsr_tables() -> Vec<String> {
    let doc = include_str!("../../../../docs/03-DATABASE-DESIGN.md");
    let start = doc.find("### 12.2 Table map").expect("§12.2");
    let end = doc[start..].find("### 12.3").expect("§12.3") + start;
    let mut out = Vec::new();
    for row in doc[start..end].lines().filter(|l| l.starts_with("| ")) {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        if cells.len() < 7 || !cells[5].starts_with('✓') {
            continue;
        }
        let name = cells[1].split(" (").next().unwrap_or("").trim();
        let mut parts = name.split([' ', '/', '+']).filter(|p| !p.is_empty());
        let first = parts.next().expect("a table");
        let schema = first.split('.').next().expect("a schema");
        out.push(first.to_owned());
        out.extend(parts.map(|p| format!("{schema}.{p}")));
    }
    assert!(out.len() > 15, "the map was read: {out:?}");
    out
}

async fn send(t: &Team, who: Uuid, channel: &[u8], text: &str, files: &[&[u8]]) -> Vec<u8> {
    t.w.send_message(
        who,
        &contract::SendMessage {
            channel_id: channel.to_vec(),
            body: Some(contract::Body {
                text: text.into(),
                rich: None,
            }),
            reply_to_id: Vec::new(),
            attachment_ids: files.iter().map(|f| f.to_vec()).collect(),
            also_to_channel: false,
            new_post: None,
        },
    )
    .await
    .unwrap()
    .message
    .id
}

fn json(entries: &HashMap<String, Vec<u8>>, name: &str) -> Value {
    serde_json::from_slice(entries.get(name).unwrap_or_else(|| panic!("{name}"))).unwrap()
}

/// Ada's unsent words in #general: a draft from two devices (Loro, as
/// the apps write it), a message for tomorrow, one automod held.
async fn unsent(t: &Team) {
    use kizuna_rich_text::{Document, Marks, Mention};
    let mut phone = Document::new();
    phone.insert_text(0, "not sent yet, ", &Marks::default());
    phone.commit();
    let first = phone.export().unwrap();
    let mut laptop = Document::import(&first).unwrap();
    laptop.insert_mention(laptop.text().len() - 1, &Mention::user("b", "Bo"));
    laptop.commit();
    let second = laptop.export().unwrap();
    for update in [first, second] {
        t.w.update_draft(
            t.ada,
            &contract::UpdateDraft {
                channel_id: t.general.clone(),
                update,
                ..contract::UpdateDraft::default()
            },
        )
        .await
        .unwrap();
    }
    let body = |text: &str| contract::Body {
        text: text.into(),
        rich: None,
    };
    t.w.schedule_message(
        t.ada,
        &contract::scheduled::ScheduleMessage {
            channel_id: t.general.clone(),
            body: Some(body("for tomorrow")),
            send_at_ms: super::super::files::now_ms() + 86_400_000,
        },
    )
    .await
    .unwrap();
    let ws = Uuid::from_slice(&t.workspace).unwrap();
    let ch = Uuid::from_slice(&t.general).unwrap();
    t.w.hold(
        t.ada,
        (ws, ch),
        (&body("held back"), None, &[]),
        "held".into(),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn my_data_is_exported_whole_and_only_to_me() {
    let Some(t) = Team::new(2).await else {
        return;
    };
    relay_all(&t.access).await;
    let general = t.general.clone();
    // What Ada has: a file, messages (one edited), a reaction, a DM.
    let file = t.file("notes.txt", b"my own notes").await;
    send(&t, t.ada, &general, "hello with a file", &[&file.id]).await;
    let second = send(&t, t.ada, &general, "second", &[]).await;
    t.w.edit_message(
        t.ada,
        &contract::EditMessage {
            channel_id: general.clone(),
            message_id: second.clone(),
            body: Some(contract::Body {
                text: "second, edited".into(),
                rich: None,
            }),
        },
    )
    .await
    .unwrap();
    let bos = send(&t, t.bo, &general, "bo's words", &[]).await;
    t.w.add_reaction(
        t.ada,
        &contract::AddReaction {
            channel_id: general.clone(),
            message_id: bos,
            emoji: "👍".into(),
        },
    )
    .await
    .unwrap();
    let dm =
        t.w.open_dm(
            t.ada,
            &conv::OpenDm {
                principal_ids: vec![t.bo.as_bytes().to_vec()],
            },
        )
        .await
        .unwrap();
    relay_all(&t.access).await;
    send(&t, t.ada, &dm.channel_id, "a private word", &[]).await;
    unsent(&t).await;
    // A formatted message, and a system message about her (a pin).
    use kizuna_contract_messaging::formatting::{block, run};
    let bold = block(
        contract::BlockKind::Paragraph,
        vec![run("loud", |r| r.bold = true)],
    );
    let asked = contract::SendMessage {
        channel_id: general.clone(),
        body: Some(contract::Body {
            text: String::new(),
            rich: Some(contract::RichText { blocks: vec![bold] }),
        }),
        reply_to_id: Vec::new(),
        attachment_ids: Vec::new(),
        also_to_channel: false,
        new_post: None,
    };
    t.w.send_message(t.ada, &asked).await.unwrap();
    let pin = contract::pins::PinMessage {
        channel_id: general.clone(),
        message_id: second.clone(),
    };
    t.w.pin_message(t.ada, &pin).await.unwrap();

    // Asked for: preparing; asking again is the same one.
    let asked = t.w.request_data_export(t.ada).await.unwrap();
    assert_eq!(asked.status(), DataRequestStatus::Preparing);
    let again = t.w.request_data_export(t.ada).await.unwrap();
    assert_eq!(again.id, asked.id);
    let id = Uuid::from_slice(&asked.id).unwrap();
    // One job, its arguments the request only.
    let args: Vec<String> = sqlx::query_scalar(
        "SELECT args::text FROM jobs.jobs WHERE kind = 'compliance.data_export'",
    )
    .fetch_all(&t.world.pool)
    .await
    .unwrap();
    assert_eq!(args.len(), 1);
    let v: Value = serde_json::from_str(&args[0]).unwrap();
    assert_eq!(v, serde_json::json!({ "request": id.to_string() }));
    assert_eq!(super::export_job_of(&args[0]), Some(id));

    // Not downloadable while preparing.
    assert!(matches!(
        t.w.download_export(id, t.ada).await,
        Err(Error::NotFound(_))
    ));

    // The job builds it; a repeat does nothing.
    let (who, ready) = t.w.make_export(id, false).await.unwrap().unwrap();
    assert_eq!(who, t.ada);
    assert_eq!(ready.status(), DataRequestStatus::Ready);
    assert!(ready.size_bytes > 0);
    let days = (ready.download_expires_at_ms - ready.completed_at_ms) / 86_400_000;
    assert_eq!(days, EXPORT_DAYS);
    assert!(t.w.make_export(id, false).await.unwrap().is_none());
    let listed = t.w.fetch_data_requests(t.ada).await.unwrap();
    assert_eq!(listed.requests, vec![ready.clone()]);
    assert!(
        t.w.fetch_data_requests(t.bo)
            .await
            .unwrap()
            .requests
            .is_empty()
    );

    // Only Ada downloads it.
    assert!(matches!(
        t.w.download_export(id, t.bo).await,
        Err(Error::NotFound(_))
    ));
    let got = t.w.download_export(id, t.ada).await.unwrap();
    assert_eq!(got.size, ready.size_bytes);
    let parts: Vec<bytes::Bytes> = got.body.try_collect().await.unwrap();
    let archive = parts.concat();
    assert_eq!(archive.len() as u64, ready.size_bytes);
    let entries: HashMap<String, Vec<u8>> = read(&archive).into_iter().collect();

    // The package's files, each with its SHA-256 in the manifest.
    let manifest = json(&entries, "manifest.json");
    for name in [
        "profile.json",
        "account.json",
        "memberships.json",
        "reactions.json",
        "saved.json",
        "notifications_prefs.json",
        "consents.json",
        "security_log.json",
        "files.json",
    ] {
        assert!(entries.contains_key(name), "{name}");
    }
    let listed = manifest["files"].as_array().unwrap();
    assert_eq!(listed.len() + 1, entries.len(), "everything but itself");
    for f in listed {
        let bytes = &entries[f["path"].as_str().unwrap()];
        let sha = digest::digest(&digest::SHA256, bytes);
        let hex: String = sha.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(f["sha256"], hex.as_str());
        assert_eq!(f["size"], bytes.len());
    }

    // The done-check: every table in the DSR map is in it (or not kept
    // yet, and said so).
    for table in dsr_tables() {
        let covered = if let Some(schema) = table.strip_suffix(".*") {
            manifest["tables"]
                .as_object()
                .unwrap()
                .keys()
                .any(|k| k.starts_with(&format!("{schema}.")))
        } else {
            manifest["tables"].get(&table).is_some()
                || manifest["not_kept_yet"].get(&table).is_some()
        };
        assert!(covered, "{table} isn't in the export");
    }

    // What she wrote, opened, with the earlier words; nobody else's.
    let ws = Uuid::from_slice(&t.workspace).unwrap();
    let ch = Uuid::from_slice(&general).unwrap();
    let mine = String::from_utf8(entries[&format!("messages/{ws}/{ch}.jsonl")].clone()).unwrap();
    let lines: Vec<Value> = mine
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let texts: Vec<&str> = lines.iter().filter_map(|l| l["text"].as_str()).collect();
    assert!(texts.contains(&"hello with a file"));
    assert!(texts.contains(&"second, edited"));
    assert!(!mine.contains("bo's words"));
    let edited = lines
        .iter()
        .find(|l| l["text"] == "second, edited")
        .unwrap();
    assert_eq!(edited["earlier_versions"][0]["text"], "second");
    let loud = lines.iter().find(|l| l["text"] == "loud").unwrap();
    assert_eq!(
        loud["rich"]["blocks"][0],
        serde_json::json!({ "kind": "paragraph", "inlines": [{ "text": "loud", "bold": true }] })
    );
    assert!(edited.get("rich").is_none(), "plain text has no rich");
    let pinned = lines.iter().find(|l| l["kind"] == "system").unwrap();
    assert_eq!(
        pinned["event"],
        serde_json::json!({ "what": "pinned", "message_id": Uuid::from_slice(&second).unwrap().to_string() })
    );
    let dm_channel = Uuid::from_slice(&dm.channel_id).unwrap();
    let private =
        String::from_utf8(entries[&format!("messages/dms/{dm_channel}.jsonl")].clone()).unwrap();
    assert!(private.contains("a private word"));

    // Her file, opened, under its name.
    let file_id = Uuid::from_slice(&file.id).unwrap();
    assert_eq!(
        entries[&format!("files/{file_id}-notes.txt")],
        b"my own notes"
    );
    let files = json(&entries, "files.json");
    assert_eq!(files["names"][file_id.to_string()]["name"], "notes.txt");
    assert_eq!(files["media.attachments"].as_array().unwrap().len(), 1);

    // Her unsent words, opened: the draft merged from both devices.
    let words = &json(&entries, "unsent.json")["words"];
    assert_eq!(words["drafts"][0]["channel_id"], ch.to_string());
    assert_eq!(words["drafts"][0]["text"], "not sent yet, @Bo");
    assert_eq!(words["scheduled"][0]["text"], "for tomorrow");
    assert_eq!(words["held"][0]["text"], "held back");
    assert_eq!(words["held"][0]["status"], "pending");

    // Her rows: no secrets in them.
    let account = json(&entries, "account.json");
    let session = &account["identity.sessions"][0];
    assert!(session.get("token_hash").is_none());
    assert!(session.get("idp_subject").is_some());
    assert_eq!(account["identity.principals"][0]["id"], t.ada.to_string());
    let reactions = json(&entries, "reactions.json");
    assert_eq!(reactions["messaging.reactions"][0]["emoji"], "👍");
    let members = json(&entries, "memberships.json");
    assert_eq!(members["directory.members"].as_array().unwrap().len(), 1);
    let archive_text = String::from_utf8_lossy(&archive);
    assert!(!archive_text.contains("bo's words"));

    // Asked for and downloaded: both in her security activity.
    let audited: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit.events WHERE actor_id = $1 AND action LIKE 'privacy.%' ORDER BY id",
    )
    .bind(t.ada)
    .fetch_all(&t.world.pool)
    .await
    .unwrap();
    assert_eq!(
        audited,
        ["privacy.export_requested", "privacy.export_downloaded"]
    );

    // Over HTTP: her session's token only.
    let device = kizuna_contract_identity::DeviceInfo {
        name: "Test Mac".into(),
        platform: kizuna_contract_identity::Platform::Macos,
        app_version: "0.1.0".into(),
        device_id: None,
    };
    let hers =
        t.w.identity
            .exchange("fake:ada:ada@example.com", &device)
            .await
            .unwrap();
    let his =
        t.w.identity
            .exchange("fake:bo:bo@example.com", &device)
            .await
            .unwrap();
    let path = format!("/v1/compliance/exports/{id}");
    let (status, _, body) = get(&t, &path, Some(&hers.token)).await;
    assert_eq!((status, body), (200, archive.clone()));
    assert_eq!(get(&t, &path, Some(&his.token)).await.0, 404);
    assert_eq!(get(&t, &path, None).await.0, 401);
    assert_eq!(get(&t, &path, Some("not-a-session")).await.0, 401);
    let (_, headers, _) = get(&t, &path, Some(&hers.token)).await;
    assert_eq!(headers["content-type"], "application/zip");
    assert_eq!(headers["cache-control"], "no-store");
    assert!(headers["content-disposition"].starts_with("attachment"));

    // Its time passes: the sweep deletes it and tells her.
    sqlx::query("UPDATE compliance.dsr_requests SET expires_at = now() - interval '1 second'")
        .execute(&t.world.pool)
        .await
        .unwrap();
    let swept = t.w.sweep_exports().await.unwrap();
    assert_eq!(swept.len(), 1);
    assert_eq!(swept[0].0, t.ada);
    assert_eq!(swept[0].1.status(), DataRequestStatus::Expired);
    assert!(matches!(
        t.w.download_export(id, t.ada).await,
        Err(Error::NotFound(_))
    ));
    assert!(t.w.sweep_exports().await.unwrap().is_empty());

    // A new one, failing on its last attempt: failed, and said so.
    let next = t.w.request_data_export(t.ada).await.unwrap();
    assert_ne!(next.id, asked.id);
    let next_id = Uuid::from_slice(&next.id).unwrap();
    let broken = t.w.clone().with_files(None);
    assert!(broken.make_export(next_id, false).await.is_err());
    let (_, failed) = broken.make_export(next_id, true).await.unwrap().unwrap();
    assert_eq!(failed.status(), DataRequestStatus::Failed);

    t.world.finish().await;
}

/// `GET path` on the export route with `token`: status, headers, body.
async fn get(t: &Team, path: &str, token: Option<&str>) -> (u16, HashMap<String, String>, Vec<u8>) {
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt as _;
    let mut request = axum::http::Request::builder().method("GET").uri(path);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let router = crate::compliance_http::router(t.w.clone(), t.w.identity.clone());
    let response = router
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_owned()))
        .collect();
    let body = to_bytes(response.into_body(), 1 << 24).await.unwrap();
    (status, headers, body.to_vec())
}
