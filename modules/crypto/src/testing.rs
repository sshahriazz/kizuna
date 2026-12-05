//! A KEK in memory, for tests only (the `testing` feature, taken as a
//! dev-dependency; no configuration can choose it). It wraps like Transit
//! does (`vault:v1:<base64>`, AES-256-GCM under a random key of its own),
//! counts its calls, and can be "down" (failing at once) or "stalled"
//! (answering only when released) to stand in for an unreachable or a hung
//! OpenBao.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use aes_gcm::aead::{Aead as _, KeyInit as _};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::future::BoxFuture;
use zeroize::Zeroizing;

use crate::kek::{Kek, KekError, Plain, Wrapped};
use crate::{NONCE_LEN, new_key, nonce};

pub struct FakeKek {
    cipher: Aes256Gcm,
    down: AtomicBool,
    /// While `true`, calls wait.
    stalled: tokio::sync::watch::Sender<bool>,
    wraps: AtomicUsize,
    unwraps: AtomicUsize,
}

impl Default for FakeKek {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeKek {
    #[must_use]
    pub fn new() -> Self {
        let key = new_key().expect("the system's random source");
        Self {
            cipher: Aes256Gcm::new(&(*key).into()),
            down: AtomicBool::new(false),
            stalled: tokio::sync::watch::Sender::new(false),
            wraps: AtomicUsize::new(0),
            unwraps: AtomicUsize::new(0),
        }
    }

    /// Unreachable (`true`) or back (`false`).
    pub fn set_down(&self, down: bool) {
        self.down.store(down, Ordering::SeqCst);
    }

    /// Hung (`true`: calls wait) or released (`false`: they go on).
    pub fn set_stalled(&self, stalled: bool) {
        self.stalled.send_replace(stalled);
    }

    /// (wrap calls, unwrap calls) so far.
    #[must_use]
    pub fn calls(&self) -> (usize, usize) {
        (
            self.wraps.load(Ordering::SeqCst),
            self.unwraps.load(Ordering::SeqCst),
        )
    }

    async fn check(&self) -> Result<(), KekError> {
        let mut released = self.stalled.subscribe();
        // The sender lives as long as `self`.
        let _ = released.wait_for(|stalled| !*stalled).await;
        if self.down.load(Ordering::SeqCst) {
            Err(KekError("OpenBao login: can't connect".into()))
        } else {
            Ok(())
        }
    }

    fn open(&self, wrapped: &[u8]) -> Option<Plain> {
        let body = STANDARD.decode(wrapped.strip_prefix(b"vault:v1:")?).ok()?;
        let (nonce, ct) = body.split_at_checked(NONCE_LEN)?;
        let nonce: [u8; NONCE_LEN] = nonce.try_into().ok()?;
        self.cipher
            .decrypt(&Nonce::from(nonce), ct)
            .ok()
            .map(Zeroizing::new)
    }
}

impl Kek for FakeKek {
    fn name(&self) -> &str {
        "kizuna-test-kek"
    }

    fn wrap<'a>(&'a self, dek: &'a [u8]) -> BoxFuture<'a, Result<Wrapped, KekError>> {
        Box::pin(async move {
            self.wraps.fetch_add(1, Ordering::SeqCst);
            self.check().await?;
            let nonce = nonce().map_err(|e| KekError(e.to_string()))?;
            let mut body = nonce.to_vec();
            body.extend(
                self.cipher
                    .encrypt(&Nonce::from(nonce), dek)
                    .map_err(|_| KekError("fake wrap failed".into()))?,
            );
            Ok(Wrapped {
                ciphertext: format!("vault:v1:{}", STANDARD.encode(body)).into_bytes(),
                version: 1,
            })
        })
    }

    fn unwrap<'a>(
        &'a self,
        wrapped: &'a [Vec<u8>],
    ) -> BoxFuture<'a, Result<Vec<Option<Plain>>, KekError>> {
        Box::pin(async move {
            self.unwraps.fetch_add(1, Ordering::SeqCst);
            self.check().await?;
            Ok(wrapped.iter().map(|w| self.open(w)).collect())
        })
    }
}
