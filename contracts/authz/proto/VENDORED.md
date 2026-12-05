# Vendored protos

SpiceDB's API, copied unchanged so the client is generated at build time
(protox + tonic, `build.rs`) with no network and no `protoc`. Update them
together with the SpiceDB version in `deploy/dokploy/kizuna-authz.compose.yml`.

| Path | Source | Version | Licence |
|---|---|---|---|
| `authzed/api/v1/{core,debug,error_reason,permission_service,schema_service,watch_service}.proto` | github.com/authzed/api | v1.57.0 (matches SpiceDB v1.57.1) | Apache-2.0 |
| `google/api/{annotations,http}.proto`, `google/rpc/status.proto` | github.com/googleapis/googleapis | b7ee643 | Apache-2.0 |
| `buf/validate/validate.proto` | github.com/bufbuild/protovalidate | v1.3.0 | Apache-2.0 |
| `validate/validate.proto` | github.com/envoyproxy/protoc-gen-validate | v1.3.3 | Apache-2.0 |
| `protoc-gen-openapiv2/options/{annotations,openapiv2}.proto` | github.com/grpc-ecosystem/grpc-gateway | v2.34.0 | BSD-3-Clause |

Only `authzed.api.v1` and `google.rpc` become Rust; the others are imported for
their annotations (validation, REST and OpenAPI mappings), which the client
doesn't use.
