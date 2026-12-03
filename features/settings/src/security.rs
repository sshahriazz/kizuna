//! Settings → Security activity: what happened to your account lately
//! (sign-ins, PIN changes, new devices, failed PIN attempts, revoked
//! sessions), each with when, which device and where. A filter shows one
//! kind; **This wasn't me** on any entry says what to do next.
//!
//! Keys: the filter (a menu), then the list (one tab stop: ↑ ↓ Home End;
//! Enter opens "This wasn't me"); Tab reaches the active entry's **This
//! wasn't me** button.

use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Window, div, prelude::*, px,
};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, Kind, Shape, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, Theme, TypographyExt, typography};

use crate::common::{self, Picker, stop};
use crate::mock::{EventKind, SECURITY_EVENTS, SecurityEvent};

pub struct SecuritySettings {
    /// Only events of this kind (`None`: all).
    filter: Option<EventKind>,
    picker: Picker,
    menu: Slot<ContextMenu>,
    shown: Vec<SecurityEvent>,
    list: RovingList,
    not_me: Vec<FocusHandle>,
    dialog: Slot<Dialog>,
}

fn icon_for(kind: EventKind) -> Icon {
    match kind {
        EventKind::SignedIn => Icon::User,
        EventKind::PinChanged => Icon::Lock,
        EventKind::NewDevice => Icon::Monitor,
        EventKind::FailedPin => Icon::TriangleAlert,
        EventKind::SessionRevoked => Icon::LogOut,
    }
}

fn label(e: &SecurityEvent) -> String {
    format!("{}, {}, {}, {}", e.what, e.when, e.device, e.place)
}

impl SecuritySettings {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            filter: None,
            picker: Picker::new(cx),
            menu: Slot::default(),
            shown: Vec::new(),
            list: RovingList::new(Vec::new(), false, cx),
            not_me: Vec::new(),
            dialog: Slot::default(),
        };
        view.refilter(cx);
        view
    }

    /// The events shown, newest first.
    #[must_use]
    pub fn shown(&self) -> &[SecurityEvent] {
        &self.shown
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Shows only `kind` (or everything).
    pub fn set_filter(&mut self, kind: Option<EventKind>, cx: &mut Context<Self>) {
        self.filter = kind;
        self.refilter(cx);
        cx.notify();
    }

    fn refilter(&mut self, cx: &mut App) {
        self.shown = SECURITY_EVENTS
            .iter()
            .filter(|e| self.filter.is_none_or(|k| e.kind == k))
            .copied()
            .collect();
        let labels = self.shown.iter().map(|e| e.what.into()).collect();
        self.list = RovingList::new(labels, false, cx);
        self.not_me = self.shown.iter().map(|_| stop(cx)).collect();
    }

    fn filter_label(&self) -> &'static str {
        self.filter.map_or("All activity", EventKind::plural)
    }

    fn open_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.filter;
        let at = self.picker.at.get();
        let items =
            std::iter::once(MenuItem::new("all", "All activity").checked(current.is_none()))
                .chain(
                    EventKind::ALL
                        .iter()
                        .map(|k| MenuItem::new(k.id(), k.plural()).checked(current == Some(*k))),
                )
                .collect();
        common::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Show",
            items,
            at,
            window,
            cx,
            |v, id, _, cx| {
                let kind = EventKind::ALL.into_iter().find(|k| k.id() == id);
                v.set_filter(kind, cx);
            },
        );
    }

    /// Advice for an entry you don't recognise.
    pub fn not_me(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.shown.get(ix).copied() else {
            return;
        };
        self.dialog.open(
            Kind::Dialog,
            |v: &mut Self| &mut v.dialog,
            move |window, cx| {
                let d = Dialog::new("Wasn't you? Secure your account", Shape::Centre, cx)
                    .body(format!(
                        "\u{201c}{}\u{201d} on {} in {}, {}.",
                        e.what, e.device, e.place, e.when
                    ))
                    .body("1. Change your PIN, from a device you trust.")
                    .body("2. In Sessions and devices, revoke any session you don't recognise.")
                    .body("3. Tell a workspace admin, so they can watch for anything odd.")
                    .action(
                        DialogAction::new("done", "Got it", ButtonStyle::Primary).initial(),
                        cx,
                    );
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
    }

    fn row(
        &self,
        ix: usize,
        e: &SecurityEvent,
        window: &Window,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme.colors;
        let handle = self.list.handle(ix);
        focus::name(&handle, format!("event:{}", e.what), cx);
        let active = ix == self.list.active();
        let button_focus = self.not_me[ix].clone().tab_stop(active);
        let warn = e.kind == EventKind::FailedPin;
        common::list_row(
            ("event", ix),
            &handle,
            label(e),
            handle.is_focused(window),
            theme,
        )
        .debug_selector(move || format!("event-{ix}"))
        .aria_position_in_set(ix + 1)
        .aria_size_of_set(self.shown.len())
        .on_click(cx.listener(move |v, _, w, cx| v.not_me(ix, w, cx)))
        .child(
            div()
                .flex_none()
                .size(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(c.bg_sunken)
                .child(icon::icon(
                    icon_for(e.kind),
                    if warn { c.warning } else { c.text_secondary },
                )),
        )
        .child(common::two_lines(
            e.what,
            format!("{} · {} · {}", e.when, e.device, e.place),
            theme,
        ))
        .child(
            button(
                ("not-me", ix),
                "This wasn't me",
                ButtonStyle::Ghost,
                &button_focus,
                theme,
            )
            .compact()
            .aria_label(format!("This wasn't me: {}, {}", e.what, e.when))
            .on_click(cx.listener(move |v, _, w, cx| {
                cx.stop_propagation();
                v.not_me(ix, w, cx);
            })),
        )
        .into_any_element()
    }
}

impl Render for SecuritySettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let shown = self.shown.clone();
        let rows: Vec<_> = shown
            .iter()
            .enumerate()
            .map(|(ix, e)| self.row(ix, e, window, &theme, cx))
            .collect();
        let list = focus::roving(
            common::list_box("security-events", "Security activity", &theme).children(rows),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |_, _, _, cx| cx.notify(),
            cx,
        );
        let filter = self.picker.render(
            "security-filter",
            "Show",
            self.filter_label(),
            self.menu.is_open(),
            &theme,
            cx,
            Self::open_filter,
        );
        screen::frame("settings.security", "security activity", cx)
            .h_auto()
            .child(
                common::body()
                    .gap(px(space::S4))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(space::S3))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(200.0))
                                    .type_style(&typography::SMALL)
                                    .text_color(c.text_secondary)
                                    .child(kizuna_ui_kit::a11y::text(
                                        "security-about",
                                        "The last 90 days. Times are in your time zone.",
                                    )),
                            )
                            .child(filter),
                    )
                    .child(if self.shown.is_empty() {
                        div()
                            .p(px(space::S4))
                            .rounded(px(radius::LG))
                            .type_style(&typography::BODY)
                            .text_color(c.text_secondary)
                            .child("Nothing of that kind lately.")
                            .into_any_element()
                    } else {
                        list.into_any_element()
                    }),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
