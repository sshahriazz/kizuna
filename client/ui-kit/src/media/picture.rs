//! The picture: what screens draw an image with instead of GPUI's `img()` (docs/04 §9.10
//! "Image attachment", avatar pictures, link-card images). It asks the app's picture cache for
//! its source at the size it is drawn, in device pixels, so the decode is never bigger than
//! what shows, and draws what the cache has:
//!
//! - **Decoded:** the picture in its box with its own corners (GPUI clips to rectangles, so
//!   the image is rounded itself), and the `line-edge` hairline in `border-subtle` when asked.
//!   A picture that replaces its loading block fades in once (§7.3 row 20, instant under
//!   reduce motion); one already decoded when it is first drawn shows at once.
//! - **Loading:** K19's pulsing skeleton block (§9.8) in the picture's own corners, since it
//!   stands in for the picture; or, given one ([`Picture::stand_in`]), its BlurHash's colours. An attachment's shows after `delay-pending` (§9.8's rule for
//!   skeletons; §9.10 says only "a skeleton block"), so a quick load never flashes it; an
//!   avatar's shows at once ([`Picture::block_at_once`], §9.7). While another size of the same
//!   picture is decoded (the window moved to another display), that one is drawn instead.
//! - **Failed:** the caller's fallback (an avatar's initials), else a well with the photo icon,
//!   "Couldn't load the image." and a Small soft "Try again" with `refresh` (§9.8's inline
//!   error), or the icon alone where the box is too small for the words (its name says it).

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Corners, Div, ElementId, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Pixels, RenderImage, RenderOnce, Role, SharedString, Size, Stateful,
    StatefulInteractiveElement as _, Styled, StyledImage as _, Window, div, img,
};

use super::source::{Fit, MediaSource};
use super::store::{self, Shown};
use crate::button::{ButtonStyle, button};
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::motion::{Presence, choreography};
use crate::status::skeleton_block::{self, Corners as BlockCorners};
use crate::text::secondary;
use crate::traits::{Clickable as _, Sizable as _, Size as ControlSize};
use crate::{ActiveTheme as _, Theme};

/// What a picture still loading is described as.
const LOADING: &str = "Loading";
/// What a picture that couldn't load says (docs/04 §9.10).
const FAILED: &str = "Couldn't load the image.";
/// Its action.
const TRY_AGAIN: &str = "Try again";

/// A picture `size` logical pixels from `source`, element `id`: covering its box, with
/// `radius-md` corners, decorative until [`Picture::label`] names it.
#[must_use]
pub fn picture(id: impl Into<ElementId>, source: &MediaSource, size: Size<Pixels>) -> Picture {
    Picture {
        id: id.into(),
        source: source.clone(),
        size,
        fit: Fit::Cover,
        corners: None,
        hairline: false,
        at_once: false,
        label: None,
        fallback: None,
        on_retry: None,
        held: false,
        while_loading: None,
        stand_in: None,
        fluid: false,
    }
}

/// What a failed picture shows in its box instead of the notice.
type Fallback = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;
/// What a loading picture shows in its box instead of the skeleton block.
type WhileLoading = Box<dyn FnOnce() -> AnyElement>;
/// What runs after "Try again".
type OnRetry = Rc<dyn Fn(&mut Window, &mut App)>;

/// A picture drawn through the app's picture cache; build it with [`picture`].
#[derive(IntoElement)]
pub struct Picture {
    id: ElementId,
    source: MediaSource,
    size: Size<Pixels>,
    fit: Fit,
    corners: Option<Corners<Pixels>>,
    hairline: bool,
    at_once: bool,
    label: Option<SharedString>,
    fallback: Option<Fallback>,
    on_retry: Option<OnRetry>,
    held: bool,
    while_loading: Option<WhileLoading>,
    stand_in: Option<MediaSource>,
    fluid: bool,
}

/// What a picture keeps between frames: whether it was last drawn loading, and its fade in.
#[derive(Default)]
struct Kept {
    loading: bool,
    fade: Option<Presence>,
}

impl Picture {
    /// How it fills its box: [`Fit::Cover`] (the default) or [`Fit::Contain`].
    #[must_use]
    pub const fn fit(mut self, fit: Fit) -> Self {
        self.fit = fit;
        self
    }

    /// Every corner `radius` (an avatar's `corner-avatar`, a link card's `radius-sm`).
    #[must_use]
    pub fn rounded(mut self, radius: Pixels) -> Self {
        self.corners = Some(Corners::all(radius));
        self
    }

