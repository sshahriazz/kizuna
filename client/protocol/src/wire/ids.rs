//! Typed ids at the wire's edge (C8): out as their 16 bytes, in parsed
//! once; a bad one is an error, never an empty or guessed id.

use kizuna_client_core::backend::{Id, IdError};

/// The wire's empty bytes for an id that isn't there (proto3's "not
/// sent"); an id that is goes as its 16 bytes.
pub(super) fn optional_id<T>(id: Option<Id<T>>) -> Vec<u8> {
    id.map_or_else(Vec::new, Id::to_wire)
}

/// An id the wire must carry.
pub(super) fn id<T>(bytes: &[u8]) -> Result<Id<T>, IdError> {
    Id::from_wire(bytes)
}

/// An id the wire may leave out (empty: `None`).
pub(super) fn maybe_id<T>(bytes: &[u8]) -> Result<Option<Id<T>>, IdError> {
    Id::from_wire_optional(bytes)
}

/// Every item of a list, or the first bad id among them.
pub(super) fn all<W, T>(
    list: Vec<W>,
    each: impl FnMut(W) -> Result<T, IdError>,
) -> Result<Vec<T>, IdError> {
    list.into_iter().map(each).collect()
}

/// Ids, each as its 16 bytes.
pub(super) fn to_wire<T>(ids: &[Id<T>]) -> Vec<Vec<u8>> {
    ids.iter().map(|id| id.to_wire()).collect()
}

/// Ids the wire carries as a list, or the first bad one among them.
pub(super) fn ids<T>(list: &[Vec<u8>]) -> Result<Vec<Id<T>>, IdError> {
    list.iter().map(|bytes| Id::from_wire(bytes)).collect()
}
