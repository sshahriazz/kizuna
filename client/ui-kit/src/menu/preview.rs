//! The Gallery page of menus: a dropdown under its button (a channel's menu, with its
//! "Notifications" submenu), a context menu at the pointer (a member's actions, opened by a
//! right-click, Shift+F10 or the Menu key), and every row state held still on a menu surface.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    SharedString, Styled as _, WeakEntity, Window, div,
};

use super::entry::{MenuEntry, heading, item, separator};
use super::panel::{self, Width};
use super::row::Row;
use super::view::Menu;
use super::{at_pointer, below};
use crate::button::preview::row;
use crate::button::{ButtonStyle, Popup, button};
use crate::icon::Icon;
use crate::overlay::{Kind, Place, Slot, TriggerBounds};
use crate::press::Held;
use crate::registry::{Component, Scope, Status};
use crate::shortcuts::actions::{OpenContextMenu, SHOW_SHORTCUTS};
use crate::traits::{Clickable as _, Disableable as _};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// The channel menu's notification levels: label and what it does.
const LEVELS: [(&str, &str); 3] = [
    ("All messages", "Every new message"),
    ("Mentions only", "@you, @here and your keywords"),
    ("Nothing", "Only direct messages"),
];

/// A trigger: its Tab stop and where it is.
#[derive(Clone)]
struct Trigger {
    focus: FocusHandle,
    bounds: TriggerBounds,
}

/// Which menu opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Channel,
    Member,
}

/// The preview's state: the slot, both triggers, and what the menus changed.
struct Host {
    slot: Slot<Menu>,
    root: FocusHandle,
    channel: Trigger,
    member: Trigger,
    chosen: SharedString,
    pinned: bool,
    level: usize,
    /// The menu last opened (open while the slot is).
    which: Which,
}

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        let trigger = || Trigger {
            focus: cx.focus_handle().tab_stop(true),
            bounds: TriggerBounds::new(),
        };
        let (channel, member) = (trigger(), trigger());
        Self {
            slot: Slot::new(&root),
            root,
            channel,
            member,
            chosen: "nothing yet".into(),
            pinned: false,
            level: 1,
            which: Which::Channel,
        }
    }

    fn open(&mut self, which: Which, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.which = which;
        let host = cx.weak_entity();
        let (label, entries) = match which {
            Which::Channel => ("Channel actions", self.channel_entries(&host)),
            Which::Member => ("Member actions", member_entries(&host)),
        };
        self.slot.open(
            Kind::Menu,
            |host: &mut Self| &mut host.slot,
            move |window, cx| Menu::new(label, entries, place, window, cx),
            window,
            cx,
        );
    }

    /// A channel row's menu (§9.9): its "Notifications" submenu chooses one level.
    fn channel_entries(&self, host: &WeakEntity<Self>) -> Vec<MenuEntry> {
        let levels = LEVELS.iter().enumerate().map(|(i, &(label, detail))| {
            item(format!("menu-level-{i}"), label)
                .detail(detail)
                .chosen(self.level == i)
                .on_choose(did(host, label, move |h| h.level = i))
                .entry()
        });
        let pinned = self.pinned;
        let pin = if pinned { "Unpinned" } else { "Pinned" };
        vec![
            item("menu-mark-read", "Mark as read")
                .icon(Icon::Eye)
                .on_choose(did(host, "Mark as read", |_| {}))
                .entry(),
            item("menu-copy-link", "Copy link")
                .icon(Icon::Link)
                .on_choose(did(host, "Copy link", |_| {}))
                .entry(),
            item("menu-notifications", "Notifications")
                .icon(Icon::Bell)
                .submenu(levels)
                .entry(),
            item("menu-pinned", "Pinned")
                .checked(pinned)
                .on_choose(did(host, pin, |h| h.pinned = !h.pinned))
                .entry(),
            separator(),
            item("menu-shortcuts", "Keyboard shortcuts")
                .shortcut(SHOW_SHORTCUTS)
                .on_choose(did(host, "Keyboard shortcuts", |_| {}))
                .entry(),
            separator(),
            item("menu-leave", "Leave channel")
                .icon(Icon::Logout)
                .destructive()
                .on_choose(did(host, "Leave channel", |_| {}))
                .entry(),
        ]
    }
}

/// A member's actions (§9.9): a heading, a submenu of durations, a disabled item that says
/// why.
fn member_entries(host: &WeakEntity<Host>) -> Vec<MenuEntry> {
    let durations = ["5 minutes", "1 hour", "1 day"]
        .into_iter()
        .enumerate()
        .map(|(i, label)| {
            item(format!("menu-time-out-{i}"), label)
                .on_choose(did(host, label, |_| {}))
                .entry()
        });
    vec![
        heading("Mika Tanaka"),
        item("menu-message", "Send a message")
            .icon(Icon::Mail)
            .on_choose(did(host, "Send a message", |_| {}))
            .entry(),
        item("menu-copy-name", "Copy username")
            .icon(Icon::Copy)
            .on_choose(did(host, "Copy username", |_| {}))
            .entry(),
        item("menu-time-out", "Time out")
            .icon(Icon::Clock)
            .submenu(durations)
            .entry(),
        separator(),
        item("menu-remove", "Remove from workspace")
            .icon(Icon::UserX)
            .destructive()
            .on_choose(did(host, "Remove from workspace", |_| {}))
            .entry(),
        item("menu-ban", "Ban")
            .icon(Icon::Ban)
            .destructive()
            .detail("Only the owner can ban")
            .disabled(true)
            .entry(),
    ]
}

/// An item's action: notes `what` was chosen and applies `change`.
fn did(
    host: &WeakEntity<Host>,
    what: &'static str,
    change: impl Fn(&mut Host) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let host = host.clone();
    move |_, cx| {
        host.update(cx, |host, cx| {
            host.chosen = what.into();
            change(host);
            cx.notify();
        })
        .ok();
    }
}

