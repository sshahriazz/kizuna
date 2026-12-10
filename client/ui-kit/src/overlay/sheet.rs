//! The sheet (docs/04 §9.9 *Sheet*, §7.3 row 5): a modal panel against the window's right
//! edge, `size-sheet` wide and full height, over the scrim; in a compact window against its
//! bottom edge, full width and `compact-sheet-height-fraction` tall. The overlay surface at
//! level 4 with its edge and `radius-xl` on its inner side only. It slides in its full width
//! (compact: its full height) on `spring-settle` as the scrim fades in, and fades out with its
//! scrim where it is; under reduce motion it takes the reduced fade.
//!
//! Its header holds the title in `title` and an `x` icon button, a `line-divider` rule in
//! `border-subtle` under them; its content scrolls between the header and an optional action
//! bar ([`crate::toolbar::action_bar`], 9.1). Focus goes to its first control (or the ×); Tab
//! and F6 stay inside; Esc, the × or a press on the scrim closes it and focus goes back. The
//! shortcut sheet (⌘/, K23) is one.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, DismissEvent, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role,
    ScrollHandle, SharedString, Styled as _, Window, div, point, prelude::FluentBuilder as _,
};

use super::surface::{edge, fill, rule};
use super::{Kind, Layer, Overlay, Place, Shown, Slot, dismisser};
use crate::button::preview::row;
use crate::button::{ButtonStyle, button, icon_button};
use crate::focus;
use crate::icon::Icon;
use crate::motion::Spring;
use crate::motion::choreography::{self, Sprung};
use crate::registry::{Component, Scope, Status};
use crate::responsive::{SizeClass, WindowClass};
use crate::scroll::scroll_area;
use crate::shortcuts::actions::DISMISS;
use crate::toolbar::action_bar;
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, TypographyExt as _};

type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A sheet. Open it in a [`Slot`] with [`Kind::Sheet`].
pub struct Sheet {
    title: SharedString,
    body: Draw,
    bar: Option<Draw>,
    first: Option<FocusHandle>,
    close: FocusHandle,
    shown: Shown,
    container: FocusHandle,
    scroll: ScrollHandle,
    /// The content scrolls itself: drawn edge to edge, with no scroll area of the sheet's.
    own_scroll: bool,
    /// How far it still has to slide in: 1 off the window, 0 in place.
    slide: Spring,
}

impl EventEmitter<DismissEvent> for Sheet {}

impl Focusable for Sheet {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.container.clone()
    }
}

impl Overlay for Sheet {
    fn shown(&self) -> &Shown {
        &self.shown
    }

    fn first_focus(&self, _: &App) -> FocusHandle {
        self.first.clone().unwrap_or_else(|| self.close.clone())
    }
}

impl Sheet {
    /// A sheet titled `title` (what screen readers call it), its content drawn by `body`
    /// each time it renders (the content's controls are the caller's).
    pub fn new(
        title: impl Into<SharedString>,
        body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let close = cx.focus_handle().tab_stop(true);
        focus::name(&close, "sheet:close", cx);
        Self {
            title: title.into(),
            body: Rc::new(body),
            bar: None,
            first: None,
            close,
            shown: Shown::new(),
            container: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            own_scroll: false,
            slide: Spring::from(1.0_f32),
        }
    }

    /// Its action bar, under the content ([`crate::toolbar::action_bar`]).
    #[must_use]
    pub fn bar(mut self, bar: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.bar = Some(Rc::new(bar));
        self
    }

    /// Its content keeps its own scrolling (the shortcut sheet: a filter field held above a
    /// list that scrolls). It fills the space between the rule and the bar edge to edge, with
    /// no scroll area or padding of the sheet's around it.
    #[must_use]
    pub const fn own_scroll(mut self) -> Self {
        self.own_scroll = true;
        self
    }

    /// Where focus goes as it opens: its first control (the × without one).
    #[must_use]
    pub fn focus_first(mut self, handle: &FocusHandle) -> Self {
        self.first = Some(handle.clone());
        self
    }
}

