//! A headless window holding K17's rows (docs/04 §9.4–9.7): a sidebar tree (the Inbox shortcut
//! with its count, a "Product" section header with an add button, and its channels: one open,
//! unread, mentioned, private, muted, many mentions, and an archived one disabled), a list box
//! whose focus stays on the field while the keyboard's row moves (selected and current apart),
//! members as line rows (one disabled), a tall inbox row with a row action, the marks on their
//! own, and a button after them. The bench keeps the open channel, the section's collapse and
//! the list box's choice, as a screen would, and records every press.
//!
//! `jump` is the jump pill over a virtual list; `counts` counts renders; `tree` reads the
//! accessibility tree; `sidebar` is the Gallery's sidebar preview on its own.

#![allow(dead_code)]

pub mod counts;
pub mod jump;
pub mod sidebar;
pub mod tree;

use gpui::{
    Bounds, ClickEvent, Context, Div, Entity, FocusHandle, Hsla, InteractiveElement as _,
    IntoElement, KeyUpEvent, Keystroke, Modifiers, ParentElement as _, Pixels, Render, Role,
    ScaledPixels, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use kizuna_ui_kit::button::{button, icon_button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{
    ChannelKind, ListItem, RailPillKind, RowKind, RowRole, count_badge, list_item, nav_item,
    rail_pill, section_header, unread_dot,
};
use kizuna_ui_kit::theme::{self, Mode, Preferences};
use kizuna_ui_kit::traits::{Clickable as _, Disableable as _, Selectable as _};
use kizuna_ui_kit::{ActiveTheme as _, SelectNext, SelectPrev};

/// A made-up channel of the sidebar.
pub struct Channel {
    pub name: &'static str,
    pub kind: ChannelKind,
    pub private: bool,
    pub unread: bool,
    pub mentions: u32,
    pub muted: bool,
    pub disabled: bool,
}

const fn channel(name: &'static str) -> Channel {
    Channel {
        name,
        kind: ChannelKind::Text,
        private: false,
        unread: false,
        mentions: 0,
        muted: false,
        disabled: false,
    }
}

/// The "Product" section's channels, in order.
pub const CHANNELS: [Channel; 6] = [
    channel("general"),
    Channel {
        unread: true,
        ..channel("design")
    },
    Channel {
        kind: ChannelKind::Forum,
        private: true,
        unread: true,
        mentions: 2,
        ..channel("launch-plan")
    },
    Channel {
        unread: true,
        muted: true,
        ..channel("random")
    },
    Channel {
        mentions: 120,
        ..channel("announcements")
    },
    Channel {
        disabled: true,
        ..channel("archived")
    },
];

/// The channel open at first (the tree's Tab stop).
pub const OPEN: usize = 0;
/// The tree's items: the Inbox shortcut, the section header, then the channels.
pub const INBOX: usize = 0;
pub const HEADER: usize = 1;
pub const FIRST_CHANNEL: usize = 2;

/// The list box's options; the first is chosen and the second is the keyboard's row at first.
pub const OPTIONS: [&str; 3] = ["general", "design", "launch-plan"];

/// The members' focus names, in order.
pub const MEMBERS: [&str; 3] = ["ada", "grace", "mention"];

/// What the tall row says.
pub const MENTION: &str = "Ada mentioned you in #design";
pub const MENTION_TEXT: &str = "Can you look at the tokens?";

pub struct Bench {
    root: FocusHandle,
    tree: RovingList,
    pub open: usize,
    pub collapsed: bool,
    field: FocusHandle,
    /// The list box's keyboard row.
    pub current: usize,
    /// The list box's chosen option.
    pub chosen: Option<usize>,
    members: Vec<FocusHandle>,
    after: FocusHandle,
    /// Every press, by what was pressed.
    pub clicks: Vec<String>,
}

fn tree_labels(collapsed: bool) -> Vec<SharedString> {
    let mut labels = vec![
        SharedString::new_static("Inbox"),
        SharedString::new_static("Product"),
    ];
    if !collapsed {
        labels.extend(CHANNELS.iter().map(|c| SharedString::new_static(c.name)));
    }
    labels
}

fn tree(bench: &mut Bench) -> &mut RovingList {
    &mut bench.tree
}

fn moved(_: &mut Bench, _: usize, _: &mut Window, _: &mut Context<Bench>) {}

impl Bench {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let mut tree = RovingList::new(tree_labels(false), false, cx);
        tree.select(FIRST_CHANNEL + OPEN);
        let field = cx.focus_handle().tab_stop(true);
        focus::name(&field, "field:Jump to", cx);
        let members: Vec<FocusHandle> = MEMBERS
            .iter()
            .map(|name| {
                let handle = cx.focus_handle().tab_stop(true);
                focus::name(&handle, format!("member:{name}"), cx);
                handle
            })
            .collect();
        let after = cx.focus_handle().tab_stop(true);
        focus::name(&after, "after", cx);
        Self {
            root,
            tree,
            open: OPEN,
            collapsed: false,
            field,
            current: 1,
            chosen: Some(0),
            members,
            after,
            clicks: Vec::new(),
        }
    }

    fn record(&mut self, what: &str, cx: &mut Context<Self>) {
        self.clicks.push(what.to_owned());
        cx.notify();
    }

    /// The header pressed: collapse or expand. The tree's items change as the sidebar's would;
    /// nothing here moves focus (the header keeps its handle).
    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        self.tree.set_labels(tree_labels(self.collapsed), cx);
        cx.notify();
    }

    fn sidebar(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let inbox = nav_item("inbox", "Inbox")
            .role(RowRole::TreeItem)
            .level(1)
            .icon(Icon::Inbox)
            .count(3)
            .focusable(&self.tree.handle(INBOX))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.record("inbox", cx)));
        let add = icon_button("product-add", Icon::Plus, "Create a channel in Product")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.record("add", cx)));
        let header = section_header("product", "Product")
            .tree_item(1)
            .collapsed(self.collapsed)
            .add_button(add)
            .focusable(&self.tree.handle(HEADER))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle(cx)));
        let channels: Vec<ListItem> = if self.collapsed {
            Vec::new()
        } else {
            CHANNELS
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    nav_item(c.name, c.name)
                        .role(RowRole::TreeItem)
                        .level(2)
                        .channel(c.kind, c.private)
                        .unread(c.unread)
                        .mentions(c.mentions)
                        .muted(c.muted)
                        .selected(i == self.open)
                        .disabled(c.disabled)
                        .focusable(&self.tree.handle(FIRST_CHANNEL + i))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.open = i;
                            this.record(CHANNELS[i].name, cx);
                        }))
                })
                .collect()
        };
        let tree_el = div()
            .id("sidebar")
            .role(Role::Tree)
            .aria_label("Sidebar")
            .flex()
            .flex_col()
            .w(px(260.))
            .child(inbox)
            .child(header)
            .children(channels);
        focus::roving(tree_el, Axis::Vertical, tree, moved, cx)
    }

    /// A list box that keeps focus on itself (as a field would) and shows the keyboard's row as
    /// current: ↑ ↓ move it, a click chooses.
    fn list_box(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let options: Vec<ListItem> = OPTIONS
            .iter()
            .enumerate()
            .map(|(i, &label)| {
                list_item(("option", i), label)
                    .kind(RowKind::Menu)
                    .role(RowRole::Option)
                    .icon(Icon::Hash)
                    .selected(self.chosen == Some(i))
                    .current(self.current == i)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.chosen = Some(i);
                        this.record(OPTIONS[i], cx);
                    }))
            })
            .collect();
        div()
            .id("list-box")
            .track_focus(&self.field)
            .role(Role::ListBox)
            .aria_label("Jump to")
            .key_context(focus::ROVING)
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                this.current = (this.current + 1).min(OPTIONS.len() - 1);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectPrev, _, cx| {
                this.current = this.current.saturating_sub(1);
                cx.notify();
            }))
            .flex()
            .flex_col()
            .w(px(260.))
            .children(options)
    }

    fn members(&mut self, cx: &mut Context<Self>) -> Div {
        let ada = list_item("ada", "Ada Lovelace")
            .icon(Icon::User)
            .detail("ada")
            .focusable(&self.members[0])
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.record("ada", cx)));
        let grace = list_item("grace", "Grace Hopper")
            .icon(Icon::User)
            .detail("away")
            .disabled(true)
            .focusable(&self.members[1])
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.record("grace", cx)));
        let read = icon_button("mention-read", Icon::Check, "Mark as read")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.record("read", cx)));
        let mention = list_item("mention", MENTION)
            .kind(RowKind::Tall)
            .icon(Icon::At)
            .detail(MENTION_TEXT)
            .time("09:41")
            .unread(true)
            .action(read)
            .focusable(&self.members[2])
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.record("mention", cx)));
        div()
            .flex()
            .flex_col()
            .w(px(260.))
            .child(ada)
            .child(grace)
            .child(mention)
    }
}

