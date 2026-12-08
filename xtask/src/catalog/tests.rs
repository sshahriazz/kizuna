use super::model::named_in;
use super::*;

/// A small catalog every rule accepts. Probes append to it or edit it.
const GOOD: &str = r#"
[[context]]
name = "identity"
owns = "people"

[[context]]
name = "messaging"
owns = "messages"

[[store]]
name = "PeopleStore"
purpose = "people"

[[store]]
name = "ChatStore"
purpose = "messages"

[[entity]]
name = "Profile"
context = "identity"
store = "PeopleStore"
slice = "1.1"
fields = ["id", "name"]

[[entity]]
name = "Message"
context = "messaging"
store = "ChatStore"
slice = "2.1"

[[derived]]
name = "unread"
store = "ChatStore"
inputs = ["Message", "draft_text"]
slice = "2.1"
definition = "messages after the read position"

[[command]]
name = "messaging.send_message"
context = "messaging"
slice = "2.1"
changes = ["Message"]
emits = ["messaging.message_posted"]
idempotent = true

[[event]]
name = "messaging.message_posted"
context = "messaging"
slice = "2.1"
updates = "Message"

[[query]]
name = "identity.fetch_profiles"
context = "identity"
slice = "1.1"
returns = ["Profile"]
paging = "none"

[[endpoint]]
name = "identity.me"
context = "identity"
slice = "1.1"
purpose = "who am I"

[[local]]
name = "draft_text"
store = "ChatStore"
purpose = "the composer's text"
"#;

/// Slices 1.1 (done), 2.1 and 3.1; the milestone delivers 3.1 before 2.1.
const ROADMAP: &str = "\
# Roadmap

## Delivery order

| Status | Step | Slices, in order | Check |
|---|---|---|---|
| ⬜ To do | **Milestone A** | 3.1 → 2.1 | demo |

## Slices

| Status | Slice | Title | Items | Contracts |
|---|---|---|---|---|
| ✅ Done | 1.1 | First | a | b |
| ⬜ To do | 2.1 | Second | a | b |
| ⬜ To do | 3.1 | Third | a | b |
";

fn catalog(toml: &str) -> Catalog {
    toml::from_str(toml).expect("probe catalog parses")
}

fn roadmap() -> Roadmap {
    Roadmap::parse(ROADMAP).expect("probe roadmap parses")
}

/// The good catalog with `from` replaced by `to` (which must change it).
fn edited(from: &str, to: &str) -> Catalog {
    assert!(GOOD.contains(from), "probe edit {from:?} matches nothing");
    catalog(&GOOD.replacen(from, to, 1))
}

fn named(value: &str, wire: Option<Wire>) -> Named {
    Named {
        at: "contracts/x/src/lib.rs:1".to_owned(),
        value: value.to_owned(),
        wire,
    }
}

fn assert_one(problems: &[String], needle: &str) {
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(problems[0].contains(needle), "{problems:#?}");
}

#[test]
fn the_good_probe_passes_every_rule() {
    let names = [
        named("messaging.send_message", Some(Wire::Command)),
        named("identity.fetch_profiles", Some(Wire::Command)),
        named("messaging.message_posted", Some(Wire::Event)),
        named("identity.me", None),
        named("member.banned", None),
    ];
    assert_eq!(
        check(&catalog(GOOD), &roadmap(), &names),
        Vec::<String>::new()
    );
}

#[test]
fn unknown_keys_and_wrong_types_are_refused() {
    assert!(toml::from_str::<Catalog>(&GOOD.replacen("paging =", "pagination =", 1)).is_err());
    assert!(
        toml::from_str::<Catalog>(&GOOD.replacen("idempotent = true", "idempotent = 1", 1))
            .is_err()
    );
    assert!(toml::from_str::<Catalog>(&format!("{GOOD}\n[[screen]]\nname = \"x\"\n")).is_err());
}

#[test]
fn a_name_defined_twice_fails() {
    let twice = format!(
        "{GOOD}\n[[local]]\nname = \"Profile\"\nstore = \"PeopleStore\"\npurpose = \"x\"\n"
    );
    assert_one(&consistent(&catalog(&twice)), "Profile is defined twice");
    let store = format!("{GOOD}\n[[store]]\nname = \"ChatStore\"\npurpose = \"again\"\n");
    assert_one(
        &consistent(&catalog(&store)),
        "store ChatStore is defined twice",
    );
}

#[test]
fn every_kind_of_dangling_reference_fails() {
    let cases = [
        (
            "context = \"identity\"\nstore",
            "context = \"nobody\"\nstore",
            "unknown context nobody",
        ),
        (
            "store = \"PeopleStore\"\nslice",
            "store = \"NoStore\"\nslice",
            "unknown store NoStore",
        ),
        (
            "\"Message\", \"draft_text\"",
            "\"Message\", \"ghost\"",
            "unknown input ghost",
        ),
        (
            "changes = [\"Message\"]",
            "changes = [\"Ghost\"]",
            "changes unknown entity Ghost",
        ),
        (
            "emits = [\"messaging.message_posted\"]",
            "emits = [\"Message\"]",
            "emits unknown event Message",
        ),
        (
            "updates = \"Message\"",
            "updates = \"unread\"",
            "updates unknown entity unread",
        ),
        (
            "returns = [\"Profile\"]",
            "returns = [\"identity.me\"]",
            "returns unknown entity identity.me",
        ),
        (
            "store = \"ChatStore\"\npurpose = \"the",
            "store = \"Nope\"\npurpose = \"the",
            "local draft_text: unknown store Nope",
        ),
    ];
    for (from, to, needle) in cases {
        assert_one(&consistent(&edited(from, to)), needle);
    }
}

