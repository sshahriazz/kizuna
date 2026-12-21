//! The picker's two small popovers (docs/04 §8.8.4 "Skin tones"; §7.3 rows 9 and 60), drawn on
//! the picker's own panel so they share its layer, its focus and its keys:
//!
//! - **Skin tones:** six `size-emoji-cell` choices above the skin-tone button, a radio group
//!   named "Skin tone" (row 60: as a popover, at `duration-small`). The arrows move and choose
//!   (WAI-ARIA's radio group) and every entry that takes a tone follows at once; Enter, Space
//!   or Esc close it and focus goes back to the button. The chosen one has `accent-subtle`, a
//!   `line-swatch` ring in `text-primary` and a `check` at `size-icon-xs` in its lower corner,
//!   so it never relies on colour.
//! - **Variants** of one cell (right-click, ⌥Enter, Shift+F10): every variant the picker data
//!   gives, in its order, rows of nine under the cell, a list box named after the emoji.
//!   Picking one inserts it and counts it in Frequently used; the default tone stays.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::model::{Cell, Grid, Kind, Section};
use super::{Aside, EmojiPicker};
use crate::emoji::catalog::{SkinTone, catalog};
use crate::emoji::{EmojiSize, emoji_still, prefs};
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::motion::{Presence, Toward, choreography};
use crate::overlay::{Kind as OverlayKind, surface};
use crate::traits::ToggleState;
use crate::{ActiveTheme as _, Dismiss, Theme};

impl EmojiPicker {
    /// Opens the skin tones above the skin-tone button, on the chosen one.
    pub(super) fn open_tones(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tone = prefs::get(cx).tone();
        let cursor = SkinTone::ALL.iter().position(|t| *t == tone).unwrap_or(0);
        self.open_aside(Aside::Tones { cursor }, window, cx);
    }

    /// Opens cell `cell`'s variants, if it has any.
    pub(super) fn open_variants(
        &mut self,
        cell: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.variants_grid(cell).is_empty() {
            return;
        }
        self.cursor = cell;
        self.open_aside(Aside::Variants { cell, cursor: 0 }, window, cx);
    }

    fn open_aside(&mut self, aside: Aside, window: &mut Window, cx: &mut Context<Self>) {
        self.aside = Some(aside);
        self.aside_drawn = Some(aside);
        self.aside_shown = Presence::new();
        window.focus(&self.aside_focus, cx);
        cx.notify();
    }

