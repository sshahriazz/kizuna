//! The server's download endpoint on a loopback port: every GET is answered with one file's
//! bytes, or with a 500 while told to fail; anything else (an upload's stream, also to this
//! address) with a 404. It counts what it served. A test's pictures are read through the
//! session's reader as the app reads them (a link, then the bytes); links for the files a view
//! asks about are given with [`give_links`].

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{Entity, VisualTestContext};
use kizuna_client_core::backend::media::{DownloadLink, DownloadLinks};
use kizuna_client_core::backend::{AttachmentId, MediaCommand, MediaReply};
use kizuna_session::{Command, Event, Reply, Session};

use super::{NOW_MS, TestServer, poke};

/// The fake: its address, how many answers are still to fail, and how many files it served.
pub struct Files {
    pub base: String,
    failing: Arc<AtomicUsize>,
    served: Arc<AtomicUsize>,
}

impl Files {
    /// The fake, serving `bytes` (as `image/png`).
    pub fn start(bytes: Vec<u8>) -> Self {
        Self::serve(bytes, "image/png")
    }

    /// The fake, serving `bytes` (of `content_type`) for every GET.
    pub fn serve(bytes: Vec<u8>, content_type: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (failing, served) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (fail, serve) = (Arc::clone(&failing), Arc::clone(&served));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                let _ = reader.read_line(&mut request);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                }
                // Only downloads (an upload's stream, also to this address, is turned away).
                if !request.starts_with("GET ") {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 404 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    continue;
                }
                let failed = fail
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_ok();
                if failed {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 500 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    continue;
                }
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
                serve.fetch_add(1, Ordering::SeqCst);
            }
        });
        Self {
            base,
            failing,
            served,
        }
    }

    /// The next `n` answers fail (a 500).
    pub fn fail_next(&self, n: usize) {
        self.failing.store(n, Ordering::SeqCst);
    }

    /// How many times the file was served.
    pub fn served(&self) -> usize {
        self.served.load(Ordering::SeqCst)
    }
}

/// A GIF `side` × `side` playing `frames` frames (`frames` > 1: an animation, 100 ms each).
pub fn gif(side: u16, frames: usize) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend(side.to_le_bytes());
    b.extend(side.to_le_bytes());
    // A global colour table of two entries (black, white).
    b.extend([0x80, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF]);
    // Loops for ever (the NETSCAPE2.0 extension).
    b.extend([0x21, 0xFF, 11]);
    b.extend(b"NETSCAPE2.0");
    b.extend([3, 1, 0, 0, 0]);
    for _ in 0..frames {
        // A graphic control extension: 100 ms.
        b.extend([0x21, 0xF9, 4, 0, 10, 0, 0, 0]);
        // An image descriptor: at 0, 0, 1 × 1, no local colour table.
        b.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
        // Its LZW data: minimum code size 2, one block, then the end.
        b.extend([2, 2, 0x44, 0x01, 0]);
    }
    b.push(0x3B);
    b
}

/// Gives a link (good for an hour) for each file the last unanswered link request asked for;
/// whether there was one.
pub fn give_links(
    server: &TestServer,
    session: &Entity<Session>,
    answered: &mut Vec<kizuna_session::CommandId>,
    cx: &mut VisualTestContext,
) -> bool {
    let asks =
        server.all_sent(|c| matches!(c, Command::Media(MediaCommand::AuthorizeDownloads { .. })));
    let mut gave = false;
    for asked in asks {
        if answered.contains(&asked) {
            continue;
        }
        answered.push(asked);
        let Some(Command::Media(MediaCommand::AuthorizeDownloads { files })) =
            server.command(asked)
        else {
            continue;
        };
        server.say(Event::Reply(asked, Ok(Reply::Media(links(&files)))));
        gave = true;
    }
    poke(session, cx);
    gave
}

/// Links for `files`, an hour long.
fn links(files: &[AttachmentId]) -> MediaReply {
    MediaReply::DownloadLinks(DownloadLinks {
        links: files
            .iter()
            .map(|file| DownloadLink {
                file: *file,
                path: format!("/v1/media/files/{file}?token=t"),
                expires_at_ms: NOW_MS + 3_600_000,
            })
            .collect(),
        refused: Vec::new(),
    })
}
