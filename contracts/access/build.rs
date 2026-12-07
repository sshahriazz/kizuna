//! Compiles `proto/kizuna/access/v1/*.proto` with protox (pure Rust: no protoc).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = [
        "proto/kizuna/access/v1/roles.proto",
        "proto/kizuna/access/v1/role_editor.proto",
        "proto/kizuna/access/v1/channel_access.proto",
        "proto/kizuna/access/v1/permissions.proto",
        "proto/kizuna/access/v1/moderation.proto",
        "proto/kizuna/access/v1/screening.proto",
    ];
    for p in &protos {
        println!("cargo:rerun-if-changed={p}");
    }
    let fds = protox::compile(protos, ["proto"])?;
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
