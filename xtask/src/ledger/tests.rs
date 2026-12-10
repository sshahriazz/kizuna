use super::coverage::{ClientFile, Entry, Kind, coverage};
use super::inventory::{self, Phases};
use super::mentions::{Mentions, functions, mentions};
use super::report::{WIDTH, wrap};
use super::*;
use crate::catalog::model::{Catalog, Named};

fn parsed(source: &str) -> syn::File {
    syn::parse_file(source).expect("probe source parses")
}

fn mentions_of(source: &str) -> Mentions {
    mentions(&parsed(source))
}

#[test]
fn mentions_are_code_identifiers_format_captures_and_doc_tags() {
    let m = mentions_of(
        r#"
//! Module docs (catalog entity `Preferences`).
use kizuna_contract_x::{a as b};
/// Names `FETCH` (the catalog's `Message`), and
/// the catalog's `Workspace.kind`; not a tag: catalog's `two words`.
fn r#type() {
    let _ = format!("{x}{{literal}}{y:?}{ 0 }");
    CALL();
}
"#,
    );
    for id in ["kizuna_contract_x", "a", "b", "type", "x", "y", "CALL"] {
        assert!(m.idents.contains(id), "{id} missing: {:?}", m.idents);
    }
    for not in ["literal", "FETCH", "Names", "Module", "doc"] {
        assert!(!m.idents.contains(not), "{not} is not code: {:?}", m.idents);
    }
    assert_eq!(m.tags, ["Preferences", "Message", "Workspace.kind"]);
}

#[test]
fn contract_functions_are_the_free_ones_with_what_their_bodies_name() {
    let file = parsed(
        r#"
pub const PREVIEW_PATH: &str = "/v1/invites/{code}";
pub fn preview_url(base: &str) -> String { format!("{base}{PREVIEW_PATH}") }
pub mod inner { pub fn nested() { super::OTHER; } }
impl Thing { pub fn method() { PREVIEW_PATH; } }
"#,
    );
    let fns = functions("kizuna_contract_directory", &file);
    let got: Vec<(&str, bool)> = fns
        .iter()
        .map(|f| (f.name.as_str(), f.names.contains("PREVIEW_PATH")))
        .collect();
    assert_eq!(got, [("preview_url", true), ("nested", false)]);
    assert!(fns.iter().all(|f| f.krate == "kizuna_contract_directory"));
}

/// Probe catalog: one of each way in (and out).
const CATALOG: &str = r#"
[[context]]
name = "identity"
owns = "x"

[[context]]
name = "directory"
owns = "x"

[[store]]
name = "S"
purpose = "x"

[[entity]]
name = "Profile"
context = "identity"
store = "S"
slice = "1.1"

[[derived]]
name = "display_name"
store = "S"
inputs = ["Profile", "draft"]
slice = "1.1"
definition = "x"

[[derived]]
name = "title"
store = "S"
inputs = ["display_name"]
slice = "1.1"
definition = "x"

[[command]]
name = "identity.update_profile"
context = "identity"
slice = "1.1"
changes = ["Profile"]
idempotent = true

[[command]]
name = "identity.sign_out"
context = "identity"
slice = "1.1"
idempotent = true
http = "/v1/sign-out"

[[event]]
name = "identity.profile_updated"
context = "identity"
slice = "1.1"
updates = "Profile"

[[query]]
name = "identity.fetch_profiles"
context = "identity"
slice = "1.1"
returns = ["Profile"]

[[endpoint]]
name = "directory.preview_invite"
context = "directory"
slice = "1.1"
purpose = "x"
http = "/v1/invites/{code}"

[[endpoint]]
name = "identity.oidc_callback"
context = "identity"
slice = "1.1"
purpose = "x"

[[local]]
name = "draft"
store = "S"
purpose = "x"

[[local]]
name = "Recents"
store = "S"
purpose = "x"
"#;

fn named(krate: &str, ident: &str, value: &str) -> Named {
    Named {
        at: "contracts/x/src/lib.rs:1".to_owned(),
        krate: format!("kizuna_contract_{krate}"),
        ident: ident.to_owned(),
        value: value.to_owned(),
        wire: None,
    }
}

