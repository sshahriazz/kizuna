//! A fixture overlay: a small panel of named buttons on the kit's layer, the way K15 and K16
//! will build theirs; a modal one has a short scrolling list and a text field (`"field:Note"`)
//! too. Its renders and samples are
//! recorded for the tests.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{DismissEvent, Empty, Entity, EventEmitter, Focusable, Point, ScrollHandle};
use kizuna_ui_kit::motion::choreography;
use kizuna_ui_kit::overlay::{
    Kind, Layer, Overlay, Place, Shown, Side, Slot, Stage, TriggerBounds, dismisser,
};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text_editor::TextEditor;

use super::item::Item;

/// What a panel shows and how it behaves.
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    /// The focus names' prefix (`"popover:One"`) and the panel's selector (`"popover"`).
    pub name: &'static str,
    pub kind: Kind,
    pub place: Place,
    /// A press outside doesn't close it.
    pub alert: bool,
    /// Its controls are someone else's: they don't leave the Tab order as it fades.
    pub foreign: bool,
}

/// Shared records of a panel's renders and stages.
#[derive(Default, Clone)]
pub struct Seen {
    pub renders: Rc<Cell<usize>>,
    pub stages: Rc<RefCell<Vec<Stage>>>,
}

impl Seen {
    pub fn last(&self) -> Stage {
        *self.stages.borrow().last().expect("rendered")
    }
}

pub struct Panel {
    spec: Spec,
    shown: Shown,
    container: FocusHandle,
    buttons: Vec<(&'static str, FocusHandle)>,
    nested: Slot<Panel>,
    nested_trigger: TriggerBounds,
    list: ScrollHandle,
    /// A modal's text field, its last Tab stop: Tab from it still wraps inside.
    field: Option<Entity<TextEditor>>,
    seen: Seen,
}

impl EventEmitter<DismissEvent> for Panel {}

impl Focusable for Panel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Overlay for Panel {
    fn shown(&self) -> &Shown {
        &self.shown
    }

    fn first_focus(&self, _: &App) -> FocusHandle {
        self.buttons[0].1.clone()
    }
}

/// The buttons: "Pick" closes at once (a chosen item); "Nested" opens a popover from a modal.
const LABELS: [&str; 3] = ["One", "Pick", "Nested"];

impl Panel {
    pub fn new(spec: Spec, seen: Seen, cx: &mut Context<Self>) -> Self {
        let container = cx.focus_handle();
        let count = if spec.kind.is_modal() { 3 } else { 2 };
        Self {
            spec,
            shown: Shown::new(),
            nested: Slot::new(&container),
            container,
            buttons: LABELS[..count]
                .iter()
                .map(|label| (*label, cx.focus_handle().tab_stop(true)))
                .collect(),
            nested_trigger: TriggerBounds::new(),
            list: ScrollHandle::new(),
            field: spec
                .kind
                .is_modal()
                .then(|| cx.new(|cx| TextEditor::single_line("Note", cx))),
            seen,
        }
    }

    pub fn nested(&self) -> &Slot<Panel> {
        &self.nested
    }

    /// How far a modal panel's list has scrolled.
    pub fn list_offset(&self) -> Point<Pixels> {
        self.list.offset()
    }

    fn pressed(&mut self, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        match label {
            "Pick" => {
                self.shown.close_now();
                cx.emit(DismissEvent);
            }
            "Nested" => {
                let spec = Spec {
                    name: "nested",
                    kind: Kind::Popover,
                    place: Place::Attached {
                        trigger: self.nested_trigger.get(),
                        side: Side::Below,
                    },
                    alert: false,
                    foreign: false,
                };
                let seen = Seen::default();
                self.nested.open(
                    Kind::Popover,
                    |panel: &mut Self| &mut panel.nested,
                    move |_, cx| Panel::new(spec, seen, cx),
                    window,
                    cx,
                );
            }
            _ => {}
        }
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.seen.renders.set(self.seen.renders.get() + 1);
        let entrance = {
            let m = &cx.theme().motion;
            match (self.spec.kind, self.spec.place) {
                (Kind::Toast, _) => choreography::toast(m),
                (_, Place::Attached { side, .. }) => choreography::popover(m, side.toward()),
                (_, Place::Centred) => choreography::dialog(m),
                (_, Place::Upper) => choreography::quick_switcher(m),
                (_, Place::Edge) => choreography::sheet(m),
                (_, Place::Corner) => choreography::toast(m),
            }
        };
        let stage = self.shown.stage(self.spec.kind, &entrance, window, cx);
        self.seen.stages.borrow_mut().push(stage);
        if stage.is_gone() {
            return Empty.into_any_element();
        }
        let theme = std::sync::Arc::clone(cx.theme());
        let buttons = self.buttons.iter().map(|(label, handle)| {
            let handle = if self.spec.foreign {
                handle.clone()
            } else {
                self.shown.handle(handle)
            };
            let label: &'static str = label;
            let item = Item::new(self.spec.name, label, Role::Button, handle).on_click(
                cx.listener(move |panel, _, window, cx| panel.pressed(label, window, cx)),
            );
            let tracked = (label == "Nested").then(|| self.nested_trigger.track());
            let selector = format!("{}:{label}", self.spec.name);
            div()
                .relative()
                .debug_selector(move || selector)
                .child(item)
                .children(tracked)
        });
        // A list one line tall, of six lines: it scrolls inside the modal while nothing
        // behind does.
        let list = self.spec.kind.is_modal().then(|| {
            let selector = format!("{}-list", self.spec.name);
            div()
                .id("list")
                .debug_selector(move || selector)
                .flex_none()
                .h(theme.size.control)
                .overflow_y_scroll()
                .track_scroll(&self.list)
                .children((0..6).map(|i| {
                    div()
                        .h(theme.size.control)
                        .flex_none()
                        .child(SharedString::from(format!("Entry {i}")))
                }))
        });
        let panel = div()
            .flex()
            .flex_col()
            .gap(theme.space.s2)
            .p(theme.space.s3)
            .w(theme.size.dialog_sm)
            .bg(theme.colors.bg_overlay)
            .children(buttons)
            .children(list)
            .children(self.field.clone())
            .children(self.nested.render());
        let mut layer = Layer::new(
            self.spec.name,
            self.spec.kind,
            &self.shown,
            &self.container,
            dismisser(cx),
        )
        .place(self.spec.place);
        if self.spec.kind != Kind::Toast {
            layer = layer.role(Role::Dialog, self.spec.name);
        }
        if self.spec.alert {
            layer = layer.keep_on_outside_press();
        }
        layer.child(panel).render(&stage, window, cx)
    }
}
