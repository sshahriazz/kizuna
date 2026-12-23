#![allow(clippy::unwrap_used)]

use std::io::{BufRead as _, BufReader};
use std::net::TcpListener;
use std::thread::JoinHandle;

use kizuna_client_core::backend::Id;
use kizuna_client_core::backend::media::{MediaErrorCode, Next, upload_path};
use kizuna_contract_media::{Attachment, AttachmentState, Message as _};

use super::*;

/// What the server was sent.
#[derive(Debug)]
struct Asked {
    line: String,
    authorization: Option<String>,
    body: Vec<u8>,
}

/// A server that answers one request with `head` (status line and
/// headers, no blank line) and `body`, after reading what was sent.
fn one_answer(head: String, body: Vec<u8>) -> (String, JoinHandle<Asked>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let (mut authorization, mut length) = (None, 0_u64);
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).unwrap();
            if header.trim().is_empty() {
                break;
            }
            let (name, value) = header.split_once(':').unwrap();
            match name.to_ascii_lowercase().as_str() {
                "authorization" => authorization = Some(value.trim().to_owned()),
                "content-length" => length = value.trim().parse().unwrap(),
                _ => {}
            }
        }
        // A stream broken off leaves less.
        let mut sent = Vec::new();
        let _ = reader.by_ref().take(length).read_to_end(&mut sent);
        let mut answer = format!(
            "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        answer.extend(body);
        let _ = stream.write_all(&answer);
        Asked {
            line: line.trim().to_owned(),
            authorization,
            body: sent,
        }
    });
    (base, served)
}

fn ticket() -> UploadTicket {
    let file = Id::from_u128(7);
    UploadTicket {
        file,
        path: upload_path(file),
        token: "tok".into(),
        expires_at_ms: 1,
    }
}

#[test]
fn an_upload_streams_its_bytes_with_its_token_and_answers_the_file() {
    let stored = Attachment {
        id: Id::<MediaFile>::from_u128(7).to_wire(),
        state: AttachmentState::Ready.into(),
        filename: "notes.txt".into(),
        content_type: "text/plain".into(),
        size_bytes: 5,
        ..Attachment::default()
    };
    let (base, served) = one_answer("HTTP/1.1 200 OK".into(), stored.encode_to_vec());
    let mut told = Vec::new();
    let stop = AtomicBool::new(false);
    let file = upload(&base, &ticket(), &b"hello"[..], 5, &stop, |n| told.push(n)).unwrap();
    let asked = served.join().unwrap();
    assert_eq!(asked.line, format!("POST {} HTTP/1.1", ticket().path));
    assert_eq!(asked.authorization.as_deref(), Some("Bearer tok"));
    assert_eq!(asked.body, b"hello");
    assert_eq!(told, [5], "told at the end");
    assert_eq!(
        (file.id, file.filename.as_str()),
        (ticket().file, "notes.txt")
    );
}

#[test]
fn a_busy_server_says_when_to_come_back() {
    let (base, served) = one_answer(
        "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 2\r\nContent-Type: application/json".into(),
        br#"{"code":"busy","message":"Busy. Try again shortly."}"#.to_vec(),
    );
    let stop = AtomicBool::new(false);
    let failure = upload(&base, &ticket(), &b"hello"[..], 5, &stop, |_| {}).unwrap_err();
    served.join().unwrap();
    assert_eq!(failure.code, Some(MediaErrorCode::Busy));
    assert_eq!(failure.message, "Busy. Try again shortly.");
    assert_eq!(failure.next(), Next::Again(Duration::from_secs(2)));
}

#[test]
fn a_stopped_upload_breaks_off() {
    let (base, served) = one_answer("HTTP/1.1 200 OK".into(), Vec::new());
    let stop = AtomicBool::new(true);
    let failure = upload(&base, &ticket(), &b"hello"[..], 5, &stop, |_| {}).unwrap_err();
    assert_eq!(failure, TransferFailure::unreachable());
    assert!(
        served.join().unwrap().body.len() < 5,
        "the bytes never all went"
    );
}

#[test]
fn a_download_streams_into_its_writer_and_a_dead_link_is_not_found() {
    let (base, served) = one_answer(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain".into(),
        b"hello".to_vec(),
    );
    let stop = AtomicBool::new(false);
    let mut into = Vec::new();
    let path = "/v1/media/files/x?token=t";
    assert_eq!(download(&base, path, &mut into, 1024, &stop), Ok(5));
    assert_eq!(into, b"hello");
    assert_eq!(served.join().unwrap().line, format!("GET {path} HTTP/1.1"));

    let (base, served) = one_answer(
        "HTTP/1.1 404 Not Found\r\nContent-Type: application/json".into(),
        br#"{"code":"not_found","message":"This file isn't available."}"#.to_vec(),
    );
    let failure = download(&base, path, &mut Vec::new(), 1024, &stop).unwrap_err();
    served.join().unwrap();
    assert_eq!(failure.code, Some(MediaErrorCode::NotFound));
    assert_eq!(failure.next(), Next::GiveUp);
    // More than allowed: broken off.
    let (base, served) = one_answer("HTTP/1.1 200 OK".into(), b"hello".to_vec());
    assert!(download(&base, path, &mut Vec::new(), 2, &stop).is_err());
    served.join().unwrap();
}

