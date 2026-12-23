//! The server's download endpoint on a loopback port: every GET is answered with one file's
//! bytes, or with a 500 while told to fail; anything else with a 404. It counts what it served.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The fake: its address, how many answers are still to fail, and how many files it served.
pub struct Files {
    pub base: String,
    failing: Arc<AtomicUsize>,
    served: Arc<AtomicUsize>,
}

impl Files {
    /// The fake, serving `bytes` (as `image/png`).
    pub fn start(bytes: Vec<u8>) -> Self {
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
                serve.fetch_add(1, Ordering::SeqCst);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(&bytes);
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
