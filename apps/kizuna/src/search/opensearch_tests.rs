//! The OpenSearch adapter: the requests it builds (always), and a round
//! trip against a real OpenSearch when `KIZUNA_TEST_OPENSEARCH_URL` is set
//! (with `KIZUNA_TEST_OPENSEARCH_USER` / `_PASSWORD`, default `admin` and
//! none); skipped without one.

use kizuna_contract_messaging::search::{self, Has};
use serde_json::json;
use uuid::Uuid;

use super::super::{Change, Doc, Find, MessageIndex as _};
use super::{OpenSearch, author_query_json, doc_json, found, mapping, query_json};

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
        boost_channels: &channels[..1],
        boost_authors: &authors,
        from: 20,
        size: 21,
    });
    let scored = &body["query"]["function_score"];
    let inner = &scored["query"]["bool"]["must"][0]["bool"];
    let must = inner["must"].as_array().unwrap();
    assert_eq!(must.len(), 3);
    // A word: itself (typos allowed) or the start of a longer one.
    let either = must[0]["bool"]["should"].as_array().unwrap();
    assert_eq!(either[0]["match"]["body"]["fuzziness"], "AUTO");
    assert_eq!(either[0]["match"]["body"]["prefix_length"], 1);
    assert_eq!(either[1]["match_bool_prefix"]["body"]["query"], "deploy");
    assert_eq!(must[0]["bool"]["minimum_should_match"], 1);
    assert_eq!(must[2]["match_phrase"]["body"], "release notes");
    // The caller's own channels and DM contacts rank higher.
    let functions = scored["functions"].as_array().unwrap();
    assert!(functions[0]["gauss"]["created_at"].is_object());
    assert_eq!(
        functions[1]["filter"]["terms"]["channel_id"],
        json!([channels[0].to_string()])
    );
    assert_eq!(functions[1]["weight"], super::OWN_CHANNEL_WEIGHT);
    assert_eq!(
        functions[2]["filter"]["terms"]["author_id"][0],
        authors[0].to_string()
    );
    assert_eq!(scored["score_mode"], "multiply");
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
        boost_channels: &channels,
        boost_authors: &[],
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

#[test]
fn an_erased_author_is_found_by_their_id() {
    let author = Uuid::now_v7();
    assert_eq!(
        author_query_json(author),
        json!({ "query": { "term": { "author_id": author.to_string() } } })
    );
    // The field it asks is the one documents carry.
    let mut d = doc(Uuid::nil(), "hi", 1);
    d.author = author;
    assert_eq!(doc_json(&d)["author_id"], author.to_string());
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
    index.write_all(&[Change::Put(a.clone())]).await.unwrap();
    index.write_all(&[Change::Put(b.clone())]).await.unwrap();
    // An older version doesn't replace a newer one.
    let mut stale = a.clone();
    stale.body = "nothing".into();
    stale.version = 4;
    index
        .write_all(&[Change::Put(stale.clone())])
        .await
        .unwrap();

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
                    boost_channels: &[],
                    boost_authors: &[],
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
    // From three letters, the start of a word (as typed so far).
    let begun = find(&search::parse("deploy relea").unwrap()).await;
    assert_eq!(
        begun.iter().map(|f| f.message).collect::<Vec<_>>(),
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

    index
        .write_all(&[Change::Remove {
            id: a.message,
            version: 6,
        }])
        .await
        .unwrap();
    index
        .write_all(&[Change::Remove {
            id: a.message,
            version: 6,
        }])
        .await
        .unwrap();
    assert!(find(&search::parse("deploy").unwrap()).await.is_empty());

    // An erased author's messages all go; someone else's stay.
    let erased = Uuid::now_v7();
    let mut theirs = doc(seen, "quarterly numbers attached", 1);
    theirs.author = erased;
    let mut also = doc(seen, "quarterly plan", 2);
    also.author = erased;
    let other = doc(seen, "quarterly review", 1);
    for d in [&theirs, &also, &other] {
        index.write_all(&[Change::Put((*d).clone())]).await.unwrap();
    }
    index.remove_by_author(erased).await.unwrap();
    index.remove_by_author(erased).await.unwrap();
    let left = find(&search::parse("quarterly").unwrap()).await;
    assert_eq!(
        left.iter().map(|f| f.message).collect::<Vec<_>>(),
        [other.message]
    );
    let _ = index
        .request(reqwest::Method::DELETE, &format!("{}-v1", index.alias))
        .send()
        .await;
}
