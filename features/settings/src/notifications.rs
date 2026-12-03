//! Settings → Notifications: what tells you something happened. Desktop
//! notifications and sounds, what to be notified about (all new messages,
//! mentions and direct messages, or nothing), per-channel overrides and
//! the email digest. **Do not disturb schedule…** and **Preview a
//! notification** ask the shell ([`NotificationEvent`]).
//!
//! Keys: the switches (Space), the "Notify me about" radio group (one tab
//! stop: arrows choose), each channel's select (a menu), the digest, then
//! the two buttons.

use gpui::{
    Context, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, px,
};
use kizuna_client_core::mock as core;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::{radio_group, switch};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::menu::{ContextMenu, MenuItem};
use kizuna_ui_kit::overlay::Slot;
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TypographyExt, typography};

use crate::common::{self, Picker, stop};

/// What the page asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationEvent {
    OpenDndSchedule,
    PreviewNotification,
}

/// What to be notified about.
pub const LEVELS: [&str; 3] = [
    "All new messages",
    "Mentions and direct messages",
    "Nothing",
];

/// A channel's override: the default, or its own level.
pub const OVERRIDES: [&str; 4] = [
    "Use default",
    "All new messages",
    "Mentions only",
    "Nothing",
];

/// How often the email digest comes.
pub const DIGESTS: [&str; 3] = ["Never", "Daily", "Weekly"];

/// Channels listed with their own setting.
const CHANNELS: usize = 5;

pub struct NotificationSettings {
    desktop: bool,
    sounds: bool,
    desktop_switch: FocusHandle,
    sounds_switch: FocusHandle,
    level: usize,
    levels: RovingList,
    /// (channel id, index into [`OVERRIDES`], its select).
    overrides: Vec<(&'static str, usize, Picker)>,
    digest: usize,
    digest_picker: Picker,
    menu: Slot<ContextMenu>,
    dnd: FocusHandle,
    preview: FocusHandle,
}

impl EventEmitter<NotificationEvent> for NotificationSettings {}

impl NotificationSettings {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let labels = LEVELS.iter().map(|&l| SharedString::from(l)).collect();
        let mut levels = RovingList::new(labels, true, cx);
        levels.select(1);
        let overrides = core::channels()
            .take(CHANNELS)
            .map(|ch| (ch.id, if ch.muted { 3 } else { 0 }, Picker::new(cx)))
            .collect();
        Self {
            desktop: true,
            sounds: true,
            desktop_switch: stop(cx),
            sounds_switch: stop(cx),
            level: 1,
            levels,
            overrides,
            digest: 2,
            digest_picker: Picker::new(cx),
            menu: Slot::default(),
            dnd: stop(cx),
            preview: stop(cx),
        }
    }

    #[must_use]
    pub fn desktop(&self) -> bool {
        self.desktop
    }

    #[must_use]
    pub fn sounds(&self) -> bool {
        self.sounds
    }

    /// What you're notified about (one of [`LEVELS`]).
    #[must_use]
    pub fn level(&self) -> &'static str {
        LEVELS[self.level]
    }

    /// Each listed channel's override (one of [`OVERRIDES`]).
    #[must_use]
    pub fn overrides(&self) -> Vec<(&'static str, &'static str)> {
        self.overrides
            .iter()
            .map(|(id, o, _)| (*id, OVERRIDES[*o]))
            .collect()
    }

    #[must_use]
    pub fn digest(&self) -> &'static str {
        DIGESTS[self.digest]
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    fn open_override(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, current, picker)) = self.overrides.get(ix) else {
            return;
        };
        let at = picker.at.get();
        let items = OVERRIDES
            .iter()
            .enumerate()
            .map(|(i, o)| MenuItem::new(i.to_string(), *o).checked(i == *current))
            .collect();
        common::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            format!("#{id} notifications"),
            items,
            at,
            window,
            cx,
            move |v, picked, _, _| {
                if let (Ok(i), Some(o)) = (picked.parse::<usize>(), v.overrides.get_mut(ix)) {
                    o.1 = i.min(OVERRIDES.len() - 1);
                }
            },
        );
    }

    fn open_digest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.digest;
        let at = self.digest_picker.at.get();
        let items = DIGESTS
            .iter()
            .enumerate()
            .map(|(i, d)| MenuItem::new(i.to_string(), *d).checked(i == current))
            .collect();
        common::open_menu(
            self,
            |v: &mut Self| &mut v.menu,
            "Email digest",
            items,
            at,
            window,
            cx,
            |v, picked, _, _| {
                if let Ok(i) = picked.parse::<usize>() {
                    v.digest = i.min(DIGESTS.len() - 1);
                }
            },
        );
    }
}

