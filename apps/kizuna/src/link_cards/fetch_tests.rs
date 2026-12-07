//! The fetcher's rules: the done-check (a link to 169.254.169.254 is
//! refused, written or redirected to), the other refusals, and a page
//! fetched from a local server (which only the tests' fetcher may reach).

use std::future::IntoFuture as _;

use axum::Router;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;

use super::*;

const PAGE: &str = r#"<!doctype html><html><head>
<meta property="og:title" content="Rail spacing, take three">
<meta property="og:site_name" content="Kizuna design">
</head><body>never read</body></html>"#;

/// A local server: a page, redirects (to cloud metadata, in a loop), and
/// JSON. Its base URL.
async fn server() -> String {
    let app = Router::new()
        .route(
            "/card",
            get(|| async { ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], PAGE) }),
        )
        .route(
            "/to-metadata",
            get(|| async {
                (
                    StatusCode::FOUND,
                    [(
                        header::LOCATION,
                        HeaderValue::from_static("http://169.254.169.254/latest/meta-data/"),
                    )],
                )
                    .into_response()
            }),
        )
        .route(
            "/loop",
            get(|| async {
                (
                    StatusCode::FOUND,
                    [(header::LOCATION, HeaderValue::from_static("/loop"))],
                )
                    .into_response()
            }),
        )
        .route(
            "/json",
            get(|| async { ([(header::CONTENT_TYPE, "application/json")], "{}") }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(axum::serve(listener, app).into_future());
    base
}

/// The done-check: cloud metadata is never fetched, however it's written.
#[tokio::test]
async fn a_link_to_cloud_metadata_is_refused() {
    let f = Fetcher::new().unwrap();
    for link in [
        "http://169.254.169.254/latest/meta-data/",
        "https://169.254.169.254/",
        "http://[::ffff:169.254.169.254]/",
        "http://[::ffff:a9fe:a9fe]/computeMetadata/v1/",
        "http://[fd00:ec2::254]/latest/meta-data/",
        "http://100.100.100.200/latest/meta-data/",
    ] {
        assert_eq!(f.page(link).await, Err(Refused::Address), "{link}");
    }
}

#[tokio::test]
async fn private_names_ports_and_odd_links_are_refused() {
    let f = Fetcher::new().unwrap();
    // Names that resolve only to loopback: the resolver keeps nothing.
    assert_eq!(f.page("http://localhost/").await, Err(Refused::Address));
    for link in ["http://127.0.0.1/", "http://10.0.0.1/", "http://[::1]/"] {
        assert_eq!(f.page(link).await, Err(Refused::Address), "{link}");
    }
    assert_eq!(f.page("http://example.com:8080/").await, Err(Refused::Port));
    assert_eq!(
        f.page("http://169.254.169.254:80/").await,
        Err(Refused::Address)
    );
    for link in [
        "ftp://example.com/",
        "file:///etc/passwd",
        "http://user:pw@example.com/",
        "not a link",
    ] {
        assert_eq!(f.page(link).await, Err(Refused::Link), "{link}");
    }
}

/// A local page reads (with the tests' fetcher); a redirect to cloud
/// metadata is refused at the hop, a loop after REDIRECTS_MAX, JSON as
/// not HTML. The real fetcher can't reach the local server at all.
#[tokio::test]
async fn pages_are_read_and_redirects_are_checked_at_every_hop() {
    let base = server().await;
    let f = Fetcher::for_local_tests();
    let page = f.page(&format!("{base}/card")).await.unwrap();
    assert!(page.html.contains("og:title"));
    let c = crate::link_cards::page::card("https://k.example", &page.url, &page.html).unwrap();
    assert_eq!(c.title, "Rail spacing, take three");

    assert_eq!(
        f.page(&format!("{base}/to-metadata")).await,
        Err(Refused::Address)
    );
    assert_eq!(
        f.page(&format!("{base}/loop")).await,
        Err(Refused::Redirects)
    );
    assert_eq!(f.page(&format!("{base}/json")).await, Err(Refused::NotHtml));
    assert_eq!(
        f.page(&format!("{base}/missing")).await,
        Err(Refused::Status(404))
    );

    // The real fetcher: not that port, and not loopback on its own one.
    let real = Fetcher::new().unwrap();
    assert_eq!(real.page(&format!("{base}/card")).await, Err(Refused::Port));
    assert_eq!(
        real.page("http://127.0.0.1/card").await,
        Err(Refused::Address)
    );
}

#[test]
fn the_head_ends_at_its_close_or_the_body() {
    assert!(ends_head(b"<html><head></HEAD>"));
    assert!(ends_head(b"<head><title>x</title><BODY>"));
    assert!(!ends_head(b"<head><title>x</title>"));
}
