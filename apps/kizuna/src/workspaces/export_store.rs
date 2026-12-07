//! An export's archive at rest (slice 14.1; docs/02 §9.52): written once
//! into object storage as it is made, sealed in chunks as a file is
//! (docs/03 §5.7: 64 KiB chunks, each `nonce ‖ ciphertext+tag`, its AAD
//! binding the export, the key, its place and whether it is the last), so
//! no plaintext of it is ever stored and it is never held whole. The key
//! is the person's own (`Owner::Personal`), destroyed with them (14.2).
//!
//! [`Archive`] keeps the ZIP's records and the manifest (each entry's
//! size and SHA-256) as entries go in, and writes them through a
//! [`Sealer`].

use aws_lc_rs::digest;
use bytes::{Bytes, BytesMut};
use kizuna_module_crypto::DataKey;
use kizuna_module_media::Writer;
use kizuna_module_media::pieces::{self, CHUNK, NONCE};
use uuid::Uuid;

use crate::zip::Zip;

/// Seals bytes as they come into one stored object.
pub(super) struct Sealer {
    writer: Writer,
    key: DataKey,
    /// The export: what each chunk's AAD binds it to.
    id: Uuid,
    buf: BytesMut,
    index: u64,
    size: u64,
}

impl Sealer {
    pub(super) fn new(writer: Writer, key: DataKey, id: Uuid) -> Self {
        Self {
            writer,
            key,
            id,
            buf: BytesMut::new(),
            index: 0,
            size: 0,
        }
    }

    async fn seal(&mut self, chunk: &[u8], last: bool) -> Result<(), String> {
        let aad = pieces::aad(self.id, self.key.id(), self.index, last);
        let sealed = self.key.seal(chunk, &aad).map_err(|e| e.to_string())?;
        let mut frame = Vec::with_capacity(NONCE + sealed.ciphertext.len());
        frame.extend_from_slice(&sealed.nonce);
        frame.extend_from_slice(&sealed.ciphertext);
        self.writer
            .write(Bytes::from(frame))
            .await
            .map_err(|e| e.to_string())?;
        self.index += 1;
        Ok(())
    }

    /// The archive's next bytes. A chunk is sealed once more come after
    /// it, so the last one is known to be last.
    pub(super) async fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.buf.extend_from_slice(bytes);
        self.size += bytes.len() as u64;
        while self.buf.len() > CHUNK {
            let chunk = self.buf.split_to(CHUNK);
            self.seal(&chunk, false).await?;
        }
        Ok(())
    }

    /// Seals the rest (an empty archive is one empty chunk) and stores the
    /// object: the archive's plaintext size.
    pub(super) async fn finish(mut self) -> Result<u64, String> {
        let rest = std::mem::take(&mut self.buf);
        self.seal(&rest, true).await?;
        self.writer.finish().await.map_err(|e| e.to_string())?;
        Ok(self.size)
    }

    /// Leaves nothing stored.
    pub(super) async fn abort(self) {
        if let Err(e) = self.writer.abort().await {
            tracing::warn!(export = %self.id, error = %e, "an export's parts weren't cleaned up");
        }
    }
}

/// One file in the manifest.
#[derive(Debug, Clone, serde::Serialize)]
pub(super) struct Listed {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The archive being made: ZIP records, the manifest, the sealed object.
pub(super) struct Archive {
    zip: Zip,
    sealer: Sealer,
    pub(super) listed: Vec<Listed>,
    open: Option<(String, digest::Context)>,
}

impl Archive {
    pub(super) fn new(sealer: Sealer, unix_secs: i64) -> Self {
        Self {
            zip: Zip::new(unix_secs),
            sealer,
            listed: Vec::new(),
            open: None,
        }
    }

    /// An entry with all its bytes.
    pub(super) async fn whole(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        let out = self.zip.whole(path, bytes).map_err(|e| e.to_string())?;
        self.sealer.write(&out).await?;
        self.listed.push(Listed {
            path: path.to_owned(),
            size: bytes.len() as u64,
            sha256: hex(digest::digest(&digest::SHA256, bytes).as_ref()),
        });
        Ok(())
    }

    /// Begins an entry streamed in with [`Archive::data`], ended by
    /// [`Archive::end`].
    pub(super) async fn begin(&mut self, path: &str) -> Result<(), String> {
        let header = self.zip.begin(path);
        self.sealer.write(&header).await?;
        self.open = Some((path.to_owned(), digest::Context::new(&digest::SHA256)));
        Ok(())
    }

    pub(super) async fn data(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.zip.data(bytes).map_err(|e| e.to_string())?;
        if let Some((_, hash)) = self.open.as_mut() {
            hash.update(bytes);
        }
        self.sealer.write(bytes).await
    }

    pub(super) async fn end(&mut self, size: u64) -> Result<(), String> {
        let descriptor = self.zip.end();
        self.sealer.write(&descriptor).await?;
        if let Some((path, hash)) = self.open.take() {
            self.listed.push(Listed {
                path,
                size,
                sha256: hex(hash.finish().as_ref()),
            });
        }
        Ok(())
    }

    /// Writes the directory and stores the archive: its size.
    pub(super) async fn finish(self) -> Result<u64, String> {
        let mut sealer = self.sealer;
        sealer.write(&self.zip.finish()).await?;
        sealer.finish().await
    }

    pub(super) async fn abort(self) {
        self.sealer.abort().await;
    }
}
