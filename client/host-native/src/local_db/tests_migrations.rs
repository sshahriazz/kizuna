//! The schema on real files: a new database at the newest version, an
//! older one brought up to date with what it holds, a failed step rolled
//! back, a newer one left alone.

use kizuna_client_engine::local_store::{LocalStore, Table};

use super::migrations::MIGRATIONS;
use super::tests::{PERSON, SERVER, Temp, bytes};
use super::*;

/// A step after this build's last, as a later build would add.
const NEXT: &str = "
CREATE TABLE extra (n INTEGER NOT NULL) STRICT;
INSERT INTO extra (n) VALUES (2);
";

fn version(db: &LocalDb) -> u32 {
    db.conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

fn tables(db: &LocalDb) -> Vec<String> {
    let mut statement = db
        .conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// This build's steps and one more.
fn newer() -> Vec<&'static str> {
    let mut steps = MIGRATIONS.to_vec();
    steps.push(NEXT);
    steps
}

fn known() -> u32 {
    u32::try_from(MIGRATIONS.len()).unwrap()
}

#[test]
fn a_new_database_starts_at_the_newest_schema() {
    let temp = Temp::new("schema-new");
    let (dbs, _keys) = temp.dbs();
    let db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(version(&db), known());
    assert_eq!(tables(&db), ["drafts", "meta", "outbox", "snapshots"]);
    assert_eq!(
        db.format(),
        Ok(0),
        "the engine's layout is set by the engine"
    );
}

#[test]
fn an_older_database_is_brought_up_to_date_with_what_it_holds() {
    let temp = Temp::new("schema-older");
    let (dbs, _keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    db.put(Table::Outbox, b"k", b"queued").unwrap();
    drop(db);

    let db = dbs.open_with(SERVER, PERSON, &newer()).unwrap();
    assert_eq!(version(&db), known() + 1);
    let extra: i64 = db
        .conn
        .query_row("SELECT n FROM extra", [], |row| row.get(0))
        .unwrap();
    assert_eq!(extra, 2, "the new step ran once");
    assert_eq!(db.get(Table::Outbox, b"k"), Ok(Some(b"queued".to_vec())));
    drop(db);

    // Opened again, nothing runs twice.
    let db = dbs.open_with(SERVER, PERSON, &newer()).unwrap();
    let rows: i64 = db
        .conn
        .query_row("SELECT count(*) FROM extra", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

#[test]
fn a_step_that_fails_leaves_the_database_as_it_was() {
    let temp = Temp::new("schema-failed");
    let (dbs, _keys) = temp.dbs();
    let mut db = dbs.open(SERVER, PERSON).unwrap();
    db.put(Table::Snapshots, b"k", b"kept").unwrap();
    drop(db);

    let mut broken = MIGRATIONS.to_vec();
    broken.push("CREATE TABLE half (n INTEGER) STRICT; THIS IS NOT SQL;");
    assert!(matches!(
        dbs.open_with(SERVER, PERSON, &broken),
        Err(DbError::Io(_))
    ));
    let db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(version(&db), known());
    assert!(
        !tables(&db).contains(&"half".to_owned()),
        "rolled back whole"
    );
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(Some(b"kept".to_vec())));
}

#[test]
fn a_newer_database_is_left_alone() {
    let temp = Temp::new("schema-newer");
    let (dbs, _keys) = temp.dbs();
    let mut db = dbs.open_with(SERVER, PERSON, &newer()).unwrap();
    db.put(Table::Snapshots, b"k", b"from a newer build")
        .unwrap();
    drop(db);
    let before = bytes(&temp.db_file());

    assert_eq!(
        dbs.open(SERVER, PERSON).unwrap_err(),
        DbError::Newer {
            found: known() + 1,
            known: known(),
        }
    );
    assert_eq!(bytes(&temp.db_file()), before, "untouched");
    let db = dbs.open_with(SERVER, PERSON, &newer()).unwrap();
    assert_eq!(
        db.get(Table::Snapshots, b"k"),
        Ok(Some(b"from a newer build".to_vec()))
    );
}
