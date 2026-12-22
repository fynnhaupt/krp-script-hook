//! Draws rectangles and text over the finished picture, with the game's own OpenGL context.
//! The recipe and the state the game leaves: `docs/research/hook-points.md`.

use std::ffi::{CStr, c_void};
use std::mem::transmute;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::OpenGL::*;
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows_sys::core::w;

const GL_TEXTURE0: u32 = 0x84C0;
const GL_ACTIVE_TEXTURE: u32 = 0x84E0;
const GL_CURRENT_PROGRAM: u32 = 0x8B8D;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const GL_CLIENT_ALL_ATTRIB_BITS: u32 = 0xFFFF_FFFF;
const GL_CLAMP_TO_EDGE: i32 = 0x812F;
/// Units the game may leave a texture on
const TEXTURE_UNITS: u32 = 8;

/// Red, green, blue and how much it covers, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

type SetOne = unsafe extern "system" fn(u32);
type SetTwo = unsafe extern "system" fn(u32, u32);

/// OpenGL functions that `opengl32.dll` doesn't export.
#[derive(Clone, Copy)]
struct Extensions {
    use_program: SetOne,
    bind_framebuffer: SetTwo,
    active_texture: SetOne,
}

impl Extensions {
    /// # Safety
    /// An OpenGL context must be current.
    unsafe fn load() -> Option<Self> {
        type Function = unsafe extern "system" fn() -> isize;
        // SAFETY: the names end with a zero, and the functions have these signatures.
        unsafe {
            let get = |name: &CStr| wglGetProcAddress(name.as_ptr().cast());
            Some(Self {
                use_program: transmute::<Function, SetOne>(get(c"glUseProgram")?),
                bind_framebuffer: transmute::<Function, SetTwo>(get(c"glBindFramebuffer")?),
                active_texture: transmute::<Function, SetOne>(get(c"glActiveTexture")?),
            })
        }
    }
}

const FIRST: usize = 0x20;
/// Latin-1; other characters show as a question mark
const LAST: usize = 0xFF;
const PER_ROW: usize = 16;

/// A font whose characters all have the same width, as one texture.
struct Font {
    texture: u32,
    /// The size of a character in pixels
    width: i32,
    height: i32,
}

impl Font {
    /// Draws all characters with GDI and makes a texture of them.
    ///
    /// # Safety
    /// An OpenGL context must be current, with the state from [`Painter::paint`].
    unsafe fn new(height: i32) -> Option<Self> {
        // SAFETY: every handle is checked or accepted as null by the functions it goes to, and
        // the bitmap's memory is only used while the bitmap lives.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let font = CreateFontW(
                height,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                ANTIALIASED_QUALITY as u32,
                (FIXED_PITCH | FF_MODERN) as u32,
                w!("Consolas"),
            );
            let old_font = SelectObject(dc, font);
            let mut metrics: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(dc, &mut metrics);
            let (width, height) = (metrics.tmAveCharWidth.max(1), metrics.tmHeight.max(1));

