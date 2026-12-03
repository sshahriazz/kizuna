//! The message pane by keyboard and mouse, in a window laid out like the
//! shell's main pane.

use gpui::{
    Entity, KeyUpEvent, Keystroke, Modifiers, MouseButton, Render, Subscription, TestAppContext,
    VisualTestContext, div, px, size,
};

use super::*;
use crate::model::{Delivery, Message};

/// Lays the pane out like the shell does.
struct Host {
    pane: Entity<MessagePane>,
    _observe: Subscription,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self
            .pane
            .update(cx, |p, cx| p.header(Chrome::default(), cx));
        let messages = self.pane.update(cx, |p, cx| p.messages(cx));
        let composer = self.pane.update(cx, |p, cx| p.composer_area(window, cx));
        let overlays = self.pane.read(cx).overlays();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .debug_selector(|| "list-frame".into())
                    .flex_1()
                    .min_h_0()
                    .child(messages),
            )
            .child(composer)
            .children(overlays)
    }
}

fn open(
    cx: &mut TestAppContext,
    conversation: Conversation,
    height: f32,
) -> (Entity<MessagePane>, &mut VisualTestContext) {
    cx.update(|cx| {
        kizuna_ui_kit::init(cx);
        registry::register(cx, shortcuts());
        registry::apply(cx);
    });
    let (host, cx) = cx.add_window_view(move |window, cx| {
        let pane = cx.new(|cx| MessagePane::new(conversation, window, cx));
        let observe = cx.observe(&pane, |_, _, cx| cx.notify());
        Host {
            pane,
            _observe: observe,
        }
    });
    cx.simulate_resize(size(px(1100.0), px(height)));
    cx.run_until_parked();
    let pane = host.read_with(cx, |h, _| h.pane.clone());
    (pane, cx)
}

fn focus_list(pane: &Entity<MessagePane>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let handle = pane.read(cx).list().focus_handle(cx);
        window.focus(&handle, cx);
    });
    cx.run_until_parked();
}

fn composer_focused(pane: &Entity<MessagePane>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        pane.read(cx)
            .composer()
            .read(cx)
            .focus_handle()
            .is_focused(window)
    })
}

fn key(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// Enter / Space click on key-up, so send both halves.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    cx.run_until_parked();
}

fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(ms));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn log<R>(pane: &Entity<MessagePane>, cx: &mut VisualTestContext, f: impl FnOnce(&Log) -> R) -> R {
    pane.read_with(cx, |p, _| f(p.log()))
}

fn last(pane: &Entity<MessagePane>, cx: &mut VisualTestContext) -> Message {
    log(pane, cx, |l| l.messages.last().unwrap().clone())
}

/// The id of #design's message that says `text`.
fn find(pane: &Entity<MessagePane>, cx: &mut VisualTestContext, text: &str) -> Id {
    log(pane, cx, |l| {
        l.messages
            .iter()
            .rev()
            .find(|m| m.plain_text().contains(text))
            .unwrap()
            .id
    })
}

/// Whether `selector` was drawn in the last frame.
fn drawn(cx: &mut VisualTestContext, selector: String) -> bool {
    cx.debug_bounds(Box::leak(selector.into_boxed_str()))
        .is_some()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} drawn"))
        .center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

const DESIGN: Conversation = Conversation::Channel("design");

#[gpui::test]
fn design_shows_one_of_everything(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, DESIGN, 2400.0);
    let id = |cx: &mut VisualTestContext, text| find(&pane, cx, text);
    let ids = [
        ("unfurl", id(cx, "rail spacing")),
        ("attachments", id(cx, "Before and after")),
        ("thread", id(cx, "Much calmer")),
        ("reactions", id(cx, "Much calmer")),
        ("tombstone", id(cx, "was deleted")),
        ("reply-quote", id(cx, "high-contrast ring")),
        ("file", id(cx, "The spec")),
    ];
    for (part, id) in ids {
        let selector = if part == "file" {
            format!("file-{id}-0")
        } else {
            format!("{part}-{id}")
        };
        assert!(drawn(cx, selector.clone()), "{selector}");
    }
    for selector in [
        "new-messages",
        "channel-header",
        "typing",
        "composer",
        "header-members",
        "header-pins",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
    }
    // Screen readers hear the whole message.
    let spec = find(&pane, cx, "Much calmer");
    let label = log(&pane, cx, |l| row::label(l, l.message(spec).unwrap()));
    assert_eq!(
        label,
        "Priya Raman, 09:14, Much calmer. @Ada Okafor can you check the focus ring in high \
         contrast?, reactions: 👍 3, 🎯 1, 12 replies · last 3m ago, pinned"
    );
}

