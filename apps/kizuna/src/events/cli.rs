//! `kizuna ops events` and `kizuna dlq` (slice 2.5): the event bus's live
//! state and its dead letters, read with the server's configuration
//! (`[nats]`, `[postgres]`); the Events dashboard keeps the history.
//!
//! - `kizuna ops events`: each reader's outbox lag, the streams, the
//!   consumers' pending events and the dead letters, then a live tail of
//!   events as they are published (subject, id, type, size; never the
//!   payload, which carries ciphertext anyway).
//! - `kizuna dlq ls`: the dead letters, oldest first.
//! - `kizuna dlq replay`: publishes dead letters again to the consumer
//!   that failed them alone (`rpl.{consumer}.{subject}`, kept by the
//!   original subject's stream; the other consumers of that stream don't
//!   get them again) and removes them, each recorded in the audit log (the
//!   system as actor, the event as target).

use std::fmt::Write as _;

use anyhow::{Context as _, Result, bail};
use async_nats::HeaderMap;
use async_nats::header::NATS_MESSAGE_ID;
use clap::Subcommand;
use futures_util::{StreamExt as _, TryStreamExt as _};
use kizuna_contract_audit as audit_contract;
use kizuna_contract_events::{self as events, EventEnvelope, Message as _};
use kizuna_module_audit::{ActorKind, Audit, NewEvent, Outcome, Source};
use kizuna_module_infra::Outbox;
use uuid::Uuid;

use super::JetStream;
use crate::ConfigArg;

#[derive(Debug, Subcommand)]
pub enum DlqCommand {
    /// The dead letters, oldest first.
    Ls {
        #[command(flatten)]
        config: ConfigArg,
        /// Only this consumer's.
        #[arg(long)]
        consumer: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Publish dead letters again, to the consumer that failed them only,
    /// and remove them. Exit 1 if one of them isn't there.
    Replay {
        /// Their numbers (from `kizuna dlq ls`).
        seqs: Vec<u64>,
        /// Every dead letter (of `--consumer`, if given).
        #[arg(long, conflicts_with = "seqs")]
        all: bool,
        #[arg(long)]
        consumer: Option<String>,
        #[command(flatten)]
        config: ConfigArg,
    },
}

/// One dead letter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadLetter {
    pub seq: u64,
    pub at: String,
    pub consumer: String,
    pub subject: String,
    pub event: Option<Uuid>,
    pub error: String,
    pub payload: bytes::Bytes,
}

async fn connect(config: &kizuna_config::Config) -> Result<JetStream> {
    let js = JetStream::connect(&config.nats, "kizuna-cli")
        .await
        .map_err(anyhow::Error::msg)?;
    Ok(js)
}

fn header(h: &HeaderMap, name: &str) -> String {
    h.get(name)
        .map(|v| v.as_str().to_owned())
        .unwrap_or_default()
}

/// The dead letters (of `consumer`, if given), oldest first, at most
/// `limit`.
///
/// # Errors
/// JetStream failed.
pub async fn dead_letters(
    js: &JetStream,
    consumer: Option<&str>,
    limit: usize,
) -> Result<Vec<DeadLetter>> {
    let mut stream = js.stream(&events::DLQ).await.map_err(anyhow::Error::msg)?;
    let state = stream.info().await?.state.clone();
    let mut out = Vec::new();
    if state.messages == 0 {
        return Ok(out);
    }
    for seq in state.first_sequence..=state.last_sequence {
        if out.len() >= limit {
            break;
        }
        // Gaps are dead letters already replayed (deleted).
        let Ok(m) = stream.get_raw_message(seq).await else {
            continue;
        };
        let consumer_of = header(&m.headers, events::DLQ_CONSUMER);
        if consumer.is_some_and(|c| c != consumer_of) {
            continue;
        }
        let event = EventEnvelope::decode(m.payload.as_ref())
            .ok()
            .and_then(|e| Uuid::from_slice(&e.event_id).ok());
        out.push(DeadLetter {
            seq,
            at: m.time.to_string(),
            consumer: consumer_of,
            subject: header(&m.headers, events::DLQ_SUBJECT),
            event,
            error: header(&m.headers, events::DLQ_ERROR),
            payload: m.payload,
        });
    }
    Ok(out)
}

