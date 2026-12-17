//! Tabs (docs/04 §9.2): the tab list over a pane's or page's sections. The panel under it is
//! the caller's.
//!
//! A `size-tab` bar with a `line-divider` rule in `border-subtle` along its bottom, across the
//! whole width. Each tab is padded `space-3`, `space-1` from the next: a `body` label at its
//! button weight, `text-secondary` (`text-primary` when selected), with an optional
//! `size-icon-md` icon before it and an optional count after it (`caption` at its count weight,
//! tabular). Every tab has the same weight, so selecting one never shifts the others: the
//! colour and the bar carry the choice. The selected tab's bar is `line-selected` in
//! `accent-solid` along its bottom edge, as wide as the tab less its padding. Under the pointer
//! a tab takes the `bg-hover` layer (`radius-sm`) and its label turns `text-primary`; pressed,
//! `bg-pressed`, but the selected tab keeps `bg-hover`, where its bar keeps 3:1 (K25).
//!
//! One Tab stop (§11.2): ← → move and select (wrapping, as WAI-ARIA's tabs), Home and End jump
//! to the ends; a disabled tab is reached so it can be read, but isn't selected (§10.3). The bar
//! moves to the new tab on `spring-snug`, fitting its width as it goes (§7.3 row 44).
//!
//! **Icon tabs** ([`Tabs::icons`], the emoji picker's categories, §9.9): each tab a `size-tool`
//! square showing only its icon, `space-0-5` apart; its label is its name and its tooltip. A
//! tab list may have no tab selected ([`Tabs::unselected`]: the picker showing search results).

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::glide::{self, Glide};
use super::{OnChoose, rove, style};
use crate::focus::Axis;
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::overlay::{tip, tooltip};
use crate::press::{Held, Looks, Press, follow, picture};
use crate::traits::{Clickable as _, Disableable, Selectable as _};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// One tab. Build it with [`tab`].
#[derive(Debug, Clone)]
pub struct Tab {
    label: SharedString,
    icon: Option<Icon>,
    count: Option<SharedString>,
    disabled: bool,
}

/// A tab labelled `label`.
#[must_use]
pub fn tab(label: impl Into<SharedString>) -> Tab {
    Tab {
        label: label.into(),
        icon: None,
        count: None,
        disabled: false,
    }
}

impl Tab {
    /// `icon` before the label.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A count after the label ("Members 12"), heard with it.
    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count.to_string().into());
        self
    }
}