/// The marks on their own (over a rail tile, beside a heading): images with names.
fn marks() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(unread_dot().label("dot", "Unread"))
        .child(count_badge(3).label("badge", "3 mentions"))
        .child(count_badge(120).label("badge-many", "120 mentions"))
        .child(rail_pill(RailPillKind::Active).label("rail-active", "Open workspace"))
        .child(rail_pill(RailPillKind::Unread).label("rail-unread", "Unread in Design guild"))
}

/// The labels of the marks drawn on their own.
pub const IMAGES: [&str; 5] = [
    "Unread",
    "3 mentions",
    "120 mentions",
    "Open workspace",
    "Unread in Design guild",
];

impl Render for Bench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tree.sync(window);
        let sidebar = self.sidebar(cx);
        let list_box = self.list_box(cx);
        let members = self.members(cx);
        let after = button("after", "Done")
            .focusable(&self.after)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.record("after", cx)));
        let page = div()
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(16.))
            .child(sidebar)
            .child(list_box)
            .child(members)
            .child(marks())
            .child(after);
        focus::window_keys(page)
    }
}

/// The bench in a headless window, light, with motion zeroed, the pointer off the rows.
pub fn open(cx: &mut TestAppContext) -> (Entity<Bench>, &mut VisualTestContext) {
    let light = Preferences {
        mode: Mode::Light,
        ..Preferences::default()
    };
    cx.update(|cx| {
        kizuna_ui_kit::init(light, cx);
        theme::set_motion_zeroed(true, cx);
    });
    let (view, cx) = cx.add_window_view(Bench::new);
    // The window is the tree's root, named by its title.
    cx.update(|window, _| window.set_window_title("Rows"));
    cx.simulate_resize(size(px(640.), px(960.)));
    cx.run_until_parked();
    away(cx);
    (view, cx)
}

