//! Generates the SpiceDB client from the vendored `authzed/api` protos
//! (`proto/`, see `proto/VENDORED.md`) with protox and tonic: pure Rust, no
//! protoc. Only the client is generated.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = [
        "proto/authzed/api/v1/permission_service.proto",
        "proto/authzed/api/v1/schema_service.proto",
        "proto/authzed/api/v1/watch_service.proto",
    ];
    println!("cargo:rerun-if-changed=proto");
    let mut fds = protox::compile(protos, ["proto"])?;
    // Imported only for their annotations (validation rules, REST and
    // OpenAPI mappings), which the client doesn't use: no code for them.
    fds.file.retain(|f| {
        let name = f.name();
        !(name.starts_with("buf/validate/")
            || name.starts_with("validate/")
            || name.starts_with("protoc-gen-openapiv2/")
            || name.starts_with("google/api/"))
    });
    tonic_prost_build::configure()
        .build_server(false)
        .compile_fds(fds)?;
    Ok(())
}
