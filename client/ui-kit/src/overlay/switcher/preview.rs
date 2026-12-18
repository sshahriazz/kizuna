//! The Gallery page of the quick switcher: a live one (its field types; the rows are a still
//! sample), and the panel held still.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{Parts, QuickSwitcher, panel, width};
use crate::button::button;
use crate::button::preview::row;
use crate::heading::{SectionKind, section};
use crate::icon::Icon;
use crate::list_item::{ChannelKind, RowKind, RowRole, list_item};
use crate::overlay::surface::max_height;
use crate::overlay::{Kind, Slot};
use crate::registry::{Component, Scope, Status};
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, TextEditor, TypographyExt as _};

const NAME: &str = "Quick switcher";

/// The sample's rows: a group's heading, then its rows (name, where, current).
fn rows(current: Option<usize>) -> AnyElement {
    let channel = |i: usize, name: &'static str, place: &'static str, private: bool| {
        list_item(("switcher-sample", i), name)
            .kind(RowKind::Line)
            .role(RowRole::Option)
            .channel(ChannelKind::Text, private)
            .detail(place)
            .current(current == Some(i))
            .on_click(|_, _, _| {})
    };
    let recent = section("switcher-recent", "Recent")
        .kind(SectionKind::Label)
        .over_rows()
        .child(channel(0, "design", "Design Club", false))
        .child(channel(1, "launch-plan", "Acme", true).unread(true));
    let channels = section("switcher-channels", "Channels")
        .kind(SectionKind::Label)
        .over_rows()
        .child(channel(2, "design-crit", "Design Club", false).mentions(2));
    div()
        .id("switcher-sample-rows")
        .role(Role::ListBox)
        .aria_label("Places")
        .flex()
        .flex_col()
        .child(recent)
        .child(channels)
        .into_any_element()
}

/// The preview's state: the slot, its trigger and the field.
struct Host {
    slot: Slot<QuickSwitcher>,
    root: FocusHandle,
    trigger: FocusHandle,
}

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        Self {
            slot: Slot::new(&root),
            root,
            trigger: cx.focus_handle().tab_stop(true),
        }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.new(|cx| {
            TextEditor::single_line("Go to", cx)
                .leading(Icon::Search)
                .frameless()
        });
        editor.update(cx, |e, cx| {
            e.set_placeholder("Find a channel, a conversation or a person", cx);
        });
        let first = editor.read(cx).focus_handle().clone();
        self.slot.open(
            Kind::Dialog,
            |host: &mut Self| &mut host.slot,
            move |_, cx| {
                let field = editor.clone();
                QuickSwitcher::new(NAME, cx)
                    .field(move |_, _| field.clone().into_any_element())
                    .body(|_, _| rows(Some(0)))
                    .focus_first(&first)
            },
            window,
            cx,
        );
    }
}

impl Component for QuickSwitcher {
    const NAME: &'static str = NAME;
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A modal panel a fifth of the way down the window: a \
        field drawn as the surface, the places found in groups as line rows (the keyboard's \
        row current), and the keys' hints at its foot. Choosing a result closes it at once.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("switcher-preview-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let (root, trigger) = {
            let h = host.read(cx);
            (h.root.clone(), h.trigger.clone())
        };
        let overlay = host.update(cx, |h, _| h.slot.render());
        let opener = {
            let host = host.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                host.update(cx, |h, cx| h.open(window, cx));
            }
        };
        let live = [button("switcher-open", "Quick switcher…")
            .focusable(&trigger)
            .on_click(opener)
            .into_any_element()];
        let parts = Parts {
            field: Some(
                div()
                    .px(theme.space.s3)
                    .py(theme.space.s2)
                    .type_style(&theme.text.body)
                    .text_color(theme.colors.text_muted)
                    .child("Find a channel, a conversation or a person")
                    .into_any_element(),
            ),
            body: Some(rows(Some(1))),
            width: width(window, cx, &theme),
            max_height: max_height(window, &theme),
            scroll: None,
        };
        let still = div()
            .id("switcher-still")
            .role(Role::Group)
            .aria_label(SharedString::new_static("The quick switcher, held still"))
            .child(panel(parts, &theme));
        div()
            .track_focus(&root)
            .flex()
            .flex_col()
            .gap(theme.space.s6)
            .child(row("Live: the quick switcher", live, &theme))
            .child(row("Held still", [still.into_any_element()], &theme))
            .children(overlay)
            .into_any_element()
    }
}
