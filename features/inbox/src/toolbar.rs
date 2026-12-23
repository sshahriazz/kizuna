//! The Inbox's toolbar (docs/04 §9.11): the filter chips, the unread line, "Preview a
//! notification", "Mark all read" and the notification settings. Where they don't fit on one
//! row the actions go under the chips, and in a compact window they are their icons alone
//! (named the same): nothing is ever cut off at the edge.

use gpui::{
    Context, InteractiveElement as _, IntoElement as _, ParentElement as _, Role, SharedString,
    Styled as _, Window, div,
};
use kizuna_client_view::inbox::{InboxModel, words};
use kizuna_ui_kit::button::{ButtonStyle, Popup, button, icon_button};
use kizuna_ui_kit::chip::filter_chip;
use kizuna_ui_kit::focus::{Axis, keyed_keys};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::SizeClass;
use kizuna_ui_kit::text::caption;

use crate::screen::{InboxEvent, InboxScreen};
use crate::{rows, settings};

impl InboxScreen {
    /// The toolbar for `model`.
    pub(crate) fn toolbar(
        &self,
        model: &InboxModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (gap, side, top) = (theme.space.s2, theme.space.s4, theme.space.s2);
        let between = theme.space.s3;
        let compact = SizeClass::from_width(window.viewport_size().width, &theme.layout)
            == SizeClass::Compact;
        let unread = div()
            .flex_auto()
            .min_w_0()
            .child(caption(model.unread_label.clone()).truncate());
        // Beside the chips where both fit, else on a row of their own; wrapping there too.
        let actions = div()
            .flex_auto()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(gap)
            .child(unread)
            .child(self.preview_button(compact, cx))
            .child(self.mark_all_button(compact, model, cx))
            .child(self.settings_button(cx));
        div()
            .debug_selector(|| "inbox-toolbar".into())
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(between)
            .gap_y(gap)
            .px(side)
            .py(top)
            .child(self.filters(model, window, cx))
            .child(actions)
            .into_any_element()
    }

    /// The filter chips: one Tab stop, ← → between them.
    fn filters(
        &self,
        model: &InboxModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let roving = self.chips.clone();
        roving.update(cx, |chips, _| chips.sync(window));
        let screen = cx.weak_entity();
        let chips = model.filters.iter().enumerate().map(|(i, f)| {
            let kind = f.kind;
            let screen = screen.clone();
            let chip = filter_chip(("inbox-filter", i), f.label.clone())
                .toggle_state(f.chosen)
                .focusable(&roving.read(cx).handle(i))
                .on_toggle(move |_, _, cx| {
                    let _ = screen.update(cx, |s, cx| s.choose(kind, cx));
                });
            match rows::glyph(kind) {
                Some(icon) => chip.icon(icon).into_any_element(),
                None => chip.into_any_element(),
            }
        });
        let group = div()
            .id("inbox-filters")
            .role(Role::Group)
            .aria_label(SharedString::from(words::SHOW))
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(cx.theme().space.s2)
            .children(chips);
        keyed_keys(group, Axis::Horizontal, &roving).into_any_element()
    }

    /// "Preview a notification": a sample, in the window.
    fn preview_button(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let show = cx.listener(|_, _, _, cx| cx.emit(InboxEvent::Preview));
        if compact {
            return icon_button("inbox-preview", Icon::Bell, words::PREVIEW)
                .focusable(&self.preview)
                .on_click(show)
                .into_any_element();
        }
        button("inbox-preview", words::PREVIEW)
            .variant(ButtonStyle::Ghost)
            .icon(Icon::Bell)
            .focusable(&self.preview)
            .on_click(show)
            .into_any_element()
    }

    /// "Mark all read". It marks every notification read, whichever filter shows: so it waits
    /// on all.
    fn mark_all_button(
        &self,
        compact: bool,
        model: &InboxModel,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let read = model.filters.iter().all(|f| f.unread == 0);
        let mark = cx.listener(|s: &mut Self, _, window, cx| s.mark_all_read(window, cx));
        if compact {
            return icon_button("inbox-mark-all", Icon::Check, words::MARK_ALL_READ)
                .disabled(read)
                .focusable(&self.mark_all)
                .on_click(mark)
                .into_any_element();
        }
        button("inbox-mark-all", words::MARK_ALL_READ)
            .variant(ButtonStyle::Ghost)
            .icon(Icon::Check)
            .disabled(read)
            .focusable(&self.mark_all)
            .on_click(mark)
            .into_any_element()
    }

    /// The notification settings, in a dialog.
    fn settings_button(&self, cx: &mut Context<Self>) -> AnyElement {
        icon_button(
            "inbox-settings",
            Icon::Settings,
            words::NOTIFICATION_SETTINGS,
        )
        .popup(Popup::Dialog)
        .expanded(self.dialog.is_open())
        .focusable(&self.settings)
        .on_click(cx.listener(|s, _, window, cx| {
            settings::open(s, |s: &mut Self| &mut s.dialog, window, cx);
        }))
        .into_any_element()
    }
}
