//! Settings → Keybindings: every shortcut in the UI kit's registry
//! (`kizuna_ui_kit::shortcuts`), grouped by category, with a search.
//!
//! Pick one in the list, then **Change** (or Enter on it): the next keys
//! pressed become its shortcut, through the registry's own rebinding
//! (`shortcuts::rebind`, which refuses keys another shortcut uses and plain
//! letters that would get in the way of typing; the reason shows and you
//! can press other keys). Esc cancels. **Reset** puts the default back.
//!
//! Keys: the search field, Change, Reset, then the list (one tab stop:
//! ↑ ↓ Home End; Enter changes the shortcut).

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, Keystroke, ParentElement, Render, Role, SharedString, Styled, Subscription,
    Window, div, prelude::*, px,
};
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::list_item::{Density, list_item, row_heading};
use kizuna_ui_kit::shortcuts::{self, ShortcutRegistry};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{
    ActiveTheme, TextEditor, TextEditorEvent, Theme, a11y, card, screen, status, text,
};

use crate::common::stop;

/// One shortcut as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    /// As shown (`⌘/`); `None` when unbound.
    pub keys: Option<String>,
    /// Not the default any more.
    pub changed: bool,
}

/// Every registered shortcut, by category, in registration order.
#[must_use]
pub fn bindings(cx: &App) -> Vec<Binding> {
    let Some(registry) = cx.try_global::<ShortcutRegistry>() else {
        return Vec::new();
    };
    let os = cx.platform_info().os;
    registry
        .by_category()
        .into_iter()
        .flat_map(|(_, list)| list)
        .map(|s| Binding {
            id: s.id,
            label: s.label,
            category: s.category,
            keys: registry.display(s.id, os),
            changed: registry.keys(s.id).unwrap_or("") != s.default_keys,
        })
        .collect()
}

fn matches(b: &Binding, query: &str) -> bool {
    query.is_empty()
        || b.label.to_lowercase().contains(query)
        || b.category.to_lowercase().contains(query)
        || b.keys
            .as_ref()
            .is_some_and(|k| k.to_lowercase().contains(query))
}

