//! The file card (docs/04 §9.6 "Attachments"): a message's file that isn't drawn as an image.
//!
//! - **Card:** `bg-raised`, `border-edge` at `line-edge`, `radius-md`, `shadow-1`, padding
//!   `space-2-5` (`space-3` on the left), parts `space-3` apart, at most
//!   `size-attachment-max` wide. Hovered: level 2 and `border-strong` (§4.1).
//! - **Icon:** a tile at `size-control` with `radius-file-tile` corners, `file` in `info-text`
//!   on `info-bg`; or the file's poster (a video's preview) covering the same tile.
//! - **Name and details:** the name in `small` at its file-name weight, `text-primary`, cut in
//!   the middle; under it "PDF · 2.4 MB" in `caption` `text-muted`, tabular.
//! - **Download** (a `download` icon button at the end). While the file comes down, the details
//!   say how far ("1.2 of 4.8 MB"), a bar runs along the card's bottom and the button turns to
//!   an `x` that stops it. Once saved, the details say where with a "Show in Finder" link, and
//!   the button opens the file (`external-link`). Given up on, the details turn `danger-text`
//!   after `alert-circle`, with a "Try again" link.
//! - **Preview** (macOS): an `eye` button before it, and Space on the card, open the system's
//!   previewer ([`super::preview_file`]).
//! - **Play:** a video or audio may carry a disabled "Play" button saying why (playing in
//!   place needs the server's streaming; owner D4).
//!
//! Every state has the same two lines, so the card never changes height and the list never
//! jumps. The card is a group named by the caller; its buttons and links are Tab stops of
//! their own.

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use super::picture::picture;
use super::preview_file::{
    FilePreview, offered, preview_bar, preview_button, previewable, shown_look,
};
use super::source::{Fit, MediaSource};
use crate::button::{ButtonStyle, IconButtonSize, button, icon_button};
use crate::icon::{Icon, IconColor, IconSize, icon};
use crate::link::link;
use crate::status::progress_bar;
use crate::theme::{Elevation, Tone};
use crate::traits::{Clickable as _, Disableable as _, Sizable as _, Size as ControlSize};
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// What a pressed part of an attachment asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveAct {
    /// Download it (again, after a failure).
    Download,
    /// Stop the download under way.
    Stop,
    /// Open the saved file.
    Open,
    /// Show the saved file in its folder.
    Reveal,
}

/// How an attachment's download stands, as drawn.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveLook {
    /// Not downloaded.
    Idle,
    /// Coming down: how far (0–1) and the detail ("1.2 of 4.8 MB").
    Saving { fraction: f32, detail: SharedString },
    /// Saved: the detail ("Saved to Downloads").
    Saved { detail: SharedString },
    /// Given up on: why ("Couldn't download."), and whether trying again may help.
    Failed { why: SharedString, retry: bool },
}

/// The words of an attachment's controls, given by the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveWords {
    /// "Download report.pdf".
    pub download: SharedString,
    /// "Stop downloading report.pdf".
    pub stop: SharedString,
    /// The bar's name while it comes down ("Downloading report.pdf").
    pub progress: SharedString,
    /// "Open report.pdf".
    pub open: SharedString,
    /// "Show in Finder".
    pub reveal: SharedString,
    /// "Try again".
    pub try_again: SharedString,
}

/// What a pressed part does.
pub type OnSave = Rc<dyn Fn(SaveAct, &mut Window, &mut App)>;

/// A poster: where its bytes are, what stands in while it loads, and whether it waits.
type Poster = (MediaSource, Option<MediaSource>, bool);

/// A file card. Build it with [`file_card`].
#[derive(IntoElement)]
pub struct FileCard {
    id: ElementId,
    name: SharedString,
    details: SharedString,
    poster: Option<Poster>,
    look: SaveLook,
    words: SaveWords,
    on_save: Option<OnSave>,
    play: Option<(SharedString, SharedString)>,
    preview: Option<FilePreview>,
    a11y_label: Option<SharedString>,
}

/// A card for the file `name` with `details` under it ("PDF · 2.4 MB"), element `id`.
#[must_use]
pub fn file_card(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    details: impl Into<SharedString>,
) -> FileCard {
    FileCard {
        id: id.into(),
        name: name.into(),
        details: details.into(),
        poster: None,
        look: SaveLook::Idle,
        words: SaveWords::default(),
        on_save: None,
        play: None,
        preview: None,
        a11y_label: None,
    }
}

