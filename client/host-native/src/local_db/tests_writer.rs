//! The local database written on a thread of its own (G85): it keeps the
//! port's contract, writes in the order given, builds snapshot batches
//! off the caller's thread, finishes what is queued before a flush, a
//! wipe or a drop returns, and a failed write comes back at the next call.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use kizuna_client_engine::local_store::{
    Batch, Entry, LocalStore, Made, MemoryStore, StoreError, Table, conformance,
};

use super::tests::{PERSON, SERVER, Temp};
use super::*;

fn writer(temp: &Temp) -> (LocalDbs, Writer) {
    let (dbs, _keys) = temp.dbs();
    let db = dbs.open(SERVER, PERSON).unwrap();
    let writer = Writer::new(Box::new(db)).ok().unwrap();
    (dbs, writer)
}

#[test]
fn it_keeps_the_port_s_contract() {
    let temp = Temp::new("writer-contract");
    let (_dbs, mut writer) = writer(&temp);
    assert_eq!(conformance::check(&mut writer), Ok(()));
}

#[test]
fn a_made_batch_is_built_off_the_caller_s_thread_and_read_back_in_order() {
    let temp = Temp::new("writer-made");
    let (_dbs, mut writer) = writer(&temp);
    let caller = std::thread::current().id();
    let elsewhere = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&elsewhere);
    writer.put(Table::Snapshots, b"k", b"first").unwrap();
    let warnings = writer
        .apply_made(Box::new(move || {
            seen.store(std::thread::current().id() != caller, Ordering::SeqCst);
            let mut batch = Batch::new();
            batch.put(Table::Snapshots, *b"k", *b"second");
            Made {
                batch,
                warnings: vec!["one isn't kept (too big)".into()],
            }
        }))
        .unwrap();
    assert!(warnings.is_empty(), "logged on the thread, not returned");
    assert_eq!(
        writer.get(Table::Snapshots, b"k"),
        Ok(Some(b"second".to_vec())),
        "a read waits for the writes given before it"
    );
    assert!(elsewhere.load(Ordering::SeqCst));
}

#[test]
fn what_is_queued_is_written_before_a_drop_and_reads_back_after_reopening() {
    let temp = Temp::new("writer-drop");
    let (dbs, mut writer) = writer(&temp);
    for n in 0_u8..50 {
        writer.put(Table::Snapshots, &[n], &[n; 64]).unwrap();
    }
    writer.flush().unwrap();
    writer.put(Table::Snapshots, b"last", b"kept").unwrap();
    drop(writer);
    let db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(db.scan(Table::Snapshots, &[]).unwrap().len(), 51);
    assert_eq!(
        db.get(Table::Snapshots, b"last"),
        Ok(Some(b"kept".to_vec()))
    );
}

#[test]
fn wiping_finishes_the_queue_then_deletes_it_all() {
    let temp = Temp::new("writer-wipe");
    let (dbs, mut writer) = writer(&temp);
    writer.put(Table::Snapshots, b"k", b"v").unwrap();
    Box::new(writer).wipe().unwrap();
    assert!(!temp.db_file().exists());
    let db = dbs.open(SERVER, PERSON).unwrap();
    assert_eq!(db.get(Table::Snapshots, b"k"), Ok(None), "a new, empty one");
}

#[test]
fn a_failed_write_comes_back_at_the_next_call_and_stops_later_writes() {
    let failing = Failing {
        store: MemoryStore::default(),
        writes_left: 1,
    };
    let mut writer = Writer::new(Box::new(failing)).ok().unwrap();
    writer.put(Table::Snapshots, b"first", b"x").unwrap();
    writer.put(Table::Snapshots, b"refused", b"x").unwrap();
    // Whichever call comes next says so.
    assert_eq!(
        writer.flush(),
        Err(StoreError::Unavailable("the disk is full".into()))
    );
    writer.put(Table::Snapshots, b"later", b"x").unwrap();
    assert!(writer.flush().is_err(), "later writes fail too");
    let kept = writer.scan(Table::Snapshots, &[]).unwrap();
    assert_eq!(kept.len(), 1, "only the write before the failure");
}

/// A store that refuses every write after `writes_left`, over a store in
/// memory.
struct Failing {
    store: MemoryStore,
    writes_left: usize,
}

impl LocalStore for Failing {
    fn format(&self) -> Result<u32, StoreError> {
        self.store.format()
    }
    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
        self.store.get(table, key)
    }
    fn scan(&self, table: Table, prefix: &[u8]) -> Result<Vec<Entry>, StoreError> {
        self.store.scan(table, prefix)
    }
    fn apply(&mut self, batch: &Batch) -> Result<(), StoreError> {
        if self.writes_left == 0 {
            return Err(StoreError::Unavailable("the disk is full".into()));
        }
        self.writes_left -= 1;
        self.store.apply(batch)
    }
    fn wipe(self: Box<Self>) -> Result<(), StoreError> {
        Ok(())
    }
}
