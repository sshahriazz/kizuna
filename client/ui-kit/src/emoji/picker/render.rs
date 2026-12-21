//! Drawing the picker (docs/04 §9.9 "Emoji picker"): the popover, `size-emoji-picker-width`
//! wide and `size-emoji-picker-height` tall (in short windows, the window's height less
//! `space-4`), padded `space-3`; the search field, the icon tabs, the grid, the preview footer
//! (each a cached view: `parts.rs`).

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    WeakEntity, Window, canvas, div, list,
};

use super::model::{Grid, Line};
use super::parts::Parts;
use super::tones::cell_box;
use super::{Aside, EmojiPicker};
use crate::button::ButtonStyle;
use crate::choice::{tab, tabs};
use crate::emoji::catalog::{Group, Ref, catalog};
use crate::emoji::{EmojiProps, EmojiSize, animated_emoji, emoji_still, prefs};
use crate::icon::Icon;
use crate::motion::choreography;
use crate::overlay::{Kind, Layer, Place, dismisser, surface};
use crate::press::{self, Politeness, Popup, Press};
use crate::traits::Clickable as _;
use crate::{ActiveTheme as _, OpenContextMenu, Theme, TypographyExt as _};

/// The category tabs' icons, in the picker's order (§8.8.4's table).
const TAB_ICONS: [Icon; 10] = [
    Icon::Clock,
    Icon::Smile,
    Icon::User,
    Icon::Paw,
    Icon::Food,
    Icon::Car,
    Icon::Ball,
    Icon::Bulb,
    Icon::Heart,
    Icon::Flag,
];

/// What every cell of a frame needs to know.
#[derive(Debug, Clone, Copy)]
struct Draw {
    cursor: usize,
    /// The grid has focus: its cursor is the active descendant.
    focused: bool,
    /// ...from the keyboard: the cursor shows `bg-hover`.
    keyboard: bool,
    /// ...and its focus shows (the keyboard's, or any while rings are always shown): the
    /// cursor shows `ring-focus`.
    ringed: bool,
}

impl Render for EmojiPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let entrance = choreography::popover(&theme.motion, self.side.toward());
        let stage = self.shown.stage(Kind::Popover, &entrance, window, cx);
        // A press elsewhere in the picker took focus from a popover on the grid: it closes.
        if self.aside.is_some() && !self.aside_focus.contains_focused(window, cx) {
            self.aside = None;
        }
        let viewport = window.viewport_size().height - theme.space.s4;
        let height = theme.size.emoji_picker_height.min(viewport);
        let parts = self.parts(cx).elements(window, cx);
        let variants = self.variants_at(window, cx);
        let said = self.live_words().map(|text| {
            press::live(
                div()
                    .id("emoji-live")
                    .role(Role::Status)
                    .aria_label(text)
                    .absolute()
                    .size_0(),
                Politeness::Polite,
            )
        });
        let panel_bounds = Rc::clone(&self.panel);
        let panel = surface::surface(Kind::Popover, &theme)
            .id("emoji-picker")
            .relative()
            .flex()
            .flex_col()
            .gap(theme.space.s2)
            .w(theme.size.emoji_picker_width)
            .h(height)
            .p(theme.space.s3)
            .rounded(theme.radius.lg)
            .on_key_down(cx.listener(Self::on_panel_key))
            .on_action(cx.listener(Self::on_field_down))
            .on_action(cx.listener(Self::on_dismiss))
            .child(
                canvas(move |b, _, _| panel_bounds.set(b), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .children(parts)
            .children(variants)
            .children(said);
        let place = Place::Attached {
            trigger: self.trigger,
            side: self.side,
        };
        Layer::new(
            "emoji-picker-layer",
            Kind::Popover,
            &self.shown,
            &self.container,
            dismisser(cx),
        )
        .place(place)
        .role(Role::Dialog, self.opener.label())
        .child(panel)
        .render(&stage, window, cx)
    }
}

impl EmojiPicker {
    /// The parts, made at the first render; the list's scrolling redraws the header when the
    /// category in view changes (its tab is selected).
    fn parts(&mut self, cx: &mut Context<Self>) -> &Parts {
        if self.parts.is_none() {
            let parts = Parts::new(&cx.entity(), cx);
            let picker = cx.entity().downgrade();
            self.list.set_scroll_handler(move |_, _, cx| {
                // GPUI calls this while it holds the list's state, which the tab in view reads:
                // checked once it lets go.
                let picker = picker.clone();
                cx.defer(move |cx| {
                    picker.update(cx, |p, cx| p.follow_tab(cx)).ok();
                });
            });
            self.parts = Some(parts);
        }
        self.parts.as_ref().expect("made above")
    }