/// A server that takes one request and answers `head` (no blank line)
/// and `start` of a longer body, then sends nothing more (a stalled
/// line) until told to end; `head` empty: it never answers at all.
fn stalled(head: &'static str, start: &'static [u8]) -> (String, std::sync::mpsc::Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (end, ended) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
        }
        if !head.is_empty() {
            let mut answer = format!("{head}\r\nContent-Length: 1000\r\n\r\n").into_bytes();
            answer.extend_from_slice(start);
            let _ = stream.write_all(&answer);
            let _ = stream.flush();
        }
        // Held open, silent, until the test is done.
        let _ = ended.recv_timeout(std::time::Duration::from_secs(30));
    });
    (base, end)
}

/// 1b's follow-up: a download whose line stalls (no answer, or a body
/// that stops coming) breaks off soon after its stop flag is set, not
/// at its timeout, and says it was unreachable; what came is kept.
#[test]
fn a_stalled_download_stops_when_told() {
    use std::sync::Arc;
    use std::time::Instant;

    for (head, start) in [("HTTP/1.1 200 OK", &b"hello"[..]), ("", &b""[..])] {
        let (base, end) = stalled(head, start);
        let stop = Arc::new(AtomicBool::new(false));
        let setter = Arc::clone(&stop);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            setter.store(true, Ordering::Relaxed);
        });
        let began = Instant::now();
        let mut into = Vec::new();
        let failure = download(&base, "/v1/media/files/x?token=t", &mut into, 1000, &stop);
        let took = began.elapsed();
        assert!(failure.is_err(), "stopped: {failure:?}");
        assert!(
            took < std::time::Duration::from_secs(3),
            "broke off at once, not at the timeout: {took:?}"
        );
        assert_eq!(into, start, "what came before the stall is written");
        let _ = end.send(());
    }
}

/// Round 2's re-check: stopped reads on stalled lines never hold up a live read; past the
/// cap of threads left behind, a new read fails at once instead of waiting.
#[test]
fn reads_left_on_stalled_lines_never_hold_up_a_live_read() {
    use std::time::Instant;

    static LEFT: Abandoned = Abandoned::new(13);
    let mut ends = Vec::new();
    for _ in 0..12 {
        let (base, end) = stalled("", b"");
        ends.push(end);
        let stop = AtomicBool::new(true);
        let url = format!("{base}/v1/media/files/x?token=t");
        let read = read_into(url, &mut Vec::new(), 1000, &stop, &LEFT, STALL);
        assert!(read.is_err(), "stopped");
    }
    assert_eq!(LEFT.left(), 12, "left behind, still on their lines");
    // A live read goes at once.
    let (base, served) = one_answer("HTTP/1.1 200 OK".into(), b"hello".to_vec());
    let began = Instant::now();
    let mut into = Vec::new();
    let url = format!("{base}/v1/media/files/y?token=t");
    let stop = AtomicBool::new(false);
    assert_eq!(read_into(url, &mut into, 1000, &stop, &LEFT, STALL), Ok(5));
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
    served.join().unwrap();
    // One more left behind fills the cap: the next read fails at once, asking nothing.
    let (base, end) = stalled("", b"");
    ends.push(end);
    let stopped = AtomicBool::new(true);
    let _ = read_into(
        format!("{base}/x"),
        &mut Vec::new(),
        1000,
        &stopped,
        &LEFT,
        STALL,
    );
    assert_eq!(LEFT.left(), 13);
    let began = Instant::now();
    let url = "http://127.0.0.1:9/never".to_owned();
    assert!(read_into(url, &mut Vec::new(), 1000, &stop, &LEFT, STALL).is_err());
    assert!(
        began.elapsed() < Duration::from_millis(50),
        "failed at once"
    );
    // Their lines give: they are counted no more.
    for end in ends {
        let _ = end.send(());
    }
    let began = Instant::now();
    while LEFT.left() > 0 && began.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(LEFT.left(), 0);
}

/// A body that stops coming is broken off after the stall timeout with no byte, without
/// being stopped.
#[test]
fn a_body_that_stops_coming_breaks_off_after_the_stall_timeout() {
    use std::time::Instant;

    static LEFT: Abandoned = Abandoned::new(4);
    let (base, end) = stalled("HTTP/1.1 200 OK", b"hello");
    let stop = AtomicBool::new(false);
    let began = Instant::now();
    let mut into = Vec::new();
    let url = format!("{base}/v1/media/files/x?token=t");
    let read = read_into(
        url,
        &mut into,
        1000,
        &stop,
        &LEFT,
        Duration::from_millis(300),
    );
    assert!(read.is_err());
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(into, b"hello");
    let _ = end.send(());
}
