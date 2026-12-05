//! The Overlays section (slice 1.6): one of each overlay, all usable from
//! the keyboard. Each opens next to (or over) what opened it, takes focus
//! if it should, and gives focus back when it closes.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Point, Render, Role, SharedString, StatefulInteractiveElement,
    Styled, Window, div, prelude::*, px,
};

use super::{Gallery, para, subheading};
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{
    Dialog, DialogAction, DialogEvent, Kind, Popover, Shape, Side, Slot, Toast, Toaster,
    TriggerBounds, tooltip,
};
use kizuna_ui_kit::shortcuts;
use kizuna_ui_kit::theme::ActiveTheme;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::typography::{self, TypographyExt};
use kizuna_ui_kit::{FocusGlow, OpenContextMenu};

/// Snooze choices in the popover.
const SNOOZE: [&str; 3] = ["30 minutes", "1 hour", "Until tomorrow"];

/// The section's controls and the overlays they open.
pub(super) struct Demo {
    pub(super) menu_button: FocusHandle,
    pub(super) popover_button: FocusHandle,
    pub(super) dialog_button: FocusHandle,
    pub(super) sheet_button: FocusHandle,
    pub(super) toast_button: FocusHandle,
    pub(super) error_button: FocusHandle,
    pub(super) new_button: FocusHandle,
    pub(super) help_button: FocusHandle,
    pub(super) target: FocusHandle,
    menu_at: TriggerBounds,
    popover_at: TriggerBounds,
    target_at: TriggerBounds,
    pub(super) menu: Slot<ContextMenu>,
    pub(super) popover: Slot<Popover>,
    pub(super) dialog: Slot<Dialog>,
    pub(super) sheet: Slot<Dialog>,
    pub(super) toaster: Entity<Toaster>,
    /// What the last overlay did.
    pub(super) result: Option<SharedString>,
}

impl Demo {
    pub(super) fn new(cx: &mut Context<Gallery>) -> Self {
        let stop = || cx.focus_handle().tab_stop(true);
        Self {
            menu_button: stop(),
            popover_button: stop(),
            dialog_button: stop(),
            sheet_button: stop(),
            toast_button: stop(),
            error_button: stop(),
            new_button: stop(),
            help_button: stop(),
            target: stop(),
            menu_at: TriggerBounds::default(),
            popover_at: TriggerBounds::default(),
            target_at: TriggerBounds::default(),
            menu: Slot::default(),
            popover: Slot::default(),
            dialog: Slot::default(),
            sheet: Slot::default(),
            toaster: cx.new(|_| Toaster::new()),
            result: None,
        }
    }

    /// The focused control of the section, for [`Gallery::focused_name`].
    pub(super) fn focused_name(&self, window: &Window, cx: &App) -> Option<String> {
        for (slot, prefix) in [(&self.dialog, "dialog"), (&self.sheet, "side")] {
            if let Some(name) = slot.view().and_then(|d| d.read(cx).focused_name(window)) {
                return Some(format!("{prefix}:{name}"));
            }
        }
        if let Some(name) = self.toaster.read(cx).focused_name(window) {
            return Some(name.to_owned());
        }
        [
            ("overlay:menu", &self.menu_button),
            ("overlay:popover", &self.popover_button),
            ("overlay:dialog", &self.dialog_button),
            ("overlay:sheet", &self.sheet_button),
            ("overlay:toast", &self.toast_button),
            ("overlay:error", &self.error_button),
            ("overlay:new", &self.new_button),
            ("overlay:help", &self.help_button),
            ("overlay:target", &self.target),
        ]
        .into_iter()
        .find(|(_, h)| h.is_focused(window))
        .map(|(name, _)| name.to_owned())
    }
}

fn channel_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::new("read", "Mark as read").group("channel"),
        MenuItem::new("copy", "Copy link").group("channel"),
        MenuItem::new("notify", "Notifications")
            .group("channel")
            .submenu(vec![
                MenuItem::new("notify-all", "All messages").checked(false),
                MenuItem::new("notify-mentions", "Mentions only").checked(true),
                MenuItem::new("notify-none", "Nothing").checked(false),
            ]),
        MenuItem::new("mute", "Mute channel").group("channel"),
        MenuItem::new("leave", "Leave channel")
            .group("danger")
            .danger(),
    ]
}

fn label_of(items: &[MenuItem], id: &str) -> Option<SharedString> {
    items.iter().find_map(|i| {
        if i.id == id {
            Some(i.label.clone())
        } else {
            label_of(&i.submenu, id)
        }
    })
}

impl Gallery {
    fn said(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.demo.result = Some(what.into());
        cx.notify();
    }

