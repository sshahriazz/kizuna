//! The permission model (docs/03-DATABASE-DESIGN.md §5.3, ADR 028):
//! capabilities and channel access ([`Capability`], [`Rule`],
//! [`ChannelPermission`]), the SpiceDB schema ([`SCHEMA`]), the same rules
//! in plain Rust ([`model`]), the relationships that carry the facts
//! ([`tuple`]), and SpiceDB's API ([`spicedb`]).

/// SpiceDB's API, generated from the vendored protos (`proto/VENDORED.md`).
/// Nested as the proto packages are, which the generated code relies on.
#[allow(clippy::all, clippy::pedantic, clippy::nursery, missing_docs)]
pub mod authzed {
    pub mod api {
        pub mod v1 {
            tonic::include_proto!("authzed.api.v1");
        }
    }
}

/// `google.rpc.Status`, carried by the bulk check answers.
#[allow(clippy::all, clippy::pedantic, clippy::nursery, missing_docs)]
pub mod google {
    pub mod rpc {
        tonic::include_proto!("google.rpc");
    }
}

/// SpiceDB's API (`authzed.api.v1`).
pub use authzed::api::v1 as spicedb;

mod capability;
pub mod model;
pub mod schema;
#[cfg(feature = "testing")]
pub mod testing;
pub mod tuple;
mod wire;

pub use capability::{Capability, ChannelPermission, Rule};
pub use schema::{SCHEMA, shape};
pub use wire::{
    Authed, Bearer, Clients, PermissionsClient, SchemaClient, WatchClient, at_least_as_fresh,
    fully_consistent, object, subject,
};
