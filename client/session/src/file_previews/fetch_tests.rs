//! Fetching a preview's file: one request the first time, none once it is kept; a short or
//! refused download leaves nothing behind.

use std::io::Read as _;
use std::net::TcpListener;

use kizuna_client_core::backend::AttachmentId;

use super::*;
use crate::file_previews::cache::{Budget, Cache};
use crate::pictures::stream::reader_serving;
use crate::save_file::tests::folder;

const CAT: AttachmentId = AttachmentId::from_u128(7);
const LINK: &str = "/v1/media/files/cat?token=t";

/// A download endpoint that counts what it is asked.
pub(crate) struct Files {
    pub base: String,
    asked: Arc<AtomicUsize>,
    held: Arc<AtomicBool>,
}

impl Files {
    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::Relaxed)
    }

    /// Lets held answers go.
    pub fn release(&self) {
        self.held.store(false, Ordering::Relaxed);
    }
}

/// A download endpoint answering every request with `status` and `body`: held after its first
/// byte until released, if `held`.
pub(crate) fn serve(status: &'static str, body: &'static [u8], held: bool) -> Files {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("a port: {e}"));
    let base = format!(
        "http://{}",
        listener
            .local_addr()
            .unwrap_or_else(|e| panic!("its address: {e}"))
    );
    let files = Files {
        base,
        asked: Arc::default(),
        held: Arc::new(AtomicBool::new(held)),
    };
    let (count, held) = (Arc::clone(&files.asked), Arc::clone(&files.held));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let (count, held) = (Arc::clone(&count), Arc::clone(&held));
            std::thread::spawn(move || {
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                count.fetch_add(1, Ordering::Relaxed);
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let (first, rest) = body.split_at(body.len().min(1));
                let _ = stream.write_all(first);
                while held.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                let _ = stream.write_all(rest);
            });
        }
    });
    files
}

fn cat(size_bytes: u64) -> PreviewFile {
    PreviewFile {
        file: CAT,
        name: "cat.png".into(),
        filename: "cat.png".into(),
        size_bytes,
        screen: 1.into(),
    }
}

fn kept_in(name: &str) -> Cache {
    Cache::new(folder(&format!("fetch-{name}")), Budget::APP)
}

#[test]
fn a_file_is_fetched_once_and_then_read_from_the_cache() {
    let files = serve("200 OK", b"meow!", false);
    let reader = reader_serving(CAT, files.base.clone(), LINK, 5);
    let cache = kept_in("once");
    let progress = Progress::default();
    let first = fetch(Some(&reader), &cache.hold(CAT), &cat(5), &progress);
    assert_eq!(first, Ok(cache.path(CAT, "cat.png")));
    assert_eq!(
        std::fs::read(cache.path(CAT, "cat.png")).ok(),
        Some(b"meow!".to_vec())
    );
    assert_eq!(progress.got.load(Ordering::Relaxed), 5);
    let again = fetch(
        Some(&reader),
        &cache.hold(CAT),
        &cat(5),
        &Progress::default(),
    );
    assert_eq!(again, first);
    assert_eq!(files.asked(), 1, "the second preview asked nothing");
    cache.clear();
}

#[test]
fn a_short_download_or_none_leaves_nothing() {
    let base = serve("200 OK", b"meo", false).base;
    let cache = kept_in("short");
    let short = fetch(
        Some(&reader_serving(CAT, base, LINK, 5)),
        &cache.hold(CAT),
        &cat(5),
        &Progress::default(),
    );
    assert_eq!(short, Err(SaveFailure::Unreachable));
    assert_eq!(cache.hit(CAT, "cat.png", 5), None);
    let dir = cache.path(CAT, "cat.png");
    assert!(
        !dir.parent().unwrap_or(&dir).exists(),
        "no temporary file left, nor its folder"
    );
    assert_eq!(
        fetch(None, &cache.hold(CAT), &cat(5), &Progress::default()),
        Err(SaveFailure::Unreachable),
        "no server to read it from"
    );
    cache.clear();
}