/// Every row state held still on a menu surface.
fn stills(theme: &Theme, cx: &App) -> Div {
    let make = |id: &str, label: &'static str, change: &dyn Fn(&mut Row)| {
        let mut row = Row::new(ElementId::Name(format!("menu-still-{id}").into()), label);
        change(&mut row);
        row
    };
    let link = |row: &mut Row| row.icon = Some(Icon::Link);
    let leave = |row: &mut Row| {
        row.icon = Some(Icon::Logout);
        row.destructive = true;
    };
    let shortcut: Option<SharedString> =
        crate::shortcuts::display(cx, SHOW_SHORTCUTS).map(Into::into);
    let mut rows: Vec<AnyElement> = vec![
        make("rest", "Mark as read", &|r| r.icon = Some(Icon::Eye))
            .still(None, "at rest", theme)
            .into_any_element(),
        make("highlighted", "Copy link", &|r| {
            link(r);
            r.current = true;
        })
        .still(None, "highlighted", theme)
        .into_any_element(),
    ];
    rows.extend(Held::ALL.map(|held| {
        make(&format!("link-{}", held.name()), "Copy link", &link)
            .still(Some(held), held.name(), theme)
            .into_any_element()
    }));
    rows.extend([
        make("submenu", "Notifications", &|r| {
            r.icon = Some(Icon::Bell);
            r.submenu = true;
        })
        .still(None, "opens a submenu", theme)
        .into_any_element(),
        make("shortcut", "Keyboard shortcuts", &|r| {
            r.shortcut.clone_from(&shortcut);
        })
        .still(None, "with its shortcut", theme)
        .into_any_element(),
        panel::separator(theme),
        panel::heading("Notify me about".into(), theme),
        make("chosen", "Mentions only", &|r| {
            r.check = true;
            r.detail = Some("@you, @here and your keywords".into());
        })
        .still(None, "chosen", theme)
        .into_any_element(),
        make("disabled", "Archive channel", &|r| r.disabled = true)
            .still(None, "disabled", theme)
            .into_any_element(),
        panel::separator(theme),
        make("destructive", "Leave channel", &leave)
            .still(None, "destructive", theme)
            .into_any_element(),
        make("destructive-pressed", "Leave channel", &leave)
            .still(Some(Held::Pressed), "Pressed", theme)
            .into_any_element(),
    ]);
    panel::surface(
        div().flex().flex_col().children(rows),
        Width::Actions,
        theme,
    )
}

impl Component for Menu {
    const NAME: &'static str = "Menu";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A menu of actions (docs/04 §9.9): a dropdown under its \
        button, a context menu at the pointer (or under its target with Shift+F10 or the Menu \
        key) and a submenu beside its row. One Tab stop: ↑ ↓ Home End and a typed letter move, \
        → and ← open and close a submenu, Enter chooses, Esc closes and focus goes back. Every \
        row state is held still below.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("menu-preview-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let (root, channel, member, chosen, open) = {
            let h = host.read(cx);
            let open = h.slot.is_open().then_some(h.which);
            let (root, chosen) = (h.root.clone(), h.chosen.clone());
            (root, h.channel.clone(), h.member.clone(), chosen, open)
        };
        let overlay = host.update(cx, |h, _| h.slot.render());
        let opener = |which: Which| {
            let host = host.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                host.update(cx, |h, cx| {
                    let trigger = match which {
                        Which::Channel => h.channel.bounds.get(),
                        Which::Member => h.member.bounds.get(),
                    };
                    h.open(which, below(trigger), window, cx);
                });
            }
        };
        let dropdown = div()
            .relative()
            .child(
                button("menu-open-channel", "Channel actions")
                    .variant(ButtonStyle::Secondary)
                    .icon_after(Icon::Chevron)
                    .popup(Popup::Menu)
                    .expanded(open == Some(Which::Channel))
                    .focusable(&channel.focus)
                    .on_click(opener(Which::Channel)),
            )
            .child(channel.bounds.track());
        let at_member = opener(Which::Member);
        let right_click = {
            let (host, focus) = (host.clone(), member.focus.clone());
            move |event: &MouseDownEvent, window: &mut Window, cx: &mut App| {
                window.focus(&focus, cx);
                host.update(cx, |h, cx| {
                    h.open(Which::Member, at_pointer(event.position), window, cx);
                });
                cx.stop_propagation();
            }
        };
        let context = div()
            .relative()
            .on_mouse_down(MouseButton::Right, right_click)
            .on_action(move |_: &OpenContextMenu, window, cx| {
                at_member(&ClickEvent::default(), window, cx);
            })
            .child(
                button("menu-open-member", "Mika Tanaka")
                    .variant(ButtonStyle::Ghost)
                    .icon(Icon::Users)
                    .popup(Popup::Menu)
                    .expanded(open == Some(Which::Member))
                    .focusable(&member.focus)
                    .on_click(opener(Which::Member)),
            )
            .child(member.bounds.track());
        let status = div()
            .type_style(&theme.text.caption)
            .text_color(theme.colors.text_muted)
            .child(format!("Last chosen: {chosen}"));
        div()
            .track_focus(&root)
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Live: a dropdown, and a member's context menu (right-click, Shift+F10 or the \
                 Menu key)",
                [dropdown, context, status],
                &theme,
            ))
            .child(row(
                "Rows: at rest, highlighted, hover, pressed, focus, a submenu, a shortcut, a \
                 heading, chosen, disabled, destructive",
                [stills(&theme, cx)],
                &theme,
            ))
            .children(overlay)
            .into_any_element()
    }
}
