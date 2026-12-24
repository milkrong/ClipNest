//! Draws annotations. The preview and the exported PNG share this code, so
//! what the editor shows is what gets copied.
use crate::edit::{frame, Area, Color, Edit, Ink, Point};
use clipnest::history;
use cosmic_text::{
    Attrs, Buffer, Command, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight,
};
use fast_image_resize::{images::Image, FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::RgbaImage;
use std::sync::{Arc, Mutex};
use tiny_skia::{
    FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Rect, Stroke, Transform,
};

const TOO_LARGE: &str = "图片导出失败，请裁切后重试";

/// A decoded image and the color profile that its pixels need.
pub struct Source {
    pixels: RgbaImage,
    profile: Option<Vec<u8>>,
}

impl Source {
    pub fn decode(png: &[u8]) -> Option<Self> {
        Some(Self {
            pixels: history::decode(png)?.into_rgba8(),
            profile: history::color_profile(png),
        })
    }

    fn full(&self) -> Area {
        Area::of(self.pixels.width(), self.pixels.height())
    }

    /// Renders the edits at the source resolution.
    pub fn export(&self, edits: &[Edit]) -> Result<Vec<u8>, String> {
        let area = frame(self.full(), edits);
        let mut canvas = crop(&self.pixels, area).ok_or(TOO_LARGE)?;
        let origin = Transform::from_translate(-area.x, -area.y);
        for edit in edits {
            mark(&mut canvas, edit, origin);
        }
        let image = into_image(canvas).ok_or(TOO_LARGE)?;
        history::encode_tagged(&image.into(), self.profile.clone())
    }
}

/// The source and the resized copy behind the current preview.
pub struct Raster {
    source: Arc<Source>,
    base: Option<(Area, (u32, u32), Pixmap)>,
}

impl Raster {
    pub fn new(source: Arc<Source>) -> Self {
        Self { source, base: None }
    }

    pub fn full(&self) -> Area {
        self.source.full()
    }

    /// Renders `area` at `size` device pixels, with an unfinished edit on top.
    pub fn preview(
        &mut self,
        area: Area,
        size: (u32, u32),
        edits: &[Edit],
        pending: Option<&Edit>,
    ) -> Option<RgbaImage> {
        if self
            .base
            .as_ref()
            .is_none_or(|(a, s, _)| (*a, *s) != (area, size))
        {
            self.base = Some((area, size, resize(&self.source.pixels, area, size)?));
        }
        let mut canvas = self.base.as_ref()?.2.clone();
        let scale = Transform::from_translate(-area.x, -area.y)
            .post_scale(size.0 as f32 / area.width, size.1 as f32 / area.height);
        for edit in edits {
            mark(&mut canvas, edit, scale);
        }
        match pending {
            Some(Edit::Crop(clip)) => crop_guide(&mut canvas, area, *clip, scale),
            Some(edit) => mark(&mut canvas, edit, scale),
            None => {}
        }
        into_image(canvas)
    }
}

/// Loads system fonts ahead of the first label.
pub fn warm_up() {
    with_fonts(|_| ());
}

fn crop(source: &RgbaImage, area: Area) -> Option<Pixmap> {
    let (width, height) = area.pixels();
    let mut canvas = Pixmap::new(width, height)?;
    let view = image::imageops::crop_imm(source, area.x as u32, area.y as u32, width, height);
    for (pixel, target) in view.to_image().pixels().zip(canvas.pixels_mut()) {
        let [r, g, b, a] = pixel.0;
        *target = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Some(canvas)
}

/// Scales a whole image. Averaging every covered source pixel keeps small
/// text readable.
pub fn fit(source: &RgbaImage, size: (u32, u32)) -> Option<RgbaImage> {
    scale(source, Area::of(source.width(), source.height()), size)
}

fn resize(source: &RgbaImage, area: Area, size: (u32, u32)) -> Option<Pixmap> {
    crop(&scale(source, area, size)?, Area::of(size.0, size.1))
}

fn scale(source: &RgbaImage, area: Area, (width, height): (u32, u32)) -> Option<RgbaImage> {
    let source = Image::from_vec_u8(
        source.width(),
        source.height(),
        source.as_raw().clone(),
        PixelType::U8x4,
    )
    .ok()?;
    let mut target = Image::new(width, height, PixelType::U8x4);
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
        .crop(
            area.x.into(),
            area.y.into(),
            area.width.into(),
            area.height.into(),
        );
    Resizer::new().resize(&source, &mut target, &options).ok()?;
    RgbaImage::from_raw(width, height, target.into_vec())
}

fn into_image(canvas: Pixmap) -> Option<RgbaImage> {
    let (width, height) = (canvas.width(), canvas.height());
    RgbaImage::from_raw(width, height, canvas.take_demultiplied())
}

fn paint(color: Color) -> Paint<'static> {
    let [_, r, g, b] = color.rgb().to_be_bytes();
    solid(r, g, b, 255)
}

fn solid(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, a);
    paint.anti_alias = true;
    paint
}