impl Disableable for Tab {
    /// Can't be selected; still reached by the arrows, so it can be read.
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A tab list. Build it with [`tabs`]; add tabs with [`Tabs::child`].
#[derive(IntoElement)]
pub struct Tabs {
    id: ElementId,
    label: SharedString,
    tabs: Vec<Tab>,
    selected: Option<usize>,
    icons: bool,
    on_change: Option<OnChoose>,
    held: Option<Held>,
}

/// A tab list heard as `label` ("Channel sections"), with element `id`; its first tab is
/// selected until [`Tabs::selected`] says otherwise.
#[must_use]
pub fn tabs(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Tabs {
    Tabs {
        id: id.into(),
        label: label.into(),
        tabs: Vec::new(),
        selected: Some(0),
        icons: false,
        on_change: None,
        held: None,
    }
}

impl Tabs {
    /// Adds `tab`.
    #[must_use]
    pub fn child(mut self, tab: Tab) -> Self {
        self.tabs.push(tab);
        self
    }

    /// Tab `index` is the selected one.
    #[must_use]
    pub const fn selected(mut self, index: usize) -> Self {
        self.selected = Some(index);
        self
    }

    /// No tab is selected (the emoji picker while it shows search results): no bar.
    #[must_use]
    pub const fn unselected(mut self) -> Self {
        self.selected = None;
        self
    }

    /// Icon tabs: `size-tool` squares showing only their icons, `space-0-5` apart, each named
    /// by its label, which is also its tooltip.
    #[must_use]
    pub const fn icons(mut self) -> Self {
        self.icons = true;
        self
    }

    /// Hears the tab a click or an arrow key selects. The caller keeps it, and shows its panel.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Shows every tab still in `held`, as pictures that take no input (the Gallery).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

/// The selected tab's bar: `line-selected` in `accent-solid` (`text-disabled` on a disabled
/// tab) along the bottom of what holds it. The caller places it across.
fn bar(disabled: bool, theme: &Theme) -> Div {
    let color = if disabled {
        theme.colors.text_disabled
    } else {
        theme.colors.accent_solid
    };
    div().absolute().bottom_0().h(theme.line.selected).bg(color)
}

/// How far the bar stops short of a tab's sides: its padding (none for an icon tab).
fn pad(icon_only: bool, theme: &Theme) -> Pixels {
    if icon_only {
        Pixels::ZERO
    } else {
        theme.space.s3
    }
}

/// Where tab `index` is drawn and what it is.
struct At<'a> {
    id: &'a ElementId,
    index: usize,
    count: usize,
    selected: bool,
    /// Its bar drawn inside it (the bar is at rest).
    bar: bool,
    /// An icon tab: its icon only, `size-tool` square.
    icon_only: bool,
}

fn one(
    tab: &Tab,
    at: &At<'_>,
    live: Option<(&FocusHandle, &OnChoose)>,
    held: Option<Held>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let id = ElementId::NamedChild(Arc::new(at.id.clone()), tab.label.clone());
    let selector = format!("{}-{}", at.id, at.index);
    let tip_id = id.clone();
    let el = div()
        .id(id)
        .debug_selector(move || selector)
        .relative()
        .flex()
        .items_center()
        .gap(theme.space.s2)
        .h_full()
        .rounded(theme.radius.sm)
        .type_style(&theme.text.body_button)
        .whitespace_nowrap()
        .map(|el| {
            if at.icon_only {
                el.justify_center().w(theme.size.tool)
            } else {
                el.px(theme.space.s3)
            }
        });
    let layers = style::tab(at.selected, &theme);
    let mut press = Press::default()
        .disabled(tab.disabled)
        .selected(at.selected)
        .focusable_when_disabled(true);
    if let Some((focus, _)) = live {
        press = press.focusable(focus);
    }
    let inherited = window.text_style().color;
    let name: SharedString = match &tab.count {
        Some(count) => format!("{} {count}", tab.label).into(),
        None => tab.label.clone(),
    };
    let (el, looks) = match held {
        Some(held) => {
            let (el, look) = picture(el, &name, &layers, held, tab.disabled, &theme);
            let looks = Looks {
                rest: look,
                hover: None,
                pressed: None,
                focus: None,
            };
            (el, looks)
        }
        None => {
            let looks = layers.resolve(press.status(window, cx), &theme);
            let el = el
                .role(Role::Tab)
                .aria_label(name)
                .aria_position_in_set(at.index + 1)
                .aria_size_of_set(at.count);
            (el, looks)
        }
    };
    let icon = tab.icon.map(|icon| {
        let svg = glyph(
            icon,
            false,
            IconSize::Md.of(&theme),
            inherited,
            Pose::REST,
            &theme,
        );
        follow(svg, &looks, inherited)
    });
    let count = tab
        .count
        .clone()
        .map(|count| div().type_style(&theme.text.caption_count).child(count));
    let pad = pad(at.icon_only, &theme);
    let el = el
        .children(icon)
        .when(!at.icon_only, |el| {
            el.child(tab.label.clone()).children(count)
        })
        .when(at.bar && at.selected, |el| {
            el.child(bar(tab.disabled, &theme).left(pad).right(pad))
        });
    match (held, live) {
        (None, Some((focus, choose))) => {
            let (choose, index) = (Rc::clone(choose), at.index);
            let press = press.on_click(move |_, window, cx| choose(index, window, cx));
            let el = press.wire(el, &layers, window, cx);
            if at.icon_only {
                let says = tip(tab.label.clone());
                tooltip(el, &tip_id, Some(focus), says, window, cx).into_any_element()
            } else {
                el.into_any_element()
            }
        }
        _ => el.into_any_element(),
    }
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let count = self.tabs.len();
        let selected = self.selected.map(|s| s.min(count.saturating_sub(1)));
        let live = self.held.is_none();
        let glide: Option<Entity<Glide>> = live.then(|| glide::glide(&self.id, window, cx));
        let position = match (&glide, selected) {
            (Some(glide), Some(selected)) => {
                glide::position(glide, selected, theme.size.tab, window, cx)
            }
            (_, selected) => selected.unwrap_or(0) as f32,
        };
        // While the bar moves it is drawn across the bar, between where the tabs were drawn;
        // at rest it is drawn inside the selected tab, so it follows any resize at once.
        let moving = glide
            .as_ref()
            .filter(|_| selected.is_some_and(|s| glide::moving(position, s)))
            .and_then(|g| glide::between(&glide::spans(g, cx), position, count));
        let labels: Vec<SharedString> = self.tabs.iter().map(|t| t.label.clone()).collect();
        let rove = live.then(|| rove::rove(&self.id, labels, selected, window, cx));
        let handles = rove
            .as_ref()
            .map(|r| rove::handles(r, cx))
            .unwrap_or_default();
        let enabled: Rc<[bool]> = self.tabs.iter().map(|t| !t.disabled).collect();
        let choose = rove::chooser(self.on_change.clone(), enabled, selected);
        let mut items = Vec::with_capacity(count);
        for (index, tab) in self.tabs.iter().enumerate() {
            let at = At {
                id: &self.id,
                index,
                count,
                selected: Some(index) == selected,
                bar: moving.is_none(),
                icon_only: self.icons,
            };
            let focus = handles.get(index).map(|focus| (focus, &choose));
            items.push(one(tab, &at, focus, self.held, window, cx));
        }
        let gap = if self.icons {
            theme.space.s0_5
        } else {
            theme.space.s1
        };
        let mut row = div().flex().items_center().gap(gap).h_full();
        if let Some(glide) = glide.clone() {
            row = row.on_children_prepainted(move |bounds: Vec<Bounds<Pixels>>, _, cx| {
                glide::keep_spans(&glide, &bounds, cx);
            });
        }
        let pad = pad(self.icons, &theme);
        let disabled = selected
            .and_then(|s| self.tabs.get(s))
            .is_some_and(|t| t.disabled);
        let gliding = moving.map(|(left, width)| {
            let selector = format!("{}-bar", self.id);
            bar(disabled, &theme)
                .debug_selector(move || selector)
                .left(left + pad)
                .w(width - pad * 2.0)
        });
        let rule = div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(theme.line.divider)
            .bg(theme.colors.border_subtle);
        let label = match self.held {
            Some(held) => held.label(&self.label),
            None => self.label.clone(),
        };
        let list = div()
            .id(self.id.clone())
            .role(if live { Role::TabList } else { Role::Group })
            .aria_label(label)
            .relative()
            .w_full()
            .h(if self.icons {
                theme.size.tool
            } else {
                theme.size.tab
            })
            .child(rule)
            .child(row.children(items))
            .children(gliding);
        match rove {
            Some(rove) => {
                rove::keys(list, Axis::Horizontal, &rove, &choose, false).into_any_element()
            }
            None => list.into_any_element(),
        }
    }
}
