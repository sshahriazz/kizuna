//! The portable check over a small cargo-metadata fixture: members core,
//! store, engine, protocol, view and rich-text (portable), host-native and session (not); registry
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
    assert_eq!(counts.crates.len(), 6);
    // tokio (from core), core (from store, engine, protocol and view),
    // store (from engine and view), engine (from view).
    assert_eq!(counts.dependencies, 4);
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
    // So do the engine, protocol and view, directly (the shortest path).
    for through in [
        "kizuna-client-engine",
        "kizuna-client-protocol",
        "kizuna-client-view",
    ] {
        assert!(
            found.iter().any(|p| p.contains(&format!(
                "{through} (portable) → kizuna-client-core → gpui-pre"
            ))),
            "{through}: {found:?}"
        );
    }
    assert_eq!(found.len(), 5, "{found:?}");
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
fn tokio_sync_is_fine_everything_else_is_not() {
    let mut meta = fixture();
    tokio_features(&mut meta, "kizuna-client-core", &["sync"]);
    assert!(problems(&meta).is_empty());
    for feature in [
        "rt",
        "net",
        "rt-multi-thread",
        "full",
        "time",
        "fs",
        "macros",
    ] {
        let mut meta = fixture();
        tokio_features(&mut meta, "kizuna-client-core", &["sync", feature]);
        let found = problems(&meta);
        assert!(
            found.iter().any(|p| {
                let (head, _) = p.split_once(": a runtime").unwrap();
                head.starts_with("kizuna-client-core (portable): tokio with ")
                    && head.contains(&format!("`{feature}`"))
            }),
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
fn malformed_markers_are_reported() {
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
fn names_lists_the_portable_crates_sorted_or_every_malformed_marker() {
    let meta = fixture();
    assert_eq!(
        names(&parse(&meta).unwrap()).unwrap(),
        [
            "kizuna-client-core",
            "kizuna-client-engine",
            "kizuna-client-protocol",
            "kizuna-client-store",
            "kizuna-client-view",
            "kizuna-rich-text"
        ]
    );
    let mut meta = fixture();
    package(&mut meta, "kizuna-client-host-native")["metadata"] =
        json!({ "kizuna": { "portable": "yes" } });
    package(&mut meta, "kizuna-session")["metadata"] = json!({ "kizuna": { "portabel": true } });
    let malformed = names(&parse(&meta).unwrap()).unwrap_err();
    assert_eq!(malformed.len(), 2, "{malformed:?}");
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

/// Adds registry package `name` with `features` and a tokio dependency
/// entry asking for nothing (`default-features = false`), resolved to the
/// fixture's tokio.
fn tokio_wrapper(meta: &mut Value, name: &str, features: Value) {
    let tokio = id(meta, "tokio");
    let id = format!("registry+https://github.com/rust-lang/crates.io-index#{name}@0.1.0");
    meta["packages"].as_array_mut().unwrap().push(json!({
        "name": name, "id": id, "manifest_path": "/r/Cargo.toml", "metadata": null,
        "features": features,
        "dependencies": [{
            "name": "tokio", "kind": null, "rename": null, "optional": false,
            "uses_default_features": false, "features": [], "target": null
        }]
    }));
    meta["resolve"]["nodes"].as_array_mut().unwrap().push(json!({
        "id": id,
        "deps": [{ "name": "tokio", "pkg": tokio, "dep_kinds": [{ "kind": null, "target": null }] }]
    }));
}

/// Adds a normal dependency entry on `dep` to `from`'s manifest.
fn declare(meta: &mut Value, from: &str, dep: &str, features: &[&str]) {
    package(meta, from)["dependencies"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "name": dep, "kind": null, "rename": null, "optional": false,
            "features": features, "target": null
        }));
}

#[test]
fn a_third_party_feature_turning_on_tokio_net_is_refused() {
    // tokio-stream: `net = ["tokio/net"]`; core asks for tokio-stream[net].
    let mut meta = fixture();
    tokio_wrapper(&mut meta, "tokio-stream", json!({ "net": ["tokio/net"] }));
    edge(&mut meta, "kizuna-client-core", "tokio-stream", None);
    declare(&mut meta, "kizuna-client-core", "tokio-stream", &["net"]);
    let found = problems(&meta);
    assert!(
        found.iter().any(
            |p| p.starts_with("kizuna-client-core (portable) → tokio-stream: tokio with `net`")
        ),
        "{found:?}"
    );
    // Without the feature, nothing asks for `net`.
    let mut meta = fixture();
    tokio_wrapper(&mut meta, "tokio-stream", json!({ "net": ["tokio/net"] }));
    edge(&mut meta, "kizuna-client-core", "tokio-stream", None);
    declare(&mut meta, "kizuna-client-core", "tokio-stream", &[]);
    assert!(problems(&meta).is_empty(), "{:?}", problems(&meta));
}

#[test]
fn a_default_feature_of_a_third_party_crate_counts() {
    // tokio-util: `default = ["rt"]`, `rt = ["tokio/rt"]`.
    let mut meta = fixture();
    tokio_wrapper(
        &mut meta,
        "tokio-util",
        json!({ "default": ["rt"], "rt": ["tokio/rt"] }),
    );
    edge(&mut meta, "kizuna-rich-text", "tokio-util", None);
    declare(&mut meta, "kizuna-rich-text", "tokio-util", &[]);
    let found = problems(&meta);
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("kizuna-rich-text (portable) → tokio-util: tokio with `rt`")),
        "{found:?}"
    );
}

#[test]
fn a_renamed_tokio_key_in_a_feature_is_followed() {
    let mut meta = fixture();
    let deps = package(&mut meta, "kizuna-client-core")["dependencies"]
        .as_array_mut()
        .unwrap();
    deps[0]["rename"] = json!("rt");
    package(&mut meta, "kizuna-client-core")["features"] = json!({ "live": ["rt/net"] });
    let found = problems(&meta);
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("kizuna-client-core (portable): tokio with `net`")),
        "{found:?}"
    );
}

#[test]
fn tokio_features_within_tokio_are_followed() {
    // core asks for `full`; tokio's own table turns on the rest, all
    // reported against core.
    let mut meta = fixture();
    tokio_features(&mut meta, "kizuna-client-core", &["full"]);
    let found = problems(&meta);
    assert!(
        found.iter().any(|p| p.starts_with(
            "kizuna-client-core (portable): tokio with `full`, `net`, `rt`, `rt-multi-thread`:"
        )),
        "{found:?}"
    );
}

#[test]
fn shipped_members_are_the_portable_crates_and_what_they_reach() {
    let names = |ids: &BTreeSet<String>| -> Vec<String> {
        ids.iter()
            .map(|i| i.rsplit('#').next().unwrap().to_owned())
            .collect()
    };
    let mut meta = fixture();
    let (_, counts) = check(&parse(&meta).unwrap());
    assert_eq!(
        names(&counts.shipped_members),
        [
            "kizuna-client-core@0.1.0",
            "kizuna-client-engine@0.1.0",
            "kizuna-client-protocol@0.1.0",
            "kizuna-rich-text@0.1.0",
            "kizuna-client-store@0.1.0",
            "kizuna-client-view@0.1.0"
        ]
    );
    // A non-portable member a portable crate reaches ships too.
    edge(
        &mut meta,
        "kizuna-rich-text",
        "kizuna-client-host-native",
        None,
    );
    let (_, counts) = check(&parse(&meta).unwrap());
    assert!(names(&counts.shipped_members).contains(&"kizuna-client-host-native@0.1.0".to_owned()));
}
