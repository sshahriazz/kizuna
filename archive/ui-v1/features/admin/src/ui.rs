//! What the settings pages share that the kit does not have: the
//! confirmation dialog destructive actions ask with, the small form inside
//! one, and a removable list of chips picked from a menu.

use gpui::{
    AnyView, App, Context, Div, ElementId, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, Styled, Subscription, Window, div,
    prelude::*, px,
};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::chip::removable_chip;
use kizuna_ui_kit::choice::Select;
use kizuna_ui_kit::menu::{ContextMenu, MenuItem, open_below};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape, Slot};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, Theme, form};

// ── confirmations ───────────────────────────────────────────────────────────

/// What a confirmation asks.
pub struct Ask {
    pub title: SharedString,
    pub body: SharedString,
    /// The destructive button: "Ban member".
    pub action: SharedString,
    /// A form under the text (a reason, a duration).
    pub content: Option<AnyView>,
}

impl Ask {
    pub fn new(
        title: impl Into<SharedString>,
        body: impl Into<SharedString>,
        action: impl Into<SharedString>,
    ) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            action: action.into(),
            content: None,
        }
    }

    #[must_use]
    pub fn content(mut self, view: impl Into<AnyView>) -> Self {
        self.content = Some(view.into());
        self
    }
}

/// Asks with an alert dialog in `slot` (focus starts on Cancel); `on_yes`
/// runs if the action is chosen.
pub fn confirm<V: 'static>(
    view: &mut V,
    slot: fn(&mut V) -> &mut Slot<Dialog>,
    ask: Ask,
    window: &mut Window,
    cx: &mut Context<V>,
    on_yes: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    let Ask {
        title,
        body,
        action,
        content,
    } = ask;
    let dialog = slot(view).open(
        Kind::Dialog,
        slot,
        move |window, cx| {
            let mut d = Dialog::new(title, Shape::Centre, cx).body(body);
            if let Some(content) = content {
                d = d.content(content);
            }
            let d = d
                .action(
                    DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                    cx,
                )
                .action(
                    DialogAction::new("confirm", action, ButtonStyle::Danger),
                    cx,
                )
                .alert();
            d.focus_initial(window, cx);
            d
        },
        window,
        cx,
    );
    let acted = cx.subscribe_in(&dialog, window, move |v, _, e: &DialogEvent, window, cx| {
        let DialogEvent::Action(a) = e;
        if a == "confirm" {
            on_yes(v, window, cx);
            cx.notify();
        }
    });
    slot(view).keep(acted);
}

// ── a form inside a confirmation ────────────────────────────────────────────

struct Choice {
    label: &'static str,
    options: &'static [&'static str],
    chosen: usize,
    picker: Select,
}

/// A small form for a confirmation: selects (a duration, how much history
/// to delete) and an optional reason.
pub struct ActionForm {
    choices: Vec<Choice>,
    reason: Option<Entity<TextEditor>>,
    menu: Slot<ContextMenu>,
}

impl ActionForm {
    /// `choices`: (label, options, chosen at first).
    pub fn new(
        choices: Vec<(&'static str, &'static [&'static str], usize)>,
        reason: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            choices: choices
                .into_iter()
                .map(|(label, options, chosen)| Choice {
                    label,
                    options,
                    chosen,
                    picker: Select::new(cx),
                })
                .collect(),
            reason: reason.then(|| {
                cx.new(|cx| {
                    TextEditor::single_line("Reason", cx).placeholder("Optional: they'll see it")
                })
            }),
            menu: Slot::default(),
        }
    }

    /// Option chosen in select `ix`.
    #[must_use]
    pub fn chosen(&self, ix: usize) -> usize {
        self.choices.get(ix).map_or(0, |c| c.chosen)
    }

    /// The reason typed (trimmed).
    #[must_use]
    pub fn reason(&self, cx: &App) -> String {
        self.reason.as_ref().map_or_else(String::new, |r| {
            r.read(cx).editor().plain_text().trim().to_owned()
        })
    }

    fn open(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choice) = self.choices.get(ix) else {
            return;
        };
        let items = choice
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| MenuItem::new(i.to_string(), *o).checked(i == choice.chosen))
            .collect();
        let at = choice.picker.at.get();
        let label = choice.label;
        open_below(
            self,
            |v: &mut Self| &mut v.menu,
            label,
            items,
            at,
            window,
            cx,
            move |v, id, _, _| {
                if let (Some(c), Ok(i)) = (v.choices.get_mut(ix), id.parse::<usize>()) {
                    c.chosen = i;
                }
            },
        );
    }
}