    /// The search field and the category tabs: the one in view selected, none for results.
    pub(super) fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let this = cx.entity().downgrade();
        let names =
            std::iter::once("Frequently used").chain(Group::ALL.iter().map(|g| g.heading()));
        let mut list = tabs("emoji-tabs", "Categories")
            .icons()
            .on_change(move |tab, _, cx| {
                this.update(cx, |picker, cx| picker.jump(tab, cx)).ok();
            });
        for (name, icon) in names.zip(TAB_ICONS) {
            list = list.child(tab(name).icon(icon));
        }
        let selected = self.tab_in_view();
        self.tab_drawn.set(selected);
        let list = match selected {
            Some(selected) => list.selected(selected),
            None => list.unselected(),
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(theme.space.s2)
            .child(self.field.clone())
            .child(list)
            .into_any_element()
    }

    /// The grid: one Tab stop over the scrolling list of headings and rows.
    pub(super) fn grid(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let focused = self.grid_focus.is_focused(window);
        let at = Draw {
            cursor: self.cursor,
            focused,
            keyboard: focused && window.last_input_was_keyboard(),
            ringed: focused && crate::focus::rings_shown(window, cx),
        };
        // Only a ring the pointer takes away needs the grid redrawn as the pointer moves.
        self.ring
            .set(at.keyboard && !crate::focus::rings_always(cx));
        if self.revealing.take() {
            let picker = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                picker.update(cx, |p, cx| p.follow_tab(cx)).ok();
            });
        }
        let grid = Rc::clone(&self.grid);
        let picker = cx.entity().downgrade();
        let rows = list(self.list.clone(), move |ix, window, cx| {
            line(&grid, ix, at, &picker, window, cx)
        })
        .size_full();
        let height = Rc::clone(&self.grid_height);
        let empty = (self.grid.is_empty() && !self.query.trim().is_empty()).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .type_style(&theme.text.small)
                .text_color(theme.colors.text_muted)
                .child(format!(
                    "No emoji match \u{201c}{}\u{201d}.",
                    self.query.trim()
                ))
        });
        div()
            .id("emoji-grid")
            .track_focus(&self.grid_focus)
            .role(Role::Grid)
            .aria_label("Emoji")
            .relative()
            .size_full()
            .on_key_down(cx.listener(Self::on_grid_key))
            .on_action(cx.listener(|this, _: &OpenContextMenu, window, cx| {
                this.open_variants(this.cursor, window, cx);
            }))
            .child(
                canvas(move |b, _, _| height.set(b.size.height), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(rows)
            .children(empty)
            .into_any_element()
    }

    /// The preview footer: the hovered or keyboard emoji (the grid's first with neither), its
    /// name and shortcode, hidden from the tree; and the skin-tone button.
    pub(super) fn footer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let keyboard = self.grid_focus.is_focused(window).then_some(self.cursor);
        let shown: Option<Ref> = self
            .hovered
            .or(keyboard)
            .or(Some(0))
            .and_then(|n| self.grid.cell(n))
            .map(|(_, _, c)| c.shown);
        let preview = shown.and_then(|r| Some((r, catalog().get(r)?)));
        let info = preview.map(|(r, emoji)| {
            let playback = self.preview_of(r);
            let props = EmojiProps {
                playback: Some(playback),
                ..EmojiProps::still(EmojiSize::Preview)
            };
            let art = animated_emoji("emoji-preview", emoji.text.to_string(), props, window, cx);
            let words = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .type_style(&theme.text.small)
                        .text_color(theme.colors.text_primary)
                        .truncate()
                        .child(emoji.name.to_string()),
                )
                .children(emoji.shortcode().map(|code| {
                    div()
                        .type_style(&theme.text.caption)
                        .text_color(theme.colors.text_muted)
                        .truncate()
                        .child(code.to_owned())
                }));
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(theme.space.s2)
                .child(art)
                .child(words)
        });
        let tones = matches!(self.aside.or(self.aside_drawn), Some(Aside::Tones { .. }))
            .then(|| self.aside(window, cx))
            .flatten()
            .map(|popover| {
                div()
                    .absolute()
                    .bottom_full()
                    .right_0()
                    .mb(theme.space.s1)
                    .child(popover)
            });
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(theme.space.s2)
            .pt(theme.space.s2)
            .border_t(theme.line.divider)
            .border_color(theme.colors.border_subtle)
            .children(info)
            .child(self.skin_button(window, cx))
            .children(tones)
            .into_any_element()
    }

    /// The skin-tone button: ✋ in your tone, "Skin tone: medium", expanded while open.
    fn skin_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Arc::clone(cx.theme());
        let tone = prefs::get(cx).tone();
        let open = matches!(self.aside, Some(Aside::Tones { .. }));
        let layers = crate::button::style::layers(ButtonStyle::Ghost, false, &theme);
        let toggle = cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
            if matches!(this.aside, Some(Aside::Tones { .. })) {
                this.close_aside(window, cx);
            } else {
                this.open_tones(window, cx);
            }
        });
        let press = Press::default()
            .focusable(&self.tone_focus)
            .popup(Popup::Dialog)
            .expanded(open)
            .on_click(toggle);
        let hand = emoji_still(tone.hand(), EmojiSize::Menu, window, cx);
        let el = div()
            .id("emoji-skin-tone")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(theme.size.tool)
            .rounded(theme.radius.sm)
            .role(Role::Button)
            .aria_label(SharedString::from(format!("Skin tone: {}", tone.word())))
            .child(hand);
        press.wire(el, &layers, window, cx).into_any_element()
    }

    /// The variants popover, under its cell's row (over it near the grid's foot), inside the
    /// panel's padding.
    fn variants_at(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(Aside::Variants { cell, .. }) = self.aside.or(self.aside_drawn) else {
            return None;
        };
        let theme = Arc::clone(cx.theme());
        let rows = self
            .variants_grid(cell)
            .lines()
            .len()
            .saturating_sub(1)
            .max(1);
        let tall = theme.size.emoji_cell * rows as f32 + theme.space.s1 * 2.;
        let panel = self.panel.get();
        let row = self.list.bounds_for_item(self.grid.line_of(cell))?;
        let below = row.bottom() - panel.top();
        let top = if below + tall > panel.size.height {
            row.top() - panel.top() - tall
        } else {
            below
        };
        let popover = self.aside(window, cx)?;
        Some(
            div()
                .absolute()
                .top(top)
                .left(theme.space.s3)
                .child(popover)
                .into_any_element(),
        )
    }
}

