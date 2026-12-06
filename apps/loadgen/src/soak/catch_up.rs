//! Getting what a session missed, when the server couldn't resume it
//! (slice 2.4; ADR 035): one `messaging.fetch_channel_deltas` with every
//! channel's cursor (the last seq the session has everything to), as the
//! desktop resyncs. Each channel that moved on comes back with the messages
//! past its cursor, ascending seq; a channel the server says to `reload`
//! (its gap older than the event log, or longer than a page) is read from
//! `messaging.fetch_history` instead, page by page, until a page says
//! nothing newer follows.
//!
//! A request refused with a retryable error (the client's rule:
//! [`crate::live::retryable`]) is asked again after the server's
//! `retry_after_ms` or the backoff. Any other refusal counts as an error
//! (`fetch_channel_deltas <CODE>`, `fetch_history <CODE>`) and the
//! channels are left there: what they would have brought then shows as
//! lost.

use std::time::Duration;

use anyhow::Result;
use kizuna_contract_envelope::{Any, ErrorCode, Frame, v1::reply};
use kizuna_contract_messaging::{self as messaging, Message as _, fetch_history::Anchor};
use uuid::Uuid;

use crate::backoff;
use crate::live::{Live, Next, retryable};
use crate::session::{Refused, Socket, command, request};

/// Gets every channel of the session back to the present.
///
/// # Errors
/// The connection failed (or the server said to go) on the way.
pub async fn catch_up(ws: &mut Socket, live: &mut Live<'_>) -> Result<()> {
    let channels = live.channels();
    for chunk in channels.chunks(messaging::SUBSCRIBE_MAX) {
        let cursors = chunk
            .iter()
            .map(|&(channel, id)| messaging::ChannelCursor {
                channel_id: id.as_bytes().to_vec(),
                last_seq: live.cursor(channel),
                open: true,
            })
            .collect();
        let Some(deltas) = fetch_deltas(ws, live, cursors).await? else {
            continue;
        };
        for delta in deltas.channels {
            let Some(head) = delta.head else { continue };
            let Some((channel, id)) = number(chunk, &head.channel_id) else {
                continue;
            };
            if delta.reload {
                live.recovered.reloads += 1;
                read_history(ws, live, channel, id).await?;
            } else {
                live.catch_up(channel, &delta.messages);
                live.advance(channel, head.last_seq);
            }
        }
    }
    for (channel, _) in channels {
        live.caught_up(channel);
    }
    Ok(())
}

/// Where each channel stands before anything is sent (its head), in one
/// request, so a session that drops before hearing anything doesn't read
/// the whole channel back. Best effort: a channel not answered starts
/// from 0.
pub async fn baseline(ws: &mut Socket, live: &mut Live<'_>) {
    let channels = live.channels();
    let cursors = channels
        .iter()
        .map(|&(_, id)| messaging::ChannelCursor {
            channel_id: id.as_bytes().to_vec(),
            last_seq: 0,
            open: false,
        })
        .collect();
    if let Ok(Some(deltas)) = fetch_deltas(ws, live, cursors).await {
        for head in deltas.channels.into_iter().filter_map(|d| d.head) {
            if let Some((channel, _)) = number(&channels, &head.channel_id) {
                live.advance(channel, head.last_seq);
            }
        }
    }
}

/// The run's number of the channel with id `bytes`, among `channels`.
fn number(channels: &[(usize, Uuid)], bytes: &[u8]) -> Option<(usize, Uuid)> {
    let id = Uuid::from_slice(bytes).ok()?;
    channels.iter().copied().find(|&(_, c)| c == id)
}

/// `channel` read from history after its cursor (the `reload` case).
async fn read_history(
    ws: &mut Socket,
    live: &mut Live<'_>,
    channel: usize,
    id: Uuid,
) -> Result<()> {
    let mut after = live.cursor(channel);
    loop {
        let payload = messaging::FetchHistory {
            channel_id: id.as_bytes().to_vec(),
            anchor: Some(Anchor::AfterSeq(after)),
            limit: 0,
        }
        .encode_to_vec();
        let Some(any) = ask(ws, live, messaging::FETCH_HISTORY, "fetch_history", payload).await?
        else {
            return Ok(());
        };
        let Ok(page) = messaging::History::decode(any.value.as_slice()) else {
            live.shared.refused("fetch_history MALFORMED_REPLY");
            return Ok(());
        };
        live.catch_up(channel, &page.messages);
        let last = page.messages.last().map_or(after, |m| m.seq);
        live.advance(channel, last);
        if !page.more_after || last <= after {
            return Ok(());
        }
        after = last;
    }
}

/// One `fetch_channel_deltas`; `None` when refused for good.
async fn fetch_deltas(
    ws: &mut Socket,
    live: &mut Live<'_>,
    cursors: Vec<messaging::ChannelCursor>,
) -> Result<Option<messaging::ChannelDeltas>> {
    let payload = messaging::FetchChannelDeltas { cursors }.encode_to_vec();
    let name = "fetch_channel_deltas";
    let Some(any) = ask(ws, live, messaging::FETCH_CHANNEL_DELTAS, name, payload).await? else {
        return Ok(None);
    };
    match messaging::ChannelDeltas::decode(any.value.as_slice()) {
        Ok(deltas) => {
            if !deltas.refused.is_empty() {
                live.shared.refused("fetch_channel_deltas REFUSED_CHANNEL");
            }
            Ok(Some(deltas))
        }
        Err(_) => {
            live.shared.refused("fetch_channel_deltas MALFORMED_REPLY");
            Ok(None)
        }
    }
}

/// A frame heard while waiting for a reply: the session's, unless the
/// server says to go.
fn route(live: &mut Live<'_>, f: Frame) -> Result<()> {
    match live.frame(f) {
        Next::Carry => Ok(()),
        Next::Go(action) => Err(Refused::Gone(action).into()),
    }
}

/// Asks `kind` with `payload`, again while refused with a retryable
/// error; the answer, or `None` when refused for good (counted as
/// `<name> <CODE>`).
async fn ask(
    ws: &mut Socket,
    live: &mut Live<'_>,
    kind: &str,
    name: &str,
    payload: Vec<u8>,
) -> Result<Option<Any>> {
    let mut refusals = 0;
    loop {
        let req = live.next_req();
        let bytes = command(req, kind, payload.clone());
        let reply = request(ws, req, bytes, &mut |f| route(live, f)).await?;
        let code = match reply.result {
            Some(reply::Result::Ok(any)) => return Ok(Some(any)),
            Some(reply::Result::Error(e)) => {
                let code = ErrorCode::try_from(e.code).unwrap_or(ErrorCode::Unspecified);
                if retryable(code) {
                    let wait =
                        backoff::after(Duration::from_millis(e.retry_after_ms.into()), refusals);
                    refusals += 1;
                    tokio::time::sleep(wait).await;
                    continue;
                }
                code.as_str_name()
            }
            None => "EMPTY_REPLY",
        };
        live.shared.refused(&format!("{name} {code}"));
        return Ok(None);
    }
}
