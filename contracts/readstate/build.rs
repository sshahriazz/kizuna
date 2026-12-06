//! Compiles `proto/kizuna/readstate/v1/*.proto` with protox (pure Rust: no protoc).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = [
        "proto/kizuna/readstate/v1/readstate.proto",
        "proto/kizuna/readstate/v1/notifications.proto",
        "proto/kizuna/readstate/v1/alerts.proto",
    ];
    for p in &protos {
        println!("cargo:rerun-if-changed={p}");
    }
    let fds = protox::compile(protos, ["proto"])?;
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
