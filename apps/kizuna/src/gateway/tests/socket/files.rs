//! Files on the wire (slice 11.1): begun over the socket, the bytes POSTed
//! over HTTP with the upload token, sent with a message that subscribers
//! hear with its files, and read back over HTTP with a download link,
//! served safely.

use kizuna_contract_media::{self as media, Message as _};
use kizuna_contract_messaging as messaging;

use super::*;

#[tokio::test]
async fn a_file_goes_up_over_http_and_comes_back_to_the_channel() {
    let Some(node) = DbNode::start_for_messages().await else {
        return;
    };
    let ada = node.sign_in_admin("ada", "Ada's Mac").await;
    let bo = node.sign_in("bo", "Bo's Mac").await;
    let ada_id = uuid::Uuid::parse_str(&ada.principal.id).unwrap();
    let (mut as_ada, _) = node.open_as(&ada.token).await;
    let (mut as_bo, _) = node.open_as(&bo.token).await;
    let made = team_of_two(&node, ada_id, &mut as_ada, &mut as_bo).await;
    let general = made.default_channel.unwrap().id;
    send(
        &mut as_bo,
        &identity_command(
            1,
            messaging::SUBSCRIBE_CHANNELS,
            messaging::SubscribeChannels {
                channel_ids: vec![general.clone()],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_bo).await.result,
        Some(reply::Result::Ok(_))
    ));

    // Begin: the id, where to POST and a token.
    let page = b"<!doctype html><script>alert(1)</script>".to_vec();
    send(
        &mut as_ada,
        &identity_command(
            2,
            media::BEGIN_UPLOAD,
            media::BeginUpload {
                channel_id: general.clone(),
                filename: "page.html".into(),
                size_bytes: page.len() as u64,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_ada).await.result else {
        panic!("begun")
    };
    assert_eq!(any.type_url, media::UPLOAD_BEGUN_TYPE);
    let begun = media::UploadBegun::decode(any.value.as_slice()).unwrap();

    // The bytes over HTTP: no token refused; with it, stored and typed by
    // its bytes (text, whatever the name says).
    let base = node.url.replace("ws://", "http://").replace(WS_PATH, "");
    let http = reqwest::Client::new();
    let url = format!("{base}{}", begun.upload_path);
    let none = http.post(&url).body(page.clone()).send().await.unwrap();
    assert_eq!(none.status(), 410);
    let put = http
        .post(&url)
        .bearer_auth(&begun.upload_token)
        .body(page.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(put.status(), 200);
    assert_eq!(put.headers()["content-type"], media::PROTOBUF);
    let file = media::Attachment::decode(put.bytes().await.unwrap().as_ref()).unwrap();
    assert_eq!(file.content_type, "text/plain; charset=utf-8");
    // Text has no preview (11.2).
    send(
        &mut as_ada,
        &identity_command(
            20,
            media::BEGIN_PREVIEW,
            media::BeginPreview {
                attachment_id: file.id.clone(),
                size_bytes: 100,
                ..media::BeginPreview::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Error(e)) = reply_past_events(&mut as_ada).await.result else {
        panic!("no preview for text")
    };
    assert_eq!(
        (e.code(), e.message.as_str()),
        (ErrorCode::Forbidden, media::CANNOT_PREVIEW)
    );
    let again = http
        .post(&url)
        .bearer_auth(&begun.upload_token)
        .body(page.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 410, "once");
    let why: media::MediaError = again.json().await.unwrap();
    assert_eq!(why.code, media::MediaErrorCode::Expired);

    // Sent: Bo hears the message with its file.
    send(
        &mut as_ada,
        &identity_command(
            3,
            messaging::SEND_MESSAGE,
            messaging::SendMessage {
                channel_id: general.clone(),
                body: Some(messaging::Body {
                    text: String::new(),
                    rich: None,
                }),
                reply_to_id: Vec::new(),
                attachment_ids: vec![file.id.clone()],
                also_to_channel: false,
                new_post: None,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    assert!(matches!(
        reply_past_events(&mut as_ada).await.result,
        Some(reply::Result::Ok(_))
    ));
    let heard = next_of(&mut as_bo, messaging::MESSAGE_POSTED).await;
    let posted = messaging::MessagePosted::decode(heard.payload.as_slice()).unwrap();
    let shown = &posted.message.unwrap().attachments;
    assert_eq!(shown.len(), 1);
    assert_eq!(
        (shown[0].filename.as_str(), shown[0].size_bytes),
        ("page.html", page.len() as u64)
    );

    // Bo's link, and the file: never shown in place, never sniffed.
    send(
        &mut as_bo,
        &identity_command(
            4,
            media::AUTHORIZE_DOWNLOADS,
            media::AuthorizeDownloads {
                attachment_ids: vec![file.id.clone()],
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("links")
    };
    let links = media::DownloadLinks::decode(any.value.as_slice()).unwrap();
    let got = http
        .get(format!("{base}{}", links.links[0].path))
        .send()
        .await
        .unwrap();
    assert_eq!(got.status(), 200);
    let h = got.headers().clone();
    assert_eq!(h["content-type"], "application/octet-stream");
    assert_eq!(
        h["content-disposition"],
        "attachment; filename=\"page.html\"; filename*=UTF-8''page.html"
    );
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["content-security-policy"], "sandbox; default-src 'none'");
    assert_eq!(h["cache-control"], "private, no-store");
    assert_eq!(got.bytes().await.unwrap().as_ref(), page.as_slice());
    let bad = http
        .get(format!(
            "{base}{}?token=nope",
            media::path_for(
                media::DOWNLOAD_PATH,
                &uuid::Uuid::from_slice(&file.id).unwrap().to_string()
            )
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 404);

    // The channel's files (11.4): Bo lists it, with Ada as its sender.
    send(
        &mut as_bo,
        &identity_command(
            5,
            media::FETCH_CHANNEL_FILES,
            media::FetchChannelFiles {
                channel_id: general.clone(),
                ..media::FetchChannelFiles::default()
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("files")
    };
    assert_eq!(any.type_url, media::CHANNEL_FILES_TYPE);
    let listed = media::ChannelFiles::decode(any.value.as_slice()).unwrap();
    assert_eq!(listed.files.len(), 1);
    assert_eq!(listed.files[0].file.as_ref().unwrap().id, file.id);

    // A profile picture begins as a file does (11.5).
    send(
        &mut as_bo,
        &identity_command(
            6,
            media::BEGIN_PICTURE,
            media::BeginPicture {
                kind: media::PictureKind::Avatar.into(),
                workspace_id: Vec::new(),
                size_bytes: 2000,
            }
            .encode_to_vec(),
        ),
    )
    .await;
    let Some(reply::Result::Ok(any)) = reply_past_events(&mut as_bo).await.result else {
        panic!("picture")
    };
    assert_eq!(any.type_url, media::UPLOAD_BEGUN_TYPE);
    node.stop().await;
}
