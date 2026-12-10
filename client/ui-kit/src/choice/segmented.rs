//! The segmented control (docs/04 §9.2): a mode, a contrast, a density, a text size.
//!
//! A `size-control` track of `bg-control`, `radius-md`, inset `space-0-5`, holds options of
//! equal width (as wide as the widest), each `radius-sm`, padded `space-3`: a `body` label at
//! its button weight in `text-secondary`, with an optional `size-icon-md` icon `space-2` before
//! it. The chosen option sits on a raised plate (`bg-raised`, `shadow-button`) and reads
//! `text-primary`; an unchosen one under the pointer takes the `bg-hover` layer.
//!
//! To assistive technology it is a radio group: one Tab stop, ← → move and choose, wrapping
//! (§11.2). The plate moves to the new choice on `spring-snug` (§7.3 row 44).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, relative,
};

use super::glide::{self, Glide};
use super::rove;
use super::{OnChoose, style};
use crate::focus::Axis;
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::press::{Held, Looks, Press, Shadow, follow, picture};
use crate::traits::{Clickable as _, Disableable, Toggleable as _};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// One option of a segmented control. Build it with [`segment`].
#[derive(Debug, Clone)]
pub struct Segment {
    label: SharedString,
    icon: Option<Icon>,
    disabled: bool,
}

/// An option labelled `label`.
#[must_use]
pub fn segment(label: impl Into<SharedString>) -> Segment {
    Segment {
        label: label.into(),
        icon: None,
        disabled: false,
    }
}

