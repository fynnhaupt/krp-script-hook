//! Turns characters into pixels with GDI, which finds a font for characters that a font lacks.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use krp_script_hook_sdk::Font;
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::core::w;

/// The sizes in pixels that characters are made in. Larger ones are stretched, as they would fill
/// the texture.
pub const SIZES: std::ops::RangeInclusive<i32> = 6..=128;

/// A character as an area of pixels that say how much of them is covered.
pub struct Glyph {
    pub width: i32,
    pub height: i32,
    /// How much of the width is before the character's place, for parts that stick out
    pub before: i32,
    pub advance: i32,
    pub cover: Vec<u8>,
}

#[derive(Default)]
struct Fonts {
    dc: HDC,
    fonts: HashMap<(Font, i32), HFONT>,
    advances: HashMap<(Font, i32, char), i32>,
}

thread_local! {
    static FONTS: RefCell<Fonts> = RefCell::default();
}

impl Fonts {
    /// Makes the font the one that the functions of GDI use.
    fn select(&mut self, font: Font, size: i32) -> HDC {
        // SAFETY: GDI checks its handles, and these stay valid until the game closes. The name of
        // the font ends with a zero.
        unsafe {
            if self.dc.is_null() {
                self.dc = CreateCompatibleDC(std::ptr::null_mut());
                SetTextColor(self.dc, 0x00FF_FFFF);
                SetBkMode(self.dc, TRANSPARENT as i32);
            }
            let handle = *self.fonts.entry((font, size)).or_insert_with(|| {
                let (name, weight, pitch) = match font {
                    Font::MONO => (w!("Consolas"), FW_NORMAL, FIXED_PITCH | FF_MODERN),
                    Font::BOLD => (w!("Segoe UI"), FW_BOLD, VARIABLE_PITCH | FF_SWISS),
                    _ => (w!("Segoe UI"), FW_NORMAL, VARIABLE_PITCH | FF_SWISS),
                };
                CreateFontW(
                    size,
                    0,
                    0,
                    0,
                    weight as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_DEFAULT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    ANTIALIASED_QUALITY as u32,
                    pitch as u32,
                    name,
                )
            });
            SelectObject(self.dc, handle);
        }
        self.dc
    }

    fn advance(&mut self, font: Font, size: i32, c: char) -> i32 {
        if let Some(advance) = self.advances.get(&(font, size, c)) {
            return *advance;
        }
        let dc = self.select(font, size);
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        let mut extent = SIZE::default();
        // SAFETY: the text has the length given.
        unsafe { GetTextExtentPoint32W(dc, units.as_ptr(), units.len() as i32, &mut extent) };
        self.advances.insert((font, size, c), extent.cx);
        extent.cx
    }

    fn glyph(&mut self, font: Font, size: i32, c: char) -> Glyph {
        let advance = self.advance(font, size, c);
        let before = size / 4;
        let (width, height) = (advance + 2 * before, size);
        let mut glyph = Glyph {
            width,
            height,
            before,
            advance,
            cover: vec![0; (width * height) as usize],
        };
        let dc = self.select(font, size);
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        // SAFETY: the bitmap's memory is only used while the bitmap lives, and has the size that
        // it was made with.
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative: the first row is the top one
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let none = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, none, 0);
            if !bitmap.is_null() {
                let old_bitmap = SelectObject(dc, bitmap);
                TextOutW(dc, before, 0, units.as_ptr(), units.len() as i32);
                GdiFlush();
                let pixels = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), glyph.cover.len());
                // White on black: every colour of a pixel says how much of it is covered
                for (cover, pixel) in glyph.cover.iter_mut().zip(pixels) {
                    *cover = pixel[1];
                }
                SelectObject(dc, old_bitmap);
                DeleteObject(bitmap);
            }
        }
        glyph
    }
}

/// Control characters have no width and nothing to see.
fn visible(c: char) -> char {
    if c.is_control() { ' ' } else { c }
}

pub fn glyph(font: Font, size: i32, c: char) -> Glyph {
    FONTS.with_borrow_mut(|fonts| fonts.glyph(font, size, visible(c)))
}

/// How far the next character is from this one, in pixels.
pub fn advance(font: Font, size: i32, c: char) -> i32 {
    FONTS.with_borrow_mut(|fonts| fonts.advance(font, size, visible(c)))
}

/// The width of a text in pixels.
pub fn width(font: Font, size: i32, text: &str) -> i32 {
    text.chars().map(|c| advance(font, size, c)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_have_pixels_and_a_width() {
        let glyph = glyph(Font::NORMAL, 40, 'W');
        assert_eq!(glyph.cover.len(), (glyph.width * glyph.height) as usize);
        assert!(glyph.cover.iter().any(|cover| *cover > 200));
        assert!(width(Font::NORMAL, 40, "iii") < width(Font::NORMAL, 40, "WWW"));
        assert_eq!(width(Font::MONO, 40, "iii"), width(Font::MONO, 40, "WWW"));
    }
}