    /// Closes the open popover; focus goes back to what opened it.
    pub(super) fn close_aside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let back = match self.aside.take() {
            Some(Aside::Tones { .. }) => self.tone_focus.clone(),
            Some(Aside::Variants { .. }) => self.grid_focus.clone(),
            None => return,
        };
        window.focus(&back, cx);
        cx.notify();
    }

    /// The skin tones' keyboard choice: tone `cursor`, chosen at once.
    pub(super) fn tone_to(&mut self, cursor: usize, cx: &mut Context<Self>) {
        let cursor = cursor.min(SkinTone::ALL.len() - 1);
        self.aside = Some(Aside::Tones { cursor });
        self.aside_drawn = self.aside;
        self.set_tone(SkinTone::ALL[cursor], cx);
        cx.notify();
    }

    /// Cell `cell`'s variants as a grid of one section.
    pub(super) fn variants_grid(&self, cell: usize) -> Grid {
        let Some((_, _, c)) = self.grid.cell(cell) else {
            return Grid::default();
        };
        // The base first, then its variants (§8.8.4: 6, 18, 26 or 36 choices).
        let cells = catalog()
            .choices_of(c.base)
            .map(|(r, _)| Cell { shown: r, base: r })
            .collect();
        Grid::new(vec![Section {
            kind: Kind::Results,
            cells,
        }])
    }

    /// Picks variant `cursor` of cell `cell`.
    pub(super) fn pick_variant(
        &mut self,
        cell: usize,
        cursor: usize,
        stay: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, _, variant)) = self.variants_grid(cell).cell(cursor) else {
            return;
        };
        self.close_aside(window, cx);
        self.picked(variant.shown, variant.shown, stay, window, cx);
    }

    /// The open popover, drawn while it is open or fading out; `None` once it has gone.
    pub(super) fn aside(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let drawn = self.aside.or(self.aside_drawn)?;
        let theme = Arc::clone(cx.theme());
        let entrance = match drawn {
            Aside::Tones { .. } => choreography::skin_tones(&theme.motion, Toward::Up),
            Aside::Variants { .. } => choreography::popover(&theme.motion, Toward::Down),
        };
        let open = self.aside.is_some();
        let sample = self
            .aside_shown
            .sample(open, &entrance.presence, window, cx);
        if !sample.should_render() {
            self.aside_drawn = None;
            return None;
        }
        // The keyboard's place: ringed while its focus shows (Always show focus rings
        // included), lit (`bg-hover`) for keyboard focus only.
        let focused = self.aside_focus.is_focused(window);
        let ringed = focused && crate::focus::rings_shown(window, cx);
        let lit = focused && window.last_input_was_keyboard();
        // The panel holds focus, so it carries the group's role: its cursor is the active
        // descendant screen readers follow.
        let (role, label, body) = match drawn {
            Aside::Tones { cursor } => self.tones(cursor, ringed, window, cx),
            Aside::Variants { cell, cursor } => {
                self.variants(cell, cursor, (lit, ringed), window, cx)
            }
        };
        // Row 9 (row 60 for the tones): it moves in from its anchor's side as it fades in.
        let moved = entrance
            .travel
            .map(|t| t.offset(&sample))
            .unwrap_or_default();
        let panel = surface::surface(OverlayKind::Popover, &theme)
            .id("emoji-aside")
            .track_focus(&self.aside_focus)
            .role(role)
            .aria_label(label)
            .occlude()
            .relative()
            .left(moved.x)
            .top(moved.y)
            .p(theme.space.s1)
            .rounded(theme.radius.lg)
            .opacity(sample.opacity())
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.close_aside(window, cx)))
            .on_key_down(cx.listener(Self::on_aside_key))
            .child(body);
        Some(panel.into_any_element())
    }

    /// The six tones, `cursor` the keyboard's: the panel's role, name and body.
    fn tones(
        &self,
        cursor: usize,
        ringed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Role, SharedString, AnyElement) {
        let theme = Arc::clone(cx.theme());
        let chosen = prefs::get(cx).tone();
        let count = SkinTone::ALL.len();
        let choices = SkinTone::ALL.into_iter().enumerate().map(|(i, tone)| {
            let on = tone == chosen;
            let hand = emoji_still(tone.hand(), EmojiSize::Picker, window, cx);
            let choose = cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                this.set_tone(tone, cx);
                this.close_aside(window, cx);
            });
            cell_box(("emoji-tone", i), &theme)
                .role(Role::RadioButton)
                .aria_label(SharedString::from(tone.name()))
                .aria_toggled(ToggleState::from(on).accessible())
                .aria_position_in_set(i + 1)
                .aria_size_of_set(count)
                .when(i == cursor, |d| d.aria_active_descendant())
                .when(on, |d| d.bg(theme.colors.accent_subtle))
                .when(ringed && i == cursor, |d| {
                    d.shadow(theme.shadow.ring_focus.clone())
                })
                .child(hand)
                .when(on, |d| d.child(chosen_marks(&theme)))
                .on_click(choose)
                .into_any_element()
        });
        let body = div()
            .flex()
            .gap(theme.space.s0_5)
            .children(choices.collect::<Vec<_>>());
        (
            Role::RadioGroup,
            "Skin tone".into(),
            body.into_any_element(),
        )
    }

    /// Cell `cell`'s variants, `cursor` the keyboard's, `(lit, ringed)` how it shows: the
    /// panel's role, name and body.
    fn variants(
        &self,
        cell: usize,
        cursor: usize,
        (lit, ringed): (bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Role, SharedString, AnyElement) {
        let theme = Arc::clone(cx.theme());
        let grid = self.variants_grid(cell);
        let catalog = catalog();
        let name = self
            .grid
            .cell(cell)
            .and_then(|(_, _, c)| catalog.get(c.base))
            .map_or_else(String::new, |e| format!("Variants of {}", e.name));
        let count = grid.len();
        let options = (0..count).filter_map(|i| {
            let (_, _, variant) = grid.cell(i)?;
            let emoji = catalog.get(variant.shown)?;
            let pick = cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                this.pick_variant(cell, i, false, window, cx);
            });
            let still = emoji_still(emoji.text.to_string(), EmojiSize::Picker, window, cx);
            Some(
                cell_box(("emoji-variant", i), &theme)
                    .role(Role::ListBoxOption)
                    .aria_label(SharedString::from(emoji.name.to_string()))
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(count)
                    .when(i == cursor, |d| d.aria_active_descendant())
                    .when(lit && i == cursor, |d| d.bg(theme.colors.bg_hover))
                    .when(ringed && i == cursor, |d| {
                        d.shadow(theme.shadow.ring_focus.clone())
                    })
                    .child(still)
                    .on_click(pick)
                    .into_any_element(),
            )
        });
        let width = theme.size.emoji_cell * (super::COLUMNS.min(count.max(1)) as f32);
        let body = div()
            .flex()
            .flex_wrap()
            .w(width)
            .children(options.collect::<Vec<_>>());
        (Role::ListBox, name.into(), body.into_any_element())
    }
}

/// A `size-emoji-cell` cell at `radius-sm`, `bg-hover` under the pointer (row 58: at once).
pub(super) fn cell_box(id: (&'static str, usize), theme: &Theme) -> gpui::Stateful<gpui::Div> {
    let hover = theme.colors.bg_hover;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(theme.size.emoji_cell)
        .rounded(theme.radius.sm)
        .hover(move |s| s.bg(hover))
}

/// The chosen tone's marks: a `line-swatch` ring in `text-primary` inside the cell's edge and
/// a `check` at `size-icon-xs` in its lower corner.
fn chosen_marks(theme: &Theme) -> impl IntoElement {
    let check = glyph(
        Icon::Check,
        false,
        IconSize::Xs.of(theme),
        theme.colors.text_primary,
        Pose::REST,
        theme,
    );
    div()
        .absolute()
        .inset_0()
        .rounded(theme.radius.sm)
        .border(theme.line.swatch)
        .border_color(theme.colors.text_primary)
        .child(div().absolute().right_0().bottom_0().child(check))
}