fn stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }
}

fn rect(area: Area) -> Option<Rect> {
    Rect::from_xywh(area.x, area.y, area.width, area.height)
}

fn mark(canvas: &mut Pixmap, edit: &Edit, transform: Transform) {
    let (path, ink) = match edit {
        Edit::Crop(_) => return,
        Edit::Cover(area) => {
            if let Some(rect) = rect(*area) {
                // Whole source pixels, without a translucent edge.
                let mut paint = paint(Color::Black);
                paint.anti_alias = false;
                canvas.fill_rect(rect, &paint, transform, None);
            }
            return;
        }
        Edit::Text {
            at,
            text,
            area,
            ink,
        } => return label(canvas, *at, text, *area, *ink, transform),
        Edit::Rect(area, ink) => (rect(*area).map(PathBuilder::from_rect), ink),
        Edit::Ellipse(area, ink) => (rect(*area).and_then(PathBuilder::from_oval), ink),
        Edit::Arrow { start, end, ink } => (arrow(*start, *end, ink.size), ink),
        Edit::Pen(points, ink) => (pen(points), ink),
    };
    if let Some(path) = path {
        canvas.stroke_path(&path, &paint(ink.color), &stroke(ink.size), transform, None);
    }
}

fn arrow(start: Point, end: Point, size: f32) -> Option<Path> {
    let (dx, dy) = (end.x - start.x, end.y - start.y);
    let angle = dy.atan2(dx);
    let length = (dx.hypot(dy) * 0.48).min(size * 5.);
    let mut path = PathBuilder::new();
    path.move_to(start.x, start.y);
    path.line_to(end.x, end.y);
    for offset in [-0.52, 0.52] {
        path.move_to(end.x, end.y);
        path.line_to(
            end.x - length * (angle + offset).cos(),
            end.y - length * (angle + offset).sin(),
        );
    }
    path.finish()
}

fn pen(points: &[Point]) -> Option<Path> {
    let first = points.first()?;
    let mut path = PathBuilder::new();
    path.move_to(first.x, first.y);
    for p in points {
        path.line_to(p.x, p.y);
    }
    path.finish()
}

fn crop_guide(canvas: &mut Pixmap, area: Area, clip: Area, transform: Transform) {
    let (Some(outer), Some(inner)) = (rect(area), rect(clip)) else {
        return;
    };
    let mut shade = PathBuilder::new();
    shade.push_rect(outer);
    shade.push_rect(inner);
    if let Some(path) = shade.finish() {
        let paint = solid(5, 17, 22, 143);
        canvas.fill_path(&path, &paint, FillRule::EvenOdd, transform, None);
    }
    let pixel = 1. / transform.sx;
    canvas.stroke_path(
        &PathBuilder::from_rect(inner),
        &solid(255, 255, 255, 255),
        &stroke(2. * pixel),
        transform,
        None,
    );
    let mut thirds = PathBuilder::new();
    for t in [1. / 3., 2. / 3.] {
        thirds.move_to(clip.x + t * clip.width, clip.y);
        thirds.line_to(clip.x + t * clip.width, clip.y + clip.height);
        thirds.move_to(clip.x, clip.y + t * clip.height);
        thirds.line_to(clip.x + clip.width, clip.y + t * clip.height);
    }
    if let Some(path) = thirds.finish() {
        let paint = solid(255, 255, 255, 166);
        canvas.stroke_path(&path, &paint, &stroke(pixel), transform, None);
    }
}