/// Moves the pointer off the rows (it starts at the window's corner) and draws again.
pub fn away(cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(point(px(620.), px(940.)), None, Modifiers::none());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// What the bench recorded so far.
pub fn clicks(view: &Entity<Bench>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |b, _| b.clicks.clone())
}

/// What has focus, by its focus name, or `"nothing"`.
pub fn focused(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        focus::focused_name(window, cx).map_or_else(|| "nothing".to_owned(), |n| n.to_string())
    })
}

/// Presses `keys` (GPUI's syntax) and returns what has focus.
pub fn press(cx: &mut VisualTestContext, keys: &str) -> String {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    focused(cx)
}

/// Enter or Space: a row presses on key-up, so send both halves.
pub fn activate(cx: &mut VisualTestContext, key: &str) {
    cx.simulate_keystrokes(key);
    let os = cx.update(|_, cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(key, os).expect("a key GPUI knows");
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// Where `name` was last drawn.
pub fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("{name} is drawn"))
}

/// The pointer over `name`'s centre.
pub fn hover(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
}

pub fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

/// Whether a quad drawn at `quad` (scaled) covers exactly `bounds`.
fn over_exactly(quad: &Bounds<ScaledPixels>, bounds: Bounds<Pixels>, scale: f32) -> bool {
    let near = |a: ScaledPixels, b: Pixels| (a.0 - f32::from(b) * scale).abs() < 1.0;
    near(quad.origin.x, bounds.origin.x)
        && near(quad.origin.y, bounds.origin.y)
        && near(quad.size.width, bounds.size.width)
        && near(quad.size.height, bounds.size.height)
}

/// Whether a quad drawn at `quad` (scaled) lies inside `bounds`.
pub fn inside(quad: &Bounds<ScaledPixels>, bounds: Bounds<Pixels>, scale: f32) -> bool {
    let (left, top) = (
        f32::from(bounds.origin.x) * scale,
        f32::from(bounds.origin.y) * scale,
    );
    let (right, bottom) = (
        left + f32::from(bounds.size.width) * scale,
        top + f32::from(bounds.size.height) * scale,
    );
    quad.origin.x.0 >= left - 1.0
        && quad.origin.y.0 >= top - 1.0
        && quad.origin.x.0 + quad.size.width.0 <= right + 1.0
        && quad.origin.y.0 + quad.size.height.0 <= bottom + 1.0
}

/// The fill drawn over exactly `name` (its plate), if it has one.
pub fn fill(cx: &mut VisualTestContext, name: &'static str) -> Option<Hsla> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let bounds = bounds(cx, name);
    cx.update(|window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .into_iter()
            .rev()
            .filter(|quad| over_exactly(&quad.bounds, bounds, scale))
            .filter_map(|quad| quad.background.as_solid())
            .find(|colour| colour.a > 0.0)
    })
}

/// Whether two colours are the same, give or take rounding.
pub fn same(a: Hsla, b: Hsla) -> bool {
    (a.h - b.h).abs() < 0.01
        && (a.s - b.s).abs() < 0.01
        && (a.l - b.l).abs() < 0.01
        && (a.a - b.a).abs() < 0.01
}

/// The theme's `bg-selected` and `bg-hover`.
pub fn row_fills(cx: &mut VisualTestContext) -> (Hsla, Hsla) {
    cx.update(|_, cx| {
        let c = &cx.theme().colors;
        (c.bg_selected, c.bg_hover)
    })
}