/// Publishes `letter` again to its consumer alone and removes it from the
/// DLQ.
///
/// # Errors
/// Its subject or consumer is unusable, or JetStream failed (it stays a
/// dead letter).
pub async fn replay(js: &JetStream, letter: &DeadLetter) -> Result<()> {
    if events::stream_of(&letter.subject).is_none() {
        bail!("dead letter {} has no subject a stream takes", letter.seq);
    }
    if !events::is_consumer_name(&letter.consumer) {
        bail!(
            "dead letter {} names no usable consumer ({:?})",
            letter.seq,
            letter.consumer
        );
    }
    let mut headers = HeaderMap::new();
    // A replay is a new message to JetStream (the original's id may still
    // be in the duplicate window); replaying it twice is dropped as one.
    headers.insert(NATS_MESSAGE_ID, format!("replay-{}", letter.seq));
    js.context()
        .publish_with_headers(
            js.namespace()
                .subject(&events::replay_subject(&letter.consumer, &letter.subject)),
            headers,
            letter.payload.clone(),
        )
        .await?
        .await?;
    js.stream(&events::DLQ)
        .await
        .map_err(anyhow::Error::msg)?
        .delete_message(letter.seq)
        .await?;
    Ok(())
}

/// `kizuna dlq …`; whether it succeeded (the exit code).
///
/// # Errors
/// The configuration doesn't load, or NATS or Postgres fails.
pub fn run(command: DlqCommand) -> Result<bool> {
    let config = match &command {
        DlqCommand::Ls { config, .. } | DlqCommand::Replay { config, .. } => {
            kizuna_config::Config::load(&config.config)?
        }
    };
    crate::runtime()?.block_on(async {
        let js = connect(&config).await?;
        match command {
            DlqCommand::Ls {
                consumer, limit, ..
            } => {
                let letters = dead_letters(&js, consumer.as_deref(), limit.clamp(1, 1_000)).await?;
                print!("{}", table(&letters));
                Ok(true)
            }
            DlqCommand::Replay {
                seqs,
                all,
                consumer,
                ..
            } => {
                if seqs.is_empty() && !all {
                    bail!("name the dead letters to replay, or --all");
                }
                let letters = dead_letters(&js, consumer.as_deref(), usize::MAX).await?;
                let chosen: Vec<&DeadLetter> = letters
                    .iter()
                    .filter(|l| all || seqs.contains(&l.seq))
                    .collect();
                let missing: Vec<u64> = seqs
                    .iter()
                    .filter(|s| !letters.iter().any(|l| l.seq == **s))
                    .copied()
                    .collect();
                let pool = crate::database::request_pool(&config.postgres)?;
                for letter in chosen {
                    replay(&js, letter).await?;
                    audited(&pool, letter).await?;
                    println!("dead letter {} ({}) replayed", letter.seq, letter.subject);
                }
                pool.close().await;
                for s in &missing {
                    println!("no dead letter {s}");
                }
                Ok(missing.is_empty())
            }
        }
    })
}

async fn audited(pool: &sqlx::PgPool, letter: &DeadLetter) -> Result<()> {
    let details = serde_json::json!({
        "consumer": letter.consumer,
        "subject": letter.subject,
    })
    .to_string();
    let mut tx = pool.begin().await?;
    Audit::record(
        &mut tx,
        &NewEvent {
            occurred_at: None,
            actor: None,
            actor_kind: ActorKind::System,
            workspace: None,
            action: audit_contract::DEAD_LETTER_REPLAYED,
            target: letter.event.map(|e| ("event", e)),
            outcome: Outcome::Success,
            source: Source::Kizuna,
            external_id: None,
            count: 1,
            details: &details,
            ip: None,
            user_agent: None,
        },
    )
    .await
    .map_err(|e| anyhow::anyhow!("{e:?}"))
    .context("recording it in the audit log")?;
    tx.commit().await?;
    Ok(())
}

