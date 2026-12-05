//! `OidcVerifier` against a local issuer: real signatures (Ed25519 and
//! ES256), the claim checks, key rotation and the refetch limit.

#![allow(clippy::unwrap_used)] // test helpers outside #[test] functions

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, Ed25519KeyPair, KeyPair as _,
};
use axum::Router;
use axum::extract::State;
use axum::routing::get;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use kizuna_module_identity::{OidcVerifier, TokenVerifier as _, VerifyError};
use serde_json::{Value, json};

const CLIENT: &str = "desktop-client";

struct Key {
    kid: &'static str,
    alg: Algorithm,
    encoding: EncodingKey,
    jwk: Value,
}

fn ed25519(kid: &'static str) -> Key {
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
    Key {
        kid,
        alg: Algorithm::EdDSA,
        encoding: EncodingKey::from_ed_der(pkcs8.as_ref()),
        jwk: json!({"kty": "OKP", "crv": "Ed25519", "use": "sig", "kid": kid,
                    "x": URL_SAFE_NO_PAD.encode(pair.public_key().as_ref())}),
    }
}

fn es256(kid: &'static str) -> Key {
    let pkcs8 =
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .unwrap();
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref()).unwrap();
    // Uncompressed point: 0x04 ‖ x ‖ y.
    let point = pair.public_key().as_ref();
    Key {
        kid,
        alg: Algorithm::ES256,
        encoding: EncodingKey::from_ec_der(pkcs8.as_ref()),
        jwk: json!({"kty": "EC", "crv": "P-256", "use": "sig", "alg": "ES256", "kid": kid,
                    "x": URL_SAFE_NO_PAD.encode(&point[1..33]),
                    "y": URL_SAFE_NO_PAD.encode(&point[33..65])}),
    }
}

#[derive(Clone)]
struct Issuer {
    url: String,
    jwks: Arc<std::sync::Mutex<Value>>,
    fetches: Arc<AtomicUsize>,
}

impl Issuer {
    async fn start(keys: &[&Key]) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let issuer = Self {
            url: url.clone(),
            jwks: Arc::new(std::sync::Mutex::new(Value::Null)),
            fetches: Arc::new(AtomicUsize::new(0)),
        };
        issuer.publish(keys);
        let app = Router::new()
            .route(
                "/.well-known/openid-configuration",
                get(|State(i): State<Issuer>| async move {
                    axum::Json(json!({"issuer": i.url, "jwks_uri": format!("{}/keys", i.url)}))
                }),
            )
            .route(
                "/keys",
                get(|State(i): State<Issuer>| async move {
                    i.fetches.fetch_add(1, Ordering::SeqCst);
                    axum::Json(i.jwks.lock().unwrap().clone())
                }),
            )
            .with_state(issuer.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        issuer
    }

    fn publish(&self, keys: &[&Key]) {
        *self.jwks.lock().unwrap() =
            json!({"keys": keys.iter().map(|k| k.jwk.clone()).collect::<Vec<_>>()});
    }

    fn verifier(&self) -> OidcVerifier {
        OidcVerifier::new(&self.url, CLIENT, reqwest::Client::new())
    }

    fn claims(&self) -> Value {
        let now = jsonwebtoken::get_current_timestamp();
        json!({"iss": self.url, "sub": "3141", "aud": [CLIENT, "project"], "azp": CLIENT,
               "iat": now, "exp": now + 600, "preferred_username": "polash@example.com",
               "given_name": "Polash", "family_name": "Haque"})
    }
}

fn sign(key: &Key, claims: &Value) -> String {
    let mut header = Header::new(key.alg);
    header.kid = Some(key.kid.to_owned());
    encode(&header, claims, &key.encoding).unwrap()
}

fn with(mut claims: Value, field: &str, value: Value) -> Value {
    claims[field] = value;
    claims
}

fn is_invalid(result: &Result<kizuna_module_identity::Verified, VerifyError>) -> bool {
    matches!(result, Err(VerifyError::Invalid(_)))
}

