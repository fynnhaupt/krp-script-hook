//! Drawing over the picture.

use std::marker::PhantomData;

use crate::Context;
use crate::abi::{self, Api, ScriptId, Str};
use crate::context::check;
use crate::data::codes;

/// How high the screen is in the units of [`Draw`], whatever its resolution.
pub const SCREEN_HEIGHT: f32 = 1080.0;

/// A colour, each part from 0 to 1.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// Red.
    pub red: f32,
    /// Green.
    pub green: f32,
    /// Blue.
    pub blue: f32,
    /// How much it covers: `0` is invisible.
    pub alpha: f32,
}

impl Default for Color {
    fn default() -> Self {
        Self::WHITE
    }
}

impl Color {
    #[allow(missing_docs)]
    pub const WHITE: Self = Self::rgb(1.0, 1.0, 1.0);
    #[allow(missing_docs)]
    pub const BLACK: Self = Self::rgb(0.0, 0.0, 0.0);
    #[allow(missing_docs)]
    pub const RED: Self = Self::rgb(0.95, 0.25, 0.2);
    #[allow(missing_docs)]
    pub const GREEN: Self = Self::rgb(0.3, 0.85, 0.35);
    #[allow(missing_docs)]
    pub const BLUE: Self = Self::rgb(0.3, 0.6, 1.0);
    #[allow(missing_docs)]
    pub const YELLOW: Self = Self::rgb(1.0, 0.85, 0.25);

    /// A colour that covers fully.
    pub const fn rgb(red: f32, green: f32, blue: f32) -> Self {
        Self {
            red,
            green,
            blue,
            alpha: 1.0,
        }
    }

    /// The same colour, covering this much.
    pub const fn alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }
}

/// A point on the screen, from the top left.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    #[allow(missing_docs)]
    pub x: f32,
    #[allow(missing_docs)]
    pub y: f32,
}

impl From<(f32, f32)> for Point {
    fn from((x, y): (f32, f32)) -> Self {
        Self { x, y }
    }
}

codes! {
    /// A font.
    Font {
        /// For most texts.
        NORMAL = 0,
        /// For headings.
        BOLD = 1,
        /// All characters have the same width, for columns.
        MONO = 2,
    }
}

codes! {
    /// Which part of a text is at the given place.
    Align {
        /// Its left end.
        LEFT = 0,
        /// Its middle.
        CENTER = 1,
        /// Its right end.
        RIGHT = 2,
    }
}

/// Something to draw, as the C interface takes it.
#[repr(C, u32)]
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// A surface with four corners, in order around it.
    Quad {
        /// The corners.
        corners: [Point; 4],
        /// For each corner the place in the picture, from 0 to 1.
        picture: [Point; 4],
        /// The picture's number; `0` for none.
        image: u32,
        /// The colour, which tints a picture.
        color: Color,
    },
    /// A line of text.
    Text {
        /// Its top, and the place that `align` says.
        at: Point,
        /// The height of the line.
        size: f32,
        /// The font.
        font: Font,
        /// What `at` is.
        align: Align,
        /// The colour.
        color: Color,
        /// The text.
        text: Str,
    },
}

/// A picture's number and size, as the C interface gives it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ImageInfo {
    /// Never `0`.
    pub image: u32,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
}

/// A picture to draw, from [`Context::load_image`]. Dropping it frees its memory.
#[derive(Debug)]
pub struct Image {
    pub(crate) info: ImageInfo,
    pub(crate) script: ScriptId,
    pub(crate) api: &'static Api,
    /// It is freed on the game's main thread
    pub(crate) main_thread: PhantomData<*const ()>,
}

impl Image {
    /// In pixels.
    pub fn width(&self) -> u32 {
        self.info.width
    }

    /// In pixels.
    pub fn height(&self) -> u32 {
        self.info.height
    }