impl Focusable for ActionForm {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.choices.first().map_or_else(
            || {
                self.reason
                    .as_ref()
                    .map_or_else(|| cx.focus_handle(), |r| r.read(cx).focus_handle().clone())
            },
            |c| c.picker.focus.clone(),
        )
    }
}

impl Render for ActionForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let open = self.menu.is_open();
        let selects: Vec<_> = self
            .choices
            .iter()
            .enumerate()
            .map(|(i, c)| {
                form::field(
                    c.label,
                    c.picker.render(
                        ("form-select", i),
                        c.label,
                        c.options[c.chosen],
                        open,
                        &theme,
                        cx.listener(move |v, _, w, cx| v.open(i, w, cx)),
                    ),
                    &theme,
                )
            })
            .collect();
        div()
            .pt(px(space::S2))
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .children(selects)
            .children(
                self.reason
                    .clone()
                    .map(|r| form::field("Reason", r, &theme)),
            )
            .children(self.menu.render())
    }
}

// ── chips ───────────────────────────────────────────────────────────────────

/// A short list picked from a menu (custodians, channels), shown as chips
/// that can each be removed.
pub struct Chips {
    pub items: Vec<(&'static str, FocusHandle)>,
    pub add: Select,
}

impl Chips {
    pub fn new(ids: &[&'static str], cx: &mut App) -> Self {
        let mut chips = Self {
            items: Vec::new(),
            add: Select::new(cx),
        };
        for id in ids {
            chips.toggle(id, cx);
        }
        chips
    }

    #[must_use]
    pub fn ids(&self) -> Vec<&'static str> {
        self.items.iter().map(|(id, _)| *id).collect()
    }

    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.items.iter().any(|(i, _)| *i == id)
    }

    /// Adds `id`, or takes it off if it's there.
    pub fn toggle(&mut self, id: &'static str, cx: &mut App) {
        if let Some(at) = self.items.iter().position(|(i, _)| *i == id) {
            self.items.remove(at);
        } else {
            self.items.push((id, cx.focus_handle().tab_stop(true)));
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Removes a chip: `(view, id, window, cx)`.
pub type OnChip<V> = fn(&mut V, &'static str, &mut Window, &mut Context<V>);
/// Opens the add menu: `(view, window, cx)`.
pub type OnAdd<V> = fn(&mut V, &mut Window, &mut Context<V>);

/// A labelled row of [`Chips`] (each with a remove button) and an add
/// button that opens a menu.
#[allow(clippy::too_many_arguments)]
pub fn chips<V: 'static>(
    id: &'static str,
    label: &'static str,
    add_label: &'static str,
    chips: &Chips,
    name_of: fn(&str) -> String,
    theme: &Theme,
    cx: &mut Context<V>,
    on_remove: OnChip<V>,
    on_add: OnAdd<V>,
) -> Div {
    let items: Vec<_> = chips
        .items
        .iter()
        .enumerate()
        .map(|(i, (chip, handle))| {
            let chip = *chip;
            removable_chip(
                ElementId::NamedInteger(format!("{id}-remove").into(), i as u64),
                name_of(chip),
            )
            .focusable(handle)
            .on_click(cx.listener(move |v, _, w, cx| on_remove(v, chip, w, cx)))
        })
        .collect();
    let add = div()
        .relative()
        .flex_none()
        .child(
            kizuna_ui_kit::button::button(
                ElementId::Name(format!("{id}-add").into()),
                add_label,
                ButtonStyle::Secondary,
                &chips.add.focus,
                theme,
            )
            .compact()
            .on_click(cx.listener(move |v, _, w, cx| on_add(v, w, cx))),
        )
        .child(chips.add.at.track());
    form::field(
        label,
        div()
            .id(id)
            .role(Role::List)
            .aria_label(label)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(space::S1_5))
            .children(items)
            .child(add),
        theme,
    )
}

/// A mock person's name.
pub fn person_name(id: &str) -> String {
    kizuna_client_core::mock::person_by_id(id).name.to_owned()
}

/// "#channel".
pub fn channel_name(id: &str) -> String {
    format!("#{id}")
}

/// Keeps subscriptions alive for a view's life.
pub type Subs = Vec<Subscription>;
