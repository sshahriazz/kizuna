//! The snapshots' layout: each part reads back as written (a formatted
//! body's form too), keys are the person's own, and anything else is
//! damaged.

use kizuna_client_core::backend::body::{Builder, Line, Marks, Mention};
use kizuna_client_core::backend::{
    Body, Category, Channel, ChannelKind, ChannelList, ChannelRef, ChatMessage, Dm, History, Id,
    LastMessage, LinkCard, MessageKind, ReactionCount, SavedItem, ThreadSummary, Workspace,
    WorkspaceAbout, WorkspaceCategory, WorkspaceChannels, WorkspaceKind, WorkspaceVisibility,
};

use kizuna_client_core::backend::media::{FilePreview, FileState, MediaFile};

use super::record::{Part, bytes, key, part_of};
use super::{body, directory, dms, message};

fn id<T>(n: u8) -> Id<T> {
    Id::from_bytes([n; 16])
}

/// Every kind of block, mark and mention.
fn rich() -> Body {
    let mut b = Builder::new();
    b.line(Line::Paragraph);
    b.text("Hello ", &Marks::default());
    b.text(
        "bold",
        &Marks {
            bold: true,
            italic: true,
            ..Marks::default()
        },
    );
    b.mention(Mention::Person(id(7)));
    b.text(" see https://example.org/a and ", &Marks::default());
    b.text(
        "this",
        &Marks {
            link: Some("https://example.org/b".into()),
            spoiler: true,
            ..Marks::default()
        },
    );
    b.line(Line::Paragraph);
    for (indent, numbered) in [(0, true), (1, false), (1, true), (0, true)] {
        b.line(if numbered {
            Line::Ordered { indent }
        } else {
            Line::Bullet { indent }
        });
        b.text("item", &Marks::default());
    }
    b.line(Line::Quote);
    b.mention(Mention::Here);
    b.text(" said", &Marks::default());
    b.line(Line::Quote);
    b.mention(Mention::Role(id(8)));
    b.mention(Mention::Channel(id(9)));
    b.mention(Mention::Everyone);
    b.line(Line::Code {
        lang: "rust".into(),
    });
    b.text("fn main() {", &Marks::default());
    b.line(Line::Code {
        lang: "rust".into(),
    });
    b.line(Line::Code {
        lang: "rust".into(),
    });
    b.text("\t}", &Marks::default());
    b.line(Line::Paragraph);
    b.text(
        "🎉",
        &Marks {
            strike: true,
            code: true,
            ..Marks::default()
        },
    );
    b.body("Hello bold <@x> see …")
}

fn round<T: serde::Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
    serde_json::from_slice(&bytes(value).unwrap()).unwrap()
}

#[test]
fn a_formatted_body_reads_back_with_its_form() {
    let rich = rich();
    assert_eq!(body::decode(round(&body::encode(&rich))), Ok(rich));
    for plain in [
        "",
        "plain <@01020304-0506-0708-090a-0b0c0d0e0f10> https://x.org",
        "🎉🎉",
    ] {
        let plain = Body::plain(plain);
        assert_eq!(body::decode(round(&body::encode(&plain))), Ok(plain));
    }
}

fn full_message(seq: u64) -> ChatMessage {
    let mut m = ChatMessage::new(
        id(1),
        Id::from_u128(u128::from(seq)),
        seq,
        id(2),
        MessageKind::Text(rich()),
        1_800_000_000_000,
    );
    m.reply_to = Some(Id::from_u128(1));
    m.mentions.people = vec![id(7)];
    m.mentions.roles = vec![id(8)];
    m.mentions.here = true;
    m.reactions = vec![ReactionCount {
        emoji: "👍".into(),
        count: 2,
        me: true,
    }];
    m.edited_at_ms = Some(5);
    m.thread = Some(id(3));
    m.from_thread = Some(id(4));
    m.pinned = true;
    m.link_cards = vec![LinkCard {
        url: "https://example.org/a".into(),
        site: "Example".into(),
        title: "A".into(),
        description: "About A".into(),
    }];
    let file = |n: u8, name: &str, content_type: &str| MediaFile {
        id: id(n),
        channel: Some(id(1)),
        state: FileState::Ready,
        filename: name.into(),
        content_type: content_type.into(),
        size_bytes: 2_400_000,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    };
    let mut photo = file(10, "cat.jpg", "image/jpeg");
    (photo.width, photo.height) = (4032, 3024);
    photo.blurhash = "LEHV6nWB2yk8pyo0adR*.7kCMdnj".into();
    photo.preview = Some(FilePreview {
        id: id(11),
        content_type: "image/jpeg".into(),
        width: 640,
        height: 480,
    });
    let mut clip = file(12, "", "video/mp4");
    clip.duration_ms = 83_000;
    m.attachments = vec![photo, clip, file(13, "notes.pdf", "application/pdf")];
    m
}

