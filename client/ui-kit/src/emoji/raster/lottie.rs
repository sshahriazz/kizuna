//! Lottie frames into a sprite sheet: `velato` evaluates each frame and hands its shapes to a
//! sink that draws them with `vello_cpu` (R1: `try_append`, so a bad file is skipped, not a
//! panic). One play is one full cycle from the rest frame round to it, at `emoji-fps` (Noto's
//! files are 60 fps, so every other frame at 30), wrapping past the file's last frame.

use velato::model::ImageAsset;
use vello_cpu::kurbo::{Affine, Rect, Shape, Stroke};
use vello_cpu::peniko::{self, ImageAlphaType};
use vello_cpu::{PaintType, Pixmap, RenderContext, Resources};

use crate::emoji::sheet::SheetLayout;
use crate::emoji::source::Drawn;

/// How closely curves are flattened, in device pixels.
const TOLERANCE: f64 = 0.1;

/// Draws velato's shapes into a `vello_cpu` context.
struct Sink<'a> {
    ctx: &'a mut RenderContext,
}

/// A brush as `vello_cpu` paints it; image brushes (Noto's emoji have none) are skipped.
fn paint(brush: &peniko::Brush) -> Option<PaintType> {
    match brush {
        peniko::Brush::Solid(color) => Some(PaintType::Solid(*color)),
        peniko::Brush::Gradient(gradient) => Some(PaintType::Gradient(gradient.clone())),
        peniko::Brush::Image(_) => None,
    }
}

impl velato::RenderSink for Sink<'_> {
    fn push_layer(
        &mut self,
        blend: impl Into<peniko::BlendMode>,
        alpha: f32,
        transform: Affine,
        shape: &impl Shape,
    ) {
        self.ctx.set_transform(transform);
        let clip = shape.to_path(TOLERANCE);
        self.ctx
            .push_layer(Some(&clip), Some(blend.into()), Some(alpha), None, None);
    }

    fn push_clip_layer(&mut self, transform: Affine, shape: &impl Shape) {
        self.ctx.set_transform(transform);
        self.ctx.push_clip_layer(&shape.to_path(TOLERANCE));
    }

    fn pop_layer(&mut self) {
        self.ctx.pop_layer();
    }

    fn draw(
        &mut self,
        stroke: Option<&Stroke>,
        transform: Affine,
        brush: &peniko::Brush,
        shape: &impl Shape,
    ) {
        let Some(paint) = paint(brush) else {
            return;
        };
        self.ctx.set_transform(transform);
        self.ctx.set_paint(paint);
        let path = shape.to_path(TOLERANCE);
        match stroke {
            Some(stroke) => {
                self.ctx.set_stroke(stroke.clone());
                self.ctx.stroke_path(&path);
            }
            None => self.ctx.fill_path(&path),
        }
    }

    fn draw_image(&mut self, _: &ImageAsset, _: Affine, _: f64) {}
}

/// How many cells one cycle of `comp` takes at `fps`.
pub(crate) fn cells(comp: &velato::Composition, fps: f32) -> u32 {
    let length = comp.frames.end - comp.frames.start;
    if fps <= 0.0 || length <= 0.0 || comp.frame_rate <= 0.0 {
        return 1;
    }
    let step = comp.frame_rate / f64::from(fps);
    ((length / step).round() as u32).max(1)
}

/// The file's frame shown in cell `cell` of a cycle starting at `rest`.
pub(crate) fn frame_at(comp: &velato::Composition, rest: f64, cell: u32, fps: f32) -> f64 {
    let (start, length) = (comp.frames.start, comp.frames.end - comp.frames.start);
    if length <= 0.0 || fps <= 0.0 {
        return rest;
    }
    let step = comp.frame_rate / f64::from(fps);
    start + ((rest - start) + f64::from(cell) * step).rem_euclid(length)
}

/// `comp` drawn `side` device pixels square: its rest frame alone, or (`sheet`) one cycle.
pub(crate) fn draw(
    comp: &velato::Composition,
    rest: f64,
    sheet: bool,
    side: u32,
    fps: f32,
) -> Option<Drawn> {
    let layout = if sheet {
        SheetLayout::new(cells(comp, fps), side)
    } else {
        SheetLayout::still(side)
    };
    let (w, h) = (
        u16::try_from(layout.width()).ok()?,
        u16::try_from(layout.height()).ok()?,
    );
    let mut ctx = RenderContext::new(w, h);
    let mut renderer = velato::Renderer::new();
    let extent = comp.width.max(comp.height).max(1) as f64;
    let scale = f64::from(layout.side) / extent;
    for cell in 0..layout.cells {
        let (x, y) = layout.origin(cell);
        let (x, y) = (f64::from(x), f64::from(y));
        let edge = f64::from(layout.side);
        ctx.set_transform(Affine::IDENTITY);
        ctx.push_clip_layer(&Rect::new(x, y, x + edge, y + edge).to_path(TOLERANCE));
        let place = Affine::translate((x, y)) * Affine::scale(scale);
        let frame = frame_at(comp, rest, cell, fps);
        let mut sink = Sink { ctx: &mut ctx };
        if let Err(e) = renderer.try_append(comp, frame, place, 1.0, &mut sink) {
            log::warn!("emoji: frame {frame} didn't evaluate: {e:?}");
        }
        ctx.set_transform(Affine::IDENTITY);
        ctx.pop_layer();
    }
    ctx.flush();
    let mut pixmap = Pixmap::new(w, h);
    ctx.render(&mut pixmap, &mut Resources::new());
    Some(Drawn {
        layout,
        rgba: pixels(pixmap),
    })
}

/// A pixmap's pixels as the picture cache takes them: RGBA, straight alpha.
pub(crate) fn pixels(pixmap: Pixmap) -> Vec<u8> {
    pixmap.take_rgba8(ImageAlphaType::Alpha)
}