#[gpui::test]
fn the_keyboard_reacts_replies_and_goes_back_to_the_composer(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, DESIGN, 900.0);
    focus_list(&pane, cx);
    key(cx, "end");
    let newest = last(&pane, cx).id;
    assert_eq!(
        pane.read_with(cx, |p, cx| p.active_message(cx)),
        Some(newest)
    );
    assert!(
        cx.debug_bounds("message-toolbar").is_some(),
        "the keyboard's message shows its bar"
    );

    // + reacts: the first quick reaction is 👍.
    key(cx, "+");
    assert!(pane.read_with(cx, |p, _| p.open_menu().is_some()));
    press(cx, "enter");
    let m = last(&pane, cx);
    assert!(
        m.reactions
            .iter()
            .any(|r| r.emoji == "👍" && r.by == [mock::ME])
    );
    assert!(!pane.read_with(cx, |p, _| p.overlay_open()));

    // R replies: the composer says to whom, and the reply quotes it.
    key(cx, "r");
    assert_eq!(pane.read_with(cx, |p, _| p.mode()), Mode::Reply(newest));
    assert!(composer_focused(&pane, cx));
    assert!(cx.debug_bounds("composer-reply").is_some());
    type_in(cx, "On it");
    key(cx, "enter");
    let sent = last(&pane, cx);
    assert_eq!(sent.reply_to, Some(newest));
    assert_eq!(sent.plain_text(), "On it");
    assert_eq!(pane.read_with(cx, |p, _| p.mode()), Mode::Write);
    assert_eq!(
        pane.read_with(cx, |p, cx| p.list().read(cx).total()),
        log(&pane, cx, |l| l.entries.len()),
        "the list grew with the log"
    );

    // Esc in the list goes back to the composer; T asks for the thread.
    focus_list(&pane, cx);
    key(cx, "end");
    let threads = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = threads.clone();
    let _sub = cx.update(|_, cx| {
        cx.subscribe(&pane, move |_, e: &MessagePaneEvent, _| {
            seen.borrow_mut().push(e.clone())
        })
    });
    key(cx, "t");
    let opened = threads.borrow().clone();
    assert!(
        matches!(&opened[..], [MessagePaneEvent::OpenThread(model::Parent::Channel("design"), m)] if m.id == sent.id),
        "{opened:?}"
    );
    key(cx, "escape");
    assert!(composer_focused(&pane, cx));
}

