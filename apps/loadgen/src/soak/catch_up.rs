//! Step 3 of coming back: getting what a session missed while it was
//! away. Today that is history, as the desktop does until slice 2.4: each
//! channel is read with `messaging.fetch_history` after the last seq the
//! session had everything to (its cursor), page by page (at most
//! `HISTORY_PAGE_MAX` each, ascending seq) until a page says nothing newer
//! follows. Slice 2.4's resume or resync replaces [`catch_up`]; the steps
//! around it (reconnect, subscribe, resend) stay.
//!
//! A page refused with a retryable error (the client's rule:
//! [`crate::live::retryable`]) is asked again after the server's
//! `retry_after_ms` or the backoff. Any other refusal counts as an error
//! (`fetch_history <CODE>`) and the channel is left there: what it would
//! have brought then shows as lost.

use std::time::Duration;

use anyhow::Result;
use kizuna_contract_envelope::{ErrorCode, Frame, v1::reply};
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
    for (channel, id) in live.channels() {
        let mut after = live.cursor(channel);
        loop {
            let Some(page) = fetch(ws, live, id, Anchor::AfterSeq(after), 0).await? else {
                break;
            };
            live.catch_up(channel, &page.messages);
            let last = page.messages.last().map_or(after, |m| m.seq);
            live.advance(channel, last);
            if !page.more_after || last <= after {
                break;
            }
            after = last;
        }
        live.caught_up(channel);
    }
    Ok(())
}

/// Where each channel stands before anything is sent (the newest seq), so
/// a session that drops before hearing anything doesn't read the whole
/// channel back. Best effort: a channel not read starts from 0.
pub async fn baseline(ws: &mut Socket, live: &mut Live<'_>) {
    for (channel, id) in live.channels() {
        if let Ok(Some(page)) = fetch(ws, live, id, Anchor::Latest(messaging::Latest {}), 1).await {
            live.advance(channel, page.last_seq);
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

/// One page of `channel` at `anchor`; `None` when refused for good.
async fn fetch(
    ws: &mut Socket,
    live: &mut Live<'_>,
    channel: Uuid,
    anchor: Anchor,
    limit: u32,
) -> Result<Option<messaging::History>> {
    let payload = messaging::FetchHistory {
        channel_id: channel.as_bytes().to_vec(),
        anchor: Some(anchor),
        limit,
    }
    .encode_to_vec();
    let mut refusals = 0;
    loop {
        let req = live.next_req();
        let bytes = command(req, messaging::FETCH_HISTORY, payload.clone());
        let reply = request(ws, req, bytes, &mut |f| route(live, f)).await?;
        let code = match reply.result {
            Some(reply::Result::Ok(any)) => {
                if let Ok(page) = messaging::History::decode(any.value.as_slice()) {
                    return Ok(Some(page));
                }
                live.shared.refused("fetch_history MALFORMED_REPLY");
                return Ok(None);
            }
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
        live.shared.refused(&format!("fetch_history {code}"));
        return Ok(None);
    }
}