impl Render for Sheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s) = (&theme.colors, &theme.space);
        let stage = self
            .shown
            .stage(Kind::Sheet, &choreography::sheet(&theme.motion), window, cx);
        let compact = WindowClass::of(window, cx).width == SizeClass::Compact;
        // The whole way in: its width, or (compact) its height.
        let travel = if compact {
            window.viewport_size().height * theme.layout.compact_sheet_height_fraction
        } else {
            theme.size.sheet
        };
        let mut policy = choreography::sprung(&theme.motion, Sprung::PaneOpen);
        if travel > Pixels::ZERO {
            // The spring runs from 1 to 0; its tolerance is in pixels of the way in.
            policy.epsilon /= travel.as_f32();
        }
        let left = self.slide.sample(0.0_f32, &policy, window, cx).max(0.0);
        let offset = if compact {
            point(Pixels::ZERO, travel * left)
        } else {
            point(travel * left, Pixels::ZERO)
        };
        let stage = super::Stage { offset, ..stage };
        let dismiss = dismisser(cx);
        let close = {
            let dismiss = Rc::clone(&dismiss);
            icon_button("sheet-close", Icon::X, "Close")
                .shortcut(DISMISS)
                .focusable(&self.shown.handle(&self.close))
                .on_click(move |_, window, cx| dismiss(window, cx))
        };
        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(s.s2)
            .px(s.s6)
            .pt(s.s6)
            .pb(s.s4)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .type_style(&theme.text.title)
                    .text_color(c.text_primary)
                    .child(self.title.clone()),
            )
            .child(close);
        let draw = Rc::clone(&self.body);
        let body = draw(window, cx);
        let content = div().flex_1().flex().flex_col().min_h_0();
        let content = if self.own_scroll {
            content.child(body)
        } else {
            content.child(
                scroll_area("sheet-content")
                    .track(&self.scroll)
                    .contain()
                    .child(div().p(s.s6).child(body)),
            )
        };
        let bar = self.bar.clone().map(|draw| draw(window, cx));
        let edge = edge(Kind::Sheet, &theme);
        let radius = theme.radius.xl;
        let panel = fill(Kind::Sheet, &theme)
            .size_full()
            .flex()
            .flex_col()
            .map(|d| {
                if compact {
                    d.border_t(theme.line.edge)
                        .rounded_tl(radius)
                        .rounded_tr(radius)
                } else {
                    d.border_l(theme.line.edge)
                        .rounded_tl(radius)
                        .rounded_bl(radius)
                }
            })
            .border_color(edge)
            .child(header)
            .child(rule(&theme))
            .child(content)
            .children(bar);
        Layer::new("sheet", Kind::Sheet, &self.shown, &self.container, dismiss)
            .place(Place::Edge)
            .role(Role::Dialog, self.title.clone())
            .child(panel)
            .render(&stage, window, cx)
    }
}

/// The preview's state: the slot, its trigger and the sheet's two buttons.
struct Host {
    slot: Slot<Sheet>,
    root: FocusHandle,
    trigger: FocusHandle,
    buttons: [FocusHandle; 2],
}

const SETTINGS: [(&str, &str); 4] = [
    ("Desktop", "Show a banner for mentions and direct messages."),
    (
        "Sounds",
        "Play a sound when a message arrives while you're away.",
    ),
    ("Email", "Send a summary of what you missed once a day."),
    ("Quiet hours", "Hold notifications from 22:00 to 08:00."),
];

impl Host {
    fn new(cx: &mut Context<Self>) -> Self {
        let root = cx.focus_handle();
        Self {
            slot: Slot::new(&root),
            root,
            trigger: cx.focus_handle().tab_stop(true),
            buttons: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
        }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = cx.weak_entity();
        let [cancel, save] = self.buttons.clone();
        self.slot.open(
            Kind::Sheet,
            |host: &mut Self| &mut host.slot,
            move |_, cx| {
                let body = |_: &mut Window, cx: &mut App| {
                    let theme = cx.theme();
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme.space.s6)
                        .children(SETTINGS.into_iter().map(|(name, what)| {
                            div()
                                .flex()
                                .flex_col()
                                .gap(theme.space.s1)
                                .child(
                                    div()
                                        .type_style(&theme.text.label)
                                        .text_color(theme.colors.text_primary)
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .type_style(&theme.text.small)
                                        .text_color(theme.colors.text_secondary)
                                        .child(what),
                                )
                        }))
                        .into_any_element()
                };
                let bar = move |_: &mut Window, _: &mut App| {
                    let closer = |host: gpui::WeakEntity<Host>| {
                        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                            host.update(cx, |h, cx| {
                                h.slot.close(window, cx);
                                cx.notify();
                            })
                            .ok();
                        }
                    };
                    action_bar("sheet-actions")
                        .child(
                            button("sheet-cancel", "Cancel")
                                .focusable(&cancel)
                                .on_click(closer(host.clone())),
                        )
                        .child(
                            button("sheet-save", "Save")
                                .variant(ButtonStyle::Primary)
                                .focusable(&save)
                                .on_click(closer(host.clone())),
                        )
                        .into_any_element()
                };
                Sheet::new("Notifications", body, cx).bar(bar)
            },
            window,
            cx,
        );
    }
}

impl Component for Sheet {
    const NAME: &'static str = "Sheet";
    const SCOPE: Scope = Scope::Overlays;
    const STATUS: Status = Status::Draft;
    const DESCRIPTION: &'static str = "A modal panel that slides in from the window's right \
        edge (from the bottom in a compact window) over the scrim: a title and ×, content that \
        scrolls, and an optional action bar. It fades out with its scrim.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let host: Entity<Host> =
            window.use_keyed_state("sheet-preview-host", cx, |_, cx| Host::new(cx));
        let theme = Arc::clone(cx.theme());
        let (root, trigger) = {
            let h = host.read(cx);
            (h.root.clone(), h.trigger.clone())
        };
        let overlay = host.update(cx, |h, _| h.slot.render());
        let open = {
            let host = host.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                host.update(cx, |h, cx| h.open(window, cx));
            }
        };
        let live = button("sheet-open", "Notification settings")
            .focusable(&trigger)
            .on_click(open);
        div()
            .track_focus(&root)
            .child(row(
                "Live: slides in from the right (from the bottom in a compact window)",
                [live],
                &theme,
            ))
            .children(overlay)
            .into_any_element()
    }
}
