//! A message's files in from the wire (11.1, 11.2): each as the app keeps
//! any file, ready in the message's channel, with its preview; a bad id
//! drops the push as any bad id does.

use kizuna_client_core::backend::Push;
use kizuna_client_core::backend::media::{FilePreview, FileState, MediaFile};
use kizuna_contract_envelope::Message as _;
use kizuna_contract_messaging as messaging;

use super::message_changes::{GENERAL, kept, said};
use super::{id, pushed};

const PHOTO: [u8; 16] = [21; 16];
const THUMB: [u8; 16] = [22; 16];
const REPORT: [u8; 16] = [23; 16];

fn posted(m: messaging::ChatMessage) -> Option<Push> {
    let posted = messaging::MessagePosted {
        message: Some(m),
        quoted: None,
    };
    pushed(messaging::MESSAGE_POSTED, &posted.encode_to_vec())
}

#[test]
fn a_message_carries_its_files_with_their_previews() {
    let wire = messaging::ChatMessage {
        attachments: vec![
            messaging::Attachment {
                id: PHOTO.to_vec(),
                filename: "cat.jpg".into(),
                content_type: "image/jpeg".into(),
                size_bytes: 2_400_000,
                width: 4032,
                height: 3024,
                preview: Some(messaging::AttachmentPreview {
                    id: THUMB.to_vec(),
                    content_type: "image/jpeg".into(),
                    width: 640,
                    height: 480,
                }),
                duration_ms: 0,
                blurhash: "LEHV6nWB2yk8pyo0adR*.7kCMdnj".into(),
            },
            messaging::Attachment {
                id: REPORT.to_vec(),
                // A name that can't be opened just now.
                filename: String::new(),
                content_type: "application/pdf".into(),
                size_bytes: 12,
                ..messaging::Attachment::default()
            },
        ],
        ..said(7)
    };
    let mut expected = kept(7);
    expected.attachments = vec![
        MediaFile {
            id: id(&PHOTO),
            channel: Some(id(&GENERAL)),
            state: FileState::Ready,
            filename: "cat.jpg".into(),
            content_type: "image/jpeg".into(),
            size_bytes: 2_400_000,
            width: 4032,
            height: 3024,
            duration_ms: 0,
            blurhash: "LEHV6nWB2yk8pyo0adR*.7kCMdnj".into(),
            preview: Some(FilePreview {
                id: id(&THUMB),
                content_type: "image/jpeg".into(),
                width: 640,
                height: 480,
            }),
            preview_of: None,
            picture: None,
        },
        MediaFile {
            id: id(&REPORT),
            channel: Some(id(&GENERAL)),
            state: FileState::Ready,
            filename: String::new(),
            content_type: "application/pdf".into(),
            size_bytes: 12,
            width: 0,
            height: 0,
            duration_ms: 0,
            blurhash: String::new(),
            preview: None,
            preview_of: None,
            picture: None,
        },
    ];
    assert_eq!(
        posted(wire),
        Some(Push::MessagePosted(Box::new(expected), None))
    );
}

#[test]
fn a_file_with_a_bad_id_is_left_out_and_the_message_kept() {
    let bad_preview = messaging::ChatMessage {
        attachments: vec![messaging::Attachment {
            id: PHOTO.to_vec(),
            preview: Some(messaging::AttachmentPreview {
                id: vec![1, 2, 3],
                ..messaging::AttachmentPreview::default()
            }),
            ..messaging::Attachment::default()
        }],
        ..said(7)
    };
    let Some(Push::MessagePosted(m, _)) = posted(bad_preview) else {
        panic!("the message is understood");
    };
    assert_eq!(m.attachments.len(), 1, "the file stays");
    assert!(m.attachments[0].preview.is_none(), "without its preview");
    let bad_file = messaging::ChatMessage {
        attachments: vec![
            messaging::Attachment {
                id: vec![9],
                ..messaging::Attachment::default()
            },
            messaging::Attachment {
                id: PHOTO.to_vec(),
                ..messaging::Attachment::default()
            },
        ],
        ..said(8)
    };
    let Some(Push::MessagePosted(m, _)) = posted(bad_file) else {
        panic!("the message is understood");
    };
    assert_eq!(m.attachments.len(), 1, "only the bad file goes");
}