impl Segment {
    /// `icon` before the label (`sun`, `moon`, `device-desktop` for a mode).
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl Disableable for Segment {
    /// Can't be chosen; still reached by the arrows, so it can be read.
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A segmented control. Build it with [`segmented`]; add options with
/// [`SegmentedControl::child`].
#[derive(IntoElement)]
pub struct SegmentedControl {
    id: ElementId,
    label: SharedString,
    options: Vec<Segment>,
    chosen: Option<usize>,
    on_change: Option<OnChoose>,
    disabled: bool,
    held: Option<Held>,
}

/// A segmented control heard as `label` ("Mode"), with element `id`.
#[must_use]
pub fn segmented(id: impl Into<ElementId>, label: impl Into<SharedString>) -> SegmentedControl {
    SegmentedControl {
        id: id.into(),
        label: label.into(),
        options: Vec::new(),
        chosen: None,
        on_change: None,
        disabled: false,
        held: None,
    }
}

impl SegmentedControl {
    /// Adds `option`.
    #[must_use]
    pub fn child(mut self, option: Segment) -> Self {
        self.options.push(option);
        self
    }

    /// Option `index` is the chosen one (`None`: none, and no plate).
    #[must_use]
    pub const fn chosen(mut self, index: Option<usize>) -> Self {
        self.chosen = index;
        self
    }

    /// Hears the option a click or an arrow key chooses. The caller keeps it.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Shows every option still in `held`, as pictures that take no input (the Gallery).
    #[must_use]
    pub const fn held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

impl Disableable for SegmentedControl {
    /// The whole control: out of the Tab order, every option unavailable.
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// The raised plate under the chosen option, `position` options from the first (between two
/// while it moves), one option wide. Its debug selector is `<id>-plate`.
fn plate(
    id: &ElementId,
    position: f32,
    count: usize,
    disabled: bool,
    theme: &Theme,
) -> impl IntoElement {
    let selector = format!("{id}-plate");
    let share = 1.0 / count.max(1) as f32;
    let shadow = if disabled {
        Shadow::None
    } else {
        Shadow::Button
    };
    div()
        .debug_selector(move || selector)
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(position * share))
        .w(relative(share))
        .rounded(theme.radius.sm)
        .bg(theme.colors.bg_raised)
        .shadow(shadow.of(theme).to_vec())
}

/// Option `index` (`segment`) drawn: live through `focus` and `choose`, or held still.
struct Drawn<'a> {
    id: &'a ElementId,
    index: usize,
    count: usize,
    chosen: bool,
    disabled: bool,
    reachable: bool,
}

fn option(
    segment: &Segment,
    at: &Drawn<'_>,
    live: Option<(&FocusHandle, &OnChoose)>,
    held: Option<Held>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let id = ElementId::NamedChild(Arc::new(at.id.clone()), segment.label.clone());
    let selector = format!("{}-{}", at.id, at.index);
    let el = div()
        .id(id)
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .justify_center()
        .gap(theme.space.s2)
        .h_full()
        .px(theme.space.s3)
        .rounded(theme.radius.sm)
        .type_style(&theme.text.body_button)
        .whitespace_nowrap();
    let layers = style::option(at.chosen, &theme);
    let mut press = Press::default()
        .disabled(at.disabled)
        .toggle_state(at.chosen)
        .focusable_when_disabled(at.reachable);
    if let Some((focus, _)) = live {
        press = press.focusable(focus);
    }
    let inherited = window.text_style().color;
    let (el, looks) = match held {
        Some(held) => {
            let (el, look) = picture(el, &segment.label, &layers, held, at.disabled, &theme);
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
                .role(Role::RadioButton)
                .aria_label(segment.label.clone())
                .aria_position_in_set(at.index + 1)
                .aria_size_of_set(at.count);
            (el, looks)
        }
    };
    let icon = segment.icon.map(|icon| {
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
    let el = el.children(icon).child(segment.label.clone());
    match (held, live) {
        (None, Some((_, choose))) => {
            let (choose, index) = (Rc::clone(choose), at.index);
            let press = press.on_click(move |_, window, cx| choose(index, window, cx));
            press.wire(el, &layers, window, cx).into_any_element()
        }
        _ => el.into_any_element(),
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let count = self.options.len();
        let live = self.held.is_none();
        let position = match (self.chosen, live) {
            (Some(chosen), true) => {
                let glide: gpui::Entity<Glide> = glide::glide(&self.id, window, cx);
                Some(glide::position(
                    &glide,
                    chosen,
                    theme.size.control,
                    window,
                    cx,
                ))
            }
            (chosen, _) => chosen.map(|c| c as f32),
        };
        let labels: Vec<SharedString> = self.options.iter().map(|o| o.label.clone()).collect();
        let rove = live.then(|| rove::rove(&self.id, labels, self.chosen, window, cx));
        let handles = rove
            .as_ref()
            .map(|r| rove::handles(r, cx))
            .unwrap_or_default();
        let enabled: Rc<[bool]> = self
            .options
            .iter()
            .map(|o| !(o.disabled || self.disabled))
            .collect();
        let choose = rove::chooser(self.on_change.clone(), enabled, self.chosen);
        let mut options = Vec::with_capacity(count);
        for (index, segment) in self.options.iter().enumerate() {
            let at = Drawn {
                id: &self.id,
                index,
                count,
                chosen: self.chosen == Some(index),
                disabled: self.disabled || segment.disabled,
                reachable: !self.disabled,
            };
            let focus = handles.get(index).map(|focus| (focus, &choose));
            options.push(option(segment, &at, focus, self.held, window, cx));
        }
        let plate = position.map(|p| plate(&self.id, p, count, self.disabled, &theme));
        // Equal columns (one `fr` each): sized to its content, each is as wide as the widest.
        let row = div()
            .relative()
            .grid()
            .grid_cols(u16::try_from(count.max(1)).unwrap_or(u16::MAX))
            .h_full()
            .children(plate)
            .children(options);
        let label = match self.held {
            Some(held) => held.label(&self.label),
            None => self.label.clone(),
        };
        let role = if live { Role::RadioGroup } else { Role::Group };
        let track = div()
            .id(self.id.clone())
            .role(role)
            .aria_label(label)
            .flex_none()
            .h(theme.size.control)
            .p(theme.space.s0_5)
            .rounded(theme.radius.md)
            .bg(theme.colors.bg_control)
            .child(row);
        match rove {
            Some(rove) if !self.disabled => {
                rove::keys(track, Axis::Horizontal, &rove, &choose, false).into_any_element()
            }
            _ => track.into_any_element(),
        }
    }
}