impl FileCard {
    /// Its poster (a video's preview) in place of the `file` tile, with what stands in while it
    /// loads (its BlurHash); `waiting` until it may be read (its download link is known).
    #[must_use]
    pub fn poster(
        mut self,
        source: MediaSource,
        stand_in: Option<MediaSource>,
        waiting: bool,
    ) -> Self {
        self.poster = Some((source, stand_in, waiting));
        self
    }

    /// How its download stands, the words of its controls, and what they do.
    #[must_use]
    pub fn save(mut self, look: SaveLook, words: SaveWords, on_save: OnSave) -> Self {
        self.look = look;
        self.words = words;
        self.on_save = Some(on_save);
        self
    }

    /// A disabled `label` ("Play") button saying `reason` (why it can't play here yet).
    #[must_use]
    pub fn play_soon(
        mut self,
        label: impl Into<SharedString>,
        reason: impl Into<SharedString>,
    ) -> Self {
        self.play = Some((label.into(), reason.into()));
        self
    }

    /// Its Preview (the system's previewer): a button, and Space on the card. None where the
    /// system has no previewer.
    #[must_use]
    pub fn preview(mut self, preview: Option<FilePreview>) -> Self {
        self.preview = preview;
        self
    }

    /// What screen readers hear for the card; its name and details when not given.
    #[must_use]
    pub fn a11y_label(mut self, label: impl Into<SharedString>) -> Self {
        self.a11y_label = Some(label.into());
        self
    }
}

/// `name` under `id`.
pub(super) fn part_id(id: &ElementId, name: &'static str) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), SharedString::new_static(name))
}

