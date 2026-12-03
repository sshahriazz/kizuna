//! Moderation (§6.3 "Settings: workspace"): slow mode per channel (how
//! long someone waits between messages; #general starts at 30 seconds),
//! automod (block links from new members, filter listed words) and the
//! bans (who, by whom, why, when) with Unban (asks first).
//!
//! Keys: each channel's slow mode (a select), the automod switches (and
//! the word list when filtering is on), then each ban's Unban.

use std::collections::HashMap;

use gpui::{
    App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card;
use kizuna_ui_kit::choice::Select;
use kizuna_ui_kit::choice::switch;
use kizuna_ui_kit::heading;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::layout::page_body;
use kizuna_ui_kit::menu::{ContextMenu, MenuItem, open_below};
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status::inline_empty;
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, form};

use crate::model::Admin;
use crate::ui::{self, Ask};

/// Slow mode choices.
pub const SLOW_MODE: [&str; 8] = [
    "Off",
    "5 seconds",
    "10 seconds",
    "30 seconds",
    "1 minute",
    "5 minutes",
    "15 minutes",
    "1 hour",
];

pub struct Moderation {
    admin: Entity<Admin>,
    /// Channel id → index into [`SLOW_MODE`].
    slow: HashMap<&'static str, usize>,
    pickers: Vec<(&'static str, Select)>,
    block_links: bool,
    filter_words: bool,
    links_switch: FocusHandle,
    words_switch: FocusHandle,
    words: Entity<TextEditor>,
    /// Each ban's Unban button.
    unban: Vec<FocusHandle>,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    scroll: ScrollHandle,
    _subscriptions: ui::Subs,
}

impl Focusable for Moderation {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.pickers
            .first()
            .map_or_else(|| cx.focus_handle(), |(_, p)| p.focus.clone())
    }
}

impl Moderation {
    pub fn new(admin: Entity<Admin>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let words = cx.new(|cx| {
            TextEditor::single_line("Listed words", cx).placeholder("Words, separated by commas")
        });
        words.update(cx, |f, cx| {
            f.update_editor(cx, |e| e.insert_text("free crypto, giveaway, dm me"));
        });
        let observed = cx.observe(&admin, |_, _, cx| cx.notify());
        Self {
            admin,
            slow: HashMap::from([("general", 3)]),
            pickers: mock::channels()
                .filter(|c| c.kind != mock::ChannelKind::Forum)
                .map(|c| (c.id, Select::new(cx)))
                .collect(),
            block_links: true,
            filter_words: false,
            links_switch: cx.focus_handle().tab_stop(true),
            words_switch: cx.focus_handle().tab_stop(true),
            words,
            unban: Vec::new(),
            menu: Slot::default(),
            dialog: Slot::default(),
            scroll: ScrollHandle::new(),
            _subscriptions: vec![observed],
        }
    }

    /// Channel `id`'s slow mode ("Off", "30 seconds").
    #[must_use]
    pub fn slow_mode(&self, channel: &str) -> &'static str {
        SLOW_MODE[self.slow.get(channel).copied().unwrap_or(0)]
    }

    /// (Block links from new members, filter listed words).
    #[must_use]
    pub fn automod(&self) -> (bool, bool) {
        (self.block_links, self.filter_words)
    }

    /// Who is banned, newest first.
    #[must_use]
    pub fn banned(&self, cx: &App) -> Vec<String> {
        self.admin
            .read(cx)
            .bans
            .iter()
            .map(|b| b.who.to_string())
            .collect()
    }

    fn open_slow(&mut self, channel: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.slow.get(channel).copied().unwrap_or(0);
        let items = SLOW_MODE
            .iter()
            .enumerate()
            .map(|(i, s)| MenuItem::new(i.to_string(), *s).checked(i == current))
            .collect();
        let Some(at) = self
            .pickers
            .iter()
            .find(|(c, _)| *c == channel)
            .map(|(_, p)| p.at.get())
        else {
            return;
        };
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            format!("Slow mode in #{channel}"),
            items,
            at,
            window,
            cx,
            move |v, id, _, cx| {
                let Ok(i) = id.parse::<usize>() else {
                    return;
                };
                let i = i.min(SLOW_MODE.len() - 1);
                let before = v.slow.insert(channel, i).unwrap_or(0);
                if before != i {
                    v.admin.update(cx, |a, cx| {
                        a.record(
                            "Changed slow mode",
                            &format!("#{channel}"),
                            vec![(
                                "Slow mode",
                                SLOW_MODE[before].to_owned(),
                                SLOW_MODE[i].to_owned(),
                            )],
                        );
                        cx.notify();
                    });
                }
            },
        );
    }

    fn toggle(&mut self, words: bool, cx: &mut Context<Self>) {
        let (name, on) = if words {
            self.filter_words = !self.filter_words;
            ("Filter listed words", self.filter_words)
        } else {
            self.block_links = !self.block_links;
            ("Block links from new members", self.block_links)
        };
        let onoff = |b: bool| if b { "On" } else { "Off" }.to_owned();
        self.admin.update(cx, |a, cx| {
            a.record(
                "Updated automod",
                name,
                vec![("Enabled", onoff(!on), onoff(on))],
            );
            cx.notify();
        });
        cx.notify();
    }

    /// Asks, then lifts ban `ix`.
    pub fn unban(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ban) = self.admin.read(cx).bans.get(ix).cloned() else {
            return;
        };
        let ask = Ask::new(
            format!("Unban {}?", ban.who),
            "They can join again with an invite. Their deleted messages stay deleted.",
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
                    if let Some(at) = a.bans.iter().position(|b| *b == ban) {
                        a.unban(at);
                    }
                    cx.notify();
                });
            },
        );
    }
}

