//! Golden files: the wire bytes of one sample of every frame kind. A change
//! to the schema that changes the bytes fails here; once the protocol is
//! frozen (the first tester build) that is a breaking change.
//! `UPDATE_GOLDEN=1 cargo test -p kizuna-contract-envelope` rewrites them.

use std::path::PathBuf;

use super::v1::{control, reply};
use super::*;

fn id(n: u8) -> Vec<u8> {
    // A UUIDv7-shaped 16 bytes.
    let mut b = vec![
        0x01, 0x93, 0x8a, 0x5c, 0x7e, 0x00, 0x70, 0x00, 0x80, 0, 0, 0, 0, 0, 0, 0,
    ];
    b[15] = n;
    b
}

/// One sample of every frame kind, by golden file name.
pub(crate) fn samples() -> Vec<(&'static str, Frame)> {
    let control = |action| {
        frame(Body::Control(Control {
            action: Some(action),
        }))
    };
    vec![
        (
            "hello",
            frame(Body::Hello(Hello {
                client_version: "0.1.0".into(),
                device: Some(Device {
                    platform: "macos".into(),
                    os_version: "26.2".into(),
                    channel: "dev".into(),
                }),
                session_token: vec![],
                resume_token: vec![],
                last_session_seq: 0,
            })),
        ),
        (
            "hello-resume",
            frame(Body::Hello(Hello {
                client_version: "0.1.0".into(),
                device: None,
                session_token: b"session-token".to_vec(),
                resume_token: b"resume-token".to_vec(),
                last_session_seq: 4_211,
            })),
        ),
        (
            "welcome",
            frame(Body::Welcome(Welcome {
                protocol: 0,
                server_version: "0.1.0 (be7c22b)".into(),
                min_client_version: "0.1.0".into(),
                heartbeat_interval_ms: 25_000,
                session_id: id(1),
                resync: true,
                principal_id: vec![],
                resume_token: vec![],
                resumed: false,
                replay_last_seq: 0,
                presence_kept: false,
            })),
        ),
        (
            "welcome-signed-in",
            frame(Body::Welcome(Welcome {
                protocol: 0,
                server_version: "0.1.0 (be7c22b)".into(),
                min_client_version: "0.1.0".into(),
                heartbeat_interval_ms: 25_000,
                session_id: id(1),
                resync: false,
                principal_id: id(5),
                resume_token: vec![0x5a; 32],
                resumed: false,
                replay_last_seq: 0,
                presence_kept: false,
            })),
        ),
        (
            "welcome-resumed",
            frame(Body::Welcome(Welcome {
                protocol: 0,
                server_version: "0.1.0 (be7c22b)".into(),
                min_client_version: "0.1.0".into(),
                heartbeat_interval_ms: 25_000,
                session_id: id(1),
                resync: false,
                principal_id: id(5),
                resume_token: vec![0x5b; 32],
                resumed: true,
                replay_last_seq: 4_214,
                presence_kept: false,
            })),
        ),
        (
            "command",
            frame(Body::Command(Command {
                req_id: 7,
                idempotency_key: vec![0xab; 16],
                trace: Some(TraceContext {
                    traceparent: "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".into(),
                    tracestate: String::new(),
                }),
                r#type: "messaging.send".into(),
                payload: vec![0x0a, 0x02, 0x68, 0x69],
            })),
        ),
        (
            "reply-ok",
            frame(Body::Reply(Reply {
                req_id: 7,
                result: Some(reply::Result::Ok(prost_types::Any {
                    type_url: "type.googleapis.com/kizuna.messaging.v1.SendResult".into(),
                    value: vec![0x08, 0x2a],
                })),
            })),
        ),
        (
            "reply-error",
            frame(Body::Reply(Reply {
                req_id: 8,
                result: Some(reply::Result::Error(Error {
                    code: ErrorCode::RateLimited.into(),
                    message: "Slow down".into(),
                    retry_after_ms: 1_500,
                    error_id: "01938a5c7e0070008000000000000002".into(),
                })),
            })),
        ),
        (
            "event",
            frame(Body::Event(Event {
                session_seq: 4_212,
                scope: Some(Scope {
                    workspace_id: id(2),
                    channel_id: id(3),
                }),
                channel_seq: 981,
                r#type: "messaging.MessageCreated".into(),
                payload: vec![0x12, 0x03, 0x68, 0x65, 0x79],
            })),
        ),
        (
            "heartbeat",
            frame(Body::Heartbeat(Heartbeat {
                heads: vec![
                    ChannelHead {
                        channel_id: id(3),
                        seq: 981,
                    },
                    ChannelHead {
                        channel_id: id(4),
                        seq: 12,
                    },
                ],
            })),
        ),
        (
            "control-reconnect",
            control(control::Action::Reconnect(Reconnect { after_ms: 30_000 })),
        ),
        (
            "control-resync",
            control(control::Action::Resync(Resync {
                scope: Some(Scope {
                    workspace_id: id(2),
                    channel_id: vec![],
                }),
            })),
        ),
        (
            "control-rate-limited",
            control(control::Action::RateLimited(RateLimited {
                retry_after_ms: 2_000,
                command_class: "messaging.send".into(),
            })),
        ),
        (
            "control-update-required",
            control(control::Action::UpdateRequired(UpdateRequired {
                min_client_version: "0.2.0".into(),
                release_url: "https://github.com/sshahriazz/kizuna/releases".into(),
                protocol: 0,
            })),
        ),
        (
            "control-signed-out",
            control(control::Action::SignedOut(SignedOut {
                reason: SignedOutReason::Revoked.into(),
            })),
        ),
    ]
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("golden")
        .join(format!("{name}.bin"))
}