    /// Each corner its own radius: a tile of a grid rounds only its outer corners.
    #[must_use]
    pub const fn corners(mut self, corners: Corners<Pixels>) -> Self {
        self.corners = Some(corners);
        self
    }

    /// The `line-edge` hairline in `border-subtle` round it, as an attachment has, so a
    /// picture as light as the page keeps its edge.
    #[must_use]
    pub const fn hairline(mut self) -> Self {
        self.hairline = true;
        self
    }

    /// Its loading block shows from the first frame, not after `delay-pending`: an avatar's
    /// picture (docs/04 §9.7, "while it loads, a `bg-control` block in the avatar's shape").
    #[must_use]
    pub const fn block_at_once(mut self) -> Self {
        self.at_once = true;
        self
    }

    /// Not decoration: an image screen readers hear as `alt`.
    #[must_use]
    pub fn label(mut self, alt: impl Into<SharedString>) -> Self {
        self.label = Some(alt.into());
        self
    }

    /// What shows in its box if it can't be loaded, instead of the notice: an avatar's
    /// initials.
    #[must_use]
    pub fn fallback(
        mut self,
        fallback: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.fallback = Some(Box::new(fallback));
        self
    }

    /// Called after "Try again" has cleared the failure (the picture loads again when next
    /// drawn): the place to fetch the bytes again, if they never arrived.
    #[must_use]
    pub fn on_retry(mut self, on_retry: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Rc::new(on_retry));
        self
    }

    /// What shows in its box while it loads, in place of the skeleton block, once decoded: a
    /// BlurHash's colours ([`super::blurhash::stand_in`]).
    #[must_use]
    pub fn stand_in(mut self, stand_in: Option<MediaSource>) -> Self {
        self.stand_in = stand_in;
        self
    }

    /// What shows in its box while it loads, in place of the skeleton block: what stood there
    /// before it could be read (an avatar's initials). The picture then takes its place at once,
    /// with no fade in: nothing of the box is empty meanwhile.
    #[must_use]
    pub fn while_loading(mut self, shows: impl FnOnce() -> AnyElement + 'static) -> Self {
        self.while_loading = Some(Box::new(shows));
        self
    }

    /// Not to be read yet (`waiting`): drawn loading (its stand-in, else the skeleton block)
    /// and nothing asked of the cache, as an attachment waits for its download link.
    #[must_use]
    pub const fn waiting(mut self, waiting: bool) -> Self {
        self.held |= waiting;
        self
    }

    /// Fills the box it is put in (sized by its parent, which may shrink in a narrow pane)
    /// instead of being its own size; it is still decoded at its size.
    #[must_use]
    pub const fn fluid(mut self) -> Self {
        self.fluid = true;
        self
    }

    /// Held loading, whatever the cache has (the Gallery).
    #[must_use]
    pub(crate) const fn held_loading(mut self) -> Self {
        self.held = true;
        self
    }

    /// `name`, under this picture's id.
    fn child_id(&self, name: &'static str) -> ElementId {
        ElementId::NamedChild(Arc::new(self.id.clone()), SharedString::new_static(name))
    }
}

impl RenderOnce for Picture {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shown = if self.held {
            Shown::Loading { block: true }
        } else {
            store::request(&self.source, self.size, self.fit, window, cx)
        };
        let kept = window.use_keyed_state(self.child_id("kept"), cx, |_, _| Kept::default());
        let fade = kept.update(cx, |kept, _| {
            match &shown {
                Shown::Loading { .. } => {
                    kept.loading = self.while_loading.is_none();
                    kept.fade = None;
                }
                Shown::Ready(_) if kept.loading => {
                    kept.loading = false;
                    kept.fade = Some(Presence::new());
                }
                Shown::Ready(_) => {}
                Shown::Failed => *kept = Kept::default(),
            }
            kept.fade.clone()
        });
        let theme = Arc::clone(cx.theme());
        let corners = self
            .corners
            .unwrap_or_else(|| Corners::all(theme.radius.md));
        let frame = div().id(self.id.clone()).relative().overflow_hidden();
        let frame = rounded(
            if self.fluid {
                frame.size_full()
            } else {
                frame.flex_none().w(self.size.width).h(self.size.height)
            },
            corners,
        );
        match shown {
            Shown::Ready(image) => {
                let opacity = fade.map_or(1.0, |fade| {
                    let policy = choreography::first_load(&theme.motion).presence;
                    fade.sample(true, &policy, window, cx).opacity()
                });
                self.ready(frame.opacity(opacity), image, corners, &theme)
            }
            Shown::Loading { block } => {
                let stood_in = self.stand_in.as_ref().and_then(|stand_in| {
                    match store::request(stand_in, self.size, Fit::Cover, window, cx) {
                        Shown::Ready(image) => Some(image),
                        Shown::Loading { .. } | Shown::Failed => None,
                    }
                });
                if let Some(image) = stood_in {
                    let blur =
                        rounded(img(image).size_full().object_fit(ObjectFit::Cover), corners);
                    return named(frame.child(blur), self.label, Some(LOADING));
                }
                if let Some(shows) = self.while_loading {
                    return named(frame.child(shows()), self.label, Some(LOADING));
                }
                let frame = if block || self.at_once {
                    let id = self.child_id("block");
                    let corners = BlockCorners::Picture(corners);
                    let skeleton = skeleton_block::block(id, corners, window, cx);
                    frame.child(skeleton.size_full())
                } else {
                    frame
                };
                named(frame, self.label, Some(LOADING))
            }
            Shown::Failed => self.failed(frame, corners, &theme, window, cx),
        }
    }
}

