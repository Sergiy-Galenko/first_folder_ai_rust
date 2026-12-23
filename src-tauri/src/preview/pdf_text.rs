//! Interpret PDF text operators without rasterizing pages or decoding images.
use anyhow::{Result, ensure};
use hayro::{
    hayro_interpret::{
        BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
        InterpreterCache, InterpreterSettings, RenderContent, SoftMask,
        font::{Glyph, GlyphRun},
        hayro_cmap::BfString,
        interpret_page,
    },
    hayro_syntax::Pdf,
    kurbo::{Affine, BezPath, Point, Rect},
};

const MAX_PAGES: usize = 512;
const MAX_TEXT: usize = 4 << 20;

#[derive(Default)]
struct Extractor {
    text: String,
    next: Option<Point>,
}

impl Device<'_> for Extractor {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        for glyph in run.glyphs() {
            if self.text.len() >= MAX_TEXT {
                return;
            }
            // A PDF may position words separately instead of including a space.
            // Compare the measured gap to 0.18 em, keeping kerning within a word.
            let transform = props.transform * glyph.transform();
            let origin = transform * Point::ZERO;
            if self.next.is_some_and(|expected| {
                origin.distance(expected) > origin.distance(transform * Point::new(180., 0.))
            }) {
                self.text.push(' ');
            }
            let width = match &**glyph {
                Glyph::Outline(g) => g.advance_width(),
                Glyph::Type3(g) => g.advance_width(),
            };
            self.next = width.map(|w| transform * Point::new(w.into(), 0.));
            match glyph.as_unicode() {
                Some(BfString::Char(c)) => self.text.push(c),
                Some(BfString::String(s)) => self.text.push_str(&s),
                None => self.text.push(char::REPLACEMENT_CHARACTER),
            }
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
}

pub(super) fn read(bytes: Vec<u8>, check: &dyn Fn() -> Result<()>) -> Result<String> {
    let pdf = Pdf::new(bytes)?;
    ensure!(pdf.pages().len() <= MAX_PAGES, "PDF page limit");
    let cache = InterpreterCache::new();
    let settings = InterpreterSettings {
        render_content: RenderContent::PAGE,
        ..Default::default()
    };
    let mut target = Extractor::default();
    for page in pdf.pages().iter() {
        check()?;
        let (w, h) = page.render_dimensions();
        let mut context = Context::new(
            Affine::IDENTITY,
            Rect::new(0., 0., w.into(), h.into()),
            &cache,
            pdf.xref(),
            settings.clone(),
        );
        target.next = None;
        interpret_page(page, &mut context, &mut target);
        ensure!(target.text.len() < MAX_TEXT, "PDF text limit");
        target.text.push('\n');
    }
    ensure!(
        target
            .text
            .chars()
            .any(|c| !c.is_whitespace() && c != char::REPLACEMENT_CHARACTER),
        "No text layer"
    );
    Ok(target.text)
}