pub struct KeybindingSettings {
    search: Entity<TextEditor>,
    shown: Vec<Binding>,
    list: RovingList,
    /// The page's controls: recording stops when focus leaves them.
    container: FocusHandle,
    change: FocusHandle,
    reset: FocusHandle,
    /// The shortcut waiting for its new keys.
    recording: Option<&'static str>,
    recorder: Option<Subscription>,
    error: Option<SharedString>,
    notice: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl KeybindingSettings {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextEditor::single_line("Find a shortcut", cx).placeholder("Find a shortcut")
        });
        let changed = cx.subscribe_in(&search, window, |v, _, e: &TextEditorEvent, _, cx| {
            if *e == TextEditorEvent::Changed {
                v.refilter(cx);
            }
        });
        let mut view = Self {
            search,
            shown: Vec::new(),
            list: RovingList::new(Vec::new(), false, cx),
            container: cx.focus_handle(),
            change: stop(cx),
            reset: stop(cx),
            recording: None,
            recorder: None,
            error: None,
            notice: None,
            _subscriptions: vec![changed],
        };
        view.refilter(cx);
        view
    }

    /// The shortcuts listed (after the search).
    #[must_use]
    pub fn shown(&self) -> &[Binding] {
        &self.shown
    }

    /// The highlighted shortcut.
    #[must_use]
    pub fn selected(&self) -> Option<&Binding> {
        self.shown.get(self.list.active())
    }

    #[must_use]
    pub fn recording(&self) -> Option<&'static str> {
        self.recording
    }

    #[must_use]
    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    fn query(&self, cx: &App) -> String {
        self.search
            .read(cx)
            .editor()
            .plain_text()
            .trim()
            .to_lowercase()
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let keep = self.selected().map(|b| b.id);
        let query = self.query(cx);
        self.shown = bindings(cx)
            .into_iter()
            .filter(|b| matches(b, &query))
            .collect();
        let labels = self.shown.iter().map(|b| b.label.into()).collect();
        self.list = RovingList::new(labels, false, cx);
        if let Some(pos) = keep.and_then(|id| self.shown.iter().position(|b| b.id == id)) {
            self.list.select(pos);
        }
        cx.notify();
    }

    /// Reads the registry again, keeping the list and its place.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let all = bindings(cx);
        for b in &mut self.shown {
            if let Some(now) = all.iter().find(|n| n.id == b.id) {
                *b = now.clone();
            }
        }
        cx.notify();
    }

    /// Waits for the keys of the highlighted shortcut (Esc cancels).
    pub fn start_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected().map(|b| b.id) else {
            return;
        };
        self.recording = Some(id);
        self.error = None;
        self.notice = None;
        let this = cx.entity().downgrade();
        let ours = window.window_handle();
        let container = self.container.clone();
        // Before any key binding: the keys are the new shortcut, not a command.
        self.recorder = Some(cx.intercept_keystrokes(move |e, window, cx| {
            if window.window_handle() != ours || e.keystroke.is_modifier_key() {
                return;
            }
            // Focus went elsewhere (a click on the navigation): not for us.
            if !container.contains_focused(window, cx) {
                this.update(cx, |v, cx| v.stop_recording(cx)).ok();
                return;
            }
            cx.stop_propagation();
            let stroke = e.keystroke.clone();
            this.update(cx, |v, cx| v.recorded(&stroke, cx)).ok();
        }));
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        self.recording = None;
        // Dropped after the keystroke it is handling.
        let recorder = self.recorder.take();
        cx.defer(move |_| drop(recorder));
        cx.notify();
    }

    fn recorded(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) {
        let Some(id) = self.recording else {
            return;
        };
        let label = self.selected().map_or("", |b| b.label);
        let m = &stroke.modifiers;
        if stroke.key == "escape" && !(m.control || m.alt || m.platform || m.shift) {
            self.notice = Some("Not changed.".into());
            self.error = None;
            self.stop_recording(cx);
            return;
        }
        let keys = stroke.unparse(cx.platform_info().os);
        match shortcuts::rebind(cx, id, &keys) {
            Ok(()) => {
                let shown = shortcuts::display(cx, id).unwrap_or(keys);
                self.notice = Some(format!("{label} is now {shown}.").into());
                self.error = None;
                self.stop_recording(cx);
                self.refresh(cx);
            }
            Err(e) => {
                self.error = Some(format!("{e}. Press other keys, or Esc to cancel.").into());
                cx.notify();
            }
        }
    }

    /// Back to the default keys.
    pub fn reset_selected(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.selected().cloned() else {
            return;
        };
        if let Some(registry) = cx.try_global::<ShortcutRegistry>()
            && registry.get(b.id).is_some()
        {
            cx.global_mut::<ShortcutRegistry>().reset(b.id);
            shortcuts::apply(cx);
        }
        self.error = None;
        self.refresh(cx);
        let now = shortcuts::display(cx, b.id).unwrap_or_else(|| "not set".into());
        self.notice = Some(format!("{} is back to {now}.", b.label).into());
    }

    fn row(&self, ix: usize, b: &Binding, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let handle = self.list.handle(ix);
        focus::name_with(&handle, || format!("shortcut:{}", b.label), cx);
        let recording = self.recording == Some(b.id);
        let keys = b.keys.clone();
        let label = format!(
            "{}: {}{}",
            b.label,
            keys.as_deref().unwrap_or("not set"),
            if b.changed { ", changed" } else { "" }
        );
        let id = b.id;
        list_item(("shortcut", ix), Role::ListItem, label)
            .focusable(&handle)
            .debug_selector(move || format!("shortcut-{id}"))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.shown.len())
            .on_click(cx.listener(move |v, _, w, cx| {
                v.list.select(ix);
                v.start_recording(w, cx);
            }))
            .child(div().flex_1().min_w_0().truncate().child(b.label))
            .when(b.changed && !recording, |d| {
                d.child(badge::tag("Changed", Tone::Accent, theme))
            })
            .child(if recording {
                badge::status("Press the new keys…", Tone::Accent, theme).into_any_element()
            } else {
                match keys {
                    Some(k) => text::keycap(k, theme).into_any_element(),
                    None => text::muted("Not set", theme).flex_none().into_any_element(),
                }
            })
            .into_any_element()
    }
}

