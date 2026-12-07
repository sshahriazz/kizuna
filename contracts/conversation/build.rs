//! Compiles `proto/kizuna/conversation/v1/*.proto` with protox (pure Rust: no protoc).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = [
        "proto/kizuna/conversation/v1/channels.proto",
        "proto/kizuna/conversation/v1/details.proto",
        "proto/kizuna/conversation/v1/dms.proto",
        "proto/kizuna/conversation/v1/forums.proto",
        "proto/kizuna/conversation/v1/group_dms.proto",
        "proto/kizuna/conversation/v1/joining.proto",
        "proto/kizuna/conversation/v1/search.proto",
        "proto/kizuna/conversation/v1/settings.proto",
        "proto/kizuna/conversation/v1/threads.proto",
    ];
    for p in &protos {
        println!("cargo:rerun-if-changed={p}");
    }
    let fds = protox::compile(protos, ["proto"])?;
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
