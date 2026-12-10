//! The shortcut sheet's Gallery page: ⌘/ (Ctrl+/) or the button opens the real sheet over the
//! page, from the one registry; three stills draw its content in place, the way the sheet
//! shows it: every shortcut, a filter that found a few, and one that found nothing.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, WeakEntity, Window, div,
};

use super::{OnKeybindings, ShortcutSheet, TITLE, on_show, toggle};
use crate::button::button;
use crate::button::preview::row;
use crate::overlay::surface::{max_height, rule, surface};
use crate::overlay::{Kind, Sheet, Slot};
use crate::registry::{Component, Scope, Status};
use crate::shortcuts::actions::SHOW_SHORTCUTS;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// The page's state: the slot the live sheet opens in, its trigger, and what its foot did.
struct Host {
    slot: Slot<Sheet>,
    root: FocusHandle,
    trigger: FocusHandle,
    last: SharedString,
}

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        Self {
            slot: Slot::new(&root),
            root,
            trigger: cx.focus_handle().tab_stop(true),
            last: "nothing yet".into(),
        }
    }

    fn slot(&mut self) -> &mut Slot<Sheet> {
        &mut self.slot
    }
}

/// The foot's press, on this page: it says where the app would go.
fn keybindings(host: WeakEntity<Host>) -> OnKeybindings {
    Rc::new(move |_: &mut Window, cx: &mut App| {
        host.update(cx, |h, cx| {
            h.last = "opened Settings → Keybindings".into();
            cx.notify();
        })
        .ok();
    })
}

/// The stills: their key, what they show, and the filter typed in them.
const STILLS: [(&str, &str, &str); 3] = [
    ("shortcut-sheet-still-all", "Every shortcut", ""),
    (
        "shortcut-sheet-still-text",
        "Filtered by \u{201c}text\u{201d}",
        "text",
    ),
    ("shortcut-sheet-still-none", "Nothing found", "xylophone"),
];

/// A still: the sheet's title, its rule and its content (live inside, so it filters and
/// moves), on the sheet's surface, as tall as an overlay stands in this window.
fn still(index: usize, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let (key, name, query) = STILLS[index];
    let content: Entity<ShortcutSheet> = window.use_keyed_state(key, cx, move |window, cx| {
        let mut sheet = ShortcutSheet::new(Rc::new(|_: &mut Window, _: &mut App| {}), window, cx);
        sheet.filter_by(query, cx);
        sheet
    });
    let height = max_height(window, &theme);
    div()
        .id(key)
        .role(Role::Group)
        .aria_label(format!("{TITLE} in place: {name}"))
        .flex()
        .flex_col()
        .gap(theme.space.s2)
        .child(caption(name, &theme))
        .child(
            surface(Kind::Sheet, &theme)
                .rounded(theme.radius.xl)
                .overflow_hidden()
                .w(theme.size.sheet)
                .h(height)
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .px(theme.space.s6)
                        .pt(theme.space.s6)
                        .pb(theme.space.s4)
                        .type_style(&theme.text.title)
                        .text_color(theme.colors.text_primary)
                        .child(TITLE),
                )
                .child(rule(&theme))
                .child(div().flex_1().min_h_0().flex().flex_col().child(content)),
        )
        .into_any_element()
}

fn caption(text: impl Into<SharedString>, theme: &Theme) -> impl IntoElement {
    div()
        .type_style(&theme.text.caption)
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

impl Component for ShortcutSheet {
    const NAME: &'static str = "Shortcut sheet";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "Every shortcut of the one registry on a sheet (⌘/, \
        Ctrl+/ elsewhere): a filter field at the top, the shortcuts in their categories, each \
        with its keys as this system writes them, rebound ones as rebound, and a way to \
        Settings → Keybindings at the foot. Typing filters; ↓ moves into the list; Esc clears, \
        then closes.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("shortcut-sheet-preview-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let on_keybindings = keybindings(host.downgrade());
        let (root, trigger, last) = {
            let h = host.read(cx);
            (h.root.clone(), h.trigger.clone(), h.last.clone())
        };
        let overlay = host.update(cx, |h, _| h.slot.render());
        let open = {
            let (host, on_keybindings) = (host.clone(), Rc::clone(&on_keybindings));
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                host.update(cx, |h, cx| {
                    toggle(h, Host::slot, &on_keybindings, window, cx)
                });
            }
        };
        let live = [
            button("shortcut-sheet-open", TITLE)
                .shortcut(SHOW_SHORTCUTS)
                .focusable(&trigger)
                .on_click(open)
                .into_any_element(),
            caption(format!("Last: {last}"), &theme).into_any_element(),
        ];
        let stills: Vec<AnyElement> = (0..STILLS.len()).map(|i| still(i, window, cx)).collect();
        let page = div()
            .track_focus(&root)
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row(
                "Live: opens from the right edge (from the bottom in a compact window)",
                live,
                &theme,
            ))
            .child(row("Held still: its content in place", stills, &theme))
            .children(overlay);
        host.update(cx, |_, cx| on_show(page, Host::slot, on_keybindings, cx))
            .into_any_element()
    }
}