#[test]
fn every_frame_kind_matches_its_golden_bytes_and_round_trips() {
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    let mut kinds = std::collections::HashSet::new();
    for (name, frame) in samples() {
        kinds.insert(std::mem::discriminant(frame.body.as_ref().unwrap()));
        let bytes = encode(&frame);
        if update {
            std::fs::write(path(name), &bytes).unwrap();
            continue;
        }
        let golden = std::fs::read(path(name))
            .unwrap_or_else(|_| panic!("golden/{name}.bin is missing: run with UPDATE_GOLDEN=1"));
        assert_eq!(
            bytes, golden,
            "{name}: the wire bytes changed (a breaking change once the protocol is frozen)"
        );
        assert_eq!(decode(&golden).unwrap(), frame, "{name} round-trips");
    }
    assert_eq!(kinds.len(), 7, "a sample of every frame body");
}

#[test]
fn oversized_empty_and_garbage_frames_are_refused() {
    assert_eq!(
        decode(&vec![0; MAX_FRAME_BYTES + 1]),
        Err(DecodeError::TooLarge(MAX_FRAME_BYTES + 1))
    );
    assert_eq!(decode(&[]), Err(DecodeError::Empty));
    assert!(matches!(
        decode(&[0xff, 0xff, 0xff]),
        Err(DecodeError::Malformed(_))
    ));
}

/// The fuzzer's stable cousin (the real one is `fuzz/`, on CI): random bytes,
/// and golden frames with bytes flipped, cut or spliced, never panic.
#[test]
fn decoding_arbitrary_bytes_never_panics() {
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move || {
        // xorshift64*
        seed ^= seed >> 12;
        seed ^= seed << 25;
        seed ^= seed >> 27;
        seed.wrapping_mul(0x2545_f491_4f6c_dd1d)
    };
    let goldens: Vec<Vec<u8>> = samples().iter().map(|(_, f)| encode(f)).collect();
    for i in 0..200_000u32 {
        let r = next();
        let mut bytes = if i % 2 == 0 {
            let len = (r % 96) as usize;
            (0..len).map(|_| next() as u8).collect()
        } else {
            goldens[(r % goldens.len() as u64) as usize].clone()
        };
        if !bytes.is_empty() {
            for _ in 0..=(r >> 8) % 4 {
                let at = (next() % bytes.len() as u64) as usize;
                match next() % 3 {
                    0 => bytes[at] ^= 1 << (next() % 8),
                    1 => bytes.truncate(at),
                    _ => bytes.insert(at, next() as u8),
                }
                if bytes.is_empty() {
                    break;
                }
            }
        }
        if let Ok(frame) = decode(&bytes) {
            // Whatever decodes, re-encodes.
            let _ = encode(&frame);
        }
    }
}