#[tokio::test]
async fn a_signed_token_names_its_person_with_either_key_type() {
    let (ed, ec) = (ed25519("ed"), es256("ec"));
    let issuer = Issuer::start(&[&ed, &ec]).await;
    let verifier = issuer.verifier();
    for key in [&ed, &ec] {
        let who = verifier.verify(&sign(key, &issuer.claims())).await.unwrap();
        assert_eq!(
            (who.issuer.as_str(), who.subject.as_str()),
            (issuer.url.as_str(), "3141")
        );
        assert_eq!(
            who.preferred_username.as_deref(),
            Some("polash@example.com")
        );
        assert_eq!(who.name.as_deref(), Some("Polash Haque"));
    }
    assert_eq!(issuer.fetches.load(Ordering::SeqCst), 1, "keys are cached");
}

#[tokio::test]
async fn tokens_for_someone_else_or_out_of_date_are_refused() {
    let key = ed25519("ed");
    let issuer = Issuer::start(&[&key]).await;
    let verifier = issuer.verifier();
    let now = jsonwebtoken::get_current_timestamp();
    let base = issuer.claims();
    let cases = [
        (
            "another issuer",
            with(base.clone(), "iss", json!("https://elsewhere.example")),
        ),
        (
            "another client",
            with(base.clone(), "aud", json!(["other"])),
        ),
        (
            "azp is another client",
            with(base.clone(), "azp", json!("other")),
        ),
        ("several audiences, no azp", {
            let mut c = base.clone();
            c.as_object_mut().unwrap().remove("azp");
            c
        }),
        ("expired", with(base.clone(), "exp", json!(now - 3600))),
        (
            "issued long ago",
            with(base.clone(), "iat", json!(now - 3600)),
        ),
        (
            "issued in the future",
            with(base.clone(), "iat", json!(now + 3600)),
        ),
    ];
    for (why, claims) in cases {
        assert!(
            is_invalid(&verifier.verify(&sign(&key, &claims)).await),
            "{why}"
        );
    }
    // One audience and no azp is fine.
    let mut single = with(base, "aud", json!(CLIENT));
    single.as_object_mut().unwrap().remove("azp");
    assert!(verifier.verify(&sign(&key, &single)).await.is_ok());

    // A good token with its signature from another key.
    let stranger = ed25519("ed");
    assert!(is_invalid(
        &verifier.verify(&sign(&stranger, &issuer.claims())).await
    ));
}

#[tokio::test]
async fn a_rotated_key_is_fetched_once_and_made_up_ones_dont_flood_the_issuer() {
    let (old, new) = (ed25519("old"), es256("new"));
    let issuer = Issuer::start(&[&old]).await;
    let verifier = issuer
        .verifier()
        .with_min_refresh(Duration::from_millis(200));
    assert!(verifier.verify(&sign(&old, &issuer.claims())).await.is_ok());

    issuer.publish(&[&old, &new]);
    // Within the refetch limit the new key isn't known yet.
    assert!(is_invalid(
        &verifier.verify(&sign(&new, &issuer.claims())).await
    ));
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(verifier.verify(&sign(&new, &issuer.claims())).await.is_ok());
    assert_eq!(issuer.fetches.load(Ordering::SeqCst), 2);

    // A burst of tokens naming unknown keys costs at most one fetch.
    tokio::time::sleep(Duration::from_millis(250)).await;
    let ghost = ed25519("ghost");
    for _ in 0..20 {
        assert!(is_invalid(
            &verifier.verify(&sign(&ghost, &issuer.claims())).await
        ));
    }
    assert_eq!(issuer.fetches.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_key_published_for_one_algorithm_checks_no_other() {
    // The JWK says ES256; a token naming it but claiming EdDSA is refused.
    let ec = es256("ec");
    let issuer = Issuer::start(&[&ec]).await;
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some("ec".to_owned());
    let forged = format!(
        "{}.{}.c2ln",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).unwrap()),
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&issuer.claims()).unwrap())
    );
    assert!(is_invalid(&issuer.verifier().verify(&forged).await));
}