            let rows = (LAST + 1 - FIRST).div_ceil(PER_ROW) as i32;
            let (columns, rows) = (PER_ROW as i32 * width, rows * height);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: columns,
                // Negative: the first row is the top one
                biHeight: -rows,
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            let mut texture = 0;
            if !bitmap.is_null() {
                let old_bitmap = SelectObject(dc, bitmap);
                SetTextColor(dc, 0x00FF_FFFF);
                SetBkColor(dc, 0);
                for (index, code) in (FIRST..=LAST).enumerate() {
                    let x = (index % PER_ROW) as i32 * width;
                    let y = (index / PER_ROW) as i32 * height;
                    TextOutW(dc, x, y, &(code as u16), 1);
                }
                GdiFlush();
                // White on black: every colour of a pixel says how much of it is covered
                let pixels =
                    std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), (columns * rows) as usize);
                let cover: Vec<u8> = pixels.iter().map(|pixel| pixel[1]).collect();
                SelectObject(dc, old_bitmap);
                DeleteObject(bitmap);

                glGenTextures(1, &mut texture);
                glBindTexture(GL_TEXTURE_2D, texture);
                glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
                for name in [
                    GL_UNPACK_ROW_LENGTH,
                    GL_UNPACK_SKIP_ROWS,
                    GL_UNPACK_SKIP_PIXELS,
                ] {
                    glPixelStorei(name, 0);
                }
                glTexImage2D(
                    GL_TEXTURE_2D,
                    0,
                    GL_ALPHA8 as i32,
                    columns,
                    rows,
                    0,
                    GL_ALPHA,
                    GL_UNSIGNED_BYTE,
                    cover.as_ptr().cast(),
                );
                for (name, value) in [
                    (GL_TEXTURE_MIN_FILTER, GL_NEAREST as i32),
                    (GL_TEXTURE_MAG_FILTER, GL_NEAREST as i32),
                    (GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE),
                    (GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE),
                ] {
                    glTexParameteri(GL_TEXTURE_2D, name, value);
                }
            }
            SelectObject(dc, old_font);
            DeleteObject(font);
            DeleteDC(dc);
            (texture != 0).then_some(Self {
                texture,
                width,
                height,
            })
        }
    }
}

/// What belongs to one OpenGL context. A change of the display mode makes a new one, and the old
/// one takes its textures along.
struct Resources {
    context: HGLRC,
    extensions: Extensions,
    font: Option<Font>,
    font_size: i32,
}

#[derive(Default)]
pub struct Painter {
    resources: Option<Resources>,
}

/// The picture to draw on. Lengths are in pixels, from the top left.
pub struct Canvas<'a> {
    font: &'a Font,
    pub width: f32,
    pub height: f32,
}

impl Canvas<'_> {
    pub fn character_width(&self) -> f32 {
        self.font.width as f32
    }

    pub fn character_height(&self) -> f32 {
        self.font.height as f32
    }

    pub fn rectangle(&self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        // SAFETY: a canvas exists only inside `Painter::paint`, with a context.
        unsafe {
            glDisable(GL_TEXTURE_2D);
            glColor4f(color.0, color.1, color.2, color.3);
            glBegin(GL_QUADS);
            glVertex2f(x, y);
            glVertex2f(x, y + height);
            glVertex2f(x + width, y + height);
            glVertex2f(x + width, y);
            glEnd();
        }
    }

    pub fn text(&self, x: f32, y: f32, text: &str, color: Color) {
        let (width, height) = (self.character_width(), self.character_height());
        let rows = (LAST + 1 - FIRST).div_ceil(PER_ROW) as f32;
        // SAFETY: as above.
        unsafe {
            glEnable(GL_TEXTURE_2D);
            glBindTexture(GL_TEXTURE_2D, self.font.texture);
            glColor4f(color.0, color.1, color.2, color.3);
            glBegin(GL_QUADS);
            for (index, c) in text.chars().enumerate() {
                let code = match c as usize {
                    code @ FIRST..=LAST => code,
                    _ => '?' as usize,
                } - FIRST;
                let left = (code % PER_ROW) as f32 / PER_ROW as f32;
                let right = left + 1.0 / PER_ROW as f32;
                let top = (code / PER_ROW) as f32 / rows;
                let bottom = top + 1.0 / rows;
                let x = x + index as f32 * width;
                glTexCoord2f(left, top);
                glVertex2f(x, y);
                glTexCoord2f(left, bottom);
                glVertex2f(x, y + height);
                glTexCoord2f(right, bottom);
                glVertex2f(x + width, y + height);
                glTexCoord2f(right, top);
                glVertex2f(x + width, y);
            }
            glEnd();
        }
    }
}

