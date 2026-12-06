//! Compiles `proto/kizuna/identity/v1/*.proto` with protox (pure Rust: no protoc).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = [
        "proto/kizuna/identity/v1/sessions.proto",
        "proto/kizuna/identity/v1/profiles.proto",
        "proto/kizuna/identity/v1/people.proto",
        "proto/kizuna/identity/v1/presence.proto",
        "proto/kizuna/identity/v1/preferences.proto",
    ];
    for p in &protos {
        println!("cargo:rerun-if-changed={p}");
    }
    let fds = protox::compile(protos, ["proto"])?;
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