#[gpui::test]
fn enter_opens_actions_and_your_messages_edit_and_delete(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, DESIGN, 900.0);
    let mine = find(&pane, cx, "Will do after standup");
    cx.update(|window, cx| pane.update(cx, |p, cx| p.go_to(mine, window, cx)));
    cx.run_until_parked();
    assert_eq!(pane.read_with(cx, |p, cx| p.active_message(cx)), Some(mine));

    // Enter: the actions, with their keys.
    press(cx, "enter");
    let items: Vec<String> = pane.read_with(cx, |p, cx| {
        p.open_menu()
            .unwrap()
            .read(cx)
            .items()
            .iter()
            .map(|i| i.label.to_string())
            .collect()
    });
    assert_eq!(
        items,
        [
            "Add a reaction",
            "Reply",
            "Reply in thread",
            "Edit",
            "Pin to channel",
            "Copy text",
            "View profile",
            "Delete message"
        ]
    );
    key(cx, "escape");
    assert!(!pane.read_with(cx, |p, _| p.overlay_open()));

    // E edits in the composer; Enter saves and marks it edited.
    key(cx, "e");
    assert_eq!(pane.read_with(cx, |p, _| p.mode()), Mode::Edit(mine));
    assert!(cx.debug_bounds("composer-edit").is_some());
    key(cx, "cmd-right");
    type_in(cx, " Done.");
    key(cx, "enter");
    let m = log(&pane, cx, |l| l.message(mine).unwrap().clone());
    assert_eq!(m.plain_text(), "Will do after standup. Done.");
    assert!(m.edited);

    // P pins; Delete asks first, and Cancel is the safe default.
    focus_list(&pane, cx);
    cx.update(|window, cx| pane.update(cx, |p, cx| p.go_to(mine, window, cx)));
    cx.run_until_parked();
    key(cx, "p");
    assert!(log(&pane, cx, |l| l.message(mine).unwrap().pinned));
    key(cx, "delete");
    assert!(pane.read_with(cx, |p, _| p.open_dialog().is_some()));
    press(cx, "enter");
    assert!(
        !log(&pane, cx, |l| l.message(mine).unwrap().is_deleted()),
        "cancelled"
    );
    key(cx, "delete");
    key(cx, "tab");
    press(cx, "enter");
    assert!(log(&pane, cx, |l| l.message(mine).unwrap().is_deleted()));
    assert!(drawn(cx, format!("tombstone-{mine}")));

    // Someone else's message: no edit, no delete.
    let theirs = find(&pane, cx, "Merging after lunch");
    cx.update(|window, cx| pane.update(cx, |p, cx| p.go_to(theirs, window, cx)));
    cx.run_until_parked();
    key(cx, "e");
    assert_eq!(pane.read_with(cx, |p, _| p.mode()), Mode::Write);
    key(cx, "delete");
    assert!(!pane.read_with(cx, |p, _| p.overlay_open()));
}

#[gpui::test]
fn hovering_shows_the_action_bar(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, DESIGN, 900.0);
    assert!(cx.debug_bounds("message-toolbar").is_none());
    let newest = last(&pane, cx).id;
    let row = cx
        .debug_bounds(Box::leak(format!("message-{newest}").into_boxed_str()))
        .unwrap();
    cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("message-toolbar").is_some());
    click(cx, "tool-reply");
    assert_eq!(pane.read_with(cx, |p, _| p.mode()), Mode::Reply(newest));
    key(cx, "escape");
    assert_eq!(
        pane.read_with(cx, |p, _| p.mode()),
        Mode::Write,
        "Esc cancels the reply"
    );
}

#[gpui::test]
fn jump_to_present_shows_when_scrolled_away(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, DESIGN, 900.0);
    assert!(cx.debug_bounds("jump-to-latest").is_none());
    focus_list(&pane, cx);
    key(cx, "home");
    wait(cx, 600);
    assert!(
        cx.debug_bounds("jump-to-latest").is_some(),
        "far from the newest"
    );
    click(cx, "jump-to-latest");
    wait(cx, 100);
    assert!(cx.debug_bounds("jump-to-latest").is_none());
    let newest = last(&pane, cx).id;
    assert!(drawn(cx, format!("message-{newest}")));
}

#[gpui::test]
fn uploads_show_progress_and_go_with_the_message(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, DESIGN, 900.0);
    click(cx, "attach");
    assert_eq!(pane.read_with(cx, |p, _| p.uploads().len()), 1);
    // Sending before it's done says to wait.
    cx.update(|window, cx| pane.update(cx, |p, cx| p.send(window, cx)));
    assert!(pane.read_with(cx, |p, cx| p.composer().read(cx).error().is_some()));
    wait(cx, 2000);
    assert!(pane.read_with(cx, |p, _| p.uploads()[0].done()));
    type_in(cx, "Screenshot");
    cx.update(|window, cx| pane.update(cx, |p, cx| p.send(window, cx)));
    cx.run_until_parked();
    let m = last(&pane, cx);
    assert_eq!(m.attachments.len(), 1);
    assert_eq!(m.attachments[0].name(), "screenshot.png");
    assert!(pane.read_with(cx, |p, _| p.uploads().is_empty()));
}