/// Line `ix` of the grid's list: a heading (a row with a row header named by it) or a row of
/// cells.
fn line(
    grid: &Grid,
    ix: usize,
    at: Draw,
    picker: &WeakEntity<EmojiPicker>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    match grid.lines().get(ix).copied() {
        Some(Line::Heading(section)) => {
            let heading = grid
                .sections()
                .get(section)
                .map_or("", |s| s.kind.heading());
            // A row of its own holding one row header: the list lays its lines out side by
            // side, so a heading can't hold its rows as a row group would.
            div()
                .id(("emoji-heading", section))
                .role(Role::Row)
                .pt(theme.space.s2)
                .pb(theme.space.s1)
                .type_style(&theme.text.caption)
                .text_color(theme.colors.text_muted)
                .child(
                    div()
                        .id(("emoji-heading-name", section))
                        .role(Role::RowHeader)
                        .aria_label(heading)
                        .child(heading),
                )
                .into_any_element()
        }
        Some(Line::Row {
            section,
            first,
            len,
        }) => {
            let size = grid.sections().get(section).map_or(0, |s| s.cells.len());
            let cells: Vec<AnyElement> = (first..first + len)
                .map(|n| cell(grid, n, size, at, picker, &theme, window, cx))
                .collect();
            div()
                .id(("emoji-row", ix))
                .role(Role::Row)
                .flex()
                .children(cells)
                .into_any_element()
        }
        None => div().into_any_element(),
    }
}

/// Cell `n`: a grid cell named by its CLDR name (with its tone) and its place in its group,
/// its still at `size-emoji-picker`; `bg-hover` under the pointer and as the keyboard's cell,
/// which also shows `ring-focus` (row 58: at once).
#[allow(clippy::too_many_arguments)]
fn cell(
    grid: &Grid,
    n: usize,
    of: usize,
    at: Draw,
    picker: &WeakEntity<EmojiPicker>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some((emoji, place, section)) = grid
        .cell(n)
        .and_then(|(section, place, c)| Some((catalog().get(c.shown)?, place, section)))
    else {
        return div().into_any_element();
    };
    let category = grid
        .sections()
        .get(section)
        .map_or("", |s| s.kind.heading());
    let current = n == at.cursor;
    let still = emoji_still(emoji.text.to_string(), EmojiSize::Picker, window, cx);
    let (hover, pick, variants) = (picker.clone(), picker.clone(), picker.clone());
    cell_box(("emoji-cell", n), theme)
        .debug_selector(move || format!("emoji-cell-{n}"))
        .role(Role::GridCell)
        .aria_label(SharedString::from(emoji.name.to_string()))
        .aria_description(category)
        .aria_position_in_set(place + 1)
        .aria_size_of_set(of)
        .when(current && at.focused, |d| d.aria_active_descendant())
        .when(current && at.keyboard, |d| d.bg(theme.colors.bg_hover))
        .when(current && at.ringed, |d| {
            d.shadow(theme.shadow.ring_focus.clone())
        })
        .on_hover(move |on, _, cx| {
            hover.update(cx, |p, cx| p.hover(n, *on, cx)).ok();
        })
        .on_click(move |_, window, cx| {
            pick.update(cx, |p, cx| p.pick(n, false, window, cx)).ok();
        })
        .on_mouse_down(MouseButton::Right, move |_, window, cx| {
            cx.stop_propagation();
            variants
                .update(cx, |p, cx| p.open_variants(n, window, cx))
                .ok();
        })
        .child(still)
        .into_any_element()
}
