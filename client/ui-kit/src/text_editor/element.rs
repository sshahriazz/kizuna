//! The element that draws the editor: it shapes the text at the width it gets (growing with
//! it, up to a maximum height, then scrolling inside), keeps the caret in view, paints the
//! blocks' fills, the selection, the text and the caret, and hands GPUI the input handler.
//! Every colour and length is read from the theme as it draws.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AvailableSpace, Bounds, ContentMask, Element, ElementId, ElementInputHandler, Entity,
    GlobalElementId, InspectorElementId, LayoutId, Pixels, ShapedLine, Style, TextAlign, TextRun,
    Window, fill, point, px, relative, size,
};
use kizuna_rich_text::Block;

use super::layout::{Laid, Lengths, Metrics, shape};
use super::sources::{Fonts, Source, sources};
use super::{MaxHeight, TextEditor};
use crate::ActiveTheme as _;
use crate::responsive::WindowClass;

pub(super) struct EditorElement {
    view: Entity<TextEditor>,
}

impl EditorElement {
    pub const fn new(view: Entity<TextEditor>) -> Self {
        Self { view }
    }
}

pub(super) struct LayoutState {
    sources: Rc<Vec<Source>>,
    measured: Rc<RefCell<Option<Laid>>>,
    metrics: Metrics,
    lengths: Lengths,
}

pub(super) struct PaintState {
    laid: Rc<Laid>,
    caret: Option<Bounds<Pixels>>,
    selection: Vec<Bounds<Pixels>>,
    placeholder: Option<ShapedLine>,
}

