//! The local database on a thread of its own (G85): the app's
//! `LocalStore` (any store, in fact) behind a queue, so the UI thread
//! never waits on SQLCipher's writes nor on encoding the snapshots.
//!
//! - **Two lanes.** Plain writes ([`LocalStore::apply`]: the outbox, a
//!   send on its way) go first; snapshot batches ([`LocalStore::apply_made`],
//!   up to about 2 MB to encode and write), reads and flushes after them,
//!   in the order given. So a send is kept at once even while a big
//!   snapshot is queued; the two never touch the same table. What a
//!   snapshot couldn't keep goes to the log here.
//! - **Reads** (`format`, `get`, `scan`) wait for their answer, after
//!   every write given before them (the engine reads only at open).
//! - **A failed write** is returned by the next call, whichever it is (the
//!   engine then lets the store go, as it would have at once), and nothing
//!   is written after it for the rest of the run. A job that panics counts
//!   as a failed write; the thread goes on.
//! - **Waiting:** [`LocalStore::flush`] returns once everything given is
//!   written (the app quits, the computer sleeps). Wiping, and dropping
//!   the store, finish what is queued first.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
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

/// What the caller and the thread share.
#[derive(Default)]
struct Queues {
    /// Plain writes: first.
    first: VecDeque<Job>,
    /// Snapshot batches, reads and flushes: when `first` is empty.
    after: VecDeque<Job>,
    /// The caller is gone: finish what is queued, then end.
    closed: bool,
    /// The write that failed, until a call returns it.
    failed: Option<StoreError>,
    /// A write failed this run: nothing more is written.
    poisoned: bool,
}

#[derive(Default)]
struct Shared {
    queues: Mutex<Queues>,
    ready: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queues> {
        self.queues.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next job, plain writes first; `None` once closed and empty.
    fn next(&self) -> Option<Job> {
        let mut queues = self.lock();
        loop {
            if let Some(job) = queues
                .first
                .pop_front()
                .or_else(|| queues.after.pop_front())
            {
                return Some(job);
            }
            if queues.closed {
                return None;
            }
            queues = self
                .ready
                .wait(queues)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn failed(&self, e: StoreError) {
        let mut queues = self.lock();
        queues.poisoned = true;
        queues.failed.get_or_insert(e);
    }
}

/// A store (the app's: a [`super::LocalDb`]) written on a thread of its own.
pub struct Writer {
    shared: Arc<Shared>,
    /// Hands the database back as it ends (`None`: it never had it).
    thread: Option<JoinHandle<Option<Store>>>,
}

impl Writer {
    /// `db`, written on a thread of its own from now on.
    ///
    /// # Errors
    /// The thread couldn't be started: `db` comes back, to be used here.
    pub fn new(db: Store) -> Result<Self, Store> {
        let shared = Arc::new(Shared::default());
        let theirs = Arc::clone(&shared);
        // The database moves to the thread only once it has started, so
        // a thread that can't start leaves it here.
        let (hand, held) = mpsc::sync_channel::<Store>(1);
        let started = std::thread::Builder::new()
            .name("kizuna-local-db".into())
            .spawn(move || {
                let mut db = held.recv().ok()?;
                while let Some(job) = theirs.next() {
                    run(&mut db, job, &theirs);
                }
                Some(db)
            });
        let Ok(thread) = started else {
            return Err(db);
        };
        hand.send(db).map_err(|mpsc::SendError(db)| db)?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    /// The write that failed since last asked, if one did.
    fn failure(&self) -> Result<(), StoreError> {
        self.shared.lock().failed.take().map_or(Ok(()), Err)
    }

    /// Queues `job`, first or after.
    fn send(&self, job: Job, first: bool) -> Result<(), StoreError> {
        {
            let mut queues = self.shared.lock();
            if let Some(e) = queues.failed.take() {
                return Err(e);
            }
            // Reads still answer; writes are refused for the rest of the run.
            if queues.poisoned && !matches!(job, Job::Run(_)) {
                return Err(StoreError::Unavailable("an earlier write failed".into()));
            }
            if queues.closed || self.thread.is_none() {
                return Err(gone());
            }
            if first {
                queues.first.push_back(job);
            } else {
                queues.after.push_back(job);
            }
        }
        self.shared.ready.notify_one();
        Ok(())
    }

    /// Runs `read` on the thread after everything queued, and waits for it.
    fn ask<T: Send + 'static>(
        &self,
        read: impl FnOnce(&mut Store) -> T + Send + 'static,
    ) -> Result<T, StoreError> {
        let (answer, answered) = mpsc::sync_channel(1);
        let job = Job::Run(Box::new(move |db| {
            let _ = answer.send(read(db));
        }));
        self.send(job, false)?;
        let value = answered.recv().map_err(|_| gone())?;
        // A write queued before it may have failed meanwhile.
        self.failure()?;
        Ok(value)
    }

    /// Ends the thread once what is queued is done: the database back.
    fn finish(&mut self) -> Option<Store> {
        self.shared.lock().closed = true;
        self.shared.ready.notify_one();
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
        self.send(Job::Apply(batch.clone()), true)
    }

    fn apply_made(&mut self, make: MakeBatch) -> Result<Vec<String>, StoreError> {
        self.send(Job::Make(make), false)?;
        Ok(Vec::new())
    }

    /// Everything queued is written; after a failed write, never (what came after it wasn't).
    fn flush(&mut self) -> Result<(), StoreError> {
        self.ask(|_| ())?;
        if self.shared.lock().poisoned {
            return Err(StoreError::Unavailable("an earlier write failed".into()));
        }
        Ok(())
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

/// One job, on the thread; one that panics is a failed write.
fn run(db: &mut Store, job: Job, shared: &Shared) {
    let done = catch_unwind(AssertUnwindSafe(|| match job {
        Job::Apply(batch) => write(db, &batch, shared),
        Job::Make(make) => {
            if shared.lock().poisoned {
                return;
            }
            let made = make();
            for why in &made.warnings {
                log::warn!("the snapshots kept: {why}");
            }
            write(db, &made.batch, shared);
        }
        Job::Run(read) => read(db),
    }));
    if done.is_err() {
        log::error!("the local database's writer: a job panicked; nothing more is written");
        shared.failed(StoreError::Unavailable("a write panicked".into()));
    }
}

/// Writes `batch`, unless a write failed already this run.
fn write(db: &mut Store, batch: &Batch, shared: &Shared) {
    if shared.lock().poisoned {
        return;
    }
    if let Err(e) = db.apply(batch) {
        shared.failed(e);
    }
}

fn gone() -> StoreError {
    StoreError::Unavailable("its writer stopped".into())
}