fn table(letters: &[DeadLetter]) -> String {
    if letters.is_empty() {
        return "no dead letters\n".to_owned();
    }
    let mut out = String::from("SEQ  AT  CONSUMER  SUBJECT  EVENT  ERROR\n");
    for l in letters {
        let event = l.event.map(|e| e.to_string()).unwrap_or_default();
        let error: String = l.error.chars().take(60).collect();
        let _ = writeln!(
            out,
            "{}  {}  {}  {}  {}  {}",
            l.seq, l.at, l.consumer, l.subject, event, error
        );
    }
    out
}

/// `kizuna ops events`: the summary, then each event published on
/// `subject` until Ctrl-C (or `count` of them).
///
/// # Errors
/// The configuration doesn't load, or NATS or Postgres fails.
pub async fn tail(config: &ConfigArg, subject: &str, count: Option<usize>) -> Result<bool> {
    let config = kizuna_config::Config::load(&config.config)?;
    let js = connect(&config).await?;
    let pool = crate::database::request_pool(&config.postgres)?;
    let lags = Outbox::new(pool.clone()).lag().await;
    pool.close().await;
    let mut summary = String::from("outbox readers:\n");
    match lags {
        Ok(lags) if lags.is_empty() => summary.push_str("  none yet\n"),
        Ok(lags) => {
            for l in lags {
                let _ = writeln!(
                    summary,
                    "  {}: {} behind, oldest {} ms",
                    l.consumer,
                    l.behind,
                    l.oldest_age_ms.unwrap_or(0)
                );
            }
        }
        Err(e) => {
            let _ = writeln!(summary, "  unreadable: {e}");
        }
    }
    summary.push_str("streams:\n");
    for spec in &events::STREAMS {
        let mut stream = js.stream(spec).await.map_err(anyhow::Error::msg)?;
        let state = stream.info().await?.state.clone();
        let _ = writeln!(
            summary,
            "  {}: {} events, {} bytes",
            spec.name, state.messages, state.bytes
        );
        let mut consumers = stream.consumers();
        while let Some(c) = consumers.try_next().await? {
            let _ = writeln!(
                summary,
                "    {}: {} pending, {} unacked",
                c.name, c.num_pending, c.num_ack_pending
            );
        }
    }
    print!("{summary}");
    println!("tailing {subject} (Ctrl-C ends)");
    let mut sub = js.client().subscribe(subject.to_owned()).await?;
    let mut seen = 0;
    loop {
        tokio::select! {
            m = sub.next() => {
                let Some(m) = m else { break };
                println!("{}", line(&m.subject, &m.payload));
                seen += 1;
                if count.is_some_and(|c| seen >= c) {
                    break;
                }
            }
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    Ok(true)
}

/// One published event as the tail shows it.
fn line(subject: &str, payload: &[u8]) -> String {
    match EventEnvelope::decode(payload) {
        Ok(e) => format!(
            "{subject}  {}  {} v{}  seq {}  {} bytes",
            Uuid::from_slice(&e.event_id)
                .map(|u| u.to_string())
                .unwrap_or_default(),
            e.r#type,
            e.version,
            e.aggregate_seq,
            payload.len()
        ),
        Err(_) => format!(
            "{subject}  (not an event envelope)  {} bytes",
            payload.len()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_shows_what_an_event_is_never_its_payload() {
        let id = Uuid::now_v7();
        let e = EventEnvelope {
            event_id: id.as_bytes().to_vec(),
            r#type: "messaging.message_created".into(),
            version: 1,
            aggregate_seq: 7,
            payload: b"ciphertext".to_vec(),
            ..EventEnvelope::default()
        };
        let shown = line("evt.messaging.p1.message_created", &e.encode_to_vec());
        assert!(shown.contains(&id.to_string()) && shown.contains("seq 7"));
        assert!(!shown.contains("ciphertext"));
        assert!(line("x", b"\xff\xff").contains("not an event envelope"));
        let empty = table(&[]);
        assert_eq!(empty, "no dead letters\n");
    }

    #[test]
    fn replaying_is_an_operator_action_in_the_audit_contract() {
        assert!(audit_contract::OPS_ACTIONS.contains(&audit_contract::DEAD_LETTER_REPLAYED));
    }
}