impl Element for EditorElement {
    type RequestLayoutState = LayoutState;
    type PrepaintState = PaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayoutState) {
        let theme = Arc::clone(cx.theme());
        let style = window.text_style();
        let rem = window.rem_size();
        let view = self.view.read(cx);
        let metrics = Metrics {
            font_size: style.font_size.to_pixels(rem),
            code_size: theme.text.code.size,
            line_height: style.line_height_in_pixels(rem),
            wrap: view.editor.config().multiline,
        };
        let lengths = Lengths::of(&theme);
        let fonts = Fonts::new(style.font(), &theme);
        let sources = Rc::new(sources(
            &view.editor,
            &theme,
            &fonts,
            view.masked(),
            view.disabled,
        ));
        let min_height = metrics.line_height * view.min_lines;
        let viewport = window.viewport_size();
        let max_height = view.max_height.map(|max| {
            let share = match max {
                MaxHeight::Composer => theme.composer_max_fraction(WindowClass::of(window, cx)),
                MaxHeight::Share(share) => share,
            };
            (viewport.height * share).max(min_height)
        });
        let measured = Rc::new(RefCell::new(None));
        let mut layout = Style::default();
        layout.size.width = relative(1.0).into();
        let (src, out) = (Rc::clone(&sources), Rc::clone(&measured));
        let id = window.request_measured_layout(layout, move |known, available, window, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(w) => w,
                _ => viewport.width,
            });
            // A field can always shrink: asked for its smallest width, it answers 0, so it
            // never pushes a row past its container (it still measures its height at a
            // readable width).
            let reported = match (known.width, available.width) {
                (None, AvailableSpace::MinContent) => px(0.0),
                _ => width,
            };
            let laid = shape(&src, width, metrics, lengths, window);
            let mut height = laid.height.max(min_height);
            if let Some(max) = max_height {
                height = height.min(max);
            }
            *out.borrow_mut() = Some(laid);
            size(reported, height)
        });
        (
            id,
            LayoutState {
                sources,
                measured,
                metrics,
                lengths,
            },
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut LayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> PaintState {
        let mut laid = match state.measured.borrow_mut().take() {
            Some(laid) if laid.width == bounds.size.width => laid,
            _ => shape(
                &state.sources,
                bounds.size.width,
                state.metrics,
                state.lengths,
                window,
            ),
        };
        let view = self.view.read(cx);
        let editor = &view.editor;
        let sel = editor.selection();
        let caret_width = state.lengths.caret;
        let caret_point = match editor.preedit() {
            Some(p) => laid.line_of(p.at).map(|line| {
                let disp = line.map.to_display(p.at) + p.selected.end;
                laid.point_for_display(line, disp)
            }),
            None => laid.point_for(sel.head),
        };
        let lh = laid.line_height;
        // A disabled field shows its text alone: no caret, no selection.
        let caret = caret_point
            .filter(|_| !view.disabled && (sel.is_empty() || editor.preedit().is_some()))
            .map(|p| Bounds::new(p, size(caret_width, lh)));
        // A single-line field scrolls sideways to keep the caret in view.
        let mut scroll_x = view.scroll_x;
        if state.metrics.wrap {
            scroll_x = px(0.0);
        } else {
            let width = bounds.size.width;
            let text_width = laid
                .lines
                .first()
                .map_or(px(0.0), |l| l.wrapped.unwrapped_layout.width);
            if let Some(p) = caret_point {
                if p.x - scroll_x > width - caret_width {
                    scroll_x = p.x - width + caret_width;
                }
                if p.x < scroll_x {
                    scroll_x = p.x;
                }
            }
            scroll_x = scroll_x
                .min((text_width + caret_width - width).max(px(0.0)))
                .max(px(0.0));
        }
        // A field at its maximum height scrolls up and down; typing or moving the caret
        // brings the caret back into view.
        let visible = bounds.size.height;
        let mut scroll_y = view.scroll_y;
        if view.follow_caret
            && let Some(p) = caret_point
        {
            if p.y < scroll_y {
                scroll_y = p.y;
            }
            if p.y + lh > scroll_y + visible {
                scroll_y = p.y + lh - visible;
            }
        }
        scroll_y = scroll_y
            .min((laid.height - visible).max(px(0.0)))
            .max(px(0.0));
        let selection = if view.disabled || editor.preedit().is_some() {
            Vec::new()
        } else {
            laid.selection_rects(sel.range())
        };
        let placeholder = (editor.is_empty()
            && editor.preedit().is_none()
            && !view.placeholder.is_empty())
        .then(|| {
            let c = &cx.theme().colors;
            let run = TextRun {
                len: view.placeholder.len(),
                font: window.text_style().font(),
                color: if view.disabled {
                    c.text_disabled
                } else {
                    c.text_muted
                },
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window.text_system().shape_line(
                view.placeholder.clone(),
                state.metrics.font_size,
                &[run],
                None,
            )
        });
        laid.origin = bounds.origin;
        laid.scroll_x = scroll_x;
        laid.scroll_y = scroll_y;
        laid.visible_height = visible;
        PaintState {
            laid: Rc::new(laid),
            caret,
            selection,
            placeholder,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut LayoutState,
        state: &mut PaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.view.read(cx).focus.clone();
        let focused = focus.is_focused(window);
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );
        let theme = Arc::clone(cx.theme());
        let c = &theme.colors;
        let laid = Rc::clone(&state.laid);
        let lh = laid.line_height;
        let origin = bounds.origin - point(laid.scroll_x, laid.scroll_y);
        let at = |b: &Bounds<Pixels>| Bounds::new(b.origin + origin, b.size);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            paint_blocks(&laid, bounds, origin, window, cx);
            let highlight = if focused {
                c.text_selection
            } else {
                c.bg_control
            };
            for rect in &state.selection {
                window.paint_quad(fill(at(rect), highlight));
            }
            for line in &laid.lines {
                let o = point(origin.x + line.left, origin.y + line.top);
                if let Some(marker) = &line.marker {
                    let x = o.x - marker.width() - laid.lengths.marker_gap;
                    let _ = marker.paint(point(x, o.y), lh, TextAlign::Left, None, window, cx);
                }
                let _ = line
                    .wrapped
                    .paint_background(o, lh, TextAlign::Left, None, window, cx);
                let _ = line.wrapped.paint(o, lh, TextAlign::Left, None, window, cx);
            }
            if let Some(placeholder) = &state.placeholder {
                let left = laid.lines.first().map_or(px(0.0), |l| l.left);
                let _ = placeholder.paint(
                    point(origin.x + left, origin.y),
                    lh,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            if focused && let Some(caret) = &state.caret {
                window.paint_quad(fill(at(caret), c.text_primary));
            }
        });
        let (scroll_x, scroll_y) = (laid.scroll_x, laid.scroll_y);
        self.view.update(cx, |view, _| {
            view.layout = Some(laid);
            view.scroll_x = scroll_x;
            view.scroll_y = scroll_y;
            view.follow_caret = false;
        });
    }
}

/// The fills behind blocks: one `code-bg` plate (`radius-code`) per run of code lines, and a
/// `line-quote` bar in `border-strong` beside each quote line, in its inset.
fn paint_blocks(
    laid: &Laid,
    bounds: Bounds<Pixels>,
    origin: gpui::Point<Pixels>,
    window: &mut Window,
    cx: &App,
) {
    let theme = cx.theme();
    let lh = laid.line_height;
    let mut code: Option<(Pixels, Pixels)> = None;
    let plate = |top: Pixels, bottom: Pixels, window: &mut Window| {
        let rect = Bounds::new(
            point(bounds.left(), top),
            size(bounds.size.width, bottom - top),
        );
        window.paint_quad(fill(rect, theme.colors.code_bg).corner_radii(theme.radius.code));
    };
    for line in &laid.lines {
        let top = origin.y + line.top;
        let bottom = top + line.height(lh);
        match &line.block {
            Block::Code { .. } => {
                code = Some(code.map_or((top, bottom), |(start, _)| (start, bottom)));
            }
            other => {
                if let Some((start, end)) = code.take() {
                    plate(start, end, window);
                }
                if *other == Block::Quote {
                    let bar =
                        Bounds::new(point(origin.x, top), size(theme.line.quote, bottom - top));
                    window.paint_quad(fill(bar, theme.colors.border_strong));
                }
            }
        }
    }
    if let Some((start, end)) = code {
        plate(start, end, window);
    }
}
