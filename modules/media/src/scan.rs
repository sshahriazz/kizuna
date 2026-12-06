//! The scanner port: every stored file passes one before it is `ready`; a
//! file it finds infected is quarantined (stored but never served, kept
//! for review). The default ([`NoScanner`]) passes everything; a ClamAV
//! adapter streams the same chunks to `clamd` (a later slice).

use futures_util::future::BoxFuture;

/// A scanner's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Clean,
    /// What it found, for the log.
    Infected(String),
}

/// Scans files; one [`Scan`] per file.
pub trait Scanner: Send + Sync {
    fn begin(&self) -> Box<dyn Scan>;
}

/// One file's scan: fed its plaintext chunks in order, then asked.
pub trait Scan: Send {
    fn feed(&mut self, chunk: &[u8]);
    /// The verdict, or why there is none (the upload then fails).
    fn finish(self: Box<Self>) -> BoxFuture<'static, Result<Verdict, String>>;
}

/// Passes every file.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoScanner;

impl Scanner for NoScanner {
    fn begin(&self) -> Box<dyn Scan> {
        Box::new(NoScanner)
    }
}

impl Scan for NoScanner {
    fn feed(&mut self, _: &[u8]) {}

    fn finish(self: Box<Self>) -> BoxFuture<'static, Result<Verdict, String>> {
        Box::pin(async { Ok(Verdict::Clean) })
    }
}