struct Fonts {
    system: FontSystem,
    cache: SwashCache,
}

fn with_fonts<R>(run: impl FnOnce(&mut Fonts) -> R) -> R {
    static FONTS: Mutex<Option<Fonts>> = Mutex::new(None);
    let mut fonts = FONTS.lock().unwrap_or_else(|e| e.into_inner());
    run(fonts.get_or_insert_with(|| Fonts {
        system: FontSystem::new(),
        cache: SwashCache::new(),
    }))
}

/// A bitmap glyph such as an emoji: its position and image.
type Bitmap = (f32, f32, Pixmap);

/// One line of text with its top left corner at the origin.
#[derive(Default)]
struct Line {
    outline: Option<Path>,
    bitmaps: Vec<Bitmap>,
    width: f32,
    /// The lowest inked pixel.
    bottom: f32,
}

/// Families to try in order. Recent macOS releases ship PingFang in an outline
/// format that the rasterizer cannot read, so an older system font follows it.
const FAMILIES: &[Family] = if cfg!(target_os = "macos") {
    &[
        Family::Name("PingFang SC"),
        Family::Name("Hiragino Sans GB"),
        Family::Name("Heiti SC"),
    ]
} else if cfg!(windows) {
    &[
        Family::Name("Segoe UI"),
        Family::Name("Microsoft YaHei UI"),
        Family::Name("Microsoft YaHei"),
    ]
} else {
    &[
        Family::SansSerif,
        Family::Name("Noto Sans CJK SC"),
        Family::Name("WenQuanYi Micro Hei"),
    ]
};

fn shape(text: &str, size: f32) -> Line {
    with_fonts(|fonts| {
        let mut best = Line::default();
        let mut fewest = usize::MAX;
        for family in FAMILIES {
            let (line, missing) = shape_with(fonts, *family, text, size);
            if missing < fewest {
                (best, fewest) = (line, missing);
            }
            if fewest == 0 {
                break;
            }
        }
        best
    })
}

/// Also counts the visible glyphs that the family could not draw.
fn shape_with(fonts: &mut Fonts, family: Family, text: &str, size: f32) -> (Line, usize) {
    let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(size, size));
    let attrs = Attrs::new().family(family).weight(Weight::BOLD);
    buffer.set_text(text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(&mut fonts.system, false);
    let mut line = Line::default();
    let mut path = PathBuilder::new();
    let mut missing = 0;
    for run in buffer.layout_runs().take(1) {
        line.width = run.line_w;
        for glyph in run.glyphs {
            let x = glyph.x + glyph.font_size * glyph.x_offset;
            let y = run.line_y + glyph.y - glyph.font_size * glyph.y_offset;
            let key = glyph.physical((0., 0.), 1.).cache_key;
            let blank = run.text[glyph.start..glyph.end].trim().is_empty();
            let outline = fonts.cache.get_outline_commands(&mut fonts.system, key);
            let drawn = if let Some(commands) = outline.filter(|c| !c.is_empty()) {
                // Without a suitable font this traces the font's placeholder box.
                trace(&mut path, commands, x, y);
                true
            } else if let Some(bitmap) = bitmap(fonts, key, x, y) {
                line.bottom = line.bottom.max(bitmap.1 + bitmap.2.height() as f32);
                line.bitmaps.push(bitmap);
                true
            } else {
                blank
            };
            missing += usize::from(!drawn || (glyph.glyph_id == 0 && !blank));
        }
    }
    line.outline = path.finish();
    if let Some(path) = &line.outline {
        line.bottom = line.bottom.max(path.bounds().bottom());
    }
    (line, missing)
}

