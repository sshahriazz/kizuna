//! Compiles `proto/kizuna/v1/*.proto` with protox (pure Rust: no protoc).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = ["proto/kizuna/v1/envelope.proto"];
    for p in &protos {
        println!("cargo:rerun-if-changed={p}");
    }
    let fds = protox::compile(protos, ["proto"])?;
    // Well-known types (Any) map to prost-types by default.
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
