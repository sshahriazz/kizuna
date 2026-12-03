//! The workspace rail: workspaces (selected pill, unread dot, mention
//! badge), drag or ⌥⇧↑ / ⌥⇧↓ to reorder, **+** to add or join one, and your
//! avatar with your menu at the foot.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar;
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, tooltip};
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{ActiveTheme, FocusGlow, Theme, TypographyExt, typography};

use super::{MoveWorkspaceDown, MoveWorkspaceUp, RAIL, ShellEvent, ShellView, WorkspaceRow};

/// The rail's roving list, with `current` selected.
pub(super) fn list(
    workspaces: &[WorkspaceRow],
    current: &SharedString,
    cx: &mut Context<ShellView>,
) -> RovingList {
    let mut list = RovingList::new(
        workspaces.iter().map(|w| w.name.clone()).collect(),
        false,
        cx,
    );
    list.select(
        workspaces
            .iter()
            .position(|w| &w.id == current)
            .unwrap_or(0),
    );
    list
}

/// A workspace being dragged, and its picture under the pointer.
#[derive(Clone)]
pub(super) struct DraggedWorkspace {
    from: usize,
    initials: SharedString,
}

impl Render for DraggedWorkspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let c = theme.colors;
        div()
            .size(px(40.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::LG))
            .bg(c.accent_solid)
            .text_color(c.text_on_accent)
            .type_style(&typography::BODY_STRONG)
            .shadow(theme.shadow(kizuna_ui_kit::Elevation::Overlay))
            .child(self.initials.clone())
    }
}

/// A count in a pill, for something already named elsewhere (screen
/// readers hear the count in that name).
pub(super) fn badge(count: u32, theme: &Theme) -> gpui::Div {
    let c = theme.colors;
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(18.0))
        .h(px(18.0))
        .px(px(space::S1))
        .rounded_full()
        .bg(c.danger_solid)
        .text_color(c.text_on_danger)
        .type_style(&typography::MICRO)
        .child(if count > 99 {
            "99+".to_owned()
        } else {
            count.to_string()
        })
}

