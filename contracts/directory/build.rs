//! Compiles `proto/kizuna/directory/v1/*.proto` with protox (pure Rust: no protoc).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = [
        "proto/kizuna/directory/v1/workspaces.proto",
        "proto/kizuna/directory/v1/invites.proto",
        "proto/kizuna/directory/v1/members.proto",
        "proto/kizuna/directory/v1/discover.proto",
    ];
    for p in &protos {
        println!("cargo:rerun-if-changed={p}");
    }
    let fds = protox::compile(protos, ["proto"])?;
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