    /// The channel menu: below the menu button, or at a point (right-click).
    pub(super) fn open_channel_menu(
        &mut self,
        at: Option<Point<gpui::Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trigger = self.demo.menu_at.get();
        let menu = self.demo.menu.open(
            Kind::Menu,
            |g: &mut Self| &mut g.demo.menu,
            move |window, cx| match at {
                Some(at) => ContextMenu::new("Channel actions", channel_menu(), at, window, cx),
                None => ContextMenu::below("Channel actions", channel_menu(), trigger, window, cx),
            },
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |g, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            let label = label_of(&channel_menu(), id).unwrap_or_else(|| id.clone());
            g.demo.menu.close(window, cx);
            g.said(format!("Menu: {label}"), cx);
        });
        self.demo.menu.keep(picked);
    }

    /// The same menu as a context menu of the demo card.
    fn open_context_menu(
        &mut self,
        at: Option<Point<gpui::Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = at.unwrap_or_else(|| self.demo.target_at.get().bottom_left());
        self.open_channel_menu(Some(at), window, cx);
    }

    fn open_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.demo.popover_at.get();
        let options = cx.new(SnoozeOptions::new);
        self.demo.popover.open(
            Kind::Popover,
            |g: &mut Self| &mut g.demo.popover,
            {
                let options = options.clone();
                move |window, cx| {
                    Popover::new(
                        "Snooze notifications",
                        trigger,
                        Side::Below,
                        options,
                        window,
                        cx,
                    )
                }
            },
            window,
            cx,
        );
        let picked = cx.subscribe_in(&options, window, |g, _, e: &Snoozed, window, cx| {
            g.demo.popover.close(window, cx);
            g.said(format!("Snoozed for {}", e.0), cx);
        });
        self.demo.popover.keep(picked);
    }

    fn open_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.demo.dialog.open(
            Kind::Dialog,
            |g: &mut Self| &mut g.demo.dialog,
            |window, cx| {
                let d = Dialog::new("Delete this draft?", Shape::Centre, cx)
                    .body("The draft in #design will be gone for good. This can't be undone.")
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                        cx,
                    )
                    .action(
                        DialogAction::new("delete", "Delete draft", ButtonStyle::Danger),
                        cx,
                    )
                    .alert();
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe(&dialog, |g, _, e: &DialogEvent, cx| {
            let DialogEvent::Action(id) = e;
            let what = if id == "delete" {
                "Deleted the draft"
            } else {
                "Kept the draft"
            };
            g.said(what, cx);
        });
        self.demo.dialog.keep(acted);
    }

    pub(super) fn open_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sheet = self.demo.sheet.open(
            Kind::Sheet,
            |g: &mut Self| &mut g.demo.sheet,
            |window, cx| {
                let d = Dialog::new("Channel details", Shape::Side, cx)
                    .body("#design · 12 members · created by Mei Chen")
                    .body("Topic: design reviews, critiques and the component library.")
                    .body("Notifications: mentions only. Messages are kept for 1 year.")
                    // Leaving takes a moment: the sheet stays open, the
                    // action busy, until it is done.
                    .action(
                        DialogAction::new("leave", "Leave channel", ButtonStyle::Danger)
                            .keeps_open(),
                        cx,
                    )
                    .action(
                        DialogAction::new("done", "Done", ButtonStyle::Primary).initial(),
                        cx,
                    );
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe_in(&sheet, window, |_, sheet, e: &DialogEvent, window, cx| {
            let DialogEvent::Action(id) = e;
            if id != "leave" {
                return;
            }
            sheet.update(cx, |d, cx| {
                d.update_action("leave", |a| a.loading(true).with_label("Leaving…"), cx);
            });
            cx.spawn_in(window, async move |g, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(800))
                    .await;
                g.update_in(cx, |g, window, cx| {
                    g.demo.sheet.close(window, cx);
                    g.said("Left #design", cx);
                })
                .ok();
            })
            .detach();
        });
        self.demo.sheet.keep(acted);
    }

    fn toast(&mut self, error: bool, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let toast = if error {
            Toast::error("Couldn't send your message. Check your connection.").action(
                "Retry",
                move |_, cx| {
                    this.update(cx, |g, cx| g.said("Retried sending", cx)).ok();
                },
            )
        } else {
            Toast::success("Message sent to #design").action("Undo", move |_, cx| {
                this.update(cx, |g, cx| g.said("Undid sending", cx)).ok();
            })
        };
        self.demo
            .toaster
            .update(cx, |t, cx| t.push(toast, window, cx));
    }

    pub(super) fn overlays(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let d = &self.demo;
        let trigger = |id: &'static str, label: &'static str, style, focus: &FocusHandle| {
            button(id, label, style, focus, &theme).relative()
        };
        let menu = trigger(
            "open-menu",
            "Channel menu ▾",
            ButtonStyle::Secondary,
            &d.menu_button,
        )
        .aria_expanded(d.menu.is_open())
        .child(d.menu_at.track())
        .on_click(cx.listener(|g, _, w, cx| g.open_channel_menu(None, w, cx)));
        let popover = trigger(
            "open-popover",
            "Snooze…",
            ButtonStyle::Secondary,
            &d.popover_button,
        )
        .aria_expanded(d.popover.is_open())
        .child(d.popover_at.track())
        .on_click(cx.listener(|g, _, w, cx| g.open_popover(w, cx)));
        let dialog = trigger(
            "open-dialog",
            "Delete draft…",
            ButtonStyle::Secondary,
            &d.dialog_button,
        )
        .on_click(cx.listener(|g, _, w, cx| g.open_dialog(w, cx)));
        let sheet = trigger(
            "open-sheet",
            "Channel details",
            ButtonStyle::Secondary,
            &d.sheet_button,
        )
        .on_click(cx.listener(|g, _, w, cx| g.open_sheet(w, cx)));
        let toast = trigger(
            "show-toast",
            "Send (toast)",
            ButtonStyle::Primary,
            &d.toast_button,
        )
        .on_click(cx.listener(|g, _, w, cx| g.toast(false, w, cx)));
        let error = trigger(
            "show-error",
            "Fail (error toast)",
            ButtonStyle::Secondary,
            &d.error_button,
        )
        .on_click(cx.listener(|g, _, w, cx| g.toast(true, w, cx)));

        let help_keys = shortcuts::display(cx, "kit.shortcuts").map(SharedString::from);
        let tips = div()
            .flex()
            .gap(px(space::S1))
            .child(tooltip(
                "tip-new",
                "New message",
                None,
                &d.new_button,
                icon_button(
                    "new-message",
                    Icon::Plus,
                    "New message",
                    &d.new_button,
                    &theme,
                )
                .on_click(cx.listener(|g, _, _, cx| g.said("New message", cx))),
            ))
            .child(tooltip(
                "tip-help",
                "Keyboard shortcuts",
                help_keys,
                &d.help_button,
                icon_button(
                    "help",
                    Icon::CircleQuestionMark,
                    "Keyboard shortcuts",
                    &d.help_button,
                    &theme,
                )
                .aria_keyshortcuts(shortcuts::aria_keys(cx, "kit.shortcuts").unwrap_or_default())
                .on_click(cx.listener(|g, _, window, cx| {
                    g.sheet.toggle(|g: &mut Self| &mut g.sheet, window, cx);
                })),
            ));

        let target = div()
            .id("context-target")
            .track_focus(&d.target)
            .role(Role::Button)
            .aria_label("Context menu demo: right-click, or press Shift-F10")
            .relative()
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .border_1()
            .border_dashed()
            .border_color(c.border_strong)
            .text_color(c.text_secondary)
            .type_style(&typography::BODY)
            .hover(move |s| s.bg(c.bg_hover))
            .focus_glow(&theme)
            .child(d.target_at.track())
            .child("Right-click, Ctrl-click or touch and hold here, or focus it and press Shift-F10 (Menu key on Windows and Linux)")
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|g, e: &gpui::MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    g.open_context_menu(Some(e.position), window, cx);
                }),
            )
            .on_action(cx.listener(|g, _: &OpenContextMenu, window, cx| {
                g.open_context_menu(None, window, cx);
            }));

        let status = self
            .demo
            .result
            .clone()
            .unwrap_or_else(|| "Nothing yet: open something above".into());

        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(para(
                "overlays-intro",
                "Menus, popovers, dialogs and sheets open next to (or over) what opened them, take focus, and give it back when they close: Esc, or a click outside. Nothing behind them hovers or scrolls. Toasts never take focus; screen readers announce them.",
                c.text_muted,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::S2))
                    .child(menu)
                    .child(popover)
                    .child(dialog)
                    .child(sheet)
                    .child(toast)
                    .child(error),
            )
            .child(subheading("h-tooltips", "Tooltips"))
            .child(para(
                "tooltips-intro",
                "Icon-only buttons name themselves on hover and on keyboard focus (Esc hides it).",
                c.text_muted,
            ))
            .child(tips)
            .child(subheading("h-context", "Context menu"))
            .child(target)
            .child(
                div()
                    .id("overlay-status")
                    .role(Role::Status)
                    .aria_label(status.clone())
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .child(status),
            )
    }
}

/// The popover's content: three snooze choices.
pub(super) struct SnoozeOptions {
    options: [FocusHandle; 3],
}

/// A snooze choice was picked.
pub(super) struct Snoozed(pub SharedString);

impl EventEmitter<Snoozed> for SnoozeOptions {}

impl SnoozeOptions {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            options: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        }
    }
}

impl Focusable for SnoozeOptions {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.options[0].clone()
    }
}

impl Render for SnoozeOptions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        div()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .child(
                div()
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .pb(px(space::S1))
                    .child("Pause notifications for"),
            )
            .children(SNOOZE.iter().enumerate().map(|(i, &label)| {
                button(
                    ("snooze", i),
                    label,
                    ButtonStyle::Ghost,
                    &self.options[i],
                    &theme,
                )
                .justify_start()
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Snoozed(label.into()))))
            }))
    }
}
