//! The message index on OpenSearch (slice 12.2; docs/03 §5.8), over its
//! REST API with the server's HTTP client.
//!
//! - **One index behind an alias:** `kizuna-messages-v1` behind
//!   `kizuna-messages`, made at the indexer's first run; a new version is
//!   built beside it and the alias moved (the reindex, later). One primary
//!   shard and no replica on the one node, so no routing yet.
//! - **Words:** the standard tokenizer, lower case, accents folded
//!   (`asciifolding`: the stock image has no ICU plugin); indexed with
//!   positions for phrases, left out of `_source`.
//! - **Versions:** each document carries the channel seq of the change it
//!   reflects (`external_gte`), so a late or repeated event never puts an
//!   older message back.
//! - **Queries:** each word must match, a little misspelt allowed
//!   (`fuzziness: AUTO`, first letter right) or, from three letters, as
//!   the start of a longer word (`match_bool_prefix`, scored lower); each
//!   phrase as written; filters on channel (always), author, workspace,
//!   what it has and when. Best first: BM25, the words as one phrase
//!   ahead, newer messages ahead (a decay over 30 days), the caller's own
//!   channels (×1.5) and people they have DMs with (×1.25) ahead. No
//!   plugin and no mapping change (the stock image, `kizuna-messages-v1`).

use std::time::Duration;

use futures_util::future::BoxFuture;
use kizuna_config::OpenSearchConfig;
use kizuna_contract_messaging::search;
use reqwest::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Change, Doc, Find, Found, IndexError, MessageIndex};

/// The alias searches and writes go through.
pub const ALIAS: &str = "kizuna-messages";
/// The index it points at now.
pub const VERSION: &str = "v1";
/// How long one request may take.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The index's settings and mapping.
#[must_use]
pub fn mapping() -> Value {
    json!({
        "settings": {
            "number_of_shards": 1,
            "number_of_replicas": 0,
            "analysis": {
                "analyzer": {
                    "kizuna_words": {
                        "type": "custom",
                        "tokenizer": "standard",
                        "filter": ["lowercase", "asciifolding"]
                    }
                }
            }
        },
        "mappings": {
            "dynamic": "strict",
            "_source": { "excludes": ["body"] },
            "properties": {
                "message_id": { "type": "keyword" },
                "channel_id": { "type": "keyword" },
                "thread_id": { "type": "keyword" },
                "workspace_id": { "type": "keyword" },
                "author_id": { "type": "keyword" },
                "created_at": { "type": "date", "format": "epoch_millis" },
                "body": { "type": "text", "analyzer": "kizuna_words" },
                "has": { "type": "keyword" },
                "mentions": { "type": "keyword" }
            }
        }
    })
}

/// `doc` as the index takes it.
#[must_use]
pub fn doc_json(doc: &Doc) -> Value {
    json!({
        "message_id": doc.message.to_string(),
        "channel_id": doc.channel.to_string(),
        "thread_id": doc.thread.map(|t| t.to_string()),
        "workspace_id": doc.workspace.map(|w| w.to_string()),
        "author_id": doc.author.to_string(),
        "created_at": doc.created_at_ms,
        "body": doc.body,
        "has": doc.has.iter().map(|h| h.name()).collect::<Vec<_>>(),
        "mentions": doc.mentions.iter().map(Uuid::to_string).collect::<Vec<_>>(),
    })
}

/// `changes` as a `_bulk` body (NDJSON, ending with a newline), each
/// versioned as a single write is.
#[must_use]
pub fn bulk_body(changes: &[Change]) -> String {
    let mut out = String::new();
    for change in changes {
        match change {
            Change::Put(doc) => {
                let action = json!({ "index": {
                    "_id": doc.message.to_string(),
                    "version": doc.version.max(0),
                    "version_type": "external_gte"
                } });
                out.push_str(&action.to_string());
                out.push('\n');
                out.push_str(&doc_json(doc).to_string());
            }
            Change::Remove { id, version } => {
                let action = json!({ "delete": {
                    "_id": id.to_string(),
                    "version": (*version).max(0),
                    "version_type": "external_gte"
                } });
                out.push_str(&action.to_string());
            }
        }
        out.push('\n');
    }
    out
}