impl Painter {
    /// Draws over the picture and leaves the game's OpenGL state as it was.
    ///
    /// # Safety
    /// Must run right before the buffers of `dc` are swapped, with its OpenGL context current.
    pub unsafe fn paint(&mut self, dc: HDC, draw: impl FnOnce(&Canvas)) {
        let mut area = RECT::default();
        // SAFETY: guaranteed by the caller.
        let context = unsafe {
            GetClientRect(WindowFromDC(dc), &mut area);
            wglGetCurrentContext()
        };
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if context.is_null() || width <= 0 || height <= 0 {
            return;
        }
        if self
            .resources
            .as_ref()
            .is_none_or(|resources| resources.context != context)
        {
            // SAFETY: the context is current.
            self.resources = unsafe { Extensions::load() }.map(|extensions| Resources {
                context,
                extensions,
                font: None,
                font_size: 0,
            });
        }
        let Some(resources) = &mut self.resources else {
            return;
        };
        let extensions = resources.extensions;
        // SAFETY: the context is current, and everything changed here is put back.
        unsafe {
            while glGetError() != GL_NO_ERROR {}
            let get = |name| {
                let mut value = 0;
                glGetIntegerv(name, &mut value);
                value as u32
            };
            let program = get(GL_CURRENT_PROGRAM);
            let framebuffer = get(GL_FRAMEBUFFER_BINDING);
            let texture_unit = get(GL_ACTIVE_TEXTURE);
            let matrix_mode = get(GL_MATRIX_MODE);
            glPushAttrib(GL_ALL_ATTRIB_BITS);
            glPushClientAttrib(GL_CLIENT_ALL_ATTRIB_BITS);

            (extensions.use_program)(0);
            (extensions.bind_framebuffer)(GL_FRAMEBUFFER, 0);
            for unit in (0..TEXTURE_UNITS).rev() {
                (extensions.active_texture)(GL_TEXTURE0 + unit);
                glDisable(GL_TEXTURE_2D);
            }
            for name in [
                GL_DEPTH_TEST,
                GL_CULL_FACE,
                GL_SCISSOR_TEST,
                GL_STENCIL_TEST,
                GL_ALPHA_TEST,
                GL_LIGHTING,
                GL_FOG,
                GL_TEXTURE_GEN_S,
                GL_TEXTURE_GEN_T,
                GL_COLOR_LOGIC_OP,
            ] {
                glDisable(name);
            }
            glEnable(GL_BLEND);
            glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
            glColorMask(1, 1, 1, 1);
            glPolygonMode(GL_FRONT_AND_BACK, GL_FILL);
            glTexEnvi(GL_TEXTURE_ENV, GL_TEXTURE_ENV_MODE, GL_MODULATE as i32);
            glViewport(0, 0, width, height);
            for mode in [GL_TEXTURE, GL_PROJECTION, GL_MODELVIEW] {
                glMatrixMode(mode);
                glPushMatrix();
                glLoadIdentity();
            }
            glMatrixMode(GL_PROJECTION);
            glOrtho(0.0, width.into(), height.into(), 0.0, -1.0, 1.0);
            glMatrixMode(GL_MODELVIEW);

            let font_size = (height / 55).clamp(14, 32);
            if resources.font.is_none() || resources.font_size != font_size {
                if let Some(font) = resources.font.take() {
                    glDeleteTextures(1, &font.texture);
                }
                resources.font = Font::new(font_size);
                resources.font_size = font_size;
            }
            if let Some(font) = &resources.font {
                draw(&Canvas {
                    font,
                    width: width as f32,
                    height: height as f32,
                });
            }

            for mode in [GL_TEXTURE, GL_PROJECTION, GL_MODELVIEW] {
                glMatrixMode(mode);
                glPopMatrix();
            }
            glPopClientAttrib();
            glPopAttrib();
            glMatrixMode(matrix_mode);
            (extensions.active_texture)(texture_unit);
            (extensions.bind_framebuffer)(GL_FRAMEBUFFER, framebuffer);
            (extensions.use_program)(program);
        }
    }
}
