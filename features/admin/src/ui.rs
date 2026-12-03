//! What the settings pages share: their layout (a scrolling column with a
//! title), section headings, chips, select buttons that open a menu, and
//! the confirmation dialog destructive actions ask with.

use gpui::{
    AnyView, App, Bounds, ClickEvent, Context, Div, ElementId, Entity, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Kind, Shape, Slot, TriggerBounds};
use kizuna_ui_kit::scroll::scrollbar;
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{ActiveTheme, TextEditor, Theme, TypographyExt, form, typography};

/// A page's body: a scrolling column, as wide as text reads well.
pub fn body(id: &'static str, scroll: &ScrollHandle, content: impl IntoElement) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .id(id)
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(
                    div()
                        .w_full()
                        .max_w(px(layout::READING_MAX))
                        .px(px(space::S8))
                        .py(px(space::S6))
                        .flex()
                        .flex_col()
                        .gap(px(space::S6))
                        .child(content),
                ),
        )
        .child(scrollbar(
            ElementId::Name(format!("{id}-scrollbar").into()),
            scroll,
        ))
}

/// A page's title (a level-2 heading) and one or two sentences about it.
pub fn title(
    id: &'static str,
    title: impl Into<SharedString>,
    intro: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    let title = title.into();
    div()
        .flex()
        .flex_col()
        .gap(px(space::S1))
        .child(
            div()
                .id(ElementId::Name(format!("{id}-title").into()))
                .role(Role::Heading)
                .aria_level(2)
                .aria_label(title.clone())
                .type_style(&typography::TITLE_2)
                .text_color(theme.colors.text_primary)
                .child(title),
        )
        .child(form::hint(
            ElementId::Name(format!("{id}-intro").into()),
            intro,
            theme,
        ))
}

/// A section's heading (level 3).
pub fn section(
    id: &'static str,
    title: impl Into<SharedString>,
    theme: &Theme,
) -> impl IntoElement {
    let title = title.into();
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(title.clone())
        .type_style(&typography::BODY_STRONG)
        .text_color(theme.colors.text_primary)
        .child(title)
}

/// A bordered box around a group of rows.
pub fn card(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.colors.border_subtle)
        .bg(theme.colors.bg_raised)
}

/// One row of a [`card`]: rule above all but the first.
pub fn row(first: bool, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(space::S3))
        .px(px(space::S4))
        .py(px(space::S2))
        .min_h(px(48.0))
        .when(!first, |d| {
            d.border_t_1().border_color(theme.colors.border_subtle)
        })
}

/// Small text in a muted colour.
pub fn muted(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .type_style(&typography::SMALL)
        .text_color(theme.colors.text_muted)
        .child(text.into())
}

/// A small rounded label; with a dot of `dot` (a role's colour) before it.
pub fn chip(text: impl Into<SharedString>, dot: Option<gpui::Hsla>, theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(space::S1))
        .px(px(space::S2))
        .py(px(space::S0_5))
        .rounded_full()
        .border_1()
        .border_color(c.border_subtle)
        .bg(c.bg_app)
        .type_style(&typography::CAPTION)
        .text_color(c.text_secondary)
        .children(dot.map(|d| div().size(px(8.0)).rounded_full().bg(d)))
        .child(text.into())
}

/// A status label: "Active", "Banned", "Timed out until 12:20".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Good,
    Warning,
    Danger,
}

pub fn status(text: impl Into<SharedString>, tone: Tone, theme: &Theme) -> Div {
    let c = theme.colors;
    let (fg, dot) = match tone {
        Tone::Neutral => (c.text_muted, c.presence_offline),
        Tone::Good => (c.success_text, c.success),
        Tone::Warning => (c.warning_text, c.warning),
        Tone::Danger => (c.danger_text, c.danger),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(space::S1))
        .type_style(&typography::CAPTION)
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(div().size(px(6.0)).rounded_full().bg(dot))
        .child(text.into())
}

// ── selects ─────────────────────────────────────────────────────────────────

/// A select: the button reading its value and where it was drawn (its menu
/// opens below it, from the keyboard too).
pub struct Picker {
    pub focus: FocusHandle,
    pub at: TriggerBounds,
}

impl Picker {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            at: TriggerBounds::default(),
        }
    }

    /// The button, named "`label`: `value`".
    pub fn render(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        open: bool,
        theme: &Theme,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Div {
        div()
            .relative()
            .flex_none()
            .child(
                select_button(id, label, value, &self.focus, theme)
                    .aria_expanded(open)
                    .on_click(on_click),
            )
            .child(self.at.track())
    }
}

/// Opens a menu named `label` below `at` in `slot` of view `V`; `on_pick`
/// gets the picked item's id, then the menu closes (focus goes back).
#[allow(clippy::too_many_arguments)]
pub fn open_menu<V: 'static>(
    view: &mut V,
    slot: fn(&mut V) -> &mut Slot<ContextMenu>,
    label: impl Into<SharedString>,
    items: Vec<MenuItem>,
    at: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, &str, &mut Window, &mut Context<V>) + 'static,
) {
    let label = label.into();
    let menu = slot(view).open(
        Kind::Menu,
        slot,
        move |window, cx| ContextMenu::below(label, items, at, window, cx),
        window,
        cx,
    );
    let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
        let MenuEvent::Pick(id) = e;
        let id = id.clone();
        slot(v).close(window, cx);
        on_pick(v, &id, window, cx);
        cx.notify();
    });
    slot(view).keep(picked);
}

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
    picker: Picker,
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
                    picker: Picker::new(cx),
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
        open_menu(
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
    pub add: Picker,
}

impl Chips {
    pub fn new(ids: &[&'static str], cx: &mut App) -> Self {
        let mut chips = Self {
            items: Vec::new(),
            add: Picker::new(cx),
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
    let c = theme.colors;
    let items: Vec<_> = chips
        .items
        .iter()
        .enumerate()
        .map(|(i, (chip, handle))| {
            let chip = *chip;
            let name = name_of(chip);
            div()
                .flex()
                .items_center()
                .gap(px(space::S0_5))
                .pl(px(space::S2))
                .rounded_full()
                .border_1()
                .border_color(c.border_subtle)
                .bg(c.bg_app)
                .type_style(&typography::SMALL)
                .text_color(c.text_primary)
                .child(name.clone())
                .child(
                    kizuna_ui_kit::button::icon_button(
                        ElementId::NamedInteger(format!("{id}-remove").into(), i as u64),
                        kizuna_ui_kit::icon::Icon::X,
                        format!("Remove {name}"),
                        handle,
                        theme,
                    )
                    .compact()
                    .on_click(cx.listener(move |v, _, w, cx| on_remove(v, chip, w, cx))),
                )
        })
        .collect();
    let add = div()
        .relative()
        .flex_none()
        .child(
            kizuna_ui_kit::button::button(
                ElementId::Name(format!("{id}-add").into()),
                add_label,
                ButtonStyle::Ghost,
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
