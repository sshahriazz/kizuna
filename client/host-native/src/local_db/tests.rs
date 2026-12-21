//! The local database on real files in a temporary folder, its keys in
//! memory ([`MemoryKeys`]): opening, reopening, lost keys, wiping, names.
//! The encryption itself is `tests_cipher`; the schema, `tests_migrations`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kizuna_client_engine::local_store::{Batch, LocalStore, Table, conformance};

use super::*;

pub(super) const SERVER: &str = "https://chat.example.com";
pub(super) const PERSON: &str = "0190c3a1-7b5e-7d2a-9f10-3c4d5e6f7a8b";

/// A folder of its own for one test, removed after it.
pub(super) struct Temp(pub(super) PathBuf);

impl Temp {
    pub(super) fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("kizuna-local-db-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }

    /// Databases in this folder, keys in memory.
    pub(super) fn dbs(&self) -> (LocalDbs, Arc<MemoryKeys>) {
        let keys = Arc::new(MemoryKeys::default());
        (LocalDbs::at(self.0.join(FOLDER), keys.clone()), keys)
    }

    /// The folder of [`PERSON`]'s database at [`SERVER`].
    pub(super) fn db_dir(&self) -> PathBuf {
        self.0.join(FOLDER).join(name_for(SERVER, PERSON))
    }

    pub(super) fn db_file(&self) -> PathBuf {
        self.db_dir().join(open::FILE)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

#[test]
fn the_sqlcipher_store_keeps_the_port_s_contract() {
    let temp = Temp::new("contract");
    let (dbs, _keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(conformance::check(&mut db), Ok(()));
}

#[test]
fn what_is_written_reads_back_after_reopening() {
    let temp = Temp::new("reopen");
    let (dbs, keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    let mut batch = Batch::new();
    batch
        .put(Table::Snapshots, *b"workspaces", *b"[w1, w2]")
        .put(Table::Outbox, 7_u64.to_be_bytes(), *b"a message on its way")
        .set_format(4);
    db.apply(&batch).unwrap();
    drop(db);

    let name = name_for(SERVER, PERSON);
    assert!(keys.load(&name).unwrap().is_some(), "the key is kept");
    let db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(db.format(), Ok(4));
    assert_eq!(
        db.get(Table::Snapshots, b"workspaces"),
        Ok(Some(b"[w1, w2]".to_vec()))
    );
    let outbox = db.scan(Table::Outbox, b"").unwrap();
    assert_eq!(outbox.len(), 1);
    assert_eq!(outbox[0].key, 7_u64.to_be_bytes());
    assert_eq!(outbox[0].value, b"a message on its way");
}

#[test]
fn each_account_has_its_own_database_and_key() {
    let temp = Temp::new("accounts");
    let (dbs, keys) = temp.dbs();
    let mut mine = dbs.open(SERVER, PERSON).unwrap();
    mine.put(Table::Snapshots, b"who", b"me").unwrap();
    let theirs = dbs.open(SERVER, "someone-else").unwrap();
    let elsewhere = dbs.open("https://other.example.org/", PERSON).unwrap();
    assert_eq!(theirs.get(Table::Snapshots, b"who"), Ok(None));
    assert_eq!(elsewhere.get(Table::Snapshots, b"who"), Ok(None));
    let key = |server, person| keys.load(&name_for(server, person)).unwrap().unwrap();
    let (a, b) = (key(SERVER, PERSON), key(SERVER, "someone-else"));
    assert_ne!(a.as_bytes(), b.as_bytes(), "a key per database");
    assert_eq!(a.as_bytes().len(), KEY_BYTES);
}

#[test]
fn a_lost_key_fails_closed_and_leaves_the_file() {
    let temp = Temp::new("lost-key");
    let (dbs, keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    db.put(Table::Snapshots, b"k", b"kept").unwrap();
    drop(db);
    let before = bytes(&temp.db_file());

    let name = name_for(SERVER, PERSON);
    keys.delete(&name).unwrap();
    assert_eq!(dbs.open(SERVER, PERSON).unwrap_err(), DbError::KeyLost);
    assert!(
        keys.load(&name).unwrap().is_none(),
        "no new key made for it"
    );
    assert_eq!(bytes(&temp.db_file()), before, "the file is untouched");

    // Wiping is how it starts over.
    dbs.wipe(SERVER, PERSON).unwrap();
    let db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(None));
}

#[test]
fn a_database_that_can_never_be_read_is_kept_until_the_person_starts_over() {
    let temp = Temp::new("start-over");
    let (dbs, keys) = temp.dbs();
    let name = name_for(SERVER, PERSON);
    let kept = |dbs: &LocalDbs| {
        let mut db = dbs.open(SERVER, PERSON).unwrap();
        db.put(Table::Snapshots, b"k", b"kept").unwrap();
    };

    // Its key gone: asked for again, then left as it is (G84).
    kept(&dbs);
    let before = bytes(&temp.db_file());
    keys.delete(&name).unwrap();
    let lost = dbs.open_kept(SERVER, PERSON).unwrap_err();
    assert_eq!(lost, DbError::KeyLost);
    assert!(lost.is_lost());
    assert_eq!(bytes(&temp.db_file()), before, "never wiped by itself");

    // A key that doesn't open it (or a damaged file): kept too.
    keys.save(&name, &DbKey::random().unwrap()).unwrap();
    let lost = dbs.open_kept(SERVER, PERSON).unwrap_err();
    assert_eq!(lost, DbError::Unreadable);
    assert!(lost.is_lost());
    assert_eq!(bytes(&temp.db_file()), before);

    // The person starts over: empty, made again.
    let db = dbs.start_over(SERVER, PERSON).unwrap();
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(None));
    drop(db);

    // One that opens is opened.
    kept(&dbs);
    let db = dbs.open_kept(SERVER, PERSON).unwrap();
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(Some(b"kept".to_vec())));
}

/// M3: a signed-out launch wipes the server's databases, but never one
/// whose key is gone (it can't be read, and may hold sends not gone out).
#[test]
fn wiping_a_server_keeps_a_database_whose_key_is_gone() {
    let temp = Temp::new("wipe-server-lost");
    let (dbs, keys) = temp.dbs();
    drop(dbs.open(SERVER, PERSON).unwrap());
    let other = "0190c3a1-7b5e-7d2a-9f10-3c4d5e6f7a8c";
    drop(dbs.open(SERVER, other).unwrap());
    keys.delete(&name_for(SERVER, PERSON)).unwrap();

    dbs.wipe_server(SERVER).unwrap();
    assert!(temp.db_file().exists(), "kept: its key is gone");
    let others = temp.0.join(FOLDER).join(name_for(SERVER, other));
    assert!(!others.exists(), "one that could be read goes");
}

#[test]
fn a_key_the_keychain_gives_late_opens_the_database() {
    let temp = Temp::new("late-key");
    let (dbs, keys) = temp.dbs();
    let name = name_for(SERVER, PERSON);
    {
        let mut db = dbs.open(SERVER, PERSON).unwrap();
        db.put(Table::Snapshots, b"k", b"kept").unwrap();
    }
    let key = keys.load(&name).unwrap().unwrap();
    let late = Arc::new(Late {
        key,
        misses: std::sync::Mutex::new(KEY_ASKS),
    });
    let slow = LocalDbs::at(temp.0.join(FOLDER), late.clone());
    let db = slow
        .open_kept_waiting(SERVER, PERSON, std::time::Duration::ZERO)
        .unwrap();
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(Some(b"kept".to_vec())));

    // One more miss than it asks: lost, and still there.
    drop(db);
    *late.misses.lock().unwrap() = KEY_ASKS + 1;
    assert_eq!(
        slow.open_kept_waiting(SERVER, PERSON, std::time::Duration::ZERO)
            .unwrap_err(),
        DbError::KeyLost
    );
    assert!(temp.db_file().exists());
}

#[test]
fn a_locked_keychain_never_starts_over() {
    let temp = Temp::new("start-over-locked");
    let (dbs, _keys) = temp.dbs();
    drop(dbs.open(SERVER, PERSON).unwrap());
    let before = bytes(&temp.db_file());
    let locked = LocalDbs::at(temp.0.join(FOLDER), Arc::new(Locked));
    let failed = locked.open_kept(SERVER, PERSON).unwrap_err();
    assert!(matches!(failed, DbError::Keychain(_)));
    assert!(!failed.is_lost());
    assert_eq!(bytes(&temp.db_file()), before, "left as it was");
}

/// A keychain that answers "nothing there" `misses` times, then has the
/// key (one that answers late).
struct Late {
    key: DbKey,
    misses: std::sync::Mutex<u32>,
}

impl KeyStore for Late {
    fn load(&self, _: &str) -> Result<Option<DbKey>, KeyError> {
        let mut misses = self.misses.lock().unwrap();
        if *misses > 0 {
            *misses -= 1;
            return Ok(None);
        }
        Ok(Some(self.key.clone()))
    }
    fn save(&self, _: &str, _: &DbKey) -> Result<(), KeyError> {
        Ok(())
    }
    fn delete(&self, _: &str) -> Result<(), KeyError> {
        Ok(())
    }
}

/// A keychain that can't be used (locked, refused).
struct Locked;

impl KeyStore for Locked {
    fn load(&self, _: &str) -> Result<Option<DbKey>, KeyError> {
        Err(KeyError::Unavailable("locked".into()))
    }
    fn save(&self, _: &str, _: &DbKey) -> Result<(), KeyError> {
        Err(KeyError::Unavailable("locked".into()))
    }
    fn delete(&self, _: &str) -> Result<(), KeyError> {
        Err(KeyError::Unavailable("locked".into()))
    }
}

#[test]
fn a_locked_keychain_opens_and_makes_nothing() {
    let temp = Temp::new("locked");
    let locked = LocalDbs::at(temp.0.join(FOLDER), Arc::new(Locked));
    let failed = locked.open(SERVER, PERSON).unwrap_err();
    assert_eq!(failed, DbError::Keychain("locked".into()));
    assert!(!temp.db_dir().exists(), "no database without its key");

    let (dbs, _keys) = temp.dbs();
    drop(dbs.open(SERVER, PERSON).unwrap());
    let before = bytes(&temp.db_file());
    assert!(matches!(
        locked.open(SERVER, PERSON),
        Err(DbError::Keychain(_))
    ));
    assert_eq!(bytes(&temp.db_file()), before, "left as it was");
}

#[test]
fn a_locked_keychain_still_lets_the_files_go() {
    let temp = Temp::new("locked-wipe");
    let (dbs, keys) = temp.dbs();
    drop(dbs.open(SERVER, PERSON).unwrap());
    let locked = LocalDbs::at(temp.0.join(FOLDER), Arc::new(Locked));
    // Signing out with the keychain locked: the data goes, and the key
    // left behind opens nothing; the error says so.
    assert!(matches!(
        locked.wipe(SERVER, PERSON),
        Err(DbError::Keychain(_))
    ));
    assert!(!temp.db_dir().exists());
    assert!(keys.load(&name_for(SERVER, PERSON)).unwrap().is_some());
}

#[test]
fn a_damaged_key_is_a_lost_one() {
    assert_eq!(DbError::from(KeyError::Damaged), DbError::KeyLost);
    assert!(DbKey::from_bytes(&[7; KEY_BYTES - 1]).is_none());
    assert!(DbKey::from_bytes(&[7; KEY_BYTES + 1]).is_none());
    assert!(DbKey::from_bytes(&[7; KEY_BYTES]).is_some());
}

#[test]
fn wiping_through_the_port_removes_the_file_and_the_key() {
    let temp = Temp::new("wipe-port");
    let (dbs, keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    db.put(Table::Outbox, b"k", b"queued").unwrap();
    let store: Box<dyn LocalStore> = Box::new(db);
    store.wipe().unwrap();
    assert!(
        !temp.db_dir().exists(),
        "the folder, the file and its journal"
    );
    assert!(keys.load(&name_for(SERVER, PERSON)).unwrap().is_none());
    assert!(temp.0.join(FOLDER).exists(), "other accounts' folder stays");
}

#[test]
fn wiping_an_account_or_all_of_them_removes_files_and_keys() {
    let temp = Temp::new("wipe");
    let (dbs, keys) = temp.dbs();
    drop(dbs.open(SERVER, PERSON).unwrap());
    drop(dbs.open(SERVER, "someone-else").unwrap());
    drop(dbs.open("https://other.example.org", PERSON).unwrap());
    let not_ours = temp.0.join(FOLDER).join("notes");
    std::fs::create_dir_all(&not_ours).unwrap();

    dbs.wipe(SERVER, PERSON).unwrap();
    assert!(!temp.db_dir().exists());
    assert!(keys.load(&name_for(SERVER, PERSON)).unwrap().is_none());
    assert!(
        keys.load(&name_for(SERVER, "someone-else"))
            .unwrap()
            .is_some()
    );

    dbs.wipe_all().unwrap();
    for (server, person) in [
        (SERVER, "someone-else"),
        ("https://other.example.org", PERSON),
    ] {
        let name = name_for(server, person);
        assert!(!temp.0.join(FOLDER).join(&name).exists(), "{name}");
        assert!(keys.load(&name).unwrap().is_none(), "{name}");
    }
    assert!(not_ours.exists(), "what isn't a database is left alone");
}

#[test]
fn wiping_a_server_leaves_the_others() {
    let temp = Temp::new("wipe-server");
    let (dbs, keys) = temp.dbs();
    let other = "https://other.example.org";
    drop(dbs.open(SERVER, PERSON).unwrap());
    drop(dbs.open(SERVER, "someone-else").unwrap());
    drop(dbs.open(other, PERSON).unwrap());

    dbs.wipe_server(&format!("{SERVER}/")).unwrap();
    for person in [PERSON, "someone-else"] {
        let name = name_for(SERVER, person);
        assert!(!temp.0.join(FOLDER).join(&name).exists(), "{name}");
        assert!(keys.load(&name).unwrap().is_none(), "{name}");
    }
    let kept = name_for(other, PERSON);
    assert!(temp.0.join(FOLDER).join(&kept).exists());
    assert!(keys.load(&kept).unwrap().is_some());
    dbs.wipe_server("https://nothing.example.net").unwrap();
}

#[test]
fn wiping_what_isn_t_there_is_fine() {
    let temp = Temp::new("wipe-nothing");
    let (dbs, _keys) = temp.dbs();
    dbs.wipe(SERVER, PERSON).unwrap();
    dbs.wipe_all().unwrap();
}

#[test]
fn names_are_stable_and_say_neither_who_nor_where() {
    // Pinned: a new name would lose every database a release made (O5
    // added the server's half before any release opened one).
    assert_eq!(name_for(SERVER, PERSON), "c28d500732fbca6f2d2ae64de1b7da60");
    assert!(name_for(SERVER, "p").starts_with(&server_part(SERVER)));
    assert!(!name_for("https://other.example.org", "p").starts_with(&server_part(SERVER)));
    assert_eq!(
        name_for(&format!("{SERVER}/"), PERSON),
        name_for(SERVER, PERSON)
    );
    assert_ne!(name_for(SERVER, "p"), name_for(SERVER, "q"));
    // The server and the person stay apart: "ab" + "c" isn't "a" + "bc".
    assert_ne!(name_for("ab", "c"), name_for("a", "bc"));
    assert!(is_name(&name_for(SERVER, PERSON)));
    assert!(!is_name("notes"));
    assert!(!is_name("2D2AE64DE1B7DA60"));
    assert!(!is_name("2d2ae64de1b7da60"), "the layout before O5");
}

#[test]
fn errors_name_no_key_and_no_path() {
    let temp = Temp::new("errors");
    let (dbs, keys) = temp.dbs();
    drop(dbs.open(SERVER, PERSON).unwrap());
    let name = name_for(SERVER, PERSON);
    keys.save(&name, &DbKey::random().unwrap()).unwrap();
    let failed = dbs.open(SERVER, PERSON).unwrap_err();
    for shown in [failed.to_string(), format!("{failed:?}")] {
        assert!(!shown.contains(&*temp.0.to_string_lossy()), "{shown}");
        assert!(!shown.contains(&name), "{shown}");
    }
    let key = DbKey::random().unwrap();
    let hex: String = key.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(format!("{key:?}"), "DbKey(<secret>)");
    let raw = key.raw();
    assert_eq!(
        raw.as_bytes(),
        format!("x'{hex}'").as_bytes(),
        "the raw-key form"
    );
}

/// The real keychain: CI has none, so run it by hand:
/// `cargo nextest run -p kizuna-client-host-native --run-ignored only local_db`.
#[test]
#[ignore = "uses the OS keychain"]
fn the_os_keychain_keeps_and_forgets_a_database_key() {
    let temp = Temp::new("keychain");
    let keys = Arc::new(KeychainKeys::with_service("Kizuna tests database"));
    let dbs = LocalDbs::at(temp.0.join(FOLDER), keys.clone());
    let person = format!("keychain-test-{}", std::process::id());
    let mut db = dbs.open(SERVER, &person).unwrap();
    db.put(Table::Snapshots, b"k", b"v").unwrap();
    drop(db);
    let name = name_for(SERVER, &person);
    assert!(keys.load(&name).unwrap().is_some());
    let db = dbs.open(SERVER, &person).unwrap();
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(Some(b"v".to_vec())));
    drop(db);
    dbs.wipe(SERVER, &person).unwrap();
    assert!(keys.load(&name).unwrap().is_none());
    assert!(!temp.0.join(FOLDER).join(&name).exists());
}
