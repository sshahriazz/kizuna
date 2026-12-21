//! Drawing the members page (the sample's `admin.members`): the title ("Members · 1,284") and
//! its intro, the search; the list filling the rest of the page's height in a panel that
//! scrolls (a skeleton only while the first page comes, so its height never jumps), each row
//! the member's avatar, name and @username, their roles as tags, and "Owner", "You" or
//! "Timed out until 15:00"; then the action bar pinned at the foot.

use gpui::{ClickEvent, Context, FocusHandle, Render, Window};
use kizuna_client_view::admin::members::{Chosen, MemberRow, MembersModel};
use kizuna_client_view::admin::{Loading, May, Page, words as w};
use kizuna_session::rendered;
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, avatar};
use kizuna_ui_kit::badge::{status, tag};
use kizuna_ui_kit::button::{Button, ButtonStyle, Popup, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::focus::{ROVING, Step};
use kizuna_ui_kit::form::FormField;
use kizuna_ui_kit::heading::page_title;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::layout::page_body;
use kizuna_ui_kit::list_item::{ListItem, RowRole, list_item};
use kizuna_ui_kit::menu::{self, Menu, MenuEntry, item};
use kizuna_ui_kit::overlay::Kind;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::status::{SkeletonShape, empty_state, inline_error, screen_error, skeleton};
use kizuna_ui_kit::text_editor::MoveDown;
use kizuna_ui_kit::theme::Tone;
use kizuna_ui_kit::toolbar::action_bar;
use kizuna_ui_kit::{
    SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev,
};

use super::members::{ACTIONS, MembersPage};
use super::members_ask::Sanction;
use super::members_keys::Move;
use crate::names::MEMBERS_VIEW;

/// Adds why `may` says no to `b`.
fn with_why(b: Button, may: &May) -> Button {
    match may.why {
        Some(why) if !may.yes => b.reason(why).disabled(true),
        _ => b,
    }
}

/// A member's row (a line row, docs/04 §9.4): avatar at `size-avatar-row`, name, @username,
/// then their roles as tags with their colour dots and what marks them (the row's name says
/// all of it, so the marks are decorative).
fn member_row(i: usize, row: &MemberRow, selected: bool, focus: &FocusHandle) -> ListItem {
    let who = Person::new(&row.person.to_string(), row.name.clone());
    let picture = avatar(("member-avatar", i), &who)
        .avatar_size(AvatarSize::Row)
        .on(Ground::Raised)
        .in_row()
        .decorative();
    let mut marks: Vec<AnyElement> = row
        .roles
        .iter()
        .enumerate()
        .map(|(r, role)| {
            tag(("member-role-tag", i * 64 + r), role.name.clone())
                .role(role.colour)
                .decorative()
                .into_any_element()
        })
        .collect();
    if row.owner {
        marks.push(
            tag(("member-owner", i), w::OWNER_TAG)
                .decorative()
                .into_any_element(),
        );
    }
    if row.you {
        marks.push(
            tag(("member-you", i), w::YOU_TAG)
                .decorative()
                .into_any_element(),
        );
    }
    if !row.timeout_line.is_empty() {
        let line = row.timeout_line.clone();
        marks.push(
            status(("member-timed-out", i), Tone::Warning, line)
                .decorative()
                .into_any_element(),
        );
    }
    list_item(("member-row", i), row.name.clone())
        .role(RowRole::Item)
        .leading(picture)
        .detail(format!("@{}", row.username))
        .end(
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .items_center()
                .children(marks),
        )
        .selected(selected)
        .accessible_name(row.a11y_label.clone())
        .focusable(focus)
}

impl MembersPage {
    /// The list: a skeleton while the first page comes, then the rows (one Tab stop, ↑ ↓
    /// between them), Load more at their end, in a panel filling the page's height.
    fn list(
        &mut self,
        model: &MembersModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let labels: Vec<SharedString> = model
            .rows
            .iter()
            .map(|r| r.a11y_label.clone().into())
            .collect();
        let focused = self.rows.update(cx, |rows, cx| {
            if rows.labels() != labels.as_slice() {
                rows.set_labels(labels, cx);
            }
            rows.select(model.selected.unwrap_or(0));
            rows.sync(window);
            rows.focused(window)
        });
        // After a kick or a ban: focus on the member chosen in their place (v1).
        if std::mem::take(&mut self.focus_chosen)
            && let Some(at) = model.selected
        {
            cx.defer_in(window, move |p, window, cx| {
                p.rows.update(cx, |rows, cx| rows.focus(at, window, cx));
            });
        }
        // The keyboard's row is kept in view as it moves.
        if focused != self.row_seen {
            self.row_seen = focused;
            if let Some(i) = focused {
                self.scroll.scroll_to_item(i);
            }
        }
        let inner = match model.state {
            Loading::Loading => {
                skeleton("members-loading", w::MEMBERS, SkeletonShape::Rows(6)).into_any_element()
            }
            Loading::Failed => screen_error("members-failed", w::LOADING_FAILED, "")
                .focusable(&self.stops.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.find(true, cx)))
                .into_any_element(),
            Loading::Ready if model.rows.is_empty() => {
                empty_state("members-none", Icon::Users, w::NOBODY_FOUND)
                    .sentence(w::NOBODY_FOUND_ABOUT)
                    .into_any_element()
            }
            Loading::Ready => self.rows_list(model, cx),
        };
        panel().fill().child(inner).into_any_element()
    }

    fn rows_list(&mut self, model: &MembersModel, cx: &mut Context<Self>) -> AnyElement {
        let mut items: Vec<AnyElement> = model
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let person = row.person;
                let handle = self.rows.read(cx).handle(i);
                member_row(i, row, model.selected == Some(i), &handle)
                    .on_click(cx.listener(move |p, e: &ClickEvent, window, cx| {
                        p.select(person, cx);
                        // Enter (or Space) on a member goes on to their Roles (v1).
                        if e.is_keyboard() {
                            window.focus(&p.stops.roles, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();
        let space = cx.theme().space;
        if model.more_failed {
            items.push(
                div()
                    .pt(space.s2)
                    .child(
                        inline_error("members-more-failed", w::LOADING_FAILED)
                            .focusable(&self.stops.retry)
                            .on_retry(cx.listener(|p, _, _, cx| p.load_more(cx))),
                    )
                    .into_any_element(),
            );
        } else if model.has_more {
            items.push(
                div()
                    .pt(space.s2)
                    .flex()
                    .child(
                        button("members-more", w::LOAD_MORE)
                            .variant(ButtonStyle::Secondary)
                            .focusable(&self.stops.more)
                            .on_click(cx.listener(|p, _, _, cx| p.load_more(cx))),
                    )
                    .into_any_element(),
            );
        }
        div()
            .id("members-list")
            .key_context(ROVING)
            .role(Role::ListBox)
            .aria_label(SharedString::new_static(w::MEMBERS))
            .size_full()
            .on_action(cx.listener(|p, _: &SelectNext, window, cx| {
                p.choose(Move::Step(Step::Next), window, cx);
            }))
            .on_action(cx.listener(|p, _: &SelectPrev, window, cx| {
                p.choose(Move::Step(Step::Prev), window, cx);
            }))
            .on_action(cx.listener(|p, _: &SelectFirst, window, cx| {
                p.choose(Move::Step(Step::First), window, cx);
            }))
            .on_action(cx.listener(|p, _: &SelectLast, window, cx| {
                p.choose(Move::Step(Step::Last), window, cx);
            }))
            .on_action(cx.listener(|p, _: &SelectPageDown, window, cx| {
                p.choose(Move::Page(true), window, cx);
            }))
            .on_action(cx.listener(|p, _: &SelectPageUp, window, cx| {
                p.choose(Move::Page(false), window, cx);
            }))
            .child(
                scroll_area("members-scroll")
                    .track(&self.scroll)
                    .children(items),
            )
            .into_any_element()
    }

    /// The Roles menu: a box per role (checked while they hold it); choosing one gives or
    /// takes it at once. Roles at or above yours are disabled, saying why.
    fn open_roles(&mut self, chosen: &Chosen, window: &mut Window, cx: &mut Context<Self>) {
        let me = cx.weak_entity();
        let entries: Vec<MenuEntry> = chosen
            .roles
            .iter()
            .enumerate()
            .map(|(i, role)| {
                let (id, on, me) = (role.id, !role.held, me.clone());
                let mut row = item(format!("member-role-{i}"), role.name.clone())
                    .checked(role.held)
                    .on_choose(move |_, cx| {
                        let _ = me.update(cx, |p, cx| p.toggle_role(id, on, cx));
                    });
                if role.locked {
                    row = row
                        .disabled(true)
                        .reason(chosen.may_roles.why.unwrap_or(w::ROLE_LOCKED));
                }
                row.entry()
            })
            .collect();
        let (name, place) = (chosen.roles_title.clone(), menu::below(self.roles_at.get()));
        self.menu.open(
            Kind::Menu,
            |p: &mut Self| &mut p.menu,
            move |window, cx| Menu::new(name, entries, place, window, cx),
            window,
            cx,
        );
    }

    /// The action bar: who is chosen, then Roles, Time out (or End timeout), Kick and Ban.
    fn bar(&mut self, chosen: Option<&Chosen>, cx: &mut Context<Self>) -> AnyElement {
        let note = chosen
            .map_or(w::PICK_MEMBER, |c| c.name.as_str())
            .to_owned();
        let none = May::no(w::PICK_MEMBER);
        let may = |f: fn(&Chosen) -> &May| chosen.map_or(&none, f).clone();
        let roles = {
            let c = chosen.cloned();
            let named = chosen.map_or(w::CHANGE_ROLES.to_owned(), |c| c.roles_title.clone());
            let b = button("member-roles", w::CHANGE_ROLES)
                .accessible_name(named)
                .icon(Icon::Shield)
                .variant(ButtonStyle::Secondary)
                .popup(Popup::Menu)
                .focusable(&self.stops.roles)
                .disabled(self.roles_sending.is_some())
                .on_click(cx.listener(move |p, _, window, cx| {
                    if let Some(c) = &c {
                        p.open_roles(c, window, cx);
                    }
                }));
            div()
                .relative()
                .child(with_why(b, &may(|c| &c.may_roles)))
                .child(self.roles_at.track())
        };
        let timeout = match chosen {
            Some(c) if c.timed_out => {
                let person = c.person;
                button("member-end-timeout", w::END_TIMEOUT)
                    .icon(Icon::Clock)
                    .variant(ButtonStyle::Secondary)
                    .focusable(&self.stops.timeout)
                    .disabled(self.ending.is_some())
                    .on_click(cx.listener(move |p, _, _, cx| p.end_timeout(person, cx)))
            }
            _ => self.ask_button(
                ("member-timeout", w::TIME_OUT),
                Icon::Clock,
                Sanction::Timeout,
                chosen,
                cx,
            ),
        };
        let kick = self.ask_button(
            ("member-kick", w::KICK),
            Icon::UserX,
            Sanction::Kick,
            chosen,
            cx,
        );
        let ban = self.ask_button(("member-ban", w::BAN), Icon::Ban, Sanction::Ban, chosen, cx);
        div()
            .debug_selector(|| "members-bar".into())
            .flex_none()
            .w_full()
            .children(
                self.changes
                    .error_at(ACTIONS, "members-failed-change")
                    .map(|e| {
                        div()
                            .px(cx.theme().space.s4)
                            .pt(cx.theme().space.s2)
                            .child(e)
                    }),
            )
            .child(
                action_bar("members-actions")
                    .note(note)
                    .child(roles)
                    .child(with_why(timeout, &may(|c| &c.may_timeout)))
                    .child(with_why(kick, &may(|c| &c.may_kick)))
                    .child(with_why(ban, &may(|c| &c.may_ban))),
            )
            .into_any_element()
    }

    /// A button that asks first (Time out, Kick, Ban).
    fn ask_button(
        &self,
        (id, label): (&'static str, &'static str),
        glyph: Icon,
        what: Sanction,
        chosen: Option<&Chosen>,
        cx: &mut Context<Self>,
    ) -> Button {
        let (style, focus) = match what {
            Sanction::Timeout => (ButtonStyle::Secondary, &self.stops.timeout),
            Sanction::Kick => (ButtonStyle::Secondary, &self.stops.kick),
            Sanction::Ban => (ButtonStyle::Danger, &self.stops.ban),
        };
        let c = chosen.cloned();
        button(id, label)
            .icon(glyph)
            .variant(style)
            .focusable(focus)
            .on_click(cx.listener(move |p, _, window, cx| {
                if let Some(c) = &c {
                    p.ask(what, c, window, cx);
                }
            }))
    }
}

impl Render for MembersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(MEMBERS_VIEW, cx);
        let model = self.feed.model().clone();
        let list = self.list(&model, window, cx);
        let bar = self.bar(model.chosen.as_ref(), cx);
        let page = Page::Members;
        let body = page_body(("admin-body", page.index()))
            .fill()
            .child(
                page_title(("admin-title", page.index()), model.title.clone()).intro(page.intro()),
            )
            .children(self.changes.error("members-failed-top"))
            .child(
                // ↓ in the search goes into the list.
                div()
                    .on_action(cx.listener(|p, _: &MoveDown, window, cx| p.enter_list(window, cx)))
                    .child(FormField::text("members-find", &self.finder.field)),
            )
            .child(list);
        div()
            .id("admin-members")
            .track_focus(&self.root)
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(body))
            .child(bar)
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
