//! The local database written on a thread of its own (G85): it keeps the
//! port's contract, writes in the order given, builds snapshot batches
//! off the caller's thread, finishes what is queued before a flush, a
//! wipe or a drop returns, a failed (or panicking) write comes back at the
//! next call and nothing is written after it, and sends go ahead of
//! snapshots still queued.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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
fn a_failed_write_comes_back_at_the_next_call_and_nothing_is_written_after() {
    let failing = Failing {
        store: MemoryStore::default(),
        writes_left: 1,
        order: Arc::default(),
    };
    let mut writer = Writer::new(Box::new(failing)).ok().unwrap();
    writer.put(Table::Snapshots, b"first", b"x").unwrap();
    writer.put(Table::Snapshots, b"refused", b"x").unwrap();
    // Whichever call comes next says so.
    assert_eq!(
        writer.flush(),
        Err(StoreError::Unavailable("the disk is full".into()))
    );
    // For the rest of the run, nothing more is taken.
    assert!(writer.put(Table::Snapshots, b"later", b"x").is_err());
    assert!(writer.flush().is_err());
}

#[test]
fn a_send_is_written_ahead_of_snapshots_still_queued() {
    let order: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let store = Failing {
        store: MemoryStore::default(),
        writes_left: usize::MAX,
        order: Arc::clone(&order),
    };
    let mut writer = Writer::new(Box::new(store)).ok().unwrap();
    let (release, held) = std::sync::mpsc::channel::<()>();
    let (begin, began) = std::sync::mpsc::channel::<()>();
    writer
        .apply_made(Box::new(move || {
            let _ = begin.send(());
            let _ = held.recv();
            snapshot(b"snap-1")
        }))
        .unwrap();
    // The writer's thread has taken it up: queued any sooner, the send would rightly go first.
    began.recv().unwrap();
    writer.apply_made(Box::new(|| snapshot(b"snap-2"))).unwrap();
    writer.put(Table::Outbox, b"send", b"x").unwrap();
    release.send(()).unwrap();
    writer.flush().unwrap();
    assert_eq!(
        *order.lock().unwrap(),
        [b"snap-1".to_vec(), b"send".to_vec(), b"snap-2".to_vec()]
    );
}

#[test]
fn a_job_that_panics_is_a_failed_write_and_the_writer_goes_on() {
    let temp = Temp::new("writer-panic");
    let (_dbs, mut writer) = writer(&temp);
    writer
        .apply_made(Box::new(|| panic!("a snapshot that can't be encoded")))
        .unwrap();
    assert_eq!(
        writer.flush(),
        Err(StoreError::Unavailable("a write panicked".into()))
    );
    assert!(
        writer.put(Table::Outbox, b"k", b"v").is_err(),
        "nothing more"
    );
    // Still answering, and it ends cleanly.
    assert_eq!(writer.get(Table::Outbox, b"k"), Ok(None));
    drop(writer);
}

fn snapshot(key: &[u8]) -> Made {
    let mut batch = Batch::new();
    batch.put(Table::Snapshots, key.to_vec(), b"x".to_vec());
    Made {
        batch,
        warnings: Vec::new(),
    }
}

/// A store that refuses every write after `writes_left`, over a store in
/// memory.
struct Failing {
    store: MemoryStore,
    writes_left: usize,
    /// Each write's first key, in the order written.
    order: Arc<Mutex<Vec<Vec<u8>>>>,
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
        if let Some(
            kizuna_client_engine::local_store::Write::Put { key, .. }
            | kizuna_client_engine::local_store::Write::Delete { key, .. },
        ) = batch.writes().first()
        {
            self.order.lock().unwrap().push(key.clone());
        }
        self.store.apply(batch)
    }
    fn wipe(self: Box<Self>) -> Result<(), StoreError> {
        Ok(())
    }
}
