#![allow(clippy::unwrap_used)]

use std::io::{BufRead as _, BufReader};
use std::net::TcpListener;
use std::thread::JoinHandle;

use kizuna_client_core::backend::Id;

use super::*;

/// What the server was asked: the request line and the authorization.
type Asked = (String, Option<String>);

/// A server that answers one request with `head` (status line and
/// headers, no blank line) and `body`.
fn one_answer(head: &str, body: Vec<u8>) -> (String, JoinHandle<Asked>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let head = head.to_owned();
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let mut authorization = None;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).unwrap();
            if header.trim().is_empty() {
                break;
            }
            let (name, value) = header.split_once(':').unwrap();
            if name.eq_ignore_ascii_case("authorization") {
                authorization = Some(value.trim().to_owned());
            }
        }
        let mut answer = format!(
            "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        answer.extend(body);
        let _ = stream.write_all(&answer);
        (line.trim().to_owned(), authorization)
    });
    (base, served)
}

fn request() -> DataRequestId {
    Id::from_u128(0x0192_e0a0_c25c_7000_8000_0000_0000_0001)
}

const ZIP: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/zip";

#[test]
fn an_export_streams_into_its_file_with_the_session_token() {
    let archive: Vec<u8> = (0..200_000_u32).map(|n| (n % 251) as u8).collect();
    let (base, served) = one_answer(ZIP, archive.clone());
    let mut file = Vec::new();
    let stop = AtomicBool::new(false);
    let size = archive.len() as u64;
    let got = download_export(&base, "tok", request(), &mut file, size, &stop);
    assert_eq!(got, Ok(size));
    assert_eq!(file, archive);
    let (line, authorization) = served.join().unwrap();
    assert_eq!(line, format!("GET {} HTTP/1.1", export_path(request())));
    assert_eq!(authorization.as_deref(), Some("Bearer tok"));
}

#[test]
fn refusals_are_the_endpoint_s_statuses() {
    for (head, want) in [
        ("HTTP/1.1 401 Unauthorized", ExportFailure::SignedOut),
        ("HTTP/1.1 404 Not Found", ExportFailure::NotAvailable),
        (
            "HTTP/1.1 503 Service Unavailable",
            ExportFailure::Unavailable,
        ),
        (
            "HTTP/1.1 500 Internal Server Error",
            ExportFailure::Unreachable,
        ),
    ] {
        let (base, served) = one_answer(head, b"no".to_vec());
        let stop = AtomicBool::new(false);
        let got = download_export(&base, "tok", request(), &mut Vec::new(), 10, &stop);
        assert_eq!(got, Err(want), "{head}");
        served.join().unwrap();
    }
}

#[test]
fn an_archive_not_its_size_or_not_written_fails() {
    let stop = AtomicBool::new(false);
    // Longer than said: cut off, not kept.
    let (base, served) = one_answer(ZIP, vec![1; 30]);
    let got = download_export(&base, "tok", request(), &mut Vec::new(), 20, &stop);
    assert_eq!(got, Err(ExportFailure::Unreachable));
    served.join().unwrap();
    // Shorter.
    let (base, served) = one_answer(ZIP, vec![1; 10]);
    let got = download_export(&base, "tok", request(), &mut Vec::new(), 20, &stop);
    assert_eq!(got, Err(ExportFailure::Unreachable));
    served.join().unwrap();
    // Somewhere that can't be written.
    let (base, served) = one_answer(ZIP, vec![1; 20]);
    let mut full: &mut [u8] = &mut [0; 4];
    let got = download_export(&base, "tok", request(), &mut full, 20, &stop);
    assert_eq!(got, Err(ExportFailure::Unwritable));
    served.join().unwrap();
    // Stopped.
    let (base, served) = one_answer(ZIP, vec![1; 20]);
    let stopped = AtomicBool::new(true);
    let got = download_export(&base, "tok", request(), &mut Vec::new(), 20, &stopped);
    assert_eq!(got, Err(ExportFailure::Unreachable));
    served.join().unwrap();
}
