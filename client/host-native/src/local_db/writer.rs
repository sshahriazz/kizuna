//! The local database on a thread of its own (G85): the app's
//! `LocalStore` (any store, in fact) behind a queue, so the UI thread
//! never waits on SQLCipher's writes nor on encoding the snapshots.
//!
//! - **Writes** ([`LocalStore::apply`], [`LocalStore::apply_made`]) are
//!   queued and return at once; the thread builds and applies each, in
//!   the order given. What a snapshot couldn't keep goes to the log here.
//! - **Reads** (`format`, `get`, `scan`) go through the same queue and
//!   wait for their answer, so they see every write given before them.
//!   They are few: at open, and a send's key looked up.
//! - **A failed write** is kept and returned by the next call, whichever
//!   it is (the engine then lets the store go, as it would have at once);
//!   nothing queued after it is written.
//! - **Waiting:** [`LocalStore::flush`] returns once everything given is
//!   written (the app quits, the computer sleeps). Wiping, and dropping
//!   the store, finish what is queued first.

use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use kizuna_client_engine::local_store::{Batch, Entry, LocalStore, MakeBatch, StoreError, Table};

/// The store the thread owns.
type Store = Box<dyn LocalStore>;

/// What the thread is asked to do.
enum Job {
    Apply(Batch),
    Make(MakeBatch),
    /// A read (or nothing: a flush), answered through its own channel.
    Run(Box<dyn FnOnce(&mut Store) + Send>),
}

/// A store (the app's: a [`super::LocalDb`]) written on a thread of its own.
pub struct Writer {
    jobs: Option<mpsc::Sender<Job>>,
    /// The first write that failed, until a call returns it.
    failed: Arc<Mutex<Option<StoreError>>>,
    /// Hands the database back as it ends (`None`: it never had it).
    thread: Option<JoinHandle<Option<Store>>>,
}

impl Writer {
    /// `db`, written on a thread of its own from now on.
    ///
    /// # Errors
    /// The thread couldn't be started: `db` comes back, to be used here.
    pub fn new(db: Store) -> Result<Self, Store> {
        let (jobs, queue) = mpsc::channel::<Job>();
        let failed = Arc::new(Mutex::new(None));
        let shared = Arc::clone(&failed);
        // The database moves to the thread only once it has started, so
        // a thread that can't start leaves it here.
        let (hand, held) = mpsc::sync_channel::<Store>(1);
        let started = std::thread::Builder::new()
            .name("kizuna-local-db".into())
            .spawn(move || {
                let mut db = held.recv().ok()?;
                for job in queue {
                    run(&mut db, job, &shared);
                }
                Some(db)
            });
        let Ok(thread) = started else {
            return Err(db);
        };
        hand.send(db).map_err(|mpsc::SendError(db)| db)?;
        Ok(Self {
            jobs: Some(jobs),
            failed,
            thread: Some(thread),
        })
    }

    /// The write that failed since last asked, if one did.
    fn failure(&self) -> Result<(), StoreError> {
        match lock(&self.failed).take() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    fn send(&self, job: Job) -> Result<(), StoreError> {
        self.failure()?;
        self.jobs
            .as_ref()
            .and_then(|jobs| jobs.send(job).ok())
            .ok_or_else(gone)
    }

    /// Runs `read` on the thread after everything queued, and waits for it.
    fn ask<T: Send + 'static>(
        &self,
        read: impl FnOnce(&mut Store) -> T + Send + 'static,
    ) -> Result<T, StoreError> {
        let (answer, answered) = mpsc::sync_channel(1);
        self.send(Job::Run(Box::new(move |db| {
            let _ = answer.send(read(db));
        })))?;
        let value = answered.recv().map_err(|_| gone())?;
        // A write queued before it may have failed meanwhile.
        self.failure()?;
        Ok(value)
    }

    /// Ends the thread once what is queued is done: the database back.
    fn finish(&mut self) -> Option<Store> {
        self.jobs = None;
        self.thread.take()?.join().ok().flatten()
    }
}

impl LocalStore for Writer {
    fn format(&self) -> Result<u32, StoreError> {
        self.ask(|db| db.format())?
    }

    fn get(&self, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
        let key = key.to_vec();
        self.ask(move |db| db.get(table, &key))?
    }

    fn scan(&self, table: Table, prefix: &[u8]) -> Result<Vec<Entry>, StoreError> {
        let prefix = prefix.to_vec();
        self.ask(move |db| db.scan(table, &prefix))?
    }

    fn apply(&mut self, batch: &Batch) -> Result<(), StoreError> {
        self.send(Job::Apply(batch.clone()))
    }

    fn apply_made(&mut self, make: MakeBatch) -> Result<Vec<String>, StoreError> {
        self.send(Job::Make(make))?;
        Ok(Vec::new())
    }

    fn flush(&mut self) -> Result<(), StoreError> {
        self.ask(|_| ())
    }

    fn wipe(mut self: Box<Self>) -> Result<(), StoreError> {
        self.finish().ok_or_else(gone)?.wipe()
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // What was given is written before the database closes.
        drop(self.finish());
    }
}

/// One job, on the thread.
fn run(db: &mut Store, job: Job, failed: &Mutex<Option<StoreError>>) {
    let writing = |db: &mut Store, batch: &Batch| {
        // Nothing more is written after a failure, until it is returned.
        if lock(failed).is_some() {
            return;
        }
        if let Err(e) = db.apply(batch) {
            *lock(failed) = Some(e);
        }
    };
    match job {
        Job::Apply(batch) => writing(db, &batch),
        Job::Make(make) => {
            let made = make();
            for why in &made.warnings {
                log::warn!("the snapshots kept: {why}");
            }
            writing(db, &made.batch);
        }
        Job::Run(read) => read(db),
    }
}

fn lock(failed: &Mutex<Option<StoreError>>) -> std::sync::MutexGuard<'_, Option<StoreError>> {
    failed.lock().unwrap_or_else(PoisonError::into_inner)
}

fn gone() -> StoreError {
    StoreError::Unavailable("its writer stopped".into())
}