impl ShellView {
    pub(super) fn rail(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme.colors;
        let count = self.workspaces.len();
        let rows = self.workspaces.iter().enumerate().map(|(i, w)| {
            let selected = w.id == self.workspace;
            let handle = self.rail.handle(i);
            focus::name(&handle, format!("workspace:{}", w.name), cx);
            let id = w.id.clone();
            let pill = if selected {
                Some(24.0)
            } else if w.unread {
                Some(8.0)
            } else {
                None
            };
            div()
                .id(("workspace", i))
                .debug_selector(move || format!("workspace-{i}"))
                .relative()
                .flex()
                .justify_center()
                .w(px(layout::RAIL))
                // Selected: a tall pill on the left; unread: a short one.
                .children(pill.map(|h| {
                    div()
                        .absolute()
                        .left_0()
                        .top(px((40.0 - h) / 2.0))
                        .w(px(4.0))
                        .h(px(h))
                        .rounded_r(px(radius::SM))
                        .bg(if selected {
                            c.accent_solid
                        } else {
                            c.text_primary
                        })
                }))
                .on_drag(
                    DraggedWorkspace {
                        from: i,
                        initials: w.initials.clone(),
                    },
                    |dragged, _, _, cx| cx.new(|_| dragged.clone()),
                )
                .drag_over::<DraggedWorkspace>(move |style, _, _, _| {
                    style.border_t_2().border_color(c.accent_solid)
                })
                .on_drop(
                    cx.listener(move |view, dragged: &DraggedWorkspace, window, cx| {
                        view.move_workspace(dragged.from, i, window, cx);
                    }),
                )
                .child(
                    div()
                        .id(("workspace-button", i))
                        .track_focus(&handle)
                        .role(Role::ListBoxOption)
                        .aria_label(w.label())
                        .aria_selected(selected)
                        .aria_position_in_set(i + 1)
                        .aria_size_of_set(count)
                        .size(px(40.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(radius::LG))
                        .bg(if selected { c.accent_solid } else { c.bg_hover })
                        .text_color(if selected {
                            c.text_on_accent
                        } else {
                            c.text_primary
                        })
                        .type_style(&typography::BODY_STRONG)
                        .cursor_pointer()
                        .focus_glow_on(theme, if selected { c.accent_solid } else { c.bg_hover })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.workspace = id.clone();
                            cx.notify();
                        }))
                        .child(w.initials.clone()),
                )
                .when(w.mentions > 0, |d| {
                    d.child(
                        div()
                            .absolute()
                            .right(px(8.0))
                            .bottom(px(-4.0))
                            .child(badge(w.mentions, theme)),
                    )
                })
        });
        let list = div()
            .id("workspaces")
            .role(Role::ListBox)
            .aria_label("Workspaces")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space::S2))
            .children(rows);
        let list = focus::roving(
            list,
            Axis::Vertical,
            |v: &mut Self| &mut v.rail,
            |_, _, _, _| {},
            cx,
        );
        let add = tooltip(
            "tip-add-workspace",
            "Add a workspace",
            None,
            &self.add_workspace,
            icon_button(
                "add-workspace",
                Icon::Plus,
                "Add a workspace",
                &self.add_workspace,
                theme,
            )
            .size(px(40.0))
            .rounded(px(radius::LG))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ShellEvent::AddWorkspace))),
        );
        div()
            .id("rail")
            .debug_selector(|| "rail".into())
            .track_focus(self.regions.container(super::WORKSPACES))
            .role(Role::Navigation)
            .aria_label("Workspaces")
            .flex_none()
            .w(px(layout::RAIL))
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .py(px(space::S3))
            .bg(c.bg_sidebar)
            .border_r_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S2))
                    .child(
                        div()
                            .key_context(RAIL)
                            .on_action(cx.listener(|view, _: &MoveWorkspaceUp, window, cx| {
                                view.nudge_workspace(-1, window, cx);
                            }))
                            .on_action(cx.listener(|view, _: &MoveWorkspaceDown, window, cx| {
                                view.nudge_workspace(1, window, cx);
                            }))
                            .child(list),
                    )
                    .child(add),
            )
            .child(self.me(theme, cx))
    }

    /// Moves the focused workspace one place up (`-1`) or down (`1`).
    fn nudge_workspace(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        self.rail.sync(window);
        let from = self.rail.active();
        let Some(to) = from
            .checked_add_signed(by)
            .filter(|&t| t < self.workspaces.len())
        else {
            return;
        };
        self.move_workspace(from, to, window, cx);
    }

    /// Moves the workspace at `from` to `to`; focus follows it.
    pub(super) fn move_workspace(
        &mut self,
        from: usize,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if from == to || from >= self.workspaces.len() || to >= self.workspaces.len() {
            return;
        }
        let row = self.workspaces.remove(from);
        self.workspaces.insert(to, row);
        self.rail = list(&self.workspaces, &self.workspace, cx);
        self.rail.focus(to, window, cx);
        self.save_order(cx);
        cx.notify();
    }

    /// Your avatar: opens your menu.
    fn me(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let me = mock::person_by_id(mock::ME);
        let presence = kizuna_feature_people::presence_of(me, cx);
        focus::name(&self.me_button, "button:You", cx);
        div().flex().justify_center().child(
            div()
                .id("me")
                .track_focus(&self.me_button)
                .role(Role::Button)
                .aria_label(format!(
                    "You: {}",
                    avatar::Avatar::label(me.name, Some(presence))
                ))
                .aria_expanded(self.me_menu.is_open())
                .relative()
                .rounded_full()
                .cursor_pointer()
                .focus_glow(theme)
                .on_click(cx.listener(|view, _, window, cx| view.open_me_menu(window, cx)))
                .child(
                    avatar::avatar("me-avatar", me.id, me.name, 36.0)
                        .presence(presence)
                        .on_surface(theme.colors.bg_sidebar)
                        .decorative(),
                )
                .child(self.me_at.track()),
        )
    }

    /// Your menu: status, profile, settings… and signing out.
    pub fn open_me_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.me_at.get();
        let menu = self.me_menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.me_menu,
            move |window, cx| {
                let mut items = kizuna_feature_people::presence_items(cx);
                items.push(
                    MenuItem::new("settings", "Settings…")
                        .keys(kizuna_ui_kit::shortcuts::display(cx, "shell.settings"))
                        .group("You"),
                );
                items.push(
                    MenuItem::new("console", "System Console…")
                        .detail("Operators")
                        .group("You"),
                );
                items.extend(crate::dev::menu_items(cx));
                items.push(MenuItem::new("sign-out", "Sign out").group("Account"));
                ContextMenu::below("Your account", items, trigger, window, cx)
            },
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |view, _, event: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = event;
            view.me_menu.close(window, cx);
            view.me_menu_pick(id, window, cx);
        });
        self.me_menu.keep(picked);
    }
}
