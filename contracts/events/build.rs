//! Compiles `proto/kizuna/events/v1/*.proto` with protox (pure Rust: no protoc).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = [
        "proto/kizuna/events/v1/events.proto",
        "proto/kizuna/events/v1/messaging.proto",
    ];
    for p in &protos {
        println!("cargo:rerun-if-changed={p}");
    }
    let fds = protox::compile(protos, ["proto"])?;
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