#[gpui::test]
fn slow_mode_counts_down_before_the_next_message(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, Conversation::Channel("general"), 900.0);
    cx.update(|window, cx| {
        let handle = pane.read(cx).composer().read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    });
    type_in(cx, "Hello");
    key(cx, "enter");
    let count = log(&pane, cx, |l| l.messages.len());
    assert_eq!(pane.read_with(cx, |p, _| p.slow_left()), 30);
    type_in(cx, "Again");
    key(cx, "enter");
    assert_eq!(log(&pane, cx, |l| l.messages.len()), count, "held back");
    let error = pane.read_with(cx, |p, cx| p.composer().read(cx).error().cloned());
    assert_eq!(
        error.as_deref(),
        Some("Slow mode: you can send again in 0:30.")
    );
    wait(cx, 10_000);
    assert_eq!(pane.read_with(cx, |p, _| p.slow_left()), 20);
    wait(cx, 20_000);
    assert_eq!(pane.read_with(cx, |p, _| p.slow_left()), 0);
    key(cx, "enter");
    assert_eq!(log(&pane, cx, |l| l.messages.len()), count + 1);
}

#[gpui::test]
fn some_channels_cannot_be_posted_in(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, Conversation::Channel("deploys"), 900.0);
    assert!(cx.debug_bounds("composer-closed").is_some());
    assert!(cx.debug_bounds("composer").is_none());
    focus_list(&pane, cx);
    key(cx, "end");
    key(cx, "r");
    assert_eq!(
        pane.read_with(cx, |p, _| p.mode()),
        Mode::Write,
        "no replies either"
    );
}

#[gpui::test]
fn offline_messages_are_queued(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, DESIGN, 900.0);
    cx.update(|_, cx| screen::set_state(ScreenState::Offline, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("composer-offline").is_some());
    cx.update(|window, cx| {
        let handle = pane.read(cx).composer().read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    });
    type_in(cx, "Later");
    key(cx, "enter");
    let m = last(&pane, cx);
    assert_eq!(m.delivery, Delivery::Queued);
    assert!(drawn(cx, format!("queued-{}", m.id)));
    cx.update(|_, cx| screen::set_state(ScreenState::Populated, cx));
    cx.run_until_parked();
    assert!(
        !drawn(cx, format!("queued-{}", m.id)),
        "sent once back online"
    );
}

#[gpui::test]
fn drafts_stay_with_their_conversation(cx: &mut TestAppContext) {
    let (pane, cx) = open(cx, DESIGN, 900.0);
    cx.update(|window, cx| {
        let handle = pane.read(cx).composer().read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    });
    type_in(cx, "Half a thought");
    let text = |cx: &mut VisualTestContext| {
        pane.read_with(cx, |p, cx| p.composer().read(cx).editor().plain_text())
    };
    cx.update(|_, cx| pane.update(cx, |p, cx| p.show(Conversation::Dm("dm-mei"), cx)));
    cx.run_until_parked();
    assert_eq!(text(cx), "");
    assert!(cx.debug_bounds("header-pins").is_none(), "DMs have no pins");
    cx.update(|_, cx| pane.update(cx, |p, cx| p.show(DESIGN, cx)));
    cx.run_until_parked();
    assert_eq!(text(cx), "Half a thought");
}

#[test]
fn composer_text_becomes_message_blocks_and_back() {
    use kizuna_rich_text::schema::Block as RichBlock;
    let mut para = Line::new(RichBlock::Paragraph);
    para.push_text("Hi ", &Marks::default());
    para.push_mention(Mention::user("mei", "Mei Chen"));
    para.push_text(
        " see",
        &Marks {
            bold: true,
            ..Marks::default()
        },
    );
    let mut code = Line::new(RichBlock::Code {
        lang: "rust".into(),
    });
    code.push_text("let a = 1;", &Marks::default());
    let mut code2 = Line::new(RichBlock::Code {
        lang: "rust".into(),
    });
    code2.push_text("let b = 2;", &Marks::default());
    let fragment = Fragment {
        lines: vec![Line::new(RichBlock::Paragraph), para, code, code2],
    };
    let blocks = from_fragment(&fragment);
    assert_eq!(
        blocks,
        [
            Block::Paragraph(vec![
                Inline::Text("Hi ".into()),
                Inline::Mention("mei"),
                Inline::Bold(" see".into()),
            ]),
            Block::Code {
                lang: "rust".into(),
                text: "let a = 1;\nlet b = 2;".into(),
            },
        ],
        "empty lines at the ends go; code lines join"
    );
    assert_eq!(from_fragment(&to_fragment(&blocks)), blocks);
}
