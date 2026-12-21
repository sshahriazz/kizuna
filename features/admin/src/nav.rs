//! Workspace settings' side navigation (docs/04 §9.4 *Side navigation (settings)*; the
//! sample's): a column on `bg-sidebar`, a `line-divider` edge in `border-subtle` on its right,
//! padded `space-sidebar-inset`; Back (`chevron-left`, Esc) first, the workspace's name, then
//! the pages' nav rows under their group labels, the open page's row selected. Pages not built
//! yet are rows too, with "Coming soon" on their pages. Back and the name stay; the pages
//! scroll under them in a short window. It narrows with the window (the kit's [`side_nav`]):
//! `layout-sidebar` wide, `layout-sidebar-min` in a medium window, its icons alone in a compact
//! one (each name in its row's tooltip).
//!
//! **Keys.** Back is a Tab stop; the pages are one more (↑ ↓ Home End and type-ahead between
//! them, Enter or Space opens one). It tracks the sidebar's region, so F6 lands here.

use gpui::{Context, EventEmitter, FocusHandle, Render, SharedString, Window};
use kizuna_client_view::admin::{GROUPS, Page, words};
use kizuna_session::rendered;
use kizuna_ui_kit::focus::{Axis, RovingList, keyed_keys};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::side_nav;
use kizuna_ui_kit::list_item::nav_item;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::shortcuts::key_cap;
use kizuna_ui_kit::text::{caption, strong};

use crate::names::NAV_VIEW;

/// What the navigation asks of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavEvent {
    Back,
    Show(Page),
}

/// The side navigation.
pub(crate) struct AdminNav {
    container: FocusHandle,
    back: FocusHandle,
    rows: gpui::Entity<RovingList>,
    page: Page,
    /// "Kizuna Core settings".
    title: SharedString,
}

impl EventEmitter<NavEvent> for AdminNav {}

/// A page's icon (docs/04 §9.4: `settings`, `shield`, `lock`, `users`, `mail`, `ban`,
/// `history`, `clock`, `download`, `plug`, `robot`; Rules screening and Legal holds aren't named
/// there and keep theirs).
pub(crate) const fn icon(page: Page) -> Icon {
    match page {
        Page::Overview => Icon::Settings,
        Page::Roles => Icon::Shield,
        Page::ChannelAccess => Icon::Lock,
        Page::Members => Icon::Users,
        Page::Invites => Icon::Mail,
        Page::Moderation => Icon::Ban,
        Page::Screening => Icon::CircleCheck,
        Page::AuditLog => Icon::History,
        Page::Retention => Icon::Clock,
        Page::LegalHolds => Icon::Hourglass,
        Page::Ediscovery => Icon::Download,
        Page::Integrations => Icon::Plug,
        Page::Agents => Icon::Robot,
    }
}

/// "Kizuna Core settings".
fn titled(name: &str) -> SharedString {
    format!("{name} {}", words::SETTINGS_TITLE).into()
}

impl AdminNav {
    pub(crate) fn new(
        container: FocusHandle,
        page: Page,
        name: String,
        cx: &mut Context<Self>,
    ) -> Self {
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
            title: titled(&name),
        }
    }

    /// The page open now: its row is selected, and the list's stop.
    pub(crate) fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.rows.update(cx, |rows, _| rows.select(page.index()));
        cx.notify();
    }

    /// The workspace was renamed.
    pub(crate) fn set_title(&mut self, name: String, cx: &mut Context<Self>) {
        let title = titled(&name);
        if title != self.title {
            self.title = title;
            cx.notify();
        }
    }

    /// Focus on the open page's row.
    pub(crate) fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.page.index();
        self.rows
            .update(cx, |rows, cx| rows.focus(index, window, cx));
    }
}

impl Render for AdminNav {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(NAV_VIEW, cx);
        self.rows.update(cx, |rows, _| rows.sync(window));
        let theme = cx.theme().clone();
        let (s, c) = (&theme.space, &theme.colors);
        let nav = side_nav(window, cx);
        let mut back = nav_item("admin-back", words::BACK)
            .icon(Icon::ChevronLeft)
            .icon_only(nav.icons_only)
            .focusable(&self.back)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(NavEvent::Back)));
        if !nav.icons_only {
            back = back.end(key_cap("Esc"));
        }
        let title = (!nav.icons_only).then(|| {
            div()
                .pt(s.s3)
                .px(s.row_x)
                .child(strong(self.title.clone()).readable("admin-nav-title"))
        });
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
                    nav_item(("admin-nav", page.index()), page.title())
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
                .id("admin-nav-pages")
                .debug_selector(|| "admin-nav-pages".into())
                .role(Role::List)
                .aria_label(SharedString::new_static(words::NAV_LABEL))
                .child(list),
            Axis::Vertical,
            &self.rows,
        );
        div()
            .id("admin-nav")
            .debug_selector(|| "admin-nav".into())
            .track_focus(&self.container)
            .role(Role::Navigation)
            .aria_label(self.title.clone())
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
            .children(title)
            // The pages scroll under Back and the name in a short window.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(scroll_area("admin-nav-scroll").child(list)),
            )
    }
}