fn file(path: &str, source: &str) -> ClientFile {
    ClientFile {
        path: path.to_owned(),
        mentions: mentions_of(source),
    }
}

/// An entry's kind, name, client path and whether it is read.
type Row = (Kind, String, Option<String>, bool);

/// The probe's coverage and problems.
fn probe(catalog: &Catalog, files: &[ClientFile]) -> (Vec<Row>, Vec<String>) {
    let names = [
        named("identity", "UPDATE_PROFILE", "identity.update_profile"),
        named("identity", "PROFILE_UPDATED", "identity.profile_updated"),
        named("identity", "FETCH_PROFILES", "identity.fetch_profiles"),
        named("identity", "SIGN_OUT_PATH", "/v1/sign-out"),
        named("directory", "PREVIEW_PATH", "/v1/invites/{code}"),
    ];
    let contract =
        parsed(r#"pub fn preview_url(base: &str) -> String { format!("{base}{PREVIEW_PATH}") }"#);
    let fns = functions("kizuna_contract_directory", &contract);
    let (entries, problems) = coverage(catalog, &names, &fns, files);
    let rows = entries
        .iter()
        .map(|e: &Entry<'_>| (e.kind, e.name.to_owned(), e.client.clone(), e.read()))
        .collect();
    (rows, problems)
}

fn client_files() -> Vec<ClientFile> {
    vec![
        file(
            "client/protocol/src/wire.rs",
            r#"
use kizuna_contract_identity::profiles;
/// FETCH_PROFILES in a doc comment is not code.
fn request() { let _ = profiles::UPDATE_PROFILE; }
fn push(kind: &str) { match kind { profiles::PROFILE_UPDATED => {} _ => {} } }
"#,
        ),
        file(
            "client/host-native/src/http.rs",
            r#"
use kizuna_contract_identity::*;
use kizuna_contract_directory::invites::preview_url;
fn go(base: &str) -> String { let _ = preview_url(base); format!("{base}{SIGN_OUT_PATH}") }
"#,
        ),
        file(
            "client/core/src/types.rs",
            r#"
/// A person (the catalog's `Profile`).
pub struct Person;
/// What kind (the catalog's `Profile.kind`).
pub enum Kind {}
"#,
        ),
        // Names identity's const, but not identity's crate: not a path.
        file(
            "client/core/src/audit.rs",
            "use kizuna_contract_audit as audit; fn f() { let _ = FETCH_PROFILES; }",
        ),
    ]
}

#[test]
fn each_kind_finds_its_client_path() {
    let c: Catalog = toml::from_str(CATALOG).expect("probe catalog parses");
    let (rows, problems) = probe(&c, &client_files());
    assert_eq!(problems, Vec::<String>::new());
    let path = |name: &str| {
        rows.iter()
            .find(|r| r.1 == name)
            .and_then(|r| r.2.clone())
            .unwrap_or_default()
    };
    assert_eq!(path("Profile"), "client/core/src/types.rs");
    assert_eq!(
        path("identity.update_profile"),
        "client/protocol/src/wire.rs"
    );
    assert_eq!(
        path("identity.profile_updated"),
        "client/protocol/src/wire.rs"
    );
    // HTTP-only: through its path's const, named in a format string.
    assert_eq!(path("identity.sign_out"), "client/host-native/src/http.rs");
    // Through the contract function built on the path's const.
    assert_eq!(
        path("directory.preview_invite"),
        "client/host-native/src/http.rs"
    );
    // A doc comment, or another crate's file, is no path.
    assert_eq!(path("identity.fetch_profiles"), "");
    for untagged in ["display_name", "title", "draft", "Recents"] {
        assert_eq!(path(untagged), "", "{untagged}");
    }
}

#[test]
fn derived_values_and_local_state_are_read_by_the_catalog_or_the_client() {
    let c: Catalog = toml::from_str(CATALOG).expect("probe catalog parses");
    let (rows, _) = probe(&c, &client_files());
    let read = |name: &str| rows.iter().find(|r| r.1 == name).is_some_and(|r| r.3);
    assert!(read("display_name"), "title takes it as an input");
    assert!(read("draft"), "display_name takes it as an input");
    assert!(!read("title"));
    assert!(!read("Recents"));
    let tagged = [file(
        "client/view/src/recents.rs",
        "/// The catalog's `Recents`.\npub struct R;",
    )];
    let (rows, _) = probe(&c, &tagged);
    assert!(rows.iter().any(|r| r.1 == "Recents" && r.3));
}

#[test]
fn an_endpoint_without_an_http_path_has_none_to_follow() {
    let c: Catalog = toml::from_str(CATALOG).expect("probe catalog parses");
    let (entries, _) = coverage(&c, &[], &[], &[]);
    let no_path: Vec<&str> = entries
        .iter()
        .filter(|e| e.no_path)
        .map(|e| e.name)
        .collect();
    assert_eq!(no_path, ["identity.oidc_callback"]);
}

#[test]
fn a_tag_naming_nothing_in_the_catalog_fails() {
    let c: Catalog = toml::from_str(CATALOG).expect("probe catalog parses");
    let stale = [file(
        "client/core/src/policy.rs",
        "/// Who may (the catalog's `Policy`; also `Nope.field`: the catalog's `Nope.field`).\npub struct P;",
    )];
    let (_, problems) = probe(&c, &stale);
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(
        problems[0]
            .contains("client/core/src/policy.rs: a doc comment names the catalog's `Policy`")
    );
    assert!(problems[1].contains("`Nope.field`"));
}

const INVENTORY: &str = "\
## Shell

| | Item | Shown in | How to get there |
|---|---|---|---|
| ✅ | **Workspace rail** | Workspace rail (`shell.rail`) | F6 |
| ✅ | › icons | Workspace rail (`shell.rail`) | F6 |
| ✅ | **Retention** | Retention (`admin.retention`) | menu |
| ✅ | **Search** | Search (`overlays.search`) | ⌘F |
";

const PLAN: &str = "\
| Status | Step | What |
|---|---|---|
| ⬜ | V2.2 | The shell |
| ⬜ | V4.8 | Search |
| ⬜ | C3.9 | Not a phase |
";

fn phases(toml: &str) -> Phases {
    toml::from_str(toml).expect("probe phases parse")
}

#[test]
fn inventory_items_take_their_screens_phase() {
    let items = inventory::items(INVENTORY);
    let screens: Vec<(&str, &str)> = items
        .iter()
        .map(|i| (i.name.as_str(), i.screen.as_str()))
        .collect();
    assert_eq!(
        screens,
        [
            ("Workspace rail", "shell.rail"),
            ("› icons", "shell.rail"),
            ("Retention", "admin.retention"),
            ("Search", "overlays.search"),
        ]
    );
    let steps = inventory::steps(PLAN);
    assert_eq!(steps.iter().collect::<Vec<_>>(), ["V2.2", "V4.8"]);
    let p = phases(
        "[[screen]]\nv1 = \"shell.rail\"\nphase = \"V2.2\"\n\n[[screen]]\nv1 = \"admin.retention\"\nnotes = \"none yet\"\n",
    );
    let r = inventory::check(&items, &p, &steps);
    assert_eq!(r.problems, Vec::<String>::new());
    assert_eq!((r.items, r.screens, r.phased), (4, 3, 2));
    assert_eq!(
        r.unphased,
        [
            ("admin.retention".to_owned(), "Retention".to_owned(), 1),
            ("overlays.search".to_owned(), "Search".to_owned(), 1),
        ]
    );
}

#[test]
fn broken_inventory_phases_fail() {
    let items = inventory::items(INVENTORY);
    let steps = inventory::steps(PLAN);
    let p = phases(
        "[[screen]]\nv1 = \"shell.rail\"\nphase = \"V2.2\"\n\n\
         [[screen]]\nv1 = \"shell.rail\"\nphase = \"V2.2\"\n\n\
         [[screen]]\nv1 = \"shell.gone\"\nphase = \"V2.2\"\n\n\
         [[screen]]\nv1 = \"overlays.search\"\nphase = \"C3.9\"\n",
    );
    let problems = inventory::check(&items, &p, &steps).problems;
    assert_eq!(problems.len(), 3, "{problems:#?}");
    for needle in [
        "screen shell.rail is listed twice",
        "screen shell.gone is not in the screen inventory",
        "screen overlays.search: phase C3.9 is not a step of docs/CLIENT-WORK.md",
    ] {
        assert!(
            problems.iter().any(|p| p.contains(needle)),
            "{needle}: {problems:#?}"
        );
    }
    assert!(toml::from_str::<Phases>("[[screen]]\nv1 = \"x\"\nstep = \"V2.2\"\n").is_err());
    let p = phases(
        "[[item]]\nv1 = \"shell.rail\"\nname = \"› gone\"\n\n\
         [[item]]\nv1 = \"shell.rail\"\nname = \"› icons\"\nphase = \"V9.9\"\n\n\
         [[item]]\nv1 = \"shell.rail\"\nname = \"› icons\"\n",
    );
    let problems = inventory::check(&items, &p, &steps).problems;
    assert_eq!(problems.len(), 3, "{problems:#?}");
    for needle in [
        "item shell.rail › gone is not in the screen inventory",
        "item shell.rail › icons: phase V9.9 is not a step",
        "item shell.rail › icons is listed twice",
    ] {
        assert!(
            problems.iter().any(|p| p.contains(needle)),
            "{needle}: {problems:#?}"
        );
    }
}

#[test]
fn an_item_overrides_its_screens_phase() {
    let items = inventory::items(INVENTORY);
    let steps = inventory::steps(PLAN);
    // The rail is V2.2 but its icons have no step; search has its own.
    let p = phases(
        "[[screen]]\nv1 = \"shell.rail\"\nphase = \"V2.2\"\n\n\
         [[item]]\nv1 = \"shell.rail\"\nname = \"› icons\"\nnotes = \"no step\"\n\n\
         [[item]]\nv1 = \"overlays.search\"\nname = \"Search\"\nphase = \"V4.8\"\n",
    );
    let r = inventory::check(&items, &p, &steps);
    assert_eq!(r.problems, Vec::<String>::new());
    assert_eq!(r.phased, 2);
    assert_eq!(
        r.unphased,
        [
            ("admin.retention".to_owned(), "Retention".to_owned(), 1),
            ("shell.rail".to_owned(), "› icons".to_owned(), 1),
        ]
    );
}

#[test]
fn the_real_inventory_phases_are_consistent() {
    let root = crate::catalog::root().expect("root");
    let r = inventory_report(&root).expect("the inventory, its phases and the plan read");
    assert_eq!(r.problems, Vec::<String>::new());
    assert!(r.phased > 0 && r.phased <= r.items);
}

#[test]
fn long_lists_wrap_under_their_head() {
    let items: Vec<String> = (0..30).map(|i| format!("identity.op_{i}")).collect();
    let lines = wrap("  command identity (30): ", &items);
    assert!(lines.len() > 1, "{lines:#?}");
    assert!(lines.iter().all(|l| l.chars().count() <= WIDTH));
    assert!(lines[0].starts_with("  command identity (30): identity.op_0,"));
    assert!(lines[1].starts_with("    identity.op_"));
    assert!(lines.last().is_some_and(|l| l.ends_with("identity.op_29")));
    assert_eq!(wrap("  local (0): ", &[]), ["  local (0): none"]);
}

#[test]
fn client_code_is_client_features_and_the_desktop_app() {
    for yes in ["client/core", "features/chat", "apps/kizuna-desktop"] {
        assert!(is_client(yes), "{yes}");
    }
    for no in [
        "apps/kizuna",
        "contracts/identity",
        "client",
        "client/a/b",
        "modules/x",
    ] {
        assert!(!is_client(no), "{no}");
    }
}
