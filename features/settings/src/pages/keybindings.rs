//! Keybindings (docs/04 §11.2; the sample's page): every shortcut in the kit's one registry,
//! under its category, its keys as key caps ("not set" for none). A filter field finds them by
//! action, category or keys. Change records the next keys pressed ([`super::recorder`]): the
//! registry checks them (a real key, a modifier for a plain character, no clash in the same
//! place) and binds them at once, and they go to the person's preferences, so every device
//! follows; Reset puts one back, "Reset all shortcuts" every one. Each change is said politely
//! through the app's live region ("Settings is now ⌘⇧Y.").

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Keystroke, Render, SharedString, Subscription,
    Task, Window,
};
use kizuna_client_view::settings::{Page, words};
use kizuna_session::{Session, rendered};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::panel;
use kizuna_ui_kit::form::{FormField, TextField};
use kizuna_ui_kit::heading::section;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::shortcuts::{ShortcutRegistry, key_cap};
use kizuna_ui_kit::status::inline_empty;
use kizuna_ui_kit::text::muted;
use kizuna_ui_kit::text_editor::TextEditorEvent;

use super::body;
use crate::appearance::{Change, change};
use crate::names::KEYBINDINGS_VIEW;

/// One shortcut's row.
#[derive(Debug, Clone)]
struct Row {
    id: &'static str,
    label: &'static str,
    /// Its keys as key caps show them, and as they are spoken.
    caps: Vec<(String, String)>,
    rebound: bool,
}

/// The rows of `registry` under their categories, those matching `query` (every word of it,
/// in the action, the category or the keys).
fn rows(
    registry: &ShortcutRegistry,
    os: gpui::OperatingSystem,
    query: &str,
) -> Vec<(&'static str, Vec<Row>)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    registry
        .by_category()
        .into_iter()
        .filter_map(|(category, shortcuts)| {
            let found: Vec<Row> = shortcuts
                .into_iter()
                .map(|s| Row {
                    id: s.id,
                    label: s.label,
                    caps: registry.caps(s.id, os).unwrap_or_default(),
                    rebound: registry.keys(s.id).unwrap_or("") != s.default_keys,
                })
                .filter(|r| {
                    let mut hay = format!("{} {category}", r.label);
                    for (shown, spoken) in &r.caps {
                        hay.push_str(&format!(" {shown} {spoken}"));
                    }
                    let hay = hay.to_lowercase();
                    words.iter().all(|w| hay.contains(w.as_str()))
                })
                .collect();
            (!found.is_empty()).then_some((category, found))
        })
        .collect()
}

