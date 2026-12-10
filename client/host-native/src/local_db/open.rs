//! Opening one database: its folder and file made owner-only before
//! SQLite sees them, then SQLCipher keyed and checked, the key checked,
//! the settings, the migrations.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension};

use super::keys::DbKey;
use super::{DbError, migrations};

/// The database's file in its folder.
pub(super) const FILE: &str = "store.db";

/// How long a write waits for another copy of the app holding the file.
const BUSY: Duration = Duration::from_secs(2);

/// Makes `dir` (and the folders above it that are new) owner-only, empty
/// of anything an earlier database left, and an empty owner-only `file` in
/// it. SQLite would make the file with the default permissions, and its
/// journal files take the file's.
pub(super) fn create(dir: &Path, file: &Path) -> io::Result<()> {
    // No file means no database: whatever is here (an old journal) is
    // debris SQLite must not replay into the new one.
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut folders = fs::DirBuilder::new();
    folders.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folders, 0o700);
    folders.create(dir)?;
    set_mode(dir, 0o700)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file).map(drop)
}

/// Owner-only again, for a folder and file an earlier build made or that
/// were loosened since.
pub(super) fn tighten(dir: &Path, file: &Path) -> io::Result<()> {
    set_mode(dir, 0o700)?;
    set_mode(file, 0o600)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// Windows: the user's AppData is already theirs alone (its ACL).
#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) -> io::Result<()> {
    Ok(())
}

/// Opens `file` with `key` and brings its schema up to `steps`, failing
/// closed: no SQLCipher, or a key that doesn't open it, is an error, never
/// a database read or written in the clear.
pub(super) fn connect(file: &Path, key: &DbKey, steps: &[&str]) -> Result<Connection, DbError> {
    // Never SQLITE_OPEN_CREATE: the file was made with its permissions.
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut conn = Connection::open_with_flags(file, flags).map_err(sql)?;
    // The key goes in before anything reads the file (SQLCipher's rule),
    // through sqlite3_key: never in SQL text.
    let raw = key.raw();
    conn.key(Some(rusqlite::MAIN_DB), raw.as_bytes(), false)
        .map_err(sql)?;
    drop(raw);
    // Plain SQLite ignores the key and would write in the clear.
    let cipher: Option<String> = conn
        .pragma_query_value(None, "cipher_version", |row| row.get(0))
        .optional()
        .map_err(sql)?;
    if cipher.is_none_or(|version| version.is_empty()) {
        return Err(DbError::NoEncryption);
    }
    // The first read checks the key: a wrong one fails page 1's HMAC
    // (SQLITE_NOTADB). An empty, new file reads as an empty database.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_err(sql)?;
    conn.busy_timeout(BUSY).map_err(sql)?;
    // WAL: writes don't block reads, and the log is encrypted too. NORMAL
    // keeps every commit through an app crash; a power cut may lose the
    // last ones. Enough for snapshots (fetched again); O4 decides whether
    // the outbox needs FULL (every commit synced to disk).
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
        .map_err(sql)?;
    migrations::migrate(&mut conn, steps)?;
    Ok(conn)
}

/// SQLite's failure as a [`DbError`]: a page that doesn't decrypt or
/// isn't a database is [`DbError::Unreadable`]; the rest, the disk.
/// SQLite's words name no path; rusqlite's would for a path it can't pass
/// on, so that one is said without it.
pub(super) fn sql(e: rusqlite::Error) -> DbError {
    if let rusqlite::Error::InvalidPath(_) = e {
        return DbError::Io("the folder's path can't be handed to SQLite".into());
    }
    match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt) => {
            DbError::Unreadable
        }
        _ => DbError::Io(e.to_string()),
    }
}
