//! Members (§6.3 "Settings: workspace"): everyone in the workspace (1,284
//! people, drawn only where they show), each with their roles; a search
//! looks through them all. For the chosen member: their roles (a menu of
//! checked roles), Time out (how long), Kick and Ban (a reason, and how
//! much of their history to delete); each asks first. Their row then says
//! so: "Timed out until 12:20", "Banned". Kicked people leave the list.
//!
//! Keys: the search field (↓ goes to the list), the list (one tab stop:
//! ↑ ↓, Page Up / Page Down, Home / End; Enter goes to the actions), then
//! Roles, Time out, Kick and Ban.

use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollStrategy,
    StatefulInteractiveElement, Styled, Subscription, UniformListScrollHandle, Window, div,
    prelude::*, px, uniform_list,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, ROVING};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp,
    SelectPrev, TextEditor, TextEditorEvent, Theme, TypographyExt, typography,
};

use crate::model::{Admin, DELETE_MESSAGES, Standing, TIMEOUTS, thousands};
use crate::ui::{self, ActionForm, Ask, Picker, Tone};

/// Every row is this tall, so only those on screen are laid out.
const ROW: f32 = 52.0;
/// Rows a Page Up / Page Down moves.
const PAGE_ROWS: usize = 8;

const DURATIONS: [&str; 5] = [
    TIMEOUTS[0].0,
    TIMEOUTS[1].0,
    TIMEOUTS[2].0,
    TIMEOUTS[3].0,
    TIMEOUTS[4].0,
];

pub struct Members {
    admin: Entity<Admin>,
    everyone: Vec<&'static mock::Person>,
    search: Entity<TextEditor>,
    /// Shown: matching the search, not kicked.
    shown: Vec<&'static mock::Person>,
    active: usize,
    list: FocusHandle,
    scroll: UniformListScrollHandle,
    roles: Picker,
    time_out: FocusHandle,
    kick: FocusHandle,
    ban: FocusHandle,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Members {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle().clone()
    }
}