#[test]
fn a_page_reads_back_as_kept() {
    let mut kinds = Vec::new();
    for (seq, kind) in [
        (2, MessageKind::Joined),
        (3, MessageKind::Pinned { message: id(5) }),
        (4, MessageKind::Unreadable),
        (5, MessageKind::Deleted),
    ] {
        kinds.push(ChatMessage::new(
            id(1),
            Id::from_u128(seq.into()),
            seq,
            id(2),
            kind,
            1,
        ));
    }
    let mut messages = vec![full_message(1)];
    messages.extend(kinds);
    messages.push(full_message(6));
    let page = History {
        messages,
        more_before: true,
        more_after: false,
        last_seq: 7,
        quoted: vec![full_message(100)],
        threads: vec![ThreadSummary {
            thread: id(3),
            channel: id(1),
            root: Id::from_u128(6),
            reply_count: 12,
            last_reply_at_ms: 9,
            recent_authors: vec![id(2), id(7)],
            last_message_seq: 30,
        }],
        saved: vec![SavedItem {
            channel: id(1),
            message: Id::from_u128(6),
            remind_at_ms: Some(20),
            reminded_at_ms: Some(21),
            done_at_ms: Some(22),
            saved_at_ms: 19,
        }],
        followed: Vec::new(),
    };
    assert_eq!(
        message::decode(id(1), round(&message::encode(&page, true))),
        Ok((page.clone(), true))
    );
    // Kept while a mark wasn't known: none come back, and it says so.
    let unmarked = History {
        saved: Vec::new(),
        ..page.clone()
    };
    assert_eq!(
        message::decode(id(1), round(&message::encode(&page, false))),
        Ok((unmarked, false))
    );
}