/// The keybindings page.
pub(crate) struct KeybindingsPage {
    session: Entity<Session>,
    root: FocusHandle,
    filter: Entity<TextField>,
    /// Each row's Change and Reset buttons, by shortcut id.
    buttons: Vec<(&'static str, FocusHandle, FocusHandle)>,
    reset_all: FocusHandle,
    /// The recorder: focused while it waits for keys.
    pub(super) recorder: FocusHandle,
    /// The shortcut whose keys are being recorded, and why the last keys were refused.
    pub(super) recording: Option<&'static str>,
    pub(super) refused: Option<SharedString>,
    /// The first key of what is being recorded, while a second is waited for.
    pub(super) first: Option<Keystroke>,
    /// The wait for that second key: once over, the first is taken alone.
    pub(super) waiting: Option<Task<()>>,
    /// While recording: every key pressed in the window comes here first (before its
    /// bindings), and focus leaving the recorder stops it.
    pub(super) listening: Option<[Subscription; 2]>,
    _filter: Subscription,
}

impl KeybindingsPage {
    pub(crate) fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| TextField::filter(words::FIND_SHORTCUT, cx));
        let editor = filter.read(cx).editor().clone();
        let typed = cx.subscribe(&editor, |_, _, event: &TextEditorEvent, cx| {
            if matches!(event, TextEditorEvent::Changed) {
                cx.notify();
            }
        });
        Self {
            session,
            root: cx.focus_handle(),
            filter,
            buttons: Vec::new(),
            reset_all: cx.focus_handle().tab_stop(true),
            recorder: cx.focus_handle().tab_stop(true),
            recording: None,
            refused: None,
            first: None,
            waiting: None,
            listening: None,
            _filter: typed,
        }
    }

    /// `id`'s Change and Reset buttons' focus.
    fn buttons_of(
        &mut self,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> (FocusHandle, FocusHandle) {
        if let Some((_, change, reset)) = self.buttons.iter().find(|(i, ..)| *i == id) {
            return (change.clone(), reset.clone());
        }
        let pair = (
            cx.focus_handle().tab_stop(true),
            cx.focus_handle().tab_stop(true),
        );
        self.buttons.push((id, pair.0.clone(), pair.1.clone()));
        pair
    }

    /// Change: the next keys pressed become `id`'s.
    fn record(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.recording = Some(id);
        self.refused = None;
        self.first = None;
        self.waiting = None;
        let recorder = self.recorder.clone();
        self.listening = Some(super::recorder::listen(&recorder, window, cx));
        window.focus(&self.recorder, cx);
        cx.notify();
    }

    /// Recording stopped (keys taken, or Esc): focus goes back to its Change button.
    pub(super) fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.recording {
            let (change, _) = self.buttons_of(id, cx);
            self.end(cx);
            window.focus(&change, cx);
        }
    }

    /// Recording ends, focus left where it is (Tab, or a click elsewhere).
    pub(super) fn end(&mut self, cx: &mut Context<Self>) {
        self.recording = None;
        self.refused = None;
        self.first = None;
        self.waiting = None;
        self.listening = None;
        cx.notify();
    }

    /// Says `words` politely, through the app's live region.
    pub(super) fn say(&self, words: String, cx: &mut Context<Self>) {
        self.session
            .update(cx, |s, cx| s.announce(words, false, cx));
    }

    /// Shortcut `id`'s name ("Settings").
    pub(super) fn label_of(&self, id: &str, cx: &App) -> &'static str {
        cx.try_global::<ShortcutRegistry>()
            .and_then(|r| r.get(id))
            .map_or("", |s| s.label)
    }

    /// Reset: `ids` back to their default keys (one, or every one rebound).
    fn reset(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        for id in &ids {
            kizuna_ui_kit::shortcuts::reset(cx, id);
        }
        let said = match ids.as_slice() {
            [one] => {
                let os = cx.platform_info().os;
                let keys = cx
                    .try_global::<ShortcutRegistry>()
                    .and_then(|r| r.display(one, os))
                    .unwrap_or_default();
                words::keys_back(self.label_of(one, cx), &keys)
            }
            _ => words::ALL_KEYS_BACK.to_owned(),
        };
        change(Change::ResetKeys(ids), cx);
        self.say(said, cx);
        cx.notify();
    }

    fn row(&mut self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let (change_focus, reset_focus) = self.buttons_of(row.id, cx);
        let id = row.id;
        let recording = self.recording == Some(id);
        let keys: AnyElement = if recording {
            self.recorder_element(cx)
        } else if row.caps.is_empty() {
            muted(words::NOT_SET).into_any_element()
        } else {
            div()
                .flex()
                .gap(cx.theme().space.s1)
                .children(row.caps.iter().enumerate().map(|(i, (shown, spoken))| {
                    key_cap(shown.clone())
                        .spoken(SharedString::from(format!("keys-{id}-{i}")), spoken.clone())
                }))
                .into_any_element()
        };
        let change_button = button(("keys-change", self.index(id)), words::CHANGE)
            .variant(ButtonStyle::Secondary)
            .accessible_name(format!("{} {}", words::CHANGE, row.label))
            .focusable(&change_focus)
            .on_click(cx.listener(move |p, _, window, cx| p.record(id, window, cx)));
        let reset_button = button(("keys-reset", self.index(id)), words::RESET)
            .variant(ButtonStyle::Ghost)
            .accessible_name(format!("{} {}", words::RESET, row.label))
            .disabled(!row.rebound)
            .focusable(&reset_focus)
            .on_click(cx.listener(move |p, _, _, cx| p.reset(vec![id.to_owned()], cx)));
        div()
            .id(("keys-row", self.index(id)))
            .role(Role::Group)
            .aria_label(SharedString::new_static(row.label))
            .flex()
            .items_center()
            .gap(cx.theme().space.s3)
            .px(cx.theme().space.s4)
            .py(cx.theme().space.s2)
            .child(div().flex_1().min_w_0().child(row.label))
            .child(keys)
            .child(change_button)
            .child(reset_button)
            .into_any_element()
    }

    /// Where `id` is among the rows' buttons (element ids).
    fn index(&self, id: &str) -> usize {
        self.buttons
            .iter()
            .position(|(i, ..)| *i == id)
            .unwrap_or_default()
    }
}

impl Render for KeybindingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(KEYBINDINGS_VIEW, cx);
        let query = self.filter.read(cx).editor().read(cx).editor().plain_text();
        let (registry_rows, any_rebound) = {
            let os = cx.platform_info().os;
            let registry = cx.default_global::<ShortcutRegistry>();
            let found = rows(registry, os, &query);
            let rebound: Vec<String> = registry
                .all()
                .iter()
                .filter(|s| registry.keys(s.id).unwrap_or("") != s.default_keys)
                .map(|s| s.id.to_owned())
                .collect();
            (found, rebound)
        };
        let mut sections: Vec<AnyElement> = Vec::new();
        for (category, list) in &registry_rows {
            let mut rows = panel().rows();
            for row in list {
                rows = rows.child(self.row(row, cx));
            }
            sections.push(
                section(("keys-category", sections.len()), *category)
                    .child(rows)
                    .into_any_element(),
            );
        }
        if sections.is_empty() {
            let theme = cx.theme().clone();
            sections.push(
                inline_empty("keys-none", words::NO_SHORTCUT_MATCHES, &theme).into_any_element(),
            );
        }
        let all = any_rebound.clone();
        let reset_all = button("keys-reset-all", words::RESET_ALL)
            .variant(ButtonStyle::Secondary)
            .disabled(any_rebound.is_empty())
            .focusable(&self.reset_all)
            .on_click(cx.listener(move |p, _, _, cx| p.reset(all.clone(), cx)));
        div()
            .id("settings-keybindings")
            .track_focus(&self.root)
            .size_full()
            .child(
                body(Page::Keybindings)
                    .child(FormField::text("keys-filter", &self.filter))
                    .children(sections)
                    .child(div().child(reset_all)),
            )
    }
}
