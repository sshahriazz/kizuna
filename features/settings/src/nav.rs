//! Settings' side navigation (docs/04 §9.4 *Side navigation (settings)*): a column on
//! `bg-sidebar`, a `line-divider` edge in `border-subtle` on its right, padded
//! `space-sidebar-inset`; Back (`chevron-left`, Esc) first, then the pages' nav rows under
//! their group labels, the open page's row selected. Back stays; the pages scroll under it in
//! a short window. It narrows with the window (the kit's [`side_nav`]): `layout-sidebar` wide,
//! `layout-sidebar-min` in a medium window, its icons alone in a compact one (each name in its
//! row's tooltip).
//!
//! **Keys.** Back is a Tab stop; the pages are one more (↑ ↓ Home End and type-ahead between
//! them, Enter or Space opens one). It tracks the sidebar's region, so F6 lands here.

use gpui::{Context, EventEmitter, FocusHandle, Render, SharedString, Window};
use kizuna_client_view::settings::{GROUPS, Page, words};
use kizuna_session::rendered;
use kizuna_ui_kit::focus::{Axis, RovingList, keyed_keys};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::side_nav;
use kizuna_ui_kit::list_item::nav_item;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::shortcuts::key_cap;
use kizuna_ui_kit::text::caption;

use crate::names::NAV_VIEW;

/// What the navigation asks of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavEvent {
    Back,
    Show(Page),
}

/// The side navigation.
pub(crate) struct SettingsNav {
    container: FocusHandle,
    back: FocusHandle,
    rows: gpui::Entity<RovingList>,
    page: Page,
}

impl EventEmitter<NavEvent> for SettingsNav {}

/// A page's icon (docs/04 §9.4: `user`, `device-desktop`, `bell`, `sun`, `accessible`,
/// `keyboard`, `shield`).
pub(crate) const fn icon(page: Page) -> Icon {
    match page {
        Page::Profile => Icon::User,
        Page::Sessions => Icon::DeviceDesktop,
        Page::Security => Icon::Shield,
        Page::Privacy => Icon::Lock,
        Page::Notifications => Icon::Bell,
        Page::Appearance => Icon::Sun,
        Page::Accessibility => Icon::Accessible,
        Page::Keybindings => Icon::Keyboard,
        Page::About => Icon::InfoCircle,
    }
}

impl SettingsNav {
    pub(crate) fn new(container: FocusHandle, page: Page, cx: &mut Context<Self>) -> Self {
        let labels: Vec<SharedString> = Page::ALL.iter().map(|p| p.title().into()).collect();
        let rows = cx.new(|cx| {
            let mut rows = RovingList::new(labels, false, cx);
            rows.select(page.index());
            rows
        });
        Self {
            container,
            back: cx.focus_handle().tab_stop(true),
            rows,
            page,
        }
    }

    /// The page open now: its row is selected, and the list's stop.
    pub(crate) fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.rows.update(cx, |rows, _| rows.select(page.index()));
        cx.notify();
    }

    /// Focus on the open page's row.
    pub(crate) fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.page.index();
        self.rows
            .update(cx, |rows, cx| rows.focus(index, window, cx));
    }
}

impl Render for SettingsNav {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(NAV_VIEW, cx);
        self.rows.update(cx, |rows, _| rows.sync(window));
        let theme = cx.theme().clone();
        let (s, c) = (&theme.space, &theme.colors);
        let nav = side_nav(window, cx);
        let mut back = nav_item("settings-back", words::BACK)
            .icon(Icon::ChevronLeft)
            .icon_only(nav.icons_only)
            .focusable(&self.back)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(NavEvent::Back)));
        if !nav.icons_only {
            back = back.end(key_cap("Esc"));
        }
        let mut list = div().flex().flex_col().gap(theme.space.row_gap);
        for (group, pages) in GROUPS {
            if nav.icons_only {
                list = list.child(div().pt(s.s4));
            } else {
                list = list.child(
                    div()
                        .pt(s.s4)
                        .pb(s.s1)
                        .px(s.row_x)
                        .child(caption(group).readable(group)),
                );
            }
            for &page in pages {
                let handle = self.rows.read(cx).handle(page.index());
                list = list.child(
                    nav_item(("settings-nav", page.index()), page.title())
                        .icon(icon(page))
                        .icon_only(nav.icons_only)
                        .selected(page == self.page)
                        .focusable(&handle)
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(NavEvent::Show(page)))),
                );
            }
        }
        let list = keyed_keys(
            div()
                .id("settings-nav-pages")
                .role(Role::List)
                .aria_label(SharedString::new_static(words::SETTINGS))
                .child(list),
            Axis::Vertical,
            &self.rows,
        );
        div()
            .id("settings-nav")
            .track_focus(&self.container)
            .role(Role::Navigation)
            .aria_label(SharedString::new_static(words::SETTINGS))
            .flex_none()
            .w(nav.width)
            .h_full()
            .bg(c.bg_sidebar)
            .border_r(theme.line.divider)
            .border_color(c.border_subtle)
            .p(s.sidebar_inset)
            .flex()
            .flex_col()
            .child(back)
            // The pages scroll under Back in a short window.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(scroll_area("settings-nav-scroll").child(list)),
            )
    }
}