#[test]
fn a_page_out_of_order_or_past_its_run_is_damaged() {
    let page = |seqs: &[u64], last_seq| History {
        messages: seqs.iter().map(|s| full_message(*s)).collect(),
        last_seq,
        ..History::default()
    };
    let decode = |p: &History| message::decode(id(1), round(&message::encode(p, true)));
    assert!(decode(&page(&[2, 1], 2)).is_err());
    assert!(decode(&page(&[1, 1], 2)).is_err(), "each once");
    assert!(
        decode(&page(&[1, 3], 2)).is_err(),
        "past where its run ended"
    );
    assert!(decode(&page(&[1, 2], 2)).is_ok());
    let bad: message::PageValue =
        serde_json::from_str(r#"{"messages":[{"id":"x","seq":1,"author":"y","kind":{"k":"joined"},"at_ms":1}],"more_before":false,"last_seq":1}"#)
            .unwrap();
    assert!(message::decode(id(1), bad).is_err(), "an id that isn't one");
}

#[test]
fn the_rail_and_a_sidebar_read_back_as_kept() {
    let w = Workspace {
        id: id(1),
        slug: "acme".into(),
        name: "Acme".into(),
        kind: WorkspaceKind::Community,
        owner_id: id(2),
        default_channel: Some(ChannelRef {
            id: id(3),
            name: "general".into(),
        }),
        member_count: 4,
        created_at_ms: 5,
        joined_at_ms: 6,
        visibility: WorkspaceVisibility::Public,
        about: WorkspaceAbout {
            description: "Makers".into(),
            icon_colour: Some(3),
            category: WorkspaceCategory::Science,
            language: "pt-BR".into(),
            icon: Some(id(9)),
        },
    };
    let back = directory::decode_workspace(round(&directory::encode_workspace(&w)));
    assert_eq!(back, Ok(w));
    let list = WorkspaceChannels {
        workspace_id: id(1),
        categories: vec![Category {
            id: id(4),
            workspace_id: id(1),
            name: "Talk".into(),
            position: 2,
        }],
        channels: vec![Channel {
            id: id(3),
            workspace_id: id(1),
            kind: ChannelKind::Forum,
            category_id: Some(id(4)),
            name: "general".into(),
            topic: "Hi".into(),
            position: 1,
            member_count: 4,
            is_private: true,
            created_by: Some(id(2)),
            created_at_ms: 5,
            can_post: true,
            can_mention_everyone: true,
            joined: true,
            hidden: true,
            slowmode_seconds: 30,
        }],
        channel_list: ChannelList::All,
        may_create_channels: true,
        may_create_categories: false,
    };
    let back = directory::decode_channels(id(1), round(&directory::encode_channels(&list)));
    assert_eq!(back, Ok(list));
}

#[test]
fn the_dm_list_reads_back_as_kept() {
    let list = vec![
        Dm {
            channel: id(1),
            participants: vec![id(2), id(3)],
            created_by: Some(id(2)),
            created_at_ms: 5,
            last_seq: 9,
            last_message: Some(LastMessage {
                id: id(4),
                author: id(3),
                text: "See you there".into(),
                created_at_ms: 40,
                unreadable: false,
            }),
            activity_ms: 40,
            group: true,
            name: "Plans".into(),
        },
        Dm {
            channel: id(5),
            participants: vec![id(2)],
            created_by: None,
            created_at_ms: 6,
            last_seq: 0,
            last_message: None,
            activity_ms: 6,
            group: false,
            name: String::new(),
        },
    ];
    assert_eq!(dms::decode(round(&dms::encode(&list))), Ok(list.clone()));
    let mut unreadable = list[0].clone();
    unreadable.last_message.as_mut().unwrap().unreadable = true;
    unreadable.last_message.as_mut().unwrap().text = String::new();
    let back = dms::decode(round(&dms::encode(std::slice::from_ref(&unreadable))));
    assert_eq!(back, Ok(vec![unreadable]));
    // At most a page is kept; more read back is damaged.
    let many: Vec<Dm> = (0..=dms::DMS_KEPT).map(|_| list[1].clone()).collect();
    assert_eq!(dms::encode(&many).len(), dms::DMS_KEPT);
    let too_many: Vec<dms::DmValue> = (0..=dms::DMS_KEPT)
        .map(|_| round(&dms::encode(&list[1..])).pop().unwrap())
        .collect();
    assert!(dms::decode(too_many).is_err());
    let bad: Vec<dms::DmValue> = serde_json::from_str(
        r#"[{"channel":"x","with":[],"created_ms":1,"activity_ms":1,"group":false}]"#,
    )
    .unwrap();
    assert!(dms::decode(bad).is_err(), "an id that isn't one");
}

#[test]
fn keys_are_the_person_s_own() {
    let (ada, bob) = ([1; 16], [2; 16]);
    for part in [
        Part::Rail,
        Part::Opened,
        Part::Dms,
        Part::Searches,
        Part::Channels(id(3)),
        Part::Window(id(4)),
    ] {
        assert_eq!(part_of(&key(&ada, part), &ada), Some(part));
        assert_eq!(part_of(&key(&ada, part), &bob), None);
    }
    let mut odd = key(&ada, Part::Rail);
    odd.push(0);
    assert_eq!(part_of(&odd, &ada), None, "nothing after the rail's key");
    assert_eq!(part_of(&ada, &ada), None, "the id alone");
}

/// A damaged record's warning says what is wrong and where, never what it
/// held (serde quotes a mistyped value).
#[test]
fn a_damaged_record_s_warning_holds_none_of_its_words() {
    let ada = [1; 16];
    let entries = vec![crate::local_store::Entry {
        key: key(&ada, Part::Window(id(4))),
        value: br#"{"messages":"meet me at the secret place","more_before":false,"last_seq":1}"#
            .to_vec(),
    }];
    let mut batch = crate::local_store::Batch::new();
    let kept = super::record::read(entries, &ada, &mut batch);
    assert_eq!(kept.damaged.len(), 1);
    assert!(!batch.is_empty(), "deleted");
    let why = &kept.damaged[0];
    assert!(!why.contains("secret"), "{why}");
    assert!(why.contains("line 1"), "{why}");
}

/// A window kept before messages kept their files would show them without: it is dropped
/// quietly (not damaged, not someone else's), and the page comes from the server.
#[test]
fn a_window_from_before_files_were_kept_is_dropped_and_fetched_again() {
    let ada = [1; 16];
    let mut old = ada.to_vec();
    old.push(b'm');
    old.extend_from_slice(id::<()>(4).as_bytes());
    let entries = vec![crate::local_store::Entry {
        key: old,
        value: br#"{"messages":[],"more_before":false,"last_seq":1}"#.to_vec(),
    }];
    let mut batch = crate::local_store::Batch::new();
    let kept = super::record::read(entries, &ada, &mut batch);
    assert!(kept.pages.is_empty(), "never shown");
    assert!(kept.damaged.is_empty() && kept.others == 0, "quietly");
    assert!(!batch.is_empty(), "deleted");
    assert_ne!(
        key(&ada, Part::Window(id(4)))[16],
        b'm',
        "windows are kept anew"
    );
}