#[test]
fn a_slice_missing_from_the_roadmap_fails() {
    let c = edited("slice = \"2.1\"\nupdates", "slice = \"9.9\"\nupdates");
    assert_one(
        &slices_exist(&c, &roadmap()),
        "event messaging.message_posted: slice 9.9 is not in the ROADMAP",
    );
}

#[test]
fn the_roadmap_orders_done_slices_then_the_chains_then_the_table() {
    let rm = roadmap();
    assert_eq!(rm.position["1.1"], 0);
    assert_eq!(rm.position["3.1"], 1);
    assert_eq!(rm.position["2.1"], 2);
    assert!(rm.done["1.1"] && !rm.done["2.1"]);
    assert!(Roadmap::parse("| ✅ Done | 1.1 | x | y | z |").is_err());
}

#[test]
fn using_something_from_a_later_slice_fails() {
    // 3.1 is delivered before 2.1, so a 3.1 command can't change a 2.1 entity.
    let c = edited("slice = \"2.1\"\nchanges", "slice = \"3.1\"\nchanges");
    let problems = in_delivery_order(&c, &roadmap());
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(problems[0].contains(
        "command messaging.send_message (slice 3.1) uses Message, which only arrives in slice 2.1"
    ));
    assert!(problems[1].contains("uses messaging.message_posted"));
    // A query in the done slice 1.1 returning a 2.1 entity, likewise.
    let c = edited("returns = [\"Profile\"]", "returns = [\"Message\"]");
    assert_one(
        &in_delivery_order(&c, &roadmap()),
        "query identity.fetch_profiles (slice 1.1) uses Message",
    );
    // Local state is there from the start: a 1.1 derived value may read it.
    let c = edited(
        "inputs = [\"Message\", \"draft_text\"]\nslice = \"2.1\"",
        "inputs = [\"draft_text\"]\nslice = \"1.1\"",
    );
    assert!(in_delivery_order(&c, &roadmap()).is_empty());
}

#[test]
fn an_empty_store_or_an_idle_context_fails() {
    let store = format!("{GOOD}\n[[store]]\nname = \"EmptyStore\"\npurpose = \"x\"\n");
    assert_one(
        &nothing_dead(&catalog(&store)),
        "store EmptyStore: holds no",
    );
    let context = format!("{GOOD}\n[[context]]\nname = \"audit\"\nowns = \"x\"\n");
    assert_one(
        &nothing_dead(&catalog(&context)),
        "context audit: owns nothing",
    );
}

#[test]
fn an_entity_nothing_delivers_fails_unless_it_is_protocol() {
    let orphan = "\n[[entity]]\nname = \"Orphan\"\ncontext = \"identity\"\nstore = \"PeopleStore\"\nslice = \"1.1\"\n";
    let c = catalog(&format!("{GOOD}{orphan}"));
    assert_one(&nothing_dead(&c), "entity Orphan: no query returns it");
    let c = catalog(&format!("{GOOD}{orphan}protocol = true\n"));
    assert!(nothing_dead(&c).is_empty());
    // Each way in counts: here only the derived value reads Message.
    let c = edited("updates = \"Message\"", "updates = \"Profile\"");
    let c = Catalog {
        command: Vec::new(),
        ..c
    };
    assert!(nothing_dead(&c).is_empty(), "{:#?}", nothing_dead(&c));
}

#[test]
fn contract_names_must_be_catalog_entries_of_their_kind() {
    let c = catalog(GOOD);
    let unknown = [named("messaging.edit_message", Some(Wire::Command))];
    assert_one(
        &contract_names_resolve(&c, &unknown),
        "the catalog doesn't define it",
    );
    let event_as_command = [named("messaging.message_posted", Some(Wire::Command))];
    assert_one(
        &contract_names_resolve(&c, &event_as_command),
        "should be a command or query; the catalog has it as event",
    );
    let query_as_event = [named("identity.fetch_profiles", Some(Wire::Event))];
    assert_one(
        &contract_names_resolve(&c, &query_as_event),
        "should be an event",
    );
    let entity = [named("messaging.unread", None)];
    assert_one(&contract_names_resolve(&c, &entity), "messaging.unread");
}

#[test]
fn op_names_are_read_with_their_doc_comment_kind() {
    let source = r#"
/// `Command.type`: [`SendMessage`] → [`MessageSent`]
/// (needs post).
pub const SEND_MESSAGE: &str = "messaging.send_message";
/// `Event.type`: [`MessagePosted`].
#[doc(alias = "posted")]
pub const MESSAGE_POSTED: &str = "messaging.message_posted";
/// Event: a thing (no wire marker).
pub const THING: &str =
    "identity.thing_happened";
/// Not an op name.
pub const ANY: &str = "type.googleapis.com/kizuna.messaging.v1.Sent";
pub const LIMIT: usize = 3;
pub const PLAIN: &str = "Write something first.";

#[cfg(test)]
mod tests { const T: &str = "messaging.not_real"; }
"#;
    let found = named_in("lib.rs", source);
    let got: Vec<(&str, Option<Wire>)> = found.iter().map(|n| (n.value.as_str(), n.wire)).collect();
    assert_eq!(
        got,
        [
            ("messaging.send_message", Some(Wire::Command)),
            ("messaging.message_posted", Some(Wire::Event)),
            ("identity.thing_happened", None),
        ]
    );
    assert_eq!(found[0].at, "lib.rs:4");
}

#[test]
fn the_real_catalog_passes() {
    assert!(run().expect("check-catalog runs"));
}