/// A Tab stop kept across frames for part `id`.
pub(super) fn tab_stop(id: &ElementId, window: &mut Window, cx: &mut App) -> gpui::FocusHandle {
    window
        .use_keyed_state(part_id(id, "focus"), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone()
}

/// A click handler doing `act` through `on_save`.
pub(super) fn doing(
    on_save: &OnSave,
    act: SaveAct,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let on_save = Rc::clone(on_save);
    move |_, window, cx| on_save(act, window, cx)
}

/// The end button for `look`: Download, Stop or Open.
pub(super) fn end_button(
    id: &ElementId,
    look: &SaveLook,
    words: &SaveWords,
    on_save: &OnSave,
    size: IconButtonSize,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (icon, label, act) = match look {
        SaveLook::Saving { .. } => (Icon::X, &words.stop, SaveAct::Stop),
        SaveLook::Saved { .. } => (Icon::ExternalLink, &words.open, SaveAct::Open),
        SaveLook::Idle | SaveLook::Failed { .. } => {
            (Icon::Download, &words.download, SaveAct::Download)
        }
    };
    let part = part_id(id, "save");
    let focus = tab_stop(&part, window, cx);
    icon_button(part, icon, label.clone())
        .box_size(size)
        .focusable(&focus)
        .on_click(doing(on_save, act))
        .into_any_element()
}

/// The line under an attachment's name (or under an image): its details at rest, how far
/// while it comes down, where it went with "Show in Finder" once saved, why it failed (in
/// `danger-text` after `alert-circle`) with "Try again" when that may help. `wrap`: under a
/// narrow image it wraps (its link onto the next line) instead of cutting the words; a card's
/// line keeps to one line, so the card never changes height.
pub(super) fn detail_line(
    id: &ElementId,
    look: &SaveLook,
    details: &SharedString,
    (words, on_save): (&SaveWords, Option<&OnSave>),
    wrap: bool,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let theme = Arc::clone(cx.theme());
    let (c, s, t) = (&theme.colors, &theme.space, &theme.text);
    let failed = matches!(look, SaveLook::Failed { .. });
    let shown = match look {
        SaveLook::Idle => details.clone(),
        SaveLook::Saving { detail, .. } | SaveLook::Saved { detail } => detail.clone(),
        SaveLook::Failed { why, .. } => why.clone(),
    };
    let mut detail = div()
        .flex()
        .items_center()
        .gap(s.s1)
        .min_w_0()
        .type_style(&t.caption.tabular())
        .text_color(if failed {
            theme.tone(Tone::Danger).text
        } else {
            c.text_muted
        })
        .when(failed, |el| {
            el.child(
                icon(Icon::AlertCircle)
                    .icon_size(IconSize::Sm)
                    .color(IconColor::Danger),
            )
        })
        .when(wrap, |el| el.flex_wrap())
        .child(div().min_w_0().when(!wrap, |el| el.truncate()).child(shown));
    let follow = match (look, on_save) {
        (SaveLook::Saved { .. }, Some(on)) => Some((&words.reveal, SaveAct::Reveal, on)),
        (SaveLook::Failed { retry: true, .. }, Some(on)) => {
            Some((&words.try_again, SaveAct::Download, on))
        }
        _ => None,
    };
    if let Some((words, act, on)) = follow {
        let part = part_id(id, "follow");
        let focus = tab_stop(&part, window, cx);
        detail = detail.child(
            link(part, words.clone())
                .standalone(true)
                .focusable(&focus)
                .on_click(doing(on, act)),
        );
    }
    detail
}

/// The `file` tile, or the poster on one.
fn tile(poster: Option<Poster>, theme: &Theme) -> AnyElement {
    let side = theme.size.control;
    match poster {
        Some((source, stand_in, waiting)) => picture("poster", &source, gpui::size(side, side))
            .fit(Fit::Cover)
            .rounded(theme.radius.file_tile)
            .stand_in(stand_in)
            .waiting(waiting)
            .into_any_element(),
        None => {
            let tone = theme.tone(Tone::Info);
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(side)
                .rounded(theme.radius.file_tile)
                .bg(tone.bg)
                .child(
                    icon(Icon::File)
                        .icon_size(IconSize::Md)
                        .color(IconColor::Info),
                )
                .into_any_element()
        }
    }
}

impl RenderOnce for FileCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Arc::clone(cx.theme());
        let (c, s, t) = (&theme.colors, &theme.space, &theme.text);
        let id = self.id;
        let label = self
            .a11y_label
            .unwrap_or_else(|| SharedString::from(format!("{}, {}", self.name, self.details)));
        let name = div()
            .min_w_0()
            .type_style(&t.small_file_name)
            .text_color(c.text_primary)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_middle()
            .child(self.name);
        let preview = offered(self.preview, window);
        let (shown, on_shown) = shown_look(
            &id,
            &self.look,
            self.on_save.as_ref(),
            preview.as_ref(),
            window,
            cx,
        );
        let detail = detail_line(
            &id,
            &shown,
            &self.details,
            (&self.words, on_shown.as_ref()),
            false,
            window,
            cx,
        );
        let play = self.play.map(|(words, reason)| {
            button(part_id(&id, "play"), words)
                .variant(ButtonStyle::Ghost)
                .size(ControlSize::Small)
                .disabled(true)
                .reason(reason)
        });
        let look_button = preview
            .as_ref()
            .map(|p| preview_button(&id, p, IconButtonSize::Default, window, cx));
        let end = self.on_save.as_ref().map(|on| {
            end_button(
                &id,
                &self.look,
                &self.words,
                on,
                IconButtonSize::Default,
                window,
                cx,
            )
        });
        let bar = match (&self.look, preview_bar(&self.look, preview.as_ref())) {
            (SaveLook::Saving { fraction, .. }, _) => {
                Some((self.words.progress.clone(), *fraction))
            }
            (_, coming) => coming,
        }
        .map(|(name, fraction)| {
            div()
                .absolute()
                .left(s.s3)
                .right(s.s2_5)
                .bottom(s.s1)
                .child(progress_bar(part_id(&id, "bar"), name, fraction))
        });
        let lifted = theme.elevation(Elevation::Lifted).to_vec();
        let strong = c.border_strong;
        let card = crate::card::raised(div(), Elevation::Sheet, &theme).id(id.clone());
        previewable(card, &id, preview.as_ref(), window, cx)
            .role(Role::Group)
            .aria_label(label)
            .relative()
            .flex()
            .items_center()
            .gap(s.s3)
            .min_w_0()
            .max_w(theme.size.attachment_max)
            .py(s.s2_5)
            .pr(s.s2_5)
            .pl(s.s3)
            .rounded(theme.radius.md)
            .hover(move |el| el.shadow(lifted.clone()).border_color(strong))
            .child(tile(self.poster, &theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(name)
                    .child(detail),
            )
            .children(play)
            .children(look_button)
            .children(end)
            .children(bar)
    }
}
