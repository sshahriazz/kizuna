//! The gateway's tests: the handshake's rules here, and the rest over a
//! real socket ([`socket`]).

use kizuna_contract_envelope::{Hello, PROTOCOL, SignedOutReason, UpdateRequired, Welcome};

use super::*;

fn policy(min: &str) -> Policy {
    Policy {
        min_client_version: semver::Version::parse(min).unwrap(),
        release_url: "https://example.com/releases".to_owned(),
        app_scheme: "kizuna".to_owned(),
    }
}

fn hello(version: &str) -> Hello {
    Hello {
        client_version: version.to_owned(),
        ..Hello::default()
    }
}

#[test]
fn a_current_app_is_welcomed_with_the_servers_terms() {
    let Admission::Welcome(w) = admit(&policy("0.2.0"), PROTOCOL, &hello("0.2.0")) else {
        panic!("welcomed");
    };
    assert_eq!(w.protocol, PROTOCOL);
    assert_eq!(w.min_client_version, "0.2.0");
    assert_eq!(w.heartbeat_interval_ms, HEARTBEAT_INTERVAL_MS);
    assert_eq!(w.server_version, kizuna_build_info::LONG_VERSION);
    assert!(matches!(
        admit(&policy("0.2.0"), PROTOCOL, &hello("1.0.0")),
        Admission::Welcome(_)
    ));
}

#[test]
fn an_old_app_or_old_protocol_must_update() {
    let expected = Admission::UpdateRequired(UpdateRequired {
        min_client_version: "0.2.0".to_owned(),
        release_url: "https://example.com/releases".to_owned(),
        protocol: PROTOCOL,
    });
    assert_eq!(admit(&policy("0.2.0"), PROTOCOL, &hello("0.1.9")), expected);
    // A dev build of an older release is older; of the minimum, it's fine.
    assert_eq!(
        admit(&policy("0.2.0"), PROTOCOL, &hello("0.1.9-dev.4")),
        expected
    );
    assert!(matches!(
        admit(&policy("0.2.0"), PROTOCOL, &hello("0.2.0-dev.3")),
        Admission::Welcome(_)
    ));
    if let Some(older) = PROTOCOL.checked_sub(1) {
        assert_eq!(admit(&policy("0.2.0"), older, &hello("9.0.0")), expected);
    }
}

#[test]
fn a_newer_protocol_or_a_bad_version_is_refused() {
    assert_eq!(
        admit(&policy("0.1.0"), PROTOCOL + 1, &hello("0.1.0")),
        Admission::Refused(close_code::PROTOCOL, "this server is older than the app")
    );
    for bad in ["", "1", "v0.1.0", "latest"] {
        assert!(
            matches!(
                admit(&policy("0.1.0"), PROTOCOL, &hello(bad)),
                Admission::Refused(close_code::POLICY, _)
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn long_versions_are_cut_for_logs() {
    assert_eq!(truncated("0.1.0"), "0.1.0");
    assert_eq!(truncated(&"é".repeat(100)).chars().count(), MAX_VERSION_LEN);
}

/// Over a real socket: the router, the upgrade, the handshake and the
/// session.
mod socket;
