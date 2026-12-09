//! The portable check over a small cargo-metadata fixture: members core,
//! store and rich-text (portable), host-native and session (not); registry
//! crates gpui-pre, keyring, tokio and rustls. Each test patches it.

use serde_json::{Value, json};

use super::*;
use crate::boundaries::workspace::parse;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixture.json")).unwrap()
}

fn id(meta: &Value, name: &str) -> String {
    meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no package {name}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn package<'a>(meta: &'a mut Value, name: &str) -> &'a mut Value {
    meta["packages"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["name"] == name)
        .unwrap()
}

/// Adds a resolved edge `from → to` of `kind` (`None` is normal).
fn edge(meta: &mut Value, from: &str, to: &str, kind: Option<&str>) {
    let (from, to) = (id(meta, from), id(meta, to));
    let node = meta["resolve"]["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["id"] == from.as_str())
        .unwrap();
    node["deps"].as_array_mut().unwrap().push(json!({
        "name": "renamed_key",
        "pkg": to,
        "dep_kinds": [{ "kind": kind, "target": null }]
    }));
}

/// Sets the features `name` declares on its first tokio entry.
fn tokio_features(meta: &mut Value, name: &str, features: &[&str]) {
    let deps = package(meta, name)["dependencies"].as_array_mut().unwrap();
    let tokio = deps.iter_mut().find(|d| d["name"] == "tokio").unwrap();
    tokio["features"] = json!(features);
}

fn problems(meta: &Value) -> Vec<String> {
    check(&parse(meta).unwrap()).0
}

#[test]
fn the_fixture_passes() {
    let meta = fixture();
    assert!(problems(&meta).is_empty(), "{:?}", problems(&meta));
    let (_, counts) = check(&parse(&meta).unwrap());
    assert_eq!(counts.crates.len(), 3);
    // tokio (from core) and core (from store).
    assert_eq!(counts.dependencies, 2);
}

#[test]
fn a_gpui_dependency_in_core_fails() {
    let mut meta = fixture();
    edge(&mut meta, "kizuna-client-core", "gpui-pre", None);
    let found = problems(&meta);
    let core: Vec<_> = found
        .iter()
        .filter(|p| p.starts_with("kizuna-client-core (portable)"))
        .collect();
    assert_eq!(core.len(), 1, "{found:?}");
    assert!(core[0].contains("kizuna-client-core (portable) → gpui-pre: GPUI;"));
    // Store reaches it through core.
    assert!(
        found
            .iter()
            .any(|p| p.contains("kizuna-client-store (portable) → kizuna-client-core → gpui-pre"))
    );
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn a_banned_crate_deeper_down_names_the_path() {
    let mut meta = fixture();
    edge(&mut meta, "kizuna-client-core", "keyring", None);
    let found = problems(&meta);
    assert!(
        found.iter().any(|p| p.contains(
            "kizuna-client-store (portable) → kizuna-client-core → keyring: the OS keychain"
        )),
        "{found:?}"
    );
}

#[test]
fn a_portable_crate_on_host_native_fails() {
    let mut meta = fixture();
    edge(
        &mut meta,
        "kizuna-client-store",
        "kizuna-client-host-native",
        None,
    );
    let found = problems(&meta);
    let via_host = "kizuna-client-store (portable) → kizuna-client-host-native →";
    assert!(
        found
            .iter()
            .any(|p| p.contains(&format!("{via_host} keyring")))
    );
    assert!(
        found
            .iter()
            .any(|p| p.contains(&format!("{via_host} rustls")))
    );
    // Host-native's tokio has `rt` and `net`.
    assert!(
        found
            .iter()
            .any(|p| p.contains("→ kizuna-client-host-native: tokio with `net`, `rt`")),
        "{found:?}"
    );
}

#[test]
fn dev_and_build_edges_are_not_followed() {
    let mut meta = fixture();
    edge(&mut meta, "kizuna-client-core", "gpui-pre", Some("dev"));
    edge(&mut meta, "kizuna-client-core", "rustls", Some("build"));
    assert!(problems(&meta).is_empty(), "{:?}", problems(&meta));
}

#[test]
fn non_portable_crates_may_use_anything() {
    let mut meta = fixture();
    edge(&mut meta, "kizuna-session", "keyring", None);
    // The fixture already has host → keyring, rustls, tokio `rt`/`net` and
    // session → gpui-pre.
    assert!(problems(&meta).is_empty(), "{:?}", problems(&meta));
}

#[test]
fn tokio_sync_is_fine_rt_and_net_are_not() {
    let mut meta = fixture();
    tokio_features(&mut meta, "kizuna-client-core", &["sync"]);
    assert!(problems(&meta).is_empty());
    for feature in ["rt", "net", "rt-multi-thread", "full"] {
        let mut meta = fixture();
        tokio_features(&mut meta, "kizuna-client-core", &["sync", feature]);
        let found = problems(&meta);
        assert!(
            found.iter().any(|p| p.starts_with(&format!(
                "kizuna-client-core (portable): tokio with `{feature}`"
            ))),
            "{feature}: {found:?}"
        );
    }
    let mut meta = fixture();
    tokio_features(&mut meta, "kizuna-client-core", &["rt"]);
    let found = problems(&meta);
    assert!(
        found.iter().any(|p| p
            .starts_with("kizuna-client-store (portable) → kizuna-client-core: tokio with `rt`")),
        "{found:?}"
    );
}

#[test]
fn an_inactive_optional_tokio_entry_is_ignored() {
    let mut meta = fixture();
    package(&mut meta, "kizuna-rich-text")["dependencies"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "name": "tokio", "kind": null, "rename": null, "optional": true,
            "features": ["rt", "net"], "target": null
        }));
    assert!(problems(&meta).is_empty(), "{:?}", problems(&meta));
    // Once something turns it on, the edge is there and it counts.
    edge(&mut meta, "kizuna-rich-text", "tokio", None);
    assert_eq!(problems(&meta).len(), 1, "{:?}", problems(&meta));
}

