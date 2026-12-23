//! What the scripts draw in a frame, and their pictures.
//!
//! Scripts draw in units of which the screen is 1080 high. They only add to a list; the painter
//! goes through it right before the picture is shown.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Align, Color, Font, ImageInfo, Point, SCREEN_HEIGHT, Shape};

use crate::fonts;
use crate::paint::Canvas;

/// More than any screen can show; keeps a script from filling the memory.
const MAXIMUM_SHAPES: usize = 50_000;
/// What every graphics card can take.
const MAXIMUM_IMAGE_SIZE: u32 = 8192;

/// A script's picture. The painter makes a texture of it when it is first drawn.
pub struct Image {
    pub number: u32,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 4]>,
    /// Goes up when the pixels change
    pub version: u32,
}

/// A [`Shape`] with a text of its own.
enum Item {
    Quad {
        corners: [Point; 4],
        picture: [Point; 4],
        image: u32,
        color: Color,
    },
    Text {
        at: Point,
        size: f32,
        font: Font,
        align: Align,
        color: Color,
        text: String,
    },
}

#[derive(Default)]
struct Screen {
    /// The size in pixels when the last picture was shown
    size: Option<(f32, f32)>,
    /// By script, so that those who started later cover the others
    items: BTreeMap<ScriptId, Vec<Item>>,
    images: BTreeMap<(ScriptId, u32), Image>,
    last_image: u32,
    /// Pictures whose textures the painter can delete
    freed: Vec<u32>,
}

thread_local! {
    static SCREEN: RefCell<Screen> = RefCell::default();
}

fn with<R>(run: impl FnOnce(&mut Screen) -> R) -> R {
    SCREEN.with_borrow_mut(run)
}

/// How many pixels one of the scripts' units is.
pub fn scale() -> f32 {
    with(|screen| {
        screen
            .size
            .map_or(1.0, |(_, height)| height / SCREEN_HEIGHT)
    })
}

pub fn width() -> f32 {
    let (width, height) = with(|screen| screen.size).unwrap_or((1920.0, 1080.0));
    width / height * SCREEN_HEIGHT
}

/// The height of a text in pixels, and how much larger to draw it.
pub fn pixels(size: f32, scale: f32) -> (i32, f32) {
    let wanted = (size * scale).round() as i32;
    let largest = *fonts::SIZES.end();
    if wanted > largest {
        (largest, wanted as f32 / largest as f32)
    } else {
        (wanted.max(*fonts::SIZES.start()), 1.0)
    }
}

pub fn line_width(font: Font, (size, stretch): (i32, f32), text: &str) -> f32 {
    fonts::width(font, size, text) as f32 * stretch
}

pub fn text_width(font: Font, size: f32, text: &str) -> f32 {
    let scale = scale();
    line_width(font, pixels(size, scale), text) / scale
}

/// Adds to the picture of this frame.
///
/// # Safety
/// The shape's text must be valid.
pub unsafe fn draw(script: ScriptId, shape: &Shape) {
    let item = match *shape {
        Shape::Quad {
            corners,
            picture,
            image,
            color,
        } => Item::Quad {
            corners,
            picture,
            image,
            color,
        },
        Shape::Text {
            at,
            size,
            font,
            align,
            color,
            text,
        } => Item::Text {
            at,
            size,
            font,
            align,
            color,
            // SAFETY: guaranteed by the caller.
            text: unsafe { text.read() },
        },
    };
    with(|screen| {
        let items = screen.items.entry(script).or_default();
        if items.len() < MAXIMUM_SHAPES {
            items.push(item);
        }
    });
}

/// Whether there is something to paint.
pub fn has_items() -> bool {
    with(|screen| screen.items.values().any(|items| !items.is_empty()) || !screen.freed.is_empty())
}

/// Forgets what was drawn. After it was shown, and at the start of a frame, because the window may
/// be minimized and show nothing.
pub fn clear() {
    with(|screen| screen.items.values_mut().for_each(Vec::clear));
}

/// Shows a picture to a function, unless it is freed.
pub fn with_image(script: ScriptId, number: u32, run: impl FnOnce(&Image)) {
    with(|screen| {
        if let Some(image) = screen.images.get(&(script, number)) {
            run(image);
        }
    });
}

/// The size of the window, whether or not there is something to paint.
pub fn set_size(width: f32, height: f32) {
    if width > 0.0 && height > 0.0 {
        with(|screen| screen.size = Some((width, height)));
    }
}

