//! Object storage for stored files (SeaweedFS's S3 API in deployments, in
//! memory in tests): written once, read as a stream, deleted by the sweep.
//! Keys are random ([`object_key`]), never derived from ids or names.
//!
//! A file up to one part ([`PART`]) is buffered and put in one request; a
//! larger one goes up as a multipart upload, at most [`IN_FLIGHT`] parts at
//! once, so an upload holds a bounded amount of memory whatever its size.

use std::sync::Arc;

use bytes::Bytes;
use futures_util::stream::{BoxStream, StreamExt as _};
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt as _, PutPayloadMut, WriteMultipart};

/// A multipart upload's part size (S3's least, but for the last).
pub const PART: usize = 5 * 1024 * 1024;
/// Parts uploading at once per file.
pub const IN_FLIGHT: usize = 2;

/// Object storage failed; details for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageError(pub String);

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "object storage: {}", self.0)
    }
}

impl std::error::Error for StorageError {}

impl From<object_store::Error> for StorageError {
    fn from(e: object_store::Error) -> Self {
        Self(e.to_string())
    }
}

/// A new random object key: `files/<32 hex>`.
///
/// # Errors
/// The system's randomness failed.
pub fn object_key() -> Result<String, StorageError> {
    let mut raw = [0u8; 16];
    aws_lc_rs::rand::fill(&mut raw).map_err(|_| StorageError("randomness failed".into()))?;
    let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("files/{hex}"))
}

/// The bucket.
#[derive(Clone)]
pub struct Blobs {
    store: Arc<dyn ObjectStore>,
}

impl std::fmt::Debug for Blobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Blobs").finish_non_exhaustive()
    }
}

impl Blobs {
    #[must_use]
    pub fn new(store: Arc<dyn ObjectStore>) -> Self {
        Self { store }
    }

    /// An empty bucket in memory (tests, and nodes without one set up are
    /// given none at all, not this).
    #[must_use]
    pub fn in_memory() -> Self {
        Self::new(Arc::new(object_store::memory::InMemory::new()))
    }

    /// Starts writing `key`, `size` bytes in all.
    ///
    /// # Errors
    /// The multipart upload couldn't be started.
    pub async fn writer(&self, key: &str, size: u64) -> Result<Writer, StorageError> {
        let path = Path::from(key);
        let inner = if size <= PART as u64 {
            Inner::Small(PutPayloadMut::new())
        } else {
            Inner::Large(WriteMultipart::new_with_chunk_size(
                self.store.put_multipart(&path).await?,
                PART,
            ))
        };
        Ok(Writer {
            store: Arc::clone(&self.store),
            path,
            inner,
        })
    }

    /// `key`'s bytes, as they come.
    ///
    /// # Errors
    /// It isn't there, or the store failed.
    pub async fn read(
        &self,
        key: &str,
    ) -> Result<BoxStream<'static, Result<Bytes, StorageError>>, StorageError> {
        let got = self.store.get(&Path::from(key)).await?;
        Ok(got
            .into_stream()
            .map(|r| r.map_err(StorageError::from))
            .boxed())
    }

    /// Deletes `key` (gone already is fine).
    ///
    /// # Errors
    /// The store failed.
    pub async fn delete(&self, key: &str) -> Result<(), StorageError> {
        match self.store.delete(&Path::from(key)).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Stores a small object `key` (a record, not a file) in one request.
    ///
    /// # Errors
    /// The store failed.
    pub async fn put_small(&self, key: &str, bytes: Bytes) -> Result<(), StorageError> {
        self.store.put(&Path::from(key), bytes.into()).await?;
        Ok(())
    }

    /// The whole of a small object `key`.
    ///
    /// # Errors
    /// It isn't there, or the store failed.
    pub async fn get_small(&self, key: &str) -> Result<Bytes, StorageError> {
        Ok(self.store.get(&Path::from(key)).await?.bytes().await?)
    }

    /// The keys of every object under `prefix` (a folder: `prefix/…`).
    ///
    /// # Errors
    /// The store failed.
    pub async fn list(&self, prefix: &str) -> Result<Vec<String>, StorageError> {
        let found: Vec<_> = self
            .store
            .list(Some(&Path::from(prefix)))
            .map(|r| r.map(|meta| meta.location.to_string()))
            .collect()
            .await;
        found
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(StorageError::from)
    }
}