impl Picture {
    fn ready(
        self,
        frame: Stateful<Div>,
        image: Arc<RenderImage>,
        corners: Corners<Pixels>,
        theme: &Theme,
    ) -> AnyElement {
        let fit = match self.fit {
            Fit::Cover => ObjectFit::Cover,
            Fit::Contain => ObjectFit::Contain,
        };
        // An id keeps an animated picture's frame between draws (GPUI's `img`).
        let picture = img(image)
            .size_full()
            .object_fit(fit)
            .id(self.child_id("img"));
        let frame = frame
            .child(rounded(picture, corners))
            .when(self.hairline, |f| {
                f.child(rounded(
                    div()
                        .absolute()
                        .inset_0()
                        .border(theme.line.edge)
                        .border_color(theme.colors.border_subtle),
                    corners,
                ))
            });
        named(frame, self.label, None)
    }

    fn failed(
        mut self,
        frame: Stateful<Div>,
        corners: Corners<Pixels>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if let Some(fallback) = self.fallback.take() {
            let fallback = fallback(window, cx);
            return named(frame.child(fallback), self.label, Some(FAILED));
        }
        let (c, s) = (&theme.colors, &theme.space);
        let well = rounded(
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(s.s2)
                .p(s.s3)
                .bg(c.bg_sunken)
                .border(theme.line.divider)
                .border_color(c.border_subtle),
            corners,
        )
        .child(
            icon(Icon::Photo)
                .icon_size(IconSize::Lg)
                .color(IconColor::Muted),
        );
        // Room for the words and the button: the icon, a line or two and a small control.
        let roomy = self.size.height >= theme.size.control_sm * 4.0
            && self.size.width >= theme.size.control_sm * 5.0;
        if !roomy {
            let (label, description) = match self.label {
                Some(alt) => (alt, Some(FAILED)),
                None => (SharedString::new_static(FAILED), None),
            };
            return named(frame.child(well), Some(label), description);
        }
        let view = window.current_view();
        let focus = window
            .use_keyed_state(self.child_id("retry"), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let (source, on_retry) = (self.source, self.on_retry);
        let retry = button("try-again", TRY_AGAIN)
            .icon(Icon::Refresh)
            .variant(ButtonStyle::Soft)
            .size(ControlSize::Small)
            .focusable(&focus)
            .on_click(move |_, window, cx| {
                store::retry(&source, cx);
                if let Some(on_retry) = &on_retry {
                    on_retry(window, cx);
                }
                cx.notify(view);
            });
        let label = self
            .label
            .unwrap_or_else(|| SharedString::new_static(FAILED));
        frame
            .role(Role::Group)
            .aria_label(label)
            .child(
                well.child(div().text_center().child(secondary(FAILED)))
                    .child(retry),
            )
            .into_any_element()
    }
}

/// `frame` as an image screen readers hear as `label`, `description` beside it; decoration
/// without a label.
fn named(
    frame: Stateful<Div>,
    label: Option<SharedString>,
    description: Option<&'static str>,
) -> AnyElement {
    match label {
        Some(label) => frame
            .role(Role::Image)
            .aria_label(label)
            .when_some(description, |f, d| f.aria_description(d))
            .into_any_element(),
        None => frame.into_any_element(),
    }
}

/// `element` with `corners`.
fn rounded<E: Styled>(element: E, corners: Corners<Pixels>) -> E {
    element
        .rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right)
        .rounded_br(corners.bottom_right)
        .rounded_bl(corners.bottom_left)
}