pub fn paint(canvas: &Canvas) {
    let scale = canvas.height / SCREEN_HEIGHT;
    let scaled = |point: Point| Point {
        x: point.x * scale,
        y: point.y * scale,
    };
    with(|screen| {
        for (script, items) in &screen.items {
            for item in items {
                match item {
                    Item::Quad {
                        corners,
                        image: 0,
                        color,
                        ..
                    } => canvas.quad(corners.map(scaled), *color),
                    Item::Quad {
                        corners,
                        picture,
                        image,
                        color,
                    } => {
                        // It may be freed since
                        if let Some(image) = screen.images.get(&(*script, *image)) {
                            canvas.image(image, corners.map(scaled), *picture, *color);
                        }
                    }
                    Item::Text {
                        at,
                        size,
                        font,
                        align,
                        color,
                        text,
                    } => {
                        let size = pixels(*size, scale);
                        let Point { x, y } = scaled(*at);
                        let x = match *align {
                            Align::CENTER => x - line_width(*font, size, text) / 2.0,
                            Align::RIGHT => x - line_width(*font, size, text),
                            _ => x,
                        };
                        canvas.text_in(*font, size, (x, y), text, *color);
                    }
                }
            }
        }
    });
}

/// Decodes a picture file.
pub fn decode(file: &[u8]) -> Result<(u32, u32, Vec<[u8; 4]>), String> {
    let picture = image::load_from_memory(file)
        .map_err(|error| error.to_string())?
        .into_rgba8();
    let (width, height) = picture.dimensions();
    Ok((
        width,
        height,
        picture.pixels().map(|pixel| pixel.0).collect(),
    ))
}

pub fn load_image(script: ScriptId, path: &Path) -> Result<ImageInfo, String> {
    let (width, height, pixels) = std::fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|file| decode(&file))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    add_image(script, width, height, pixels)
}

pub fn check_size(width: u32, height: u32) -> Result<(), String> {
    let sizes = 1..=MAXIMUM_IMAGE_SIZE;
    if sizes.contains(&width) && sizes.contains(&height) {
        return Ok(());
    }
    Err(format!(
        "a picture of {width} x {height} can't be drawn, only up to {MAXIMUM_IMAGE_SIZE}"
    ))
}

pub fn add_image(
    script: ScriptId,
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
) -> Result<ImageInfo, String> {
    check_size(width, height)?;
    Ok(with(|screen| {
        screen.last_image += 1;
        let number = screen.last_image;
        let image = Image {
            number,
            width,
            height,
            pixels,
            version: 0,
        };
        screen.images.insert((script, number), image);
        ImageInfo {
            image: number,
            width,
            height,
        }
    }))
}

/// Replaces the pixels of a picture.
pub fn update_image(script: ScriptId, number: u32, pixels: &[[u8; 4]]) -> Result<(), String> {
    with(|screen| {
        let image = screen.images.get_mut(&(script, number));
        let image = image.ok_or("the picture is gone")?;
        if pixels.len() != image.pixels.len() {
            return Err(format!(
                "a picture of {} x {} doesn't have {} pixels",
                image.width,
                image.height,
                pixels.len()
            ));
        }
        image.pixels.copy_from_slice(pixels);
        image.version = image.version.wrapping_add(1);
        Ok(())
    })
}

pub fn free_image(script: ScriptId, number: u32) {
    with(|screen| {
        if screen.images.remove(&(script, number)).is_some() {
            screen.freed.push(number);
        }
    });
}

pub fn take_freed() -> Vec<u32> {
    with(|screen| std::mem::take(&mut screen.freed))
}

/// Forgets a script that was stopped.
pub fn remove(script: ScriptId) {
    with(|screen| {
        screen.items.remove(&script);
        let images = screen.images.keys().filter(|(owner, _)| *owner == script);
        let numbers: Vec<_> = images.map(|(_, number)| *number).collect();
        for number in numbers {
            screen.images.remove(&(script, number));
            screen.freed.push(number);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_png() {
        // One red pixel, half transparent
        let mut file = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 128]))
            .write_to(&mut file, image::ImageFormat::Png)
            .unwrap();
        let (width, height, pixels) = decode(file.get_ref()).unwrap();
        assert_eq!((width, height, pixels), (1, 1, vec![[255, 0, 0, 128]]));
        assert!(decode(b"no picture").is_err());
    }

    #[test]
    fn large_text_keeps_its_size() {
        assert_eq!(pixels(20.0, 0.5), (10, 1.0));
        let (size, stretch) = pixels(200.0, 2.0);
        assert_eq!(size as f32 * stretch, 400.0);
    }

    #[test]
    fn new_pixels_must_be_as_many() {
        let image = add_image(3, 2, 1, vec![[0; 4]; 2]).unwrap().image;
        update_image(3, image, &[[1; 4], [2; 4]]).unwrap();
        assert!(update_image(3, image, &[[3; 4]]).is_err());
        assert!(update_image(4, image, &[[3; 4]; 2]).is_err());
        with_image(3, image, |image| {
            assert_eq!(image.pixels, [[1; 4], [2; 4]]);
            assert_eq!(image.version, 1);
        });
    }

    #[test]
    fn a_stopped_script_leaves_no_pictures() {
        let kept = add_image(1, 1, 1, vec![[0; 4]]).unwrap();
        let lost = add_image(2, 1, 1, vec![[0; 4]]).unwrap();
        // Only the owner can free it
        free_image(2, kept.image);
        remove(2);
        assert_eq!(take_freed(), [lost.image]);
        assert!(add_image(1, 0, 5, vec![]).is_err());
    }
}