enum Inner {
    Small(PutPayloadMut),
    Large(WriteMultipart),
}

/// One object being written: [`Writer::finish`] stores it,
/// [`Writer::abort`] (or dropping it) leaves nothing.
pub struct Writer {
    store: Arc<dyn ObjectStore>,
    path: Path,
    inner: Inner,
}

impl std::fmt::Debug for Writer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Writer")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Writer {
    /// The next bytes, waiting while too many parts are uploading.
    ///
    /// # Errors
    /// A part failed to upload.
    pub async fn write(&mut self, bytes: Bytes) -> Result<(), StorageError> {
        match &mut self.inner {
            Inner::Small(buf) => buf.push(bytes),
            Inner::Large(up) => {
                up.wait_for_capacity(IN_FLIGHT).await?;
                up.put(bytes);
            }
        }
        Ok(())
    }

    /// Stores the object.
    ///
    /// # Errors
    /// The store failed (a multipart upload is aborted).
    pub async fn finish(self) -> Result<(), StorageError> {
        match self.inner {
            Inner::Small(buf) => {
                self.store.put(&self.path, buf.freeze()).await?;
            }
            Inner::Large(up) => {
                up.finish().await?;
            }
        }
        Ok(())
    }

    /// Abandons it, cleaning up any parts.
    ///
    /// # Errors
    /// The store failed to clean up its parts.
    pub async fn abort(self) -> Result<(), StorageError> {
        match self.inner {
            Inner::Small(_) => Ok(()),
            Inner::Large(up) => Ok(up.abort().await?),
        }
    }
}

#[cfg(test)]
mod tests {
    use futures_util::TryStreamExt as _;

    use super::*;

    async fn round_trip(size: usize) {
        let blobs = Blobs::in_memory();
        let key = object_key().unwrap();
        let data: Vec<u8> = (0..size).map(|i| (i % 253) as u8).collect();
        let mut w = blobs.writer(&key, size as u64).await.unwrap();
        for part in data.chunks(100_000) {
            w.write(Bytes::copy_from_slice(part)).await.unwrap();
        }
        w.finish().await.unwrap();
        let back: Vec<Bytes> = blobs.read(&key).await.unwrap().try_collect().await.unwrap();
        assert_eq!(back.concat(), data);
        blobs.delete(&key).await.unwrap();
        assert!(blobs.read(&key).await.is_err());
        blobs.delete(&key).await.unwrap();
    }

    #[tokio::test]
    async fn small_and_multipart_objects_round_trip() {
        round_trip(0).await;
        round_trip(1234).await;
        round_trip(PART * 2 + 17).await;
    }

    #[tokio::test]
    async fn small_records_are_listed_by_folder() {
        let blobs = Blobs::in_memory();
        blobs
            .put_small("ledger/a.json", Bytes::from_static(b"{}"))
            .await
            .unwrap();
        blobs
            .put_small("ledger/b.json", Bytes::from_static(b"[]"))
            .await
            .unwrap();
        blobs
            .put_small("files/c", Bytes::from_static(b"x"))
            .await
            .unwrap();
        let mut listed = blobs.list("ledger").await.unwrap();
        listed.sort();
        assert_eq!(listed, ["ledger/a.json", "ledger/b.json"]);
        assert_eq!(&blobs.get_small("ledger/b.json").await.unwrap()[..], b"[]");
        assert!(blobs.list("nothing").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn aborted_writes_leave_nothing() {
        let blobs = Blobs::in_memory();
        for size in [10, PART as u64 + 1] {
            let key = object_key().unwrap();
            let mut w = blobs.writer(&key, size).await.unwrap();
            w.write(Bytes::from_static(b"partial")).await.unwrap();
            w.abort().await.unwrap();
            assert!(blobs.read(&key).await.is_err());
        }
        assert_ne!(object_key().unwrap(), object_key().unwrap());
    }
}
