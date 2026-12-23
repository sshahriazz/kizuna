//! What a toast says (docs/04 §9.9 *Toast*): its message and tone, an action or two, and for
//! one that stands for someone's message a title and their picture.

use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window};

use crate::icon::{Icon, IconColor};
use crate::theme::Tone;

/// What a toast is about: nothing in particular, or a status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ToastTone {
    /// The overlay surface, no bar, no icon.
    #[default]
    Neutral,
    Success,
    Warning,
    /// An error: it stays until dismissed, and is read out at once.
    Danger,
    Info,
}

impl ToastTone {
    pub const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Success,
        Self::Warning,
        Self::Danger,
        Self::Info,
    ];

    /// Its status's colours (none when neutral).
    #[must_use]
    pub const fn tone(self) -> Option<Tone> {
        match self {
            Self::Neutral => None,
            Self::Success => Some(Tone::Success),
            Self::Warning => Some(Tone::Warning),
            Self::Danger => Some(Tone::Danger),
            Self::Info => Some(Tone::Info),
        }
    }

    /// Its icon, in its status's `-text` (none when neutral).
    #[must_use]
    pub const fn icon(self) -> Option<(Icon, IconColor)> {
        match self {
            Self::Neutral => None,
            Self::Success => Some((Icon::CircleCheck, IconColor::Success)),
            Self::Warning => Some((Icon::AlertTriangle, IconColor::Warning)),
            Self::Danger => Some((Icon::AlertCircle, IconColor::Danger)),
            Self::Info => Some((Icon::InfoCircle, IconColor::Info)),
        }
    }
}

/// Draws what stands before the words.
type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
/// What a press on it does.
pub(super) type Run = Rc<dyn Fn(&mut Window, &mut App)>;

/// A toast to show. Build it with [`toast`]; show it with [`Toaster::push`].
#[derive(Clone)]
pub struct Toast {
    pub(super) message: SharedString,
    pub(super) tone: ToastTone,
    pub(super) title: Option<SharedString>,
    pub(super) leading: Option<Draw>,
    pub(super) action: Option<(SharedString, Run)>,
    pub(super) other: Option<(SharedString, Run)>,
    pub(super) open: Option<Run>,
    stays: Option<bool>,
}

/// A toast saying `message` (what happened, and what to do if anything: "Message deleted.").
#[must_use]
pub fn toast(message: impl Into<SharedString>) -> Toast {
    Toast {
        message: message.into(),
        tone: ToastTone::Neutral,
        title: None,
        leading: None,
        action: None,
        other: None,
        open: None,
        stays: None,
    }
}

impl Toast {
    #[must_use]
    pub const fn tone(mut self, tone: ToastTone) -> Self {
        self.tone = tone;
        self
    }

    /// Its one action ("Undo", "View"): pressing it runs `run` and dismisses the toast.
    #[must_use]
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(run)));
        self
    }

    /// Under a title ("Mei Chen in #design"), in `strong` on one line; the message is then
    /// `text-secondary`, two lines at most, and the buttons go under both.
    #[must_use]
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Drawn before the words (the sender's picture), decorative: the title names them.
    #[must_use]
    pub fn leading(mut self, draw: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.leading = Some(Rc::new(draw));
        self
    }

    /// A second, quieter action before [`Toast::action`] ("Mark as read"): a ghost button.
    #[must_use]
    pub fn other_action(
        mut self,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.other = Some((label.into(), Rc::new(run)));
        self
    }

    /// A click on the words runs `run` and dismisses the toast. For the pointer only: what it
    /// opens must be reached by one of the buttons too.
    #[must_use]
    pub fn on_open(mut self, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(run));
        self
    }

    /// Stays until dismissed (`true`), or leaves after `delay-toast` (`false`). By default
    /// errors stay and the rest leave.
    #[must_use]
    pub const fn stays(mut self, stays: bool) -> Self {
        self.stays = Some(stays);
        self
    }

    #[must_use]
    pub const fn message(&self) -> &SharedString {
        &self.message
    }

    pub(super) const fn stays_put(&self) -> bool {
        match self.stays {
            Some(stays) => stays,
            None => matches!(self.tone, ToastTone::Danger),
        }
    }
}