    /// Replaces its pixels, as many as it has, row by row from the top. What draws it shows the new
    /// ones from this frame on, also if it was drawn before.
    ///
    /// The pixels go to the graphics card anew, so a large picture in every frame costs frame rate.
    pub fn update(&mut self, pixels: &[[u8; 4]]) -> crate::Result<()> {
        // SAFETY: on the main thread, and the pixels are as many as it says.
        let status = unsafe {
            (self.api.update_image)(self.script, self.info.image, pixels.as_ptr(), pixels.len())
        };
        check(self.script, self.api.last_error, status)
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: on the main thread, because an image can't leave it.
        unsafe { (self.api.free_image)(self.script, self.info.image) };
    }
}

/// Draws over the picture, from [`Context::draw`].
///
/// The top left is `(0, 0)`. The screen is always [`SCREEN_HEIGHT`] high and
/// [`width`](Self::width) wide, 1920 at 16:9, so a drawing has the same size in every resolution.
/// Later drawings cover earlier ones, and those of scripts that started later cover the others.
///
/// A drawing is there for one frame: draw it anew in every [`Script::frame`](crate::Script::frame).
/// In a headset it isn't visible, only on the monitor.
pub struct Draw<'a> {
    context: &'a Context,
}

impl<'a> Draw<'a> {
    pub(crate) fn new(context: &'a Context) -> Self {
        Self { context }
    }

    /// The width of the screen.
    pub fn width(&self) -> f32 {
        let Context { api, script, .. } = self.context;
        // SAFETY: on the main thread.
        unsafe { (api.screen_width)(*script) }
    }

    fn shape(&self, shape: Shape) {
        let Context { api, script, .. } = self.context;
        // SAFETY: on the main thread, and the shape lives until the call returns.
        unsafe { (api.draw)(*script, &shape) };
    }

    /// Fills a surface with four corners, in order around it.
    pub fn quad(&self, corners: [Point; 4], color: Color) {
        self.shape(Shape::Quad {
            corners,
            picture: [Point::default(); 4],
            image: 0,
            color,
        });
    }

    /// Fills a rectangle, given by its top left corner and its size.
    pub fn rectangle(&self, at: impl Into<Point>, width: f32, height: f32, color: Color) {
        self.quad(rectangle(at.into(), width, height), color);
    }

    /// Draws a line.
    pub fn line(&self, from: impl Into<Point>, to: impl Into<Point>, thickness: f32, color: Color) {
        if let Some(corners) = line(from.into(), to.into(), thickness) {
            self.quad(corners, color);
        }
    }

    /// Fills a circle.
    pub fn circle(&self, center: impl Into<Point>, radius: f32, color: Color) {
        /// Even, as each surface takes two of the edge's pieces
        const PIECES: usize = 32;
        let center = center.into();
        let edge = |piece: usize| {
            let (sin, cos) = (piece as f32 / PIECES as f32 * std::f32::consts::TAU).sin_cos();
            Point {
                x: center.x + radius * sin,
                y: center.y - radius * cos,
            }
        };
        for piece in (0..PIECES).step_by(2) {
            self.quad(
                [center, edge(piece), edge(piece + 1), edge(piece + 2)],
                color,
            );
        }
    }

    /// Draws a line of text, given by its top left corner and the height of the line. For more
    /// choices see [`text_with`](Self::text_with).
    pub fn text(&self, at: impl Into<Point>, size: f32, color: Color, text: &str) {
        self.text_with(at, size, color, Font::NORMAL, Align::LEFT, text);
    }

    /// Draws a line of text in a font, with its left end, its middle or its right end at a place.
    pub fn text_with(
        &self,
        at: impl Into<Point>,
        size: f32,
        color: Color,
        font: Font,
        align: Align,
        text: &str,
    ) {
        self.shape(Shape::Text {
            at: at.into(),
            size,
            font,
            align,
            color,
            text: Str::new(text),
        });
    }

