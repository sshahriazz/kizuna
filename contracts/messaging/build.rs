//! Compiles `proto/kizuna/messaging/v1/*.proto` with protox (pure Rust: no protoc).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = [
        "proto/kizuna/messaging/v1/formatting.proto",
        "proto/kizuna/messaging/v1/messages.proto",
        "proto/kizuna/messaging/v1/reactions.proto",
        "proto/kizuna/messaging/v1/edits.proto",
        "proto/kizuna/messaging/v1/drafts.proto",
        "proto/kizuna/messaging/v1/stats.proto",
        "proto/kizuna/messaging/v1/typing.proto",
        "proto/kizuna/messaging/v1/threads.proto",
        "proto/kizuna/messaging/v1/pins.proto",
        "proto/kizuna/messaging/v1/saved.proto",
        "proto/kizuna/messaging/v1/scheduled.proto",
        "proto/kizuna/messaging/v1/held.proto",
        "proto/kizuna/messaging/v1/link_cards.proto",
        "proto/kizuna/messaging/v1/search.proto",
    ];
    for p in &protos {
        println!("cargo:rerun-if-changed={p}");
    }
    let fds = protox::compile(protos, ["proto"])?;
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
