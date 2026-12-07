//! Attachments (slice 11.1; docs/03 §5.7): files on messages, uploaded
//! through the server.
//!
//! - **The table** ([`attachments`]): a row per file, begun → stored →
//!   sent, or cancelled, failed, swept.
//! - **What a file is** ([`sniff`], [`check`]): its real type from its
//!   first bytes (programs refused), its SHA-256 and an image's size, as it
//!   streams in; the app's word and the filename are never trusted.
//! - **How it's stored** ([`pieces`], [`blobs`]): cut into 64 KiB chunks,
//!   each sealed by the app with the uploader's data key and bound to its
//!   file, key, place and end; written once to object storage under a
//!   random key.
//! - **The scanner port** ([`scan`]): passes a file before it's `ready`.
//! - **Previews** ([`previews`], 11.2): made by the sender's app, stored
//!   as small files of their own, checked from their headers
//!   ([`check::preview_fits`]); nothing is decoded.
//!
//! The data keys, who may upload where and who may read what are the
//! app's; modules never call each other. Queries are checked against the
//! schema at compile time (`sqlx::query!`, metadata in `.sqlx/`).

use sqlx::PgPool;

pub mod attachments;
pub mod blobs;
pub mod check;
mod dsr;
mod grants;
pub mod listing;
pub mod pictures;
pub mod pieces;
pub mod previews;
pub mod scan;
pub mod sniff;

pub use attachments::{Attachment, Attachments, New, Preview, State, Stored, Sweepable};
pub use blobs::{Blobs, StorageError, Writer};
pub use listing::Kinds;
pub use pictures::Picture;

/// A request that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Postgres failed; details for the log.
    Database(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(e) => write!(f, "database: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e.to_string())
    }
}

/// The table recording which of this module's migrations ran.
pub const MIGRATIONS_TABLE: &str = "media._sqlx_migrations";

fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.dangerous_set_table_name(MIGRATIONS_TABLE);
    migrator.create_schema("media");
    migrator
}

/// Creates or updates the `media` schema. Run as the schema's owner
/// (`kizuna_migrator`); safe to run again, and from two places at once.
///
/// # Errors
/// A migration failed, or an applied one was changed since.
pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    migrator().run(pool).await
}

/// This build's migrations the database hasn't applied (empty when up to
/// date), for readiness.
///
/// # Errors
/// The database can't be read (other than the table not existing yet).
pub async fn pending_migrations(pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
    let applied: Vec<i64> =
        match sqlx::query_scalar!("SELECT version FROM media._sqlx_migrations WHERE success")
            .fetch_all(pool)
            .await
        {
            Ok(versions) => versions,
            // 42P01 undefined_table, 3F000 invalid_schema_name: nothing applied yet.
            Err(sqlx::Error::Database(e))
                if matches!(e.code().as_deref(), Some("42P01" | "3F000")) =>
            {
                Vec::new()
            }
            Err(e) => return Err(e),
        };
    Ok(migrator()
        .iter()
        .map(|m| m.version)
        .filter(|v| !applied.contains(v))
        .collect())
}
