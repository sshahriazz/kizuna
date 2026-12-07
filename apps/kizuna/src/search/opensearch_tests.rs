//! The OpenSearch adapter: the requests it builds (always), and a round
//! trip against a real OpenSearch when `KIZUNA_TEST_OPENSEARCH_URL` is set
//! (with `KIZUNA_TEST_OPENSEARCH_USER` / `_PASSWORD`, default `admin` and
//! none); skipped without one.

use kizuna_contract_messaging::search::{self, Has};
use serde_json::json;
use uuid::Uuid;

use super::super::{Doc, Find, MessageIndex as _};
use super::{OpenSearch, doc_json, found, mapping, query_json};

fn doc(channel: Uuid, body: &str, version: i64) -> Doc {
    Doc {
        message: Uuid::now_v7(),
        channel,
        thread: None,
        workspace: Some(Uuid::nil()),
        author: Uuid::nil(),
        created_at_ms: 1_765_000_000_000,
        body: body.into(),
        has: vec![Has::File],
        mentions: Vec::new(),
        version,
    }
}

#[test]
fn the_body_is_indexed_but_never_stored() {
    let m = mapping();
    assert_eq!(m["mappings"]["_source"]["excludes"], json!(["body"]));
    assert_eq!(m["mappings"]["dynamic"], "strict");
    assert_eq!(m["mappings"]["properties"]["body"]["type"], "text");
    // Every field a document carries is mapped.
    let d = doc_json(&doc(Uuid::nil(), "hi", 1));
    for key in d.as_object().unwrap().keys() {
        assert!(m["mappings"]["properties"][key].is_object(), "{key}");
    }
    assert_eq!(d["has"], json!(["file"]));
}

#[test]
fn a_query_always_filters_by_channel_and_allows_typos() {
    let q =
        search::parse(r#"deploy fridy "release notes" from:ada has:pin after:2026-12-01"#).unwrap();
    let channels = [Uuid::now_v7(), Uuid::now_v7()];
    let authors = [Uuid::now_v7()];
    let body = query_json(&Find {
        query: &q,
        channels: &channels,
        authors: &authors,
        workspace: None,
        from: 20,
        size: 21,
    });
    let inner = &body["query"]["function_score"]["query"]["bool"]["must"][0]["bool"];
    let must = inner["must"].as_array().unwrap();
    assert_eq!(must.len(), 3);
    assert_eq!(must[0]["match"]["body"]["fuzziness"], "AUTO");
    assert_eq!(must[0]["match"]["body"]["prefix_length"], 1);
    assert_eq!(must[2]["match_phrase"]["body"], "release notes");
    let filter = inner["filter"].as_array().unwrap();
    assert_eq!(
        filter[0]["terms"]["channel_id"],
        json!([channels[0].to_string(), channels[1].to_string()])
    );
    assert_eq!(filter[1]["terms"]["author_id"][0], authors[0].to_string());
    assert_eq!(filter[2]["term"]["has"], "pin");
    assert_eq!(filter[3]["range"]["created_at"]["gte"], q.after_ms.unwrap());
    assert_eq!(
        (body["from"].as_u64(), body["size"].as_u64()),
        (Some(20), Some(21))
    );
    assert_eq!(
        body["_source"],
        json!(["message_id", "channel_id", "thread_id"])
    );

    // Filters only: newest first, no scoring.
    let only = search::parse("has:file").unwrap();
    let body = query_json(&Find {
        query: &only,
        channels: &channels,
        authors: &[],
        workspace: Some(Uuid::nil()),
        from: 0,
        size: 5,
    });
    assert_eq!(body["sort"][0]["created_at"], "desc");
    assert_eq!(
        body["query"]["bool"]["filter"][1]["term"]["workspace_id"],
        Uuid::nil().to_string()
    );
}

#[test]
fn hits_are_read_back_by_id() {
    let (m, c, t) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let body = json!({ "hits": { "hits": [
        { "_source": { "message_id": m.to_string(), "channel_id": c.to_string(), "thread_id": t.to_string() } },
        { "_source": { "message_id": "not an id", "channel_id": c.to_string() } },
        { "_source": { "message_id": m.to_string(), "channel_id": c.to_string(), "thread_id": null } }
    ] } });
    let hits = found(&body);
    assert_eq!(hits.len(), 2);
    assert_eq!((hits[0].stored_in(), hits[1].stored_in()), (t, c));
}

fn live() -> Option<OpenSearch> {
    let Ok(url) = std::env::var("KIZUNA_TEST_OPENSEARCH_URL") else {
        eprintln!("KIZUNA_TEST_OPENSEARCH_URL not set: skipping");
        return None;
    };
    let cfg = kizuna_config::OpenSearchConfig {
        url,
        user: std::env::var("KIZUNA_TEST_OPENSEARCH_USER").unwrap_or_else(|_| "admin".into()),
        password: kizuna_config::Secret::new(
            std::env::var("KIZUNA_TEST_OPENSEARCH_PASSWORD").unwrap_or_default(),
        ),
    };
    let alias = format!("kizuna-test-{}", Uuid::now_v7().simple());
    Some(OpenSearch::named(&cfg, &alias).unwrap().refreshing())
}

/// Against a real OpenSearch: made once, written with versions, found by
/// words with a typo and by phrase, only in the channels asked, removed.
#[tokio::test]
async fn round_trip_on_a_real_opensearch() {
    let Some(index) = live() else { return };
    index.ensure().await.unwrap();
    index.ensure().await.unwrap();
    let (seen, hidden) = (Uuid::now_v7(), Uuid::now_v7());
    let a = doc(seen, "The deploy is on Friday, read the release notes", 5);
    let b = doc(hidden, "deploy secrets", 3);
    index.put(&a).await.unwrap();
    index.put(&b).await.unwrap();
    // An older version doesn't replace a newer one.
    let mut stale = a.clone();
    stale.body = "nothing".into();
    stale.version = 4;
    index.put(&stale).await.unwrap();

    let find = |q: &search::Query| {
        let q = q.clone();
        let index = index.clone();
        async move {
            index
                .find(&Find {
                    query: &q,
                    channels: &[seen],
                    authors: &[],
                    workspace: None,
                    from: 0,
                    size: 10,
                })
                .await
                .unwrap()
        }
    };
    let typo = find(&search::parse("delpoy fridy").unwrap()).await;
    assert_eq!(
        typo.iter().map(|f| f.message).collect::<Vec<_>>(),
        [a.message]
    );
    let phrase = find(&search::parse("\"release notes\" has:file").unwrap()).await;
    assert_eq!(phrase.len(), 1);
    assert!(
        find(&search::parse("\"notes release\"").unwrap())
            .await
            .is_empty()
    );
    assert!(find(&search::parse("secrets").unwrap()).await.is_empty());

    index.remove(a.message, 6).await.unwrap();
    index.remove(a.message, 6).await.unwrap();
    assert!(find(&search::parse("deploy").unwrap()).await.is_empty());
    let _ = index
        .request(reqwest::Method::DELETE, &format!("{}-v1", index.alias))
        .send()
        .await;
}