impl Render for Moderation {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let open = self.menu.is_open();
        let bans = self.admin.read(cx).bans.clone();
        while self.unban.len() < bans.len() {
            self.unban.push(cx.focus_handle().tab_stop(true));
        }
        self.unban.truncate(bans.len());
        let slow_rows: Vec<_> = self
            .pickers
            .iter()
            .enumerate()
            .map(|(i, (channel, picker))| {
                let channel = *channel;
                let value = self.slow_mode(channel);
                card::panel_row(i == 0, &theme)
                    .child(icon::icon(Icon::Hash, c.text_muted))
                    .child(
                        form::setting_row(
                            channel,
                            None,
                            picker.render(
                                ("slow-mode", i),
                                format!("Slow mode in #{channel}"),
                                value,
                                open,
                                &theme,
                                cx.listener(move |v, _, w, cx| v.open_slow(channel, w, cx)),
                            ),
                            &theme,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
            })
            .collect();
        let ban_rows: Vec<_> = bans
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let by = mock::person_by_id(b.by);
                card::panel_row(i == 0, &theme)
                    .id(("ban", i))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{}, banned by {} {}: {}",
                        b.who, by.name, b.when, b.reason
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(text::strong(b.who.clone(), &theme))
                            .child(text::muted(b.reason.clone(), &theme)),
                    )
                    .child(
                        div()
                            .w(px(150.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(space::S1_5))
                            .child(avatar(("ban-by", i), by.id, by.name, 20.0).decorative())
                            .child(text::muted(by.name, &theme).truncate()),
                    )
                    .child(text::muted(b.when.clone(), &theme).w(px(90.0)).flex_none())
                    .child(
                        button(
                            ("unban", i),
                            format!("Unban {}", b.who),
                            ButtonStyle::Secondary,
                            &self.unban[i],
                            &theme,
                        )
                        .compact()
                        .on_click(cx.listener(move |v, _: &ClickEvent, w, cx| v.unban(i, w, cx))),
                    )
            })
            .collect();
        let no_bans = ban_rows.is_empty();
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(heading::page_title(
                "moderation",
                "Moderation",
                Some("Slow things down, keep spam out, and see who is banned.".into()),
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(heading::section_heading("slow-mode-title", "Slow mode", &theme))
                    .child(text::muted(
                        "How long people wait between messages in a channel. Moderators aren't slowed.",
                        &theme,
                    ))
                    .child(
                        card::table(&theme)
                            .id("slow-mode")
                            .role(Role::Group)
                            .aria_label("Slow mode")
                            .children(slow_rows),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(heading::section_heading("automod-title", "Automod", &theme))
                    .child(
                        card::panel(&theme)
                            .gap(px(space::S2))
                            .child(form::with_hint(
                                switch(
                                    "automod-links",
                                    "Block links from new members",
                                    self.block_links,
                                    &self.links_switch,
                                )
                                .on_click(cx.listener(|v, _, _, cx| v.toggle(false, cx))),
                                "automod-links-hint",
                                "People who joined in the last 10 minutes can't post links.",
                                &theme,
                            ))
                            .child(form::with_hint(
                                switch(
                                    "automod-words",
                                    "Filter listed words",
                                    self.filter_words,
                                    &self.words_switch,
                                )
                                .on_click(cx.listener(|v, _, _, cx| v.toggle(true, cx))),
                                "automod-words-hint",
                                "Messages with these words are held until a moderator looks.",
                                &theme,
                            ))
                            .when(self.filter_words, |d| {
                                d.child(form::field("Listed words", self.words.clone(), &theme))
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S2))
                    .child(heading::section_heading("bans-title", format!("Bans · {}", bans.len()), &theme))
                    .child(
                        card::table(&theme)
                            .id("bans")
                            .role(Role::List)
                            .aria_label(format!("Bans, {}", bans.len()))
                            .children(ban_rows)
                            .when(no_bans, |d| {
                                d.child(inline_empty("No one is banned.", &theme))
                            }),
                    ),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::frame("admin.moderation", "moderation settings", cx)
.empty(Icon::CircleCheck, "Nothing to moderate", "No slow mode, automod or bans yet.")
                    .denied("Moderation needs the Manage messages or Ban members permission. Ask a workspace admin.")
                    .child(page_body("moderation-scroll", &self.scroll, content)),
            )
            .children(self.menu.render())
            .children(self.dialog.render())
    }
}