/// The first item of a `_bulk` response that failed for real: a newer
/// version there (409) or a delete of nothing (404) is fine; 429 and 5xx
/// are the index being down; anything else refused the write.
#[must_use]
pub fn bulk_failure(body: &Value) -> Option<IndexError> {
    if body["errors"].as_bool() != Some(true) {
        return None;
    }
    body["items"].as_array()?.iter().find_map(|item| {
        let (_, result) = item.as_object()?.iter().next()?;
        let status = result["status"].as_u64().unwrap_or(0);
        let why = || {
            result["error"]["reason"]
                .as_str()
                .unwrap_or("no reason given")
                .to_owned()
        };
        match status {
            200..=299 | 404 | 409 => None,
            429 | 500..=599 => Some(IndexError::Unavailable(format!("HTTP {status}: {}", why()))),
            _ => Some(IndexError::Rejected(format!("HTTP {status}: {}", why()))),
        }
    })
}

/// How much more a message in one of the caller's own channels counts.
pub const OWN_CHANNEL_WEIGHT: f64 = 1.5;
/// How much more a message by someone the caller has DMs with counts.
pub const CONTACT_WEIGHT: f64 = 1.25;
/// How much a word's prefix match counts against a whole word's.
const PREFIX_BOOST: f64 = 0.5;

/// One query word: the word, a little misspelt, or (from
/// [`search::PREFIX_MIN`] letters) the start of a longer one.
fn word_query(word: &str) -> Value {
    let whole = json!({ "match": { "body": {
        "query": word, "fuzziness": "AUTO", "prefix_length": 1
    } } });
    if word.chars().count() < search::PREFIX_MIN {
        return whole;
    }
    json!({ "bool": {
        "should": [
            whole,
            { "match_bool_prefix": { "body": { "query": word, "boost": PREFIX_BOOST } } }
        ],
        "minimum_should_match": 1
    } })
}

/// The query for every document by `author` (their erasure).
#[must_use]
pub fn author_query_json(author: Uuid) -> Value {
    json!({ "query": { "term": { "author_id": author.to_string() } } })
}

fn ids(list: &[Uuid]) -> Vec<String> {
    list.iter().map(Uuid::to_string).collect()
}

/// The search request for `find`.
#[must_use]
pub fn query_json(find: &Find<'_>) -> Value {
    let q = find.query;
    let mut must: Vec<Value> = q.words.iter().map(|w| word_query(w)).collect();
    must.extend(
        q.phrases
            .iter()
            .map(|p| json!({ "match_phrase": { "body": p.join(" ") } })),
    );
    let mut filter = vec![json!({ "terms": { "channel_id": ids(find.channels) } })];
    if !find.authors.is_empty() {
        filter.push(json!({ "terms": { "author_id": ids(find.authors) } }));
    }
    if let Some(ws) = find.workspace {
        filter.push(json!({ "term": { "workspace_id": ws.to_string() } }));
    }
    for h in &q.has {
        filter.push(json!({ "term": { "has": h.name() } }));
    }
    if q.after_ms.is_some() || q.before_ms.is_some() {
        let mut range = serde_json::Map::new();
        if let Some(after) = q.after_ms {
            range.insert("gte".into(), after.into());
        }
        if let Some(before) = q.before_ms {
            range.insert("lt".into(), before.into());
        }
        filter.push(json!({ "range": { "created_at": range } }));
    }
    let bool_query = json!({ "bool": { "must": must, "filter": filter } });
    let (query, sort) = if q.has_text() {
        // Exact phrasing ranks first; newer messages ahead.
        let all = q.words.join(" ");
        let boosted = if q.words.len() > 1 {
            json!({ "bool": {
                "must": [bool_query],
                "should": [{ "match_phrase": { "body": { "query": all, "boost": 2 } } }]
            } })
        } else {
            bool_query
        };
        let mut functions = vec![json!({ "gauss": { "created_at": {
            "origin": "now", "scale": "30d", "decay": 0.5
        } } })];
        if !find.boost_channels.is_empty() {
            functions.push(json!({
                "filter": { "terms": { "channel_id": ids(find.boost_channels) } },
                "weight": OWN_CHANNEL_WEIGHT
            }));
        }
        if !find.boost_authors.is_empty() {
            functions.push(json!({
                "filter": { "terms": { "author_id": ids(find.boost_authors) } },
                "weight": CONTACT_WEIGHT
            }));
        }
        (
            json!({ "function_score": {
                "query": boosted,
                "functions": functions,
                "score_mode": "multiply",
                "boost_mode": "multiply"
            } }),
            json!(["_score", { "created_at": "desc" }, { "message_id": "asc" }]),
        )
    } else {
        // Filters only: newest first.
        (
            bool_query,
            json!([{ "created_at": "desc" }, { "message_id": "asc" }]),
        )
    };
    json!({
        "from": find.from,
        "size": find.size,
        "track_total_hits": false,
        "_source": ["message_id", "channel_id", "thread_id"],
        "query": query,
        "sort": sort,
    })
}

