//! Messaging's commands about drafts: the composer's updates, kept per
//! person and conversation and heard by the person's other sessions.

use kizuna_client_core::backend::messaging::limits::MALFORMED;
use kizuna_client_core::backend::{
    ChannelId, Draft, DraftChange, DraftHead, DraftUpdate, ErrorCode, MessagingCommand,
    MessagingReply, Push, WorkspaceId, WorkspaceKind,
};
use kizuna_contract_messaging::drafts;

use super::{channel_named, channels, create, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "update_draft",
        covers: &[drafts::UPDATE_DRAFT],
        run: update_draft,
    },
    Scenario {
        name: "fetch_drafts",
        covers: &[drafts::FETCH_DRAFTS],
        run: fetch_drafts,
    },
    Scenario {
        name: "fetch_draft",
        covers: &[drafts::FETCH_DRAFT],
        run: fetch_draft,
    },
];

fn update(channel: ChannelId, update: &[u8], replaces_seq: u64) -> DraftChange {
    DraftChange {
        channel,
        update: update.to_vec(),
        replaces_seq,
        clear: false,
    }
}

fn clear(channel: ChannelId) -> DraftChange {
    DraftChange {
        channel,
        update: Vec::new(),
        replaces_seq: 0,
        clear: true,
    }
}

/// The draft's number once `change` is kept, and whether a snapshot is
/// wanted next.
fn keep(w: &mut dyn World, change: DraftChange) -> Result<(u64, bool), Failure> {
    let saved = w.me().messaging(MessagingCommand::UpdateDraft(change))?;
    Ok(want!(saved, MessagingReply::DraftSaved { seq, compact } => (seq, compact)))
}

/// A new team and its #general.
fn a_team(w: &mut dyn World) -> Result<(WorkspaceId, ChannelId), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let general = channel_named(&channels(w, team.id)?, "general")?;
    Ok((team.id, general))
}

fn update_draft(w: &mut dyn World) -> Result<(), Failure> {
    let (_, general) = a_team(w)?;
    same!(
        keep(w, update(general, b"a", 0))?,
        (1, false),
        "the first update"
    );
    same!(keep(w, update(general, b"b", 0))?, (2, false), "the next");
    same!(
        keep(w, update(general, b"ab", 2))?,
        (3, false),
        "a snapshot of both"
    );
    // Heard by the person's other sessions, not this one.
    w.me()
        .expect_quiet("draft_updated", |p| matches!(p, Push::DraftUpdated(_)))?;
    same!(
        keep(w, clear(general))?,
        (3, false),
        "cleared at its number"
    );
    same!(
        keep(w, clear(general))?,
        (0, false),
        "cleared again: nothing to clear"
    );
    w.me().refused(
        MessagingCommand::UpdateDraft(update(general, b"", 0)),
        ErrorCode::Invalid,
        MALFORMED,
    )?;
    w.me().refused(
        MessagingCommand::UpdateDraft(DraftChange {
            update: b"x".to_vec(),
            ..clear(general)
        }),
        ErrorCode::Invalid,
        MALFORMED,
    )?;
    w.me().refused(
        MessagingCommand::UpdateDraft(update(unknown(), b"a", 0)),
        ErrorCode::Forbidden,
        drafts::CANNOT_DRAFT,
    )
}

fn heads(w: &mut dyn World) -> Result<Vec<DraftHead>, Failure> {
    let got = w.me().messaging(MessagingCommand::FetchDrafts)?;
    Ok(want!(got, MessagingReply::Drafts(d) => d))
}

/// A head without its time (the backend's).
fn untimed(head: &DraftHead) -> DraftHead {
    DraftHead {
        updated_at_ms: 0,
        ..*head
    }
}

fn fetch_drafts(w: &mut dyn World) -> Result<(), Failure> {
    same!(heads(w)?, [], "no drafts yet");
    let (team, general) = a_team(w)?;
    keep(w, update(general, b"a", 0))?;
    keep(w, update(general, b"b", 0))?;
    let got = heads(w)?;
    same!(
        got.iter().map(untimed).collect::<Vec<_>>(),
        [DraftHead {
            channel: general,
            workspace: Some(team),
            last_seq: 2,
            cleared_seq: 0,
            empty: false,
            updated_at_ms: 0,
        }],
        "#general's draft"
    );
    ensure!(
        got.iter().all(|h| h.updated_at_ms > 0),
        "changed at a time: {got:?}"
    );
    keep(w, clear(general))?;
    same!(
        heads(w)?.iter().map(untimed).collect::<Vec<_>>(),
        [DraftHead {
            channel: general,
            workspace: Some(team),
            last_seq: 2,
            cleared_seq: 2,
            empty: true,
            updated_at_ms: 0,
        }],
        "cleared: still listed, empty"
    );
    Ok(())
}

fn draft(w: &mut dyn World, channel: ChannelId, after_seq: u64) -> Result<Draft, Failure> {
    let got = w
        .me()
        .messaging(MessagingCommand::FetchDraft { channel, after_seq })?;
    Ok(want!(got, MessagingReply::Draft(d) => d))
}

/// A draft's updates, as (number, bytes).
fn updates(d: &Draft) -> Vec<(u64, Vec<u8>)> {
    d.updates
        .iter()
        .map(|DraftUpdate { seq, update }| (*seq, update.clone()))
        .collect()
}

fn fetch_draft(w: &mut dyn World) -> Result<(), Failure> {
    let (team, general) = a_team(w)?;
    let never = |channel| Draft {
        head: Some(DraftHead {
            channel,
            workspace: None,
            last_seq: 0,
            cleared_seq: 0,
            empty: true,
            updated_at_ms: 0,
        }),
        updates: Vec::new(),
    };
    same!(
        draft(w, general, 0)?,
        never(general),
        "never drafted: empty"
    );
    for bytes in [b"a", b"b"] {
        keep(w, update(general, bytes, 0))?;
    }
    let all = draft(w, general, 0)?;
    same!(
        (all.head.as_ref().map(untimed), updates(&all)),
        (
            Some(DraftHead {
                channel: general,
                workspace: Some(team),
                last_seq: 2,
                cleared_seq: 0,
                empty: false,
                updated_at_ms: 0,
            }),
            vec![(1, b"a".to_vec()), (2, b"b".to_vec())]
        ),
        "every update"
    );
    same!(
        updates(&draft(w, general, 1)?),
        [(2, b"b".to_vec())],
        "after 1"
    );
    keep(w, update(general, b"ab", 2))?;
    same!(
        updates(&draft(w, general, 0)?),
        [(3, b"ab".to_vec())],
        "a snapshot replaces what it holds"
    );
    let nobody = unknown();
    same!(
        draft(w, nobody, 0)?,
        never(nobody),
        "a channel the person can't see: as never drafted"
    );
    Ok(())
}