impl Members {
    pub fn new(admin: Entity<Admin>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextEditor::single_line("Find a member", cx)
                .placeholder("Find by name or username")
                .pass_arrows()
        });
        let changed = cx.subscribe_in(
            &search,
            window,
            |v, _, e: &TextEditorEvent, w, cx| match e {
                TextEditorEvent::Changed => v.filter(cx),
                TextEditorEvent::Submit => {
                    if !v.shown.is_empty() {
                        w.focus(&v.list, cx);
                    }
                }
            },
        );
        let observed = cx.observe(&admin, |v, _, cx| v.filter(cx));
        let list = cx.focus_handle().tab_stop(true);
        focus::name(&list, "list:Members", cx);
        let mut view = Self {
            admin,
            everyone: mock::channel_members("general"),
            search,
            shown: Vec::new(),
            active: 0,
            list,
            scroll: UniformListScrollHandle::new(),
            roles: Picker::new(cx),
            time_out: cx.focus_handle().tab_stop(true),
            kick: cx.focus_handle().tab_stop(true),
            ban: cx.focus_handle().tab_stop(true),
            menu: Slot::default(),
            dialog: Slot::default(),
            _subscriptions: vec![changed, observed],
        };
        view.filter(cx);
        view
    }

    /// Everyone in the workspace (not kicked).
    #[must_use]
    pub fn total(&self, cx: &App) -> usize {
        let admin = self.admin.read(cx);
        self.everyone
            .iter()
            .filter(|p| admin.standing(p.id) != Standing::Removed)
            .count()
    }

    /// The people shown, in order.
    #[must_use]
    pub fn shown(&self) -> Vec<&'static str> {
        self.shown.iter().map(|p| p.id).collect()
    }

    /// The chosen member.
    #[must_use]
    pub fn active(&self) -> Option<&'static mock::Person> {
        self.shown.get(self.active).copied()
    }

    /// What the chosen member's row says about them ("Banned", "Timed out
    /// until 12:20"), if anything.
    #[must_use]
    pub fn note(&self, person: &str, cx: &App) -> Option<String> {
        match self.admin.read(cx).standing(person) {
            Standing::Active | Standing::Removed => None,
            Standing::TimedOut(until) => Some(format!("Timed out until {until}")),
            Standing::Banned => Some("Banned".into()),
        }
    }

    #[must_use]
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_open()
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let keep = self.active().map(|p| p.id);
        let query = self
            .search
            .read(cx)
            .editor()
            .plain_text()
            .trim()
            .to_lowercase();
        let admin = self.admin.read(cx);
        self.shown = self
            .everyone
            .iter()
            .copied()
            .filter(|p| admin.standing(p.id) != Standing::Removed)
            .filter(|p| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.username.contains(&query)
            })
            .collect();
        self.active = keep
            .and_then(|id| self.shown.iter().position(|p| p.id == id))
            .unwrap_or(0)
            .min(self.shown.len().saturating_sub(1));
        cx.notify();
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        if self.shown.is_empty() {
            return;
        }
        self.active = to.min(self.shown.len() - 1);
        self.scroll
            .scroll_to_item(self.active, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let to = self.active.saturating_add_signed(by);
        self.go(to, cx);
    }

    /// Whether the chosen member can be acted on (not you, not the owner).
    fn actionable(&self) -> bool {
        self.active()
            .is_some_and(|p| p.id != mock::ME && p.role != "Owner")
    }

    fn open_roles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(person) = self.active() else {
            return;
        };
        let admin = self.admin.read(cx);
        let theirs = admin.roles_of(person);
        let items = admin
            .roles
            .iter()
            .map(|r| {
                MenuItem::new(r.id.clone(), r.name.clone())
                    .checked(theirs.contains(&r.id))
                    .disabled(r.is_owner())
            })
            .collect();
        let at = self.roles.at.get();
        ui::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            format!("Roles of {}", person.name),
            items,
            at,
            window,
            cx,
            move |v, id, _, cx| {
                v.admin.update(cx, |a, cx| {
                    a.toggle_role(person, id);
                    cx.notify();
                });
            },
        );
    }

    /// Time out (or, if they are timed out, end it).
    pub fn time_out_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(person) = self.active().filter(|_| self.actionable()) else {
            return;
        };
        match self.admin.read(cx).standing(person.id) {
            Standing::TimedOut(_) => {
                self.admin.update(cx, |a, cx| {
                    a.end_time_out(person);
                    cx.notify();
                });
                return;
            }
            Standing::Banned | Standing::Removed => return,
            Standing::Active => {}
        }
        let options: &'static [&'static str] = &DURATIONS;
        let form = cx.new(|cx| ActionForm::new(vec![("Duration", options, 2)], true, cx));
        let read = form.clone();
        let ask = Ask::new(
            format!("Time out {}?", person.name),
            "They can read but can't send messages, react or join calls until it ends.",
            "Time out",
        )
        .content(form);
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, _, cx| {
                let (ix, reason) = read.read_with(cx, |f, cx| (f.chosen(0), f.reason(cx)));
                let minutes = TIMEOUTS[ix.min(TIMEOUTS.len() - 1)].1;
                v.admin.update(cx, |a, cx| {
                    a.time_out(person, minutes, &reason);
                    cx.notify();
                });
            },
        );
    }

    /// Asks, then kicks the chosen member.
    pub fn kick_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(person) = self.active().filter(|_| self.actionable()) else {
            return;
        };
        let form = cx.new(|cx| ActionForm::new(Vec::new(), true, cx));
        let read = form.clone();
        let ask = Ask::new(
            format!("Kick {}?", person.name),
            "They leave the workspace. They can come back with a new invite.",
            "Kick",
        )
        .content(form);
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, window, cx| {
                let reason = read.read_with(cx, |f, cx| f.reason(cx));
                v.admin.update(cx, |a, cx| {
                    a.kick(person, &reason);
                    cx.notify();
                });
                window.focus(&v.list, cx);
            },
        );
    }

    /// Asks, then bans the chosen member (if they are banned: asks, then
    /// lifts it).
    pub fn ban_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(person) = self.active().filter(|_| self.actionable()) else {
            return;
        };
        if self.admin.read(cx).standing(person.id) == Standing::Banned {
            let ask = Ask::new(
                format!("Unban {}?", person.name),
                "They can join again with an invite.",
                "Unban",
            );
            ui::confirm(
                self,
                |v: &mut Self| &mut v.dialog,
                ask,
                window,
                cx,
                move |v, _, cx| {
                    v.admin.update(cx, |a, cx| {
                        if let Some(ix) = a.bans.iter().position(|b| b.person == Some(person.id)) {
                            a.unban(ix);
                        }
                        cx.notify();
                    });
                },
            );
            return;
        }
        let options: &'static [&'static str] = &DELETE_MESSAGES;
        let form = cx
            .new(|cx| ActionForm::new(vec![("Delete their messages from", options, 1)], true, cx));
        let read = form.clone();
        let ask = Ask::new(
            format!("Ban {}?", person.name),
            "They're removed from the workspace and can't come back, even with an invite, until they're unbanned.",
            "Ban",
        )
        .content(form);
        ui::confirm(
            self,
            |v: &mut Self| &mut v.dialog,
            ask,
            window,
            cx,
            move |v, _, cx| {
                let (ix, reason) = read.read_with(cx, |f, cx| (f.chosen(0), f.reason(cx)));
                let delete = DELETE_MESSAGES[ix.min(DELETE_MESSAGES.len() - 1)];
                v.admin.update(cx, |a, cx| {
                    a.ban(person, &reason, delete);
                    cx.notify();
                });
            },
        );
    }

    fn row(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme.colors;
        let p = self.shown[ix];
        let active = ix == self.active;
        let admin = self.admin.read(cx);
        let roles: Vec<_> = admin
            .roles_of(p)
            .iter()
            .filter_map(|id| admin.role(id))
            .map(|r| (r.name.clone(), r.colour.color(theme)))
            .collect();
        let note = self.note(p.id, cx);
        let tone = if note.as_deref() == Some("Banned") {
            Tone::Danger
        } else {
            Tone::Warning
        };
        let mut label = format!(
            "{}, @{}, {}",
            p.name,
            p.username,
            roles
                .iter()
                .map(|(n, _)| n.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
        if let Some(n) = &note {
            label.push_str(&format!(", {n}"));
        }
        let id = p.id;
        div()
            .id(("admin-member", ix))
            .debug_selector(move || format!("admin-member-{id}"))
            .role(Role::ListBoxOption)
            .aria_label(label)
            .aria_selected(active)
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.shown.len())
            .when(active, |d| d.aria_active_descendant().bg(c.bg_selected))
            .h(px(ROW))
            .w_full()
            .flex()
            .items_center()
            .gap(px(space::S3))
            .px(px(space::S3))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                if let ClickEvent::Mouse(_) = e {
                    v.go(ix, cx);
                    w.focus(&v.list, cx);
                }
            }))
            .child(avatar(("admin-member-avatar", ix), p.id, p.name, 32.0).decorative())
            .child(
                div()
                    .w(px(200.0))
                    .flex_none()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .type_style(&typography::BODY)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text_primary)
                            .child(p.name),
                    )
                    .child(ui::muted(format!("@{}", p.username), theme).truncate()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .gap(px(space::S1))
                    .overflow_hidden()
                    .children(
                        roles
                            .into_iter()
                            .map(|(n, col)| ui::chip(n, Some(col), theme)),
                    ),
            )
            .children(note.map(|n| ui::status(n, tone, theme)))
            .into_any_element()
    }
}