impl Render for NotificationSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.levels.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let levels: Vec<SharedString> = LEVELS.iter().map(|&l| l.into()).collect();
        let this = cx.entity().downgrade();
        let radios = focus::roving(
            radio_group(
                "notify-level",
                "Notify me about",
                &levels,
                self.level,
                &self.levels,
                move |ix, _, cx| {
                    this.update(cx, |v, cx| {
                        v.level = ix;
                        cx.notify();
                    })
                    .ok();
                },
                &theme,
            ),
            Axis::Both,
            |v: &mut Self| &mut v.levels,
            |v, ix, _, cx| {
                v.level = ix;
                cx.notify();
            },
            cx,
        );
        let menu_open = self.menu.is_open();
        let channel_rows: Vec<_> = self
            .overrides
            .iter()
            .enumerate()
            .map(|(ix, (id, o, picker))| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(space::S3))
                    .py(px(space::S1))
                    .child(
                        div()
                            .type_style(&typography::BODY)
                            .text_color(c.text_primary)
                            .child(format!("#{id}")),
                    )
                    .child(picker.render(
                        ("channel-override", ix),
                        format!("#{id}"),
                        OVERRIDES[*o],
                        menu_open,
                        &theme,
                        cx,
                        move |v, w, cx| v.open_override(ix, w, cx),
                    ))
            })
            .collect();
        let digest = self.digest_picker.render(
            "email-digest",
            "Email digest",
            self.digest(),
            menu_open,
            &theme,
            cx,
            Self::open_digest,
        );
        screen::frame("settings.notifications", "notification settings", cx)
            .h_auto()
            .child(
                common::body()
                    .child(
                        common::group("notify-how", "How you're notified", None, &theme)
                            .child(common::with_hint(
                                switch(
                                    "desktop-notifications",
                                    "Desktop notifications",
                                    self.desktop,
                                    &self.desktop_switch,
                                )
                                .on_click(cx.listener(
                                    |v, _, _, cx| {
                                        v.desktop = !v.desktop;
                                        cx.notify();
                                    },
                                )),
                                "desktop-hint",
                                "Shown by your system, even when Kizuna is in the background.",
                                &theme,
                            ))
                            .child(
                                switch("sounds", "Sounds", self.sounds, &self.sounds_switch)
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.sounds = !v.sounds;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div().flex().flex_wrap().gap(px(space::S2)).child(
                                    button(
                                        "dnd-schedule",
                                        "Do not disturb schedule…",
                                        ButtonStyle::Secondary,
                                        &self.dnd,
                                        &theme,
                                    )
                                    .on_click(cx.listener(
                                        |_, _, _, cx| {
                                            cx.emit(NotificationEvent::OpenDndSchedule);
                                        },
                                    )),
                                ),
                            ),
                    )
                    .child(
                        common::group(
                            "notify-what",
                            "Notify me about",
                            Some("Applies to every channel without its own setting."),
                            &theme,
                        )
                        .child(radios),
                    )
                    .child(
                        common::group(
                            "notify-channels",
                            "Channels",
                            Some("Give a channel its own setting."),
                            &theme,
                        )
                        .child(div().flex().flex_col().children(channel_rows)),
                    )
                    .child(
                        common::group(
                            "notify-email",
                            "Email",
                            Some("A summary of what you missed, if you weren't around."),
                            &theme,
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(space::S3))
                                .child(
                                    div()
                                        .type_style(&typography::BODY)
                                        .text_color(c.text_primary)
                                        .child("Email digest"),
                                )
                                .child(digest),
                        ),
                    )
                    .child(
                        div().flex().child(
                            button(
                                "preview-notification",
                                "Preview a notification",
                                ButtonStyle::Secondary,
                                &self.preview,
                                &theme,
                            )
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(NotificationEvent::PreviewNotification);
                            })),
                        ),
                    ),
            )
            .children(self.menu.render())
    }
}