/// The hits of a search response.
fn found(body: &Value) -> Vec<Found> {
    let parse = |v: &Value| v.as_str().and_then(|s| s.parse::<Uuid>().ok());
    body["hits"]["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| {
            let s = &h["_source"];
            Some(Found {
                message: parse(&s["message_id"])?,
                channel: parse(&s["channel_id"])?,
                thread: parse(&s["thread_id"]),
            })
        })
        .collect()
}

/// The message index on OpenSearch.
#[derive(Clone)]
pub struct OpenSearch {
    http: reqwest::Client,
    url: String,
    user: String,
    secret: kizuna_config::Secret,
    alias: String,
    /// Tests: each write is searchable when it returns.
    refresh: bool,
}

impl OpenSearch {
    /// # Errors
    /// The HTTP client can't be built.
    pub fn new(cfg: &OpenSearchConfig) -> Result<Self, String> {
        Self::named(cfg, ALIAS)
    }

    /// With the alias `alias` (tests: one each).
    ///
    /// # Errors
    /// The HTTP client can't be built.
    pub fn named(cfg: &OpenSearchConfig, alias: &str) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("kizuna/", env!("CARGO_PKG_VERSION")))
            .timeout(TIMEOUT)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            http,
            url: cfg.url.trim_end_matches('/').to_owned(),
            user: cfg.user.clone(),
            secret: kizuna_config::Secret::clone(&cfg.password),
            alias: alias.to_owned(),
            refresh: false,
        })
    }

    #[cfg(test)]
    #[must_use]
    pub fn refreshing(mut self) -> Self {
        self.refresh = true;
        self
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, format!("{}/{path}", self.url))
            .basic_auth(&self.user, Some(self.secret.expose()))
    }

    fn refresh_param(&self) -> &'static str {
        if self.refresh { "&refresh=true" } else { "" }
    }

    /// Sends `req`: the status and the body (JSON, or null).
    async fn send(req: reqwest::RequestBuilder) -> Result<(StatusCode, Value), IndexError> {
        let response = req
            .send()
            .await
            .map_err(|e| IndexError::Unavailable(e.to_string()))?;
        let status = response.status();
        let body = response.json::<Value>().await.unwrap_or(Value::Null);
        if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
            return Err(IndexError::Unavailable(format!("HTTP {status}")));
        }
        Ok((status, body))
    }

    fn refused(status: StatusCode, body: &Value) -> IndexError {
        let why = body["error"]["reason"]
            .as_str()
            .unwrap_or("no reason given");
        IndexError::Rejected(format!("HTTP {status}: {why}"))
    }

    async fn ensure_now(&self) -> Result<(), IndexError> {
        let (status, _) = Self::send(self.request(reqwest::Method::HEAD, &self.alias)).await?;
        if status.is_success() {
            return Ok(());
        }
        let mut made = mapping();
        made["aliases"] = json!({ self.alias.clone(): {} });
        let index = format!("{}-{VERSION}", self.alias);
        let (status, body) =
            Self::send(self.request(reqwest::Method::PUT, &index).json(&made)).await?;
        let raced = body["error"]["type"] == "resource_already_exists_exception";
        if status.is_success() || raced {
            Ok(())
        } else {
            Err(Self::refused(status, &body))
        }
    }

    async fn put_now(&self, doc: &Doc) -> Result<(), IndexError> {
        let path = format!(
            "{}/_doc/{}?version={}&version_type=external_gte{}",
            self.alias,
            doc.message,
            doc.version.max(0),
            self.refresh_param()
        );
        let (status, body) = Self::send(
            self.request(reqwest::Method::PUT, &path)
                .json(&doc_json(doc)),
        )
        .await?;
        // 409: a newer version is there already.
        if status.is_success() || status == StatusCode::CONFLICT {
            Ok(())
        } else {
            Err(Self::refused(status, &body))
        }
    }

    async fn remove_now(&self, id: Uuid, version: i64) -> Result<(), IndexError> {
        let path = format!(
            "{}/_doc/{id}?version={}&version_type=external_gte{}",
            self.alias,
            version.max(0),
            self.refresh_param()
        );
        let (status, body) = Self::send(self.request(reqwest::Method::DELETE, &path)).await?;
        if status.is_success() || status == StatusCode::NOT_FOUND || status == StatusCode::CONFLICT
        {
            Ok(())
        } else {
            Err(Self::refused(status, &body))
        }
    }

    async fn write_all_now(&self, changes: &[Change]) -> Result<(), IndexError> {
        match changes {
            [] => return Ok(()),
            [Change::Put(doc)] => return self.put_now(doc).await,
            [Change::Remove { id, version }] => return self.remove_now(*id, *version).await,
            _ => {}
        }
        let path = format!(
            "{}/_bulk?{}",
            self.alias,
            self.refresh_param().trim_start_matches('&')
        );
        let (status, body) = Self::send(
            self.request(reqwest::Method::POST, &path)
                .header(reqwest::header::CONTENT_TYPE, "application/x-ndjson")
                .body(bulk_body(changes)),
        )
        .await?;
        if !status.is_success() {
            return Err(Self::refused(status, &body));
        }
        bulk_failure(&body).map_or(Ok(()), Err)
    }

    /// Deletes `author`'s documents, then asks for the segments holding
    /// deleted documents to be merged away (in the background), so their
    /// words leave the index's files, not just its results (docs/03
    /// §11.4). A document changed meanwhile is a conflict: asked again.
    async fn remove_by_author_now(&self, author: Uuid) -> Result<(), IndexError> {
        let path = format!(
            "{}/_delete_by_query?conflicts=proceed{}",
            self.alias,
            self.refresh_param()
        );
        let (status, body) = Self::send(
            self.request(reqwest::Method::POST, &path)
                .json(&author_query_json(author)),
        )
        .await?;
        if status == StatusCode::NOT_FOUND {
            return Ok(());
        }
        if !status.is_success() {
            return Err(Self::refused(status, &body));
        }
        if body["version_conflicts"].as_u64().unwrap_or(0) > 0
            || body["failures"].as_array().is_some_and(|f| !f.is_empty())
        {
            return Err(IndexError::Unavailable(
                "some of their documents changed while deleting".into(),
            ));
        }
        let path = format!(
            "{}/_forcemerge?only_expunge_deletes=true&wait_for_completion=false",
            self.alias
        );
        let (status, body) = Self::send(self.request(reqwest::Method::POST, &path)).await?;
        if status.is_success() {
            Ok(())
        } else {
            Err(Self::refused(status, &body))
        }
    }

    async fn find_now(&self, find: &Find<'_>) -> Result<Vec<Found>, IndexError> {
        if find.channels.is_empty() || find.size == 0 {
            return Ok(Vec::new());
        }
        let path = format!("{}/_search", self.alias);
        let (status, body) = Self::send(
            self.request(reqwest::Method::POST, &path)
                .json(&query_json(find)),
        )
        .await?;
        if status.is_success() {
            Ok(found(&body))
        } else {
            Err(Self::refused(status, &body))
        }
    }
}

impl MessageIndex for OpenSearch {
    fn ensure(&self) -> BoxFuture<'_, Result<(), IndexError>> {
        Box::pin(self.ensure_now())
    }
    fn write_all<'a>(&'a self, changes: &'a [Change]) -> BoxFuture<'a, Result<(), IndexError>> {
        Box::pin(self.write_all_now(changes))
    }
    fn remove_by_author(&self, author: Uuid) -> BoxFuture<'_, Result<(), IndexError>> {
        Box::pin(self.remove_by_author_now(author))
    }
    fn find<'a>(&'a self, find: &'a Find<'a>) -> BoxFuture<'a, Result<Vec<Found>, IndexError>> {
        Box::pin(self.find_now(find))
    }
}

#[cfg(test)]
#[path = "opensearch_tests.rs"]
mod tests;
