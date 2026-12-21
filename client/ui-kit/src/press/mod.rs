//! The press core: the one way the kit makes a surface pressable (docs/04 §10). Every
//! interactive component keeps a [`Press`] and wires its states through it, so all of them
//! answer the pointer and the keyboard alike; a screen never spells a state (so none of this
//! is in the prelude: kit components use `crate::press`).
//!
//! # The state order
//!
//! A component describes its look as [`Layers`], built in `render` from `cx.theme()`. The core
//! paints them in one order (§10.1), and `tests/state_order.rs` pins it, so a change that
//! reorders them fails:
//!
//! | # | Layer | Paints | Rule |
//! |---|---|---|---|
//! | 1 | The style | the component's own fill, edge, shadow and content | instance styles first |
//! | 2 | The value state | selected, on, chosen, error, a tint | replaces what it sets |
//! | 3 | The state layer | hover, or pressed (which replaces hover) | its fill is laid over 1–2 |
//! | 4 | The content | text and icons, in the colour the layers above set | |
//! | 5 | The focus ring | `ring-focus`, inset, with keyboard focus (any focus while rings are always shown) | over every shadow |
//! | 6 | Disabled | its own colours over 1, 2 and 4 | **last**: removes 3 and 5 |
//!
//! Hover and press are instant (§7.1 rows 39–41): no fade, no movement, no frame requests.
//! Pressed shows for the mouse and for Space or Enter held on the focused control. Busy keeps
//! hover and focus but shows nothing pressed and ignores presses, with the arrow cursor.
//!
//! # How it maps onto GPUI
//!
//! The resting look is the element's base style; hover, pressed and focus are GPUI's `hover`,
//! `active` and `focus_visible` refinements, each a complete look computed from layers 1–2.
//! GPUI applies them in its own order (focus-visible, then hover, then active, `div.rs`
//! `compute_style_internal`). Pressed sets every field hover sets, so it replaces hover whole.
//! Focus-visible and hover don't show together in GPUI 0.3.16: a key press turns hover off
//! (`Hitbox::is_hovered` in keyboard modality) and a mouse move or press turns focus-visible
//! off (`last_input_modality`); `tests/press_looks.rs` pins that. Two exceptions remain; in
//! both GPUI's later refinement (hover or active) replaces the ring's look for as long as the
//! pointer is at work, and the ring comes back when it lets go:
//! - a hitbox holding pointer capture stays hovered in keyboard modality (`window.rs`,
//!   `HitboxId::is_hovered`): splitters and sliders being dragged (K9, K21);
//! - the mouse held down on a control and then a key pressed: `active` and focus-visible
//!   both apply until the mouse comes up.
//!
//! While the person asked for **Always show focus rings** ([`crate::focus::rings_always`]) the
//! ring is GPUI's `focus` refinement instead of `focus_visible`, and a focused control's hover
//! and pressed looks carry the ring too ([`Looks::ringed`]), so pointer and ring show together
//! as §10.1's order says.
//!
//! Space or Enter held is kit state (`press/held.rs`): GPUI's `active` follows the mouse only.
//!
//! A text field is focusable but never pressed: it takes the core through
//! [`Press::wire_field`] (`press/field.rs`), with no hover, pressed or held state.
//!
//! Icons inside a control follow its content colour through [`follow`] (GPUI paints an SVG in
//! its own colour, never an inherited one), and the Gallery shows a transient state still with
//! [`picture`] (`press/picture.rs`).
//!
//! A control whose states show on a part inside it (a checkbox's box, a switch's track: its
//! label is part of the target, but hover, pressed and the ring belong to the box) is wired
//! with [`Press::ring_on_part`] and paints the part with [`part`] (`press/part.rs`).

mod field;
mod held;
mod live;
mod modal;
mod paint;
mod part;
mod picture;
mod region;
mod specimen;
mod wire;

use gpui::{A11ySubtreeBuilder, App, ClickEvent, FocusHandle, Window};

pub use live::{Politeness, live, spoken};
pub use modal::modal;
pub use paint::{Layers, Look, Looks, Paint, Shadow, Status};
pub use part::{part, ring_shown, still};
pub use picture::{GROUP, Held, follow, picture};
pub use region::busy_region;
pub use specimen::Specimen;
pub use wire::FocusRing;

use crate::traits::{Clickable, Disableable, Selectable, ToggleState, Toggleable};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type OnHover = Box<dyn Fn(&bool, &mut Window, &mut App)>;
type A11yChildren = Box<dyn FnOnce(&mut A11ySubtreeBuilder)>;

/// What a control opens ([`Press::popup`]): a menu (a menu button), a list box, or a dialog
/// (the add chip's emoji picker).
///
/// Screen readers hear the kind (`aria-haspopup`, set on the control's own node through the
/// accessibility slot, as the text editor's link button does) and whether it is collapsed or
/// expanded ([`Press::expanded`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popup {
    Menu,
    ListBox,
    Dialog,
}