impl Render for KeybindingSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        // Rows under their category's heading.
        let mut groups: Vec<AnyElement> = Vec::new();
        let mut i = 0;
        while i < self.shown.len() {
            let category = self.shown[i].category;
            let mut rows = Vec::new();
            while i < self.shown.len() && self.shown[i].category == category {
                let b = self.shown[i].clone();
                rows.push(self.row(i, &b, &theme, cx));
                i += 1;
            }
            groups.push(
                div()
                    .id(SharedString::from(format!("category-{category}")))
                    .role(Role::Group)
                    .aria_label(category)
                    .flex()
                    .flex_col()
                    .child(row_heading(
                        SharedString::from(format!("category-{category}-heading")),
                        category,
                        3,
                        Density::Line,
                        &theme,
                    ))
                    .children(rows)
                    .into_any_element(),
            );
        }
        let empty = self.shown.is_empty();
        let list = focus::roving(
            card::list_box("shortcuts", "Shortcuts", &theme).children(groups),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |_, _, _, cx| cx.notify(),
            cx,
        );
        let selected = self.selected().cloned();
        let recording = self.recording.is_some();
        // The picked shortcut and what to do with it.
        let actions = card::well(&theme)
            .flex_row()
            .flex_wrap()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.0))
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(icon::icon(Icon::Keyboard, c.text_muted))
                    .child(a11y::text(
                        "shortcut-selected",
                        selected
                            .as_ref()
                            .map_or_else(|| "Pick a shortcut".to_owned(), |b| b.label.to_owned()),
                    )),
            )
            .child(
                button(
                    "shortcut-change",
                    if recording { "Press keys…" } else { "Change" },
                    ButtonStyle::Secondary,
                    &self.change,
                    &theme,
                )
                .aria_label("Change")
                .disabled(selected.is_none())
                .on_click(cx.listener(|v, _, w, cx| {
                    if v.recording.is_none() {
                        v.start_recording(w, cx);
                    }
                })),
            )
            .child(
                button(
                    "shortcut-reset",
                    "Reset",
                    ButtonStyle::Ghost,
                    &self.reset,
                    &theme,
                )
                .disabled(!selected.as_ref().is_some_and(|b| b.changed))
                .on_click(cx.listener(|v, _, _, cx| v.reset_selected(cx))),
            );
        let message = match (&self.error, &self.notice, self.recording) {
            (Some(e), _, _) => Some(("shortcut-error", e.clone(), Tone::Danger)),
            (None, _, Some(_)) => Some((
                "shortcut-recording",
                "Press the new keys. Esc cancels.".into(),
                Tone::Accent,
            )),
            (None, Some(n), None) => Some(("shortcut-notice", n.clone(), Tone::Neutral)),
            (None, None, None) => None,
        };
        screen::frame("settings.keybindings", "shortcuts", cx)
            .h_auto()
            .child(
                div()
                    .id("keybindings")
                    .w_full()
                    .flex()
                    .flex_col()
                    .track_focus(&self.container)
                    .gap(px(space::S3))
                    .child(self.search.clone())
                    .child(actions)
                    .when_some(message, |d, (id, line, tone)| {
                        d.child(
                            status::live_line(id, line, tone, &theme)
                                .debug_selector(move || id.to_owned()),
                        )
                    })
                    .child(if empty {
                        status::inline_empty("No shortcuts match.", &theme).into_any_element()
                    } else {
                        list.into_any_element()
                    }),
            )
    }
}