    /// How wide a line of text gets.
    pub fn text_width(&self, size: f32, font: Font, text: &str) -> f32 {
        let Context { api, script, .. } = self.context;
        // SAFETY: on the main thread, and the text lives until the call returns.
        unsafe { (api.text_width)(*script, font, size, Str::new(text)) }
    }

    /// Draws a picture into a rectangle. [`Color::WHITE`] leaves its colours as they are.
    pub fn image(&self, image: &Image, at: impl Into<Point>, width: f32, height: f32, tint: Color) {
        self.shape(Shape::Quad {
            corners: rectangle(at.into(), width, height),
            picture: rectangle(Point::default(), 1.0, 1.0),
            image: image.info.image,
            color: tint,
        });
    }
}

fn rectangle(at: Point, width: f32, height: f32) -> [Point; 4] {
    let (right, bottom) = (at.x + width, at.y + height);
    [
        at,
        (at.x, bottom).into(),
        (right, bottom).into(),
        (right, at.y).into(),
    ]
}

/// The surface that a line covers, unless it has no length.
fn line(from: Point, to: Point, thickness: f32) -> Option<[Point; 4]> {
    let (x, y) = (to.x - from.x, to.y - from.y);
    let length = x.hypot(y);
    if length <= 0.0 {
        return None;
    }
    let (aside_x, aside_y) = (-y / length * thickness / 2.0, x / length * thickness / 2.0);
    Some([
        (from.x + aside_x, from.y + aside_y).into(),
        (to.x + aside_x, to.y + aside_y).into(),
        (to.x - aside_x, to.y - aside_y).into(),
        (from.x - aside_x, from.y - aside_y).into(),
    ])
}

impl Context {
    /// Draws over the picture of this frame, on every screen of the game.
    ///
    /// Draw in [`Script::frame`](crate::Script::frame),
    /// [`Script::hotkey`](crate::Script::hotkey) or
    /// [`Script::controller_hotkey`](crate::Script::controller_hotkey). What the other callbacks
    /// draw may not show up, as some of them come before the frame begins.
    pub fn draw(&self) -> Draw<'_> {
        Draw::new(self)
    }

    /// Loads a picture, a PNG or JPEG file. A relative path starts at the script's
    /// [folder](Self::folder).
    pub fn load_image(&mut self, path: impl AsRef<std::path::Path>) -> crate::Result<Image> {
        let path = path.as_ref().to_string_lossy();
        let mut info = ImageInfo::default();
        // SAFETY: on the main thread, with a place for the answer.
        let status = unsafe { (self.api.load_image)(self.script, Str::new(&path), &mut info) };
        self.image(status, info)
    }

    /// Makes a picture from its pixels, row by row from the top, each with red, green, blue and
    /// alpha.
    pub fn create_image(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[[u8; 4]],
    ) -> crate::Result<Image> {
        if pixels.len() as u64 != u64::from(width) * u64::from(height) {
            return Err(crate::Error::new(format!(
                "a picture of {width} x {height} doesn't have {} pixels",
                pixels.len()
            )));
        }
        let mut info = ImageInfo::default();
        // SAFETY: on the main thread, with a place for the answer; the pixels are as many as the
        // size says.
        let status = unsafe {
            (self.api.create_image)(self.script, width, height, pixels.as_ptr(), &mut info)
        };
        self.image(status, info)
    }

    fn image(&self, status: abi::Status, info: ImageInfo) -> crate::Result<Image> {
        self.check(status)?;
        Ok(Image {
            info,
            script: self.script,
            api: self.api,
            main_thread: PhantomData,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_its_thickness_across() {
        let corners = line((0.0, 10.0).into(), (100.0, 10.0).into(), 4.0).unwrap();
        assert_eq!(
            corners.map(|corner| (corner.x, corner.y)),
            [(0.0, 12.0), (100.0, 12.0), (100.0, 8.0), (0.0, 8.0)]
        );
        assert!(line((5.0, 5.0).into(), (5.0, 5.0).into(), 4.0).is_none());
    }
}
