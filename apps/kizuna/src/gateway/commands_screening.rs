//! Rules screening (slice 10.6): the setting, and a newcomer agreeing.
//! Split from [`super`] to keep it small. A change reaches the caller's
//! other sessions (`access.rules_screening_updated`); whoever's
//! permissions changed (the one who agreed; those let in when it was
//! turned off) hears `access.permissions_changed`.

use kizuna_contract_access::{Message as _, screening as s};
use kizuna_contract_envelope::{Command, v1::reply};

use super::{Commands, invalid, ok, refused, signed_in};
use crate::gateway::registry::Push;
use crate::workspaces::{self, Sanctioned};

/// The caller and the payload decoded, or the refusal; then `run`.
async fn answered<T, F, Fut>(command: &Command, commands: &Commands, run: F) -> reply::Result
where
    T: prost::Message + Default,
    F: FnOnce(uuid::Uuid, T) -> Fut,
    Fut: std::future::Future<Output = Result<Sanctioned<s::RulesScreening>, workspaces::Error>>,
{
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = T::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match run(caller.principal, asked).await {
        Ok(done) => {
            let payload = done.value.encode_to_vec();
            if done.changed {
                commands.sessions.push_to(
                    caller.principal,
                    caller.session,
                    &Push::new(s::RULES_SCREENING_UPDATED, payload.clone()),
                );
            }
            super::permissions::permissions_changed(commands, done.affected);
            ok(s::RULES_SCREENING_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `access.fetch_rules_screening` (a member).
pub(super) async fn fetch_rules_screening(command: &Command, commands: &Commands) -> reply::Result {
    let w = &commands.workspaces;
    answered(
        command,
        commands,
        |p, asked: s::FetchRulesScreening| async move {
            w.fetch_rules_screening(p, &asked)
                .await
                .map(|value| Sanctioned {
                    value,
                    changed: false,
                    affected: None,
                })
        },
    )
    .await
}

/// `access.update_rules_screening` (manage_workspace).
pub(super) async fn update_rules_screening(
    command: &Command,
    commands: &Commands,
) -> reply::Result {
    let w = &commands.workspaces;
    answered(command, commands, |p, asked: s::UpdateRulesScreening| async move {
        w.update_rules_screening(p, &asked).await
    })
    .await
}

/// `access.agree_to_rules` (a member).
pub(super) async fn agree_to_rules(command: &Command, commands: &Commands) -> reply::Result {
    let w = &commands.workspaces;
    answered(command, commands, |p, asked: s::AgreeToRules| async move {
        w.agree_to_rules(p, &asked).await
    })
    .await
}
