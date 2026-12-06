//! Preferences and layout (slice 3.6): read after sign-in, changed by
//! patches, each change pushed whole to the person's other sessions (never
//! back to the one that sent it: it has the reply). Split from [`super`]
//! to keep it small.

use kizuna_contract_envelope::{Command, v1::reply};
use kizuna_contract_identity::preferences::{self as prefs, Message as _};
use kizuna_module_identity::Error;

use super::{Commands, failed, invalid, ok, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces;

/// A patch refused is the caller's to fix (its reason shown as is); the
/// rest are failures.
fn refused(err: &Error) -> reply::Result {
    match err {
        Error::Invalid(why) => invalid(why),
        other => failed(other),
    }
}

/// `identity.fetch_preferences`: the person's preferences and layout.
pub(super) async fn fetch_preferences(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    if prefs::FetchPreferences::decode(command.payload.as_slice()).is_err() {
        return invalid(workspaces::MALFORMED);
    }
    match commands
        .identity
        .store()
        .preferences(caller.principal)
        .await
    {
        Ok((preferences, layout)) => ok(
            prefs::SYNCED_TYPE,
            prefs::SyncedPreferences {
                preferences: Some(preferences),
                layout: Some(layout),
            }
            .encode_to_vec(),
        ),
        Err(err) => failed(&err),
    }
}

/// `identity.update_preferences`: the patch applied, answered with all of
/// them; a change goes to the other sessions as
/// `identity.preferences_updated`.
pub(super) async fn update_preferences(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(patch) = prefs::UpdatePreferences::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .identity
        .store()
        .update_preferences(caller.principal, &patch)
        .await
    {
        Ok((now, changed)) => {
            if changed {
                let push = Push::new(
                    prefs::PREFERENCES_UPDATED,
                    prefs::PreferencesUpdated {
                        preferences: Some(now.clone()),
                    }
                    .encode_to_vec(),
                );
                commands
                    .sessions
                    .push_to(caller.principal, caller.session, &push);
            }
            ok(prefs::PREFERENCES_TYPE, now.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}

/// `identity.update_layout`: as [`update_preferences`], for the layout
/// (`identity.layout_updated`).
pub(super) async fn update_layout(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(patch) = prefs::UpdateLayout::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .identity
        .store()
        .update_layout(caller.principal, &patch)
        .await
    {
        Ok((now, changed)) => {
            if changed {
                let push = Push::new(
                    prefs::LAYOUT_UPDATED,
                    prefs::LayoutUpdated {
                        layout: Some(now.clone()),
                    }
                    .encode_to_vec(),
                );
                commands
                    .sessions
                    .push_to(caller.principal, caller.session, &push);
            }
            ok(prefs::LAYOUT_TYPE, now.encode_to_vec())
        }
        Err(err) => refused(&err),
    }
}