#[test]
fn a_feature_turning_on_tokio_net_is_refused() {
    for enables in ["tokio/net", "tokio?/rt"] {
        let mut meta = fixture();
        package(&mut meta, "kizuna-client-core")["features"] = json!({ "live": [enables] });
        let found = problems(&meta);
        assert!(
            found
                .iter()
                .any(|p| p.starts_with("kizuna-client-core (portable): tokio with")),
            "{enables}: {found:?}"
        );
    }
    let mut meta = fixture();
    package(&mut meta, "kizuna-client-core")["features"] = json!({ "s": ["tokio/sync"] });
    assert!(problems(&meta).is_empty());
}

#[test]
fn the_marker_is_strict() {
    let cases = [
        (json!({ "kizuna": { "portable": "yes" } }), true),
        (json!({ "kizuna": { "portabel": true } }), true),
        (Value::Null, false),
        (json!({ "kizuna": { "portable": false } }), false),
    ];
    for (metadata, malformed) in cases {
        let mut meta = fixture();
        package(&mut meta, "kizuna-client-host-native")["metadata"] = metadata.clone();
        let found = problems(&meta);
        assert_eq!(
            found
                .iter()
                .any(|p| p.starts_with("kizuna-client-host-native: [package.metadata.kizuna]")),
            malformed,
            "{metadata}: {found:?}"
        );
        assert_eq!(found.len(), usize::from(malformed), "{metadata}: {found:?}");
    }
}

#[test]
fn the_adr_038_crates_keep_their_mark() {
    for metadata in [Value::Null, json!({ "kizuna": { "portable": false } })] {
        let mut meta = fixture();
        package(&mut meta, "kizuna-client-core")["metadata"] = metadata;
        let found = problems(&meta);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("kizuna-client-core: must exist and carry"));
    }
}

#[test]
fn banned_names_match_either_spelling() {
    assert_eq!(banned("gpui_platform"), Some("GPUI's platform layer"));
    assert_eq!(banned("gpui-pre-platform"), Some("GPUI's platform layer"));
    assert_eq!(banned("tokio_rustls"), Some("TLS (sockets)"));
    assert_eq!(banned("tokio"), None);
    assert_eq!(banned("mio"), None, "unified with the server's tokio");
}