impl Popup {
    /// Its `aria-haspopup` value.
    #[must_use]
    pub const fn has_popup(self) -> gpui::accesskit::HasPopup {
        match self {
            Self::Menu => gpui::accesskit::HasPopup::Menu,
            Self::ListBox => gpui::accesskit::HasPopup::Listbox,
            Self::Dialog => gpui::accesskit::HasPopup::Dialog,
        }
    }

    /// Marks `node` as opening this kind of popup.
    pub fn mark(self, node: &mut gpui::accesskit::Node) {
        node.set_has_popup(self.has_popup());
    }
}

/// What every interactive component holds besides its look: its focus, its states and its
/// handlers. Components implement the shared traits by handing the value on to it.
#[derive(Default)]
pub struct Press {
    focus: Option<FocusHandle>,
    disabled: bool,
    busy: bool,
    focusable_when_disabled: bool,
    /// Its looks and ring are drawn on a part inside it ([`part`]), not on itself.
    on_part: bool,
    shows_focus: bool,
    popup: Option<Popup>,
    expanded: bool,
    selected: Option<bool>,
    toggle: Option<ToggleState>,
    on_click: Option<OnClick>,
    on_hover: Option<OnHover>,
    a11y_children: Option<A11yChildren>,
}

impl Press {
    /// Takes keyboard focus through `focus` (a Tab stop, or a roving list's handle) and shows
    /// the focus ring while focus came from the keyboard.
    #[must_use]
    pub fn focusable(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Keeps the control focusable while disabled: a menu, list box or tab item stays
    /// reachable by the arrow keys so it can be read, but does nothing (§10.3). Other
    /// controls leave the Tab order when disabled.
    #[must_use]
    pub const fn focusable_when_disabled(mut self, focusable: bool) -> Self {
        self.focusable_when_disabled = focusable;
        self
    }

    /// Draws nothing of its own: its looks and its keyboard ring belong to a part inside it,
    /// painted with [`part`] (a checkbox's box, a switch's track, §10.3), while it keeps the
    /// role, the name, the focus, the clicks and Space or Enter held for the whole row, its label
    /// included. Wire it with layers that set its content colour only.
    #[must_use]
    pub const fn ring_on_part(mut self) -> Self {
        self.on_part = true;
        self
    }

    /// Draws the keyboard focus ring at rest although focus sits on an ancestor that names
    /// this control its active descendant: a list box's current option, whose list keeps focus
    /// (§10.3, *Rows*: the ring inside the row). Pass whether focus came from the keyboard.
    /// Disabled removes it, as it removes every ring.
    #[must_use]
    pub const fn shows_focus(mut self, shows: bool) -> Self {
        self.shows_focus = shows;
        self
    }

    /// It opens `popup` (a menu button): screen readers hear it collapsed, or expanded while
    /// the popup is open ([`Press::expanded`]).
    #[must_use]
    pub const fn popup(mut self, popup: Popup) -> Self {
        self.popup = Some(popup);
        self
    }

    /// Its popup ([`Press::popup`]) is open.
    #[must_use]
    pub const fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// Its action is on its way (§10.2, *Loading*): announced as busy, presses ignored at
    /// once, focus and hover kept, nothing shown pressed.
    #[must_use]
    pub const fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Hears the pointer come onto it (`true`) or leave. GPUI takes one hover listener per
    /// element, so the core forwards this one.
    #[must_use]
    pub fn on_hover(mut self, listener: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Box::new(listener));
        self
    }

    /// Adds synthetic accessibility children (a text field's runs). GPUI gives an element one
    /// such closure and the core uses it for the disabled and busy marks, so a component adds
    /// its own here and the core runs both.
    #[must_use]
    pub fn a11y_children(
        mut self,
        children: impl FnOnce(&mut A11ySubtreeBuilder) + 'static,
    ) -> Self {
        self.a11y_children = Some(Box::new(children));
        self
    }

    #[must_use]
    pub const fn is_disabled(&self) -> bool {
        self.disabled
    }

    #[must_use]
    pub const fn is_busy(&self) -> bool {
        self.busy
    }

    #[must_use]
    pub fn is_selected(&self) -> bool {
        self.selected.unwrap_or(false)
    }

    /// Where the control stands now, beyond the pointer: what [`Layers::resolve`] paints for.
    /// A component that paints parts of its own (its icons, through [`follow`]) resolves its
    /// layers with it, as [`Press::wire`] does.
    #[must_use]
    pub fn status(&self, window: &Window, cx: &mut App) -> Status {
        if self.disabled {
            Status::Disabled
        } else if self.busy {
            Status::Busy
        } else if self
            .focus
            .as_ref()
            .is_some_and(|f| held::is_held(f, window, cx))
        {
            Status::Held
        } else {
            Status::Ready
        }
    }

    /// The toggle's value (off for a component that isn't one).
    #[must_use]
    pub fn toggled(&self) -> ToggleState {
        self.toggle.unwrap_or_default()
    }
}

impl Disableable for Press {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Clickable for Press {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl Selectable for Press {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
}

impl Toggleable for Press {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.toggle = Some(state.into());
        self
    }
}