/// Font outlines point up, images point down.
fn trace(path: &mut PathBuilder, commands: &[Command], x: f32, y: f32) {
    for command in commands {
        match command {
            Command::MoveTo(p) => path.move_to(x + p.x, y - p.y),
            Command::LineTo(p) => path.line_to(x + p.x, y - p.y),
            Command::QuadTo(a, p) => path.quad_to(x + a.x, y - a.y, x + p.x, y - p.y),
            Command::CurveTo(a, b, p) => {
                path.cubic_to(x + a.x, y - a.y, x + b.x, y - b.y, x + p.x, y - p.y)
            }
            Command::Close => path.close(),
        }
    }
}

fn bitmap(fonts: &mut Fonts, key: cosmic_text::CacheKey, x: f32, y: f32) -> Option<Bitmap> {
    let glyph = fonts
        .cache
        .get_image(&mut fonts.system, key)
        .as_ref()
        .filter(|g| g.content == SwashContent::Color)?;
    let at = glyph.placement;
    let image = RgbaImage::from_raw(at.width, at.height, glyph.data.clone())?;
    let pixmap = crop(&image, Area::of(at.width, at.height))?;
    Some((x + at.left as f32, y - at.top as f32, pixmap))
}

fn label(canvas: &mut Pixmap, at: Point, text: &str, area: Area, ink: Ink, transform: Transform) {
    let line = shape(text, ink.size);
    let edge = (ink.size / 10.).max(1.);
    let inset = edge.min(area.width / 4.).min(area.height / 4.);
    let limit = area.width - inset * 2.;
    let left =
        at.x.min(area.x + area.width - line.width - inset)
            .max(area.x + inset);
    let top =
        at.y.min(area.y + area.height - line.bottom - inset)
            .max(area.y + inset);
    // Labels wider than the image are condensed to fit.
    let condense = (limit / line.width.max(1.)).min(1.);
    let transform = Transform::from_scale(condense, 1.)
        .post_translate(left, top)
        .post_concat(transform);
    if let Some(path) = &line.outline {
        // A contrasting edge keeps labels readable on any background.
        let contrast = if ink.color == Color::White {
            solid(0x18, 0x21, 0x2a, 0xc9)
        } else {
            solid(255, 255, 255, 0xdf)
        };
        canvas.stroke_path(path, &contrast, &stroke(edge), transform, None);
        canvas.fill_path(path, &paint(ink.color), FillRule::Winding, transform, None);
    }
    let smooth = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    for (x, y, glyph) in &line.bitmaps {
        let transform = transform.pre_translate(*x, *y);
        canvas.draw_pixmap(0, 0, glyph.as_ref(), &smooth, transform, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Ink = Ink {
        color: Color::Red,
        size: 5.,
    };

    const SAMPLE: &[u8] = include_bytes!("../fixtures/sample.png");

    fn source() -> Source {
        Source::decode(SAMPLE).unwrap()
    }

    fn sample() -> RgbaImage {
        source().pixels
    }

    fn export(edits: &[Edit]) -> RgbaImage {
        let png = source().export(edits).unwrap();
        assert!(history::color_profile(SAMPLE).is_some());
        assert_eq!(history::color_profile(&png), history::color_profile(SAMPLE));
        history::decode(&png).unwrap().into_rgba8()
    }

    fn area(x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    fn has_red(image: &RgbaImage, area: Area) -> bool {
        let (w, h) = area.pixels();
        image::imageops::crop_imm(image, area.x as u32, area.y as u32, w, h)
            .to_image()
            .pixels()
            .any(|p| p.0[0] > 200 && p.0[1] < 100 && p.0[2] < 120)
    }

    #[test]
    fn untouched_pixels_are_exact() {
        let source = sample();
        let out = export(&[Edit::Cover(area(0., 0., 10., 10.))]);
        assert_eq!(out.dimensions(), source.dimensions());
        assert_eq!(out.get_pixel(800, 400), source.get_pixel(800, 400));
    }

    #[test]
    fn covers_are_opaque_to_the_last_pixel() {
        let out = export(&[Edit::Cover(area(100., 200., 300., 50.))]);
        for (x, y) in [(100, 200), (399, 200), (100, 249), (399, 249), (250, 225)] {
            assert_eq!(out.get_pixel(x, y).0, [23, 25, 28, 255]);
        }
        let source = sample();
        for (x, y) in [(99, 200), (400, 249), (250, 199), (250, 250)] {
            assert_eq!(out.get_pixel(x, y), source.get_pixel(x, y));
        }
    }

    #[test]
    fn marks_survive_a_crop_at_full_resolution() {
        let start = Point { x: 300., y: 300. };
        let end = Point { x: 700., y: 500. };
        let clip = area(200., 200., 800., 400.);
        let out = export(&[
            Edit::Arrow {
                start,
                end,
                ink: RED,
            },
            Edit::Rect(area(250., 250., 100., 80.), RED),
            Edit::Ellipse(area(800., 250., 100., 80.), RED),
            Edit::Pen(vec![Point { x: 750., y: 450. }, end], RED),
            Edit::Crop(clip),
        ]);
        assert_eq!(out.dimensions(), (800, 400));
        assert!(has_red(&out, area(290., 190., 20., 20.)), "arrow");
        assert!(has_red(&out, area(45., 60., 10., 40.)), "rectangle");
        assert!(has_red(&out, area(595., 80., 10., 20.)), "ellipse");
        assert!(has_red(&out, area(515., 265., 20., 20.)), "stroke");
    }

    #[test]
    fn labels_stay_inside_the_image() {
        let full = area(0., 0., 1640., 776.);
        let label = |text: &str, x, y| Edit::Text {
            at: Point { x, y },
            text: text.into(),
            area: full,
            ink: Ink {
                color: Color::Red,
                size: 60.,
            },
        };
        let out = export(&[label("右下角 Pine", 1640., 776.)]);
        assert!(has_red(&out, area(1300., 690., 340., 86.)));
        assert!(!has_red(&out, area(0., 0., 1200., 776.)));
        // A label wider than the image is condensed, not cut off.
        let out = export(&[label(&"很长的标注".repeat(20), 0., 300.)]);
        assert!(has_red(&out, area(1500., 280., 130., 120.)));
        assert!(has_red(&out, area(10., 280., 130., 120.)));
    }

    #[test]
    fn previews_show_the_visible_area_at_the_requested_size() {
        let mut raster = Raster::new(Arc::new(source()));
        let cover = Edit::Cover(area(0., 0., 820., 776.));
        let image = raster
            .preview(
                raster.full(),
                (410, 194),
                std::slice::from_ref(&cover),
                None,
            )
            .unwrap();
        assert_eq!(image.dimensions(), (410, 194));
        assert_eq!(image.get_pixel(100, 100).0, [23, 25, 28, 255]);
        let clip = area(820., 0., 820., 776.);
        let image = raster.preview(clip, (205, 194), &[cover], None).unwrap();
        assert_ne!(image.get_pixel(1, 100).0, [23, 25, 28, 255]);
        // The crop guide dims what will be removed.
        let bright = raster.preview(clip, (205, 194), &[], None).unwrap();
        let guide = Edit::Crop(area(1230., 0., 410., 776.));
        let dimmed = raster.preview(clip, (205, 194), &[], Some(&guide)).unwrap();
        assert!(dimmed.get_pixel(20, 100).0[1] < bright.get_pixel(20, 100).0[1]);
    }
}
