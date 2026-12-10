//! The encryption on real files: nothing readable without the key, a wrong
//! key opens nothing and changes nothing, the crypto each OS was built
//! with, and owner-only files.

use kizuna_client_engine::local_store::{LocalStore, Table};
use rusqlite::{Connection, ErrorCode, OpenFlags};

use super::tests::{PERSON, SERVER, Temp, bytes};
use super::*;

const MARKER: &[u8] = b"kizuna-plaintext-marker";

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn with_suffix(file: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

#[test]
fn the_file_is_not_readable_as_plain_sqlite() {
    let temp = Temp::new("not-plain");
    let (dbs, _keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    db.put(Table::Snapshots, MARKER, MARKER).unwrap();
    db.put(Table::Outbox, b"k", MARKER).unwrap();
    // While open, the write-ahead log holds the pages: encrypted too.
    let wal = with_suffix(&temp.db_file(), "-wal");
    if wal.exists() {
        assert!(!contains(&bytes(&wal), MARKER), "the log is encrypted");
    }
    drop(db);

    let file = bytes(&temp.db_file());
    assert!(!file.is_empty());
    assert!(!file.starts_with(b"SQLite format 3\0"), "no plain header");
    assert!(!contains(&file, MARKER), "no plain value");
    if wal.exists() {
        assert!(!contains(&bytes(&wal), MARKER));
    }

    // SQLite without the key finds no database there.
    let plain =
        Connection::open_with_flags(temp.db_file(), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let read = plain.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    });
    assert_eq!(
        read.unwrap_err().sqlite_error_code(),
        Some(ErrorCode::NotADatabase)
    );
}

#[test]
fn a_wrong_key_fails_closed_and_changes_nothing() {
    let temp = Temp::new("wrong-key");
    let (dbs, keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    db.put(Table::Snapshots, b"k", b"kept").unwrap();
    drop(db);
    let name = name_for(SERVER, PERSON);
    let right = keys.load(&name).unwrap().unwrap();
    let before = bytes(&temp.db_file());

    keys.save(&name, &DbKey::random().unwrap()).unwrap();
    assert_eq!(dbs.open(SERVER, PERSON).unwrap_err(), DbError::Unreadable);
    assert_eq!(bytes(&temp.db_file()), before, "the file is untouched");
    assert!(temp.db_file().exists(), "never wiped on its own");

    // The right key still opens it: nothing was lost or made anew.
    keys.save(&name, &right).unwrap();
    let db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(Some(b"kept".to_vec())));
}

#[test]
fn sqlcipher_is_built_with_the_os_s_crypto() {
    let temp = Temp::new("provider");
    let (dbs, _keys) = temp.dbs();
    let db = dbs.open(SERVER, PERSON).unwrap();
    let pragma = |name: &str| -> String {
        db.conn
            .pragma_query_value(None, name, |row| row.get(0))
            .unwrap()
    };
    assert!(!pragma("cipher_version").is_empty());
    // macOS: Apple's CommonCrypto, no OpenSSL in the binary. Windows and
    // Linux: the OpenSSL 3 built in (Cargo.toml), never the system's.
    let want = if cfg!(target_os = "macos") {
        "commoncrypto"
    } else {
        "openssl"
    };
    assert_eq!(pragma("cipher_provider"), want);
}

#[cfg(unix)]
#[test]
fn the_folders_and_files_are_the_owner_s_alone() {
    use std::os::unix::fs::PermissionsExt;

    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let temp = Temp::new("modes");
    let (dbs, _keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    db.put(Table::Snapshots, b"k", b"v").unwrap();
    assert_eq!(mode(&temp.0.join(FOLDER)), 0o700);
    assert_eq!(mode(&temp.db_dir()), 0o700);
    assert_eq!(mode(&temp.db_file()), 0o600);
    let wal = with_suffix(&temp.db_file(), "-wal");
    if wal.exists() {
        assert_eq!(mode(&wal), 0o600, "the log takes the file's");
    }
    drop(db);

    // Loosened since: opening makes them owner-only again.
    let set = |path: &std::path::Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set(&temp.db_file(), 0o644);
    set(&temp.db_dir(), 0o755);
    drop(dbs.open(SERVER, PERSON).unwrap());
    assert_eq!(mode(&temp.db_dir()), 0o700);
    assert_eq!(mode(&temp.db_file()), 0o600);
}

#[test]
fn a_new_database_never_replays_what_an_old_one_left() {
    let temp = Temp::new("debris");
    let (dbs, _keys) = temp.dbs();
    // An old journal in the folder, with no database beside it.
    std::fs::create_dir_all(temp.db_dir()).unwrap();
    std::fs::write(with_suffix(&temp.db_file(), "-wal"), [0xAB; 4096]).unwrap();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(db.scan(Table::Snapshots, b""), Ok(Vec::new()));
    db.put(Table::Snapshots, b"k", b"v").unwrap();
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(Some(b"v".to_vec())));
}
