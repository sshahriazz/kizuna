//! The overlay stack's fixture: a plain panel with two press-core plates, opened as a popover
//! below its trigger or as a modal dialog in the middle of the window. It shows the stack (the
//! layer, placement, the entrance and exit, focus in and out) until K15 and K16 build the real
//! overlays on it; no screen uses it.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, DismissEvent, Empty, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{Kind, Layer, Overlay, Place, Shown, Side, Slot, TriggerBounds, dismisser};
use crate::motion::choreography::{self, Entrance};
use crate::press::Specimen;
use crate::registry::{self, Component, Scope};
use crate::theme::Motion;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, TypographyExt as _};

/// A fixture overlay: a labelled panel with a "Keep" plate and a "Close" plate.
pub struct OverlayFixture {
    kind: Kind,
    place: Place,
    label: SharedString,
    shown: Shown,
    container: FocusHandle,
    plates: [FocusHandle; 2],
}

impl EventEmitter<DismissEvent> for OverlayFixture {}

impl Focusable for OverlayFixture {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Overlay for OverlayFixture {
    fn shown(&self) -> &Shown {
        &self.shown
    }

    fn first_focus(&self, _: &App) -> FocusHandle {
        self.plates[0].clone()
    }
}

impl OverlayFixture {
    /// A `kind` overlay named `label`, placed at `place`.
    pub fn new(
        kind: Kind,
        place: Place,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            kind,
            place,
            label: label.into(),
            shown: Shown::new(),
            container: cx.focus_handle(),
            plates: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
        }
    }

    /// Its catalogue row: a popover's (§7.3 row 9) or a dialog's (rows 6–7).
    fn entrance(&self, m: &Motion) -> Entrance {
        match self.place {
            Place::Attached { side, .. } => choreography::popover(m, side.toward()),
            Place::Centred => choreography::dialog(m),
        }
    }

    fn close(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
    }
}

impl Render for OverlayFixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entrance = self.entrance(&cx.theme().motion);
        let stage = self.shown.stage(self.kind, &entrance, window, cx);
        if stage.is_gone() {
            return Empty.into_any_element();
        }
        let theme = Arc::clone(cx.theme());
        let plates = div()
            .flex()
            .gap(theme.space.s2)
            .child(
                Specimen::new("overlay-fixture-keep", "Keep")
                    .focusable(&self.shown.handle(&self.plates[0])),
            )
            .child(
                Specimen::new("overlay-fixture-close", "Close")
                    .focusable(&self.shown.handle(&self.plates[1]))
                    .on_click(cx.listener(Self::close)),
            );
        let panel = div()
            .id("overlay-fixture")
            .role(Role::Dialog)
            .aria_label(self.label.clone())
            .flex()
            .flex_col()
            .gap(theme.space.s3)
            .p(theme.space.s3)
            .bg(theme.colors.bg_overlay)
            .border(theme.line.edge)
            .border_color(theme.colors.border_edge)
            .rounded(theme.radius.lg)
            .shadow(theme.elevation(self.kind.elevation()).to_vec())
            .child(
                div()
                    .type_style(&theme.text.body)
                    .text_color(theme.colors.text_primary)
                    .child(self.label.clone()),
            )
            .child(plates);
        Layer::new(
            "overlay-fixture-panel",
            self.kind,
            &self.shown,
            &self.container,
            dismisser(cx),
        )
        .place(self.place)
        .child(panel)
        .render(&stage, window, cx)
    }
}

/// The preview's state: the slot, the two triggers and the fallback focus.
struct Host {
    slot: Slot<OverlayFixture>,
    root: FocusHandle,
    triggers: [(FocusHandle, TriggerBounds); 2],
}

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        let trigger =
            |cx: &mut Context<Self>| (cx.focus_handle().tab_stop(true), TriggerBounds::new());
        Self {
            slot: Slot::new(&root),
            root,
            triggers: [trigger(cx), trigger(cx)],
        }
    }

    fn open(&mut self, which: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (kind, place, label) = if which == 0 {
            let trigger = self.triggers[0].1.get();
            let place = Place::Attached {
                trigger,
                side: Side::Below,
            };
            (Kind::Popover, place, "A popover below its trigger")
        } else {
            (Kind::Dialog, Place::Centred, "A modal dialog")
        };
        self.slot.open(
            kind,
            |host: &mut Self| &mut host.slot,
            move |_, cx| OverlayFixture::new(kind, place, label, cx),
            window,
            cx,
        );
    }
}

const TRIGGERS: [(&str, &str); 2] = [
    ("overlay-fixture-open-popover", "Open a popover"),
    ("overlay-fixture-open-dialog", "Open a dialog"),
];

impl Component for OverlayFixture {
    const NAME: &'static str = "Overlay stack";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: registry::Status = registry::Status::Fixture;
    const DESCRIPTION: &'static str = "The stack every overlay sits on: placement next to its \
        trigger with flipping, the layer that holds the pointer and the wheel, the entrance and \
        exit, focus in and back to the trigger, Esc for the topmost. No screen uses it: the \
        menus, popovers, dialogs, sheets, toasts and tooltips (K15, K16) are built on it.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("overlay-fixture-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let (root, triggers) = {
            let state = host.read(cx);
            (state.root.clone(), state.triggers.clone())
        };
        let overlay = host.update(cx, |host, _| host.slot.render());
        let buttons = triggers
            .into_iter()
            .enumerate()
            .map(|(which, (focus, bounds))| {
                let host = host.clone();
                let (id, label) = TRIGGERS[which];
                div()
                    .relative()
                    .child(Specimen::new(id, label).focusable(&focus).on_click(
                        move |_, window, cx| host.update(cx, |h, cx| h.open(which, window, cx)),
                    ))
                    .child(bounds.track())
            });
        div()
            .track_focus(&root)
            .flex()
            .flex_wrap()
            .gap(theme.space.s3)
            .children(buttons)
            .children(overlay)
            .into_any_element()
    }
}