impl Render for Members {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let count = self.shown.len();
        let rows = uniform_list(
            "admin-members",
            count,
            cx.processor(
                move |view: &mut Self, range: std::ops::Range<usize>, _, cx| {
                    let theme = cx.theme().clone();
                    range.map(|ix| view.row(ix, &theme, cx)).collect::<Vec<_>>()
                },
            ),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let total = thousands(self.total(cx));
        let active = self.active();
        let actionable = self.actionable();
        let standing = active.map(|p| self.admin.read(cx).standing(p.id));
        let timed_out = matches!(standing, Some(Standing::TimedOut(_)));
        let banned = standing == Some(Standing::Banned);
        let open = self.menu.is_open();
        let who = active.map_or_else(String::new, |p| p.name.to_owned());
        let actions = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .px(px(space::S8))
            .py(px(space::S3))
            .border_t_1()
            .border_color(c.border_subtle)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .type_style(&typography::BODY_STRONG)
                    .child(who),
            )
            .child(self.roles.render(
                "member-roles",
                "Roles",
                "Roles",
                open,
                &theme,
                cx.listener(|v, _, w, cx| v.open_roles(w, cx)),
            ))
            .child(
                button(
                    "member-time-out",
                    if timed_out {
                        "Remove time-out"
                    } else {
                        "Time out"
                    },
                    ButtonStyle::Secondary,
                    &self.time_out,
                    &theme,
                )
                .disabled(!actionable || banned)
                .on_click(cx.listener(|v, _, w, cx| v.time_out_active(w, cx))),
            )
            .child(
                button(
                    "member-kick",
                    "Kick",
                    ButtonStyle::Secondary,
                    &self.kick,
                    &theme,
                )
                .disabled(!actionable || banned)
                .on_click(cx.listener(|v, _, w, cx| v.kick_active(w, cx))),
            )
            .child(
                button(
                    "member-ban",
                    if banned { "Unban" } else { "Ban" },
                    ButtonStyle::Danger,
                    &self.ban,
                    &theme,
                )
                .disabled(!actionable)
                .on_click(cx.listener(|v, _, w, cx| v.ban_active(w, cx))),
            );
        let list = div()
            .id("admin-member-list")
            .track_focus(&self.list)
            .key_context(ROVING)
            .role(Role::ListBox)
            .aria_label(format!("Members, {total}"))
            .size_full()
            .px(px(space::S2))
            .rounded(px(radius::LG))
            .focus_glow_on(&theme, c.bg_app)
            .on_action(cx.listener(|v, _: &SelectNext, _, cx| v.step(1, cx)))
            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| v.step(-1, cx)))
            .on_action(cx.listener(|v, _: &SelectPageDown, _, cx| {
                v.step(PAGE_ROWS as isize, cx);
            }))
            .on_action(cx.listener(|v, _: &SelectPageUp, _, cx| {
                v.step(-(PAGE_ROWS as isize), cx);
            }))
            .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.go(0, cx)))
            .on_action(cx.listener(|v, _: &SelectLast, _, cx| v.go(usize::MAX, cx)))
            .on_click(cx.listener(|v, e: &ClickEvent, w, cx| {
                if let ClickEvent::Keyboard(_) = e {
                    w.focus(&v.roles.focus, cx);
                }
            }))
            .child(rows);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(space::S8))
                    .pt(px(space::S6))
                    .pb(px(space::S3))
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .child(ui::title(
                        "members",
                        format!("Members · {total}"),
                        "Everyone in the workspace and their roles. Choose someone to change their roles, time them out, kick or ban them.",
                        &theme,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .on_action(cx.listener(|v, _: &MoveDown, w, cx| {
                                if !v.shown.is_empty() {
                                    w.focus(&v.list, cx);
                                }
                            }))
                            .on_action(cx.listener(|_, _: &MoveUp, _, _| {}))
                            .child(icon::icon(Icon::Search, c.text_muted))
                            .child(div().flex_1().child(self.search.clone())),
                    ),
            )
            .child(
                screen::frame("admin.members", "members", cx)
                    .flex_1()
                    .min_h_0()
                    .empty(Icon::Users, "Nobody by that name", "Try a username, or part of a name.")
                    .denied("Managing members needs the Kick, Ban or Time out members permission. Ask a workspace admin.")
                    .when(count == 0, |f| f.state(screen::ScreenState::Empty))
                    .child(div().flex_1().min_h_0().px(px(space::S6)).child(list)),
            )
            .child(actions)
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
