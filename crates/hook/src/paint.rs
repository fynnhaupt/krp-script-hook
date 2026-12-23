//! Draws rectangles and text over the finished picture, with the game's own OpenGL context.
//! The recipe and the state the game leaves: `docs/research/hook-points.md`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::mem::transmute;

use krp_script_hook_sdk::{Color, Font, Point, Pose, Vec3};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::OpenGL::*;
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::fonts;
use crate::scene::View;
use crate::screen::{self, Image};

const GL_TEXTURE0: u32 = 0x84C0;
const GL_ACTIVE_TEXTURE: u32 = 0x84E0;
const GL_CURRENT_PROGRAM: u32 = 0x8B8D;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const GL_CLIENT_ALL_ATTRIB_BITS: u32 = 0xFFFF_FFFF;
const GL_CLAMP_TO_EDGE: i32 = 0x812F;
const GL_GENERATE_MIPMAP: u32 = 0x8191;
/// Units the game may leave a texture on
const TEXTURE_UNITS: u32 = 8;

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

/// The width and height of the texture that holds the characters.
const ATLAS: i32 = 2048;

/// Where a character is in the atlas.
#[derive(Clone, Copy)]
struct Placed {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    /// How much of the width is before the character's place, for parts that stick out
    before: i32,
    advance: i32,
}

/// All characters used so far, in all fonts and sizes, in one texture.
struct Atlas {
    texture: u32,
    placed: HashMap<(Font, i32, char), Placed>,
    /// The free place in the current row, and the row's top and height
    x: i32,
    y: i32,
    row: i32,
}

/// Keeps characters from touching when they are drawn at uneven places.
const SPACE: i32 = 1;

impl Atlas {
    /// # Safety
    /// An OpenGL context must be current, with the state from [`Painter::paint`].
    unsafe fn new() -> Self {
        let empty = vec![0_u8; (ATLAS * ATLAS) as usize];
        // SAFETY: guaranteed by the caller; the pixels are as many as the size says.
        let texture = unsafe { new_texture(ATLAS, ATLAS, GL_ALPHA8, GL_ALPHA, empty.as_ptr()) };
        Self {
            texture,
            placed: HashMap::new(),
            x: 0,
            y: 0,
            row: 0,
        }
    }

    /// Finds a character, and draws it into the texture the first time.
    ///
    /// # Safety
    /// As for [`new`](Self::new), and outside `glBegin`.
    unsafe fn place(&mut self, font: Font, size: i32, c: char) -> Placed {
        if let Some(placed) = self.placed.get(&(font, size, c)) {
            return *placed;
        }
        let glyph = fonts::glyph(font, size, c);
        let (width, height) = (glyph.width + SPACE, glyph.height + SPACE);
        if self.x + width > ATLAS {
            (self.x, self.y, self.row) = (0, self.y + self.row, 0);
        }
        if self.y + height > ATLAS {
            // Full: start again with what is in use now. Texts of this frame that are already
            // drawn stay as they are
            self.placed.clear();
            (self.x, self.y, self.row) = (0, 0, 0);
        }
        let placed = Placed {
            x: self.x,
            y: self.y,
            width: glyph.width.min(ATLAS),
            height: glyph.height.min(ATLAS),
            before: glyph.before,
            advance: glyph.advance,
        };
        // With the space, or what was there before would show at the edges
        let mut cover = vec![0_u8; (width * height) as usize];
        for (row, pixels) in glyph.cover.chunks_exact(glyph.width as usize).enumerate() {
            let start = row * width as usize;
            cover[start..start + pixels.len()].copy_from_slice(pixels);
        }
        if width <= ATLAS && height <= ATLAS {
            // SAFETY: guaranteed by the caller; the area lies inside the texture.
            unsafe {
                glBindTexture(GL_TEXTURE_2D, self.texture);
                glTexSubImage2D(
                    GL_TEXTURE_2D,
                    0,
                    placed.x,
                    placed.y,
                    width,
                    height,
                    GL_ALPHA,
                    GL_UNSIGNED_BYTE,
                    cover.as_ptr().cast(),
                );
            }
        }
        self.x += width;
        self.row = self.row.max(height);
        self.placed.insert((font, size, c), placed);
        placed
    }
}

/// # Safety
/// An OpenGL context must be current, with the state from [`Painter::paint`], and `pixels` must
/// lead to as many as the size and the format say.
unsafe fn new_texture(
    width: i32,
    height: i32,
    kept_as: u32,
    format: u32,
    pixels: *const u8,
) -> u32 {
    let mut texture = 0;
    // SAFETY: guaranteed by the caller.
    unsafe {
        glGenTextures(1, &mut texture);
        glBindTexture(GL_TEXTURE_2D, texture);
        for (name, value) in [
            (GL_TEXTURE_MIN_FILTER, GL_LINEAR as i32),
            (GL_TEXTURE_MAG_FILTER, GL_LINEAR as i32),
            (GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE),
            (GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE),
        ] {
            glTexParameteri(GL_TEXTURE_2D, name, value);
        }
        if format == GL_RGBA {
            // Pictures are often drawn much smaller than they are
            glTexParameteri(GL_TEXTURE_2D, GL_GENERATE_MIPMAP, 1);
            let filter = GL_LINEAR_MIPMAP_LINEAR as i32;
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, filter);
        }
        glTexImage2D(
            GL_TEXTURE_2D,
            0,
            kept_as as i32,
            width,
            height,
            0,
            format,
            GL_UNSIGNED_BYTE,
            pixels.cast(),
        );
    }
    texture
}

/// What belongs to one OpenGL context. A change of the display mode makes a new one, and the old
/// one takes its textures along.
struct Resources {
    context: HGLRC,
    extensions: Extensions,
    atlas: Option<Atlas>,
    /// The textures of the scripts' pictures and the version of the pixels in each, by the pictures'
    /// numbers
    images: HashMap<u32, (u32, u32)>,
}

#[derive(Default)]
pub struct Painter {
    resources: Option<Resources>,
}

/// The picture to draw on. Lengths are in pixels, from the top left.
pub struct Canvas<'a> {
    atlas: RefCell<&'a mut Atlas>,
    images: RefCell<&'a mut HashMap<u32, (u32, u32)>>,
    /// The font size of the hook's own texts
    size: i32,
    pub width: f32,
    pub height: f32,
}

impl Canvas<'_> {
    /// The width of a character in the hook's own texts.
    pub fn character_width(&self) -> f32 {
        fonts::advance(Font::MONO, self.size, '0') as f32
    }

    pub fn character_height(&self) -> f32 {
        self.size as f32
    }

    pub fn rectangle(&self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        let (right, bottom) = (x + width, y + height);
        let corners = [(x, y), (x, bottom), (right, bottom), (right, y)].map(Point::from);
        self.quad(corners, color);
    }

    pub fn quad(&self, corners: [Point; 4], color: Color) {
        // SAFETY: a canvas exists only inside `Painter::paint`, with a context.
        unsafe {
            glDisable(GL_TEXTURE_2D);
            set_color(color);
            glBegin(GL_QUADS);
            for corner in corners {
                glVertex2f(corner.x, corner.y);
            }
            glEnd();
        }
    }

    /// Draws a picture. `places` are the parts of it at the corners, from 0 to 1.
    pub fn image(&self, image: &Image, corners: [Point; 4], places: [Point; 4], color: Color) {
        self.textured(image, color, || {
            for (corner, place) in corners.iter().zip(places) {
                // SAFETY: as above.
                unsafe {
                    glTexCoord2f(place.x, place.y);
                    glVertex2f(corner.x, corner.y);
                }
            }
        });
    }

    fn textured(&self, image: &Image, color: Color, corners: impl FnOnce()) {
        // SAFETY: as above, and an image has as many pixels as its size says.
        unsafe {
            let (width, height) = (image.width as i32, image.height as i32);
            let pixels = image.pixels.as_ptr();
            let mut images = self.images.borrow_mut();
            let (texture, version) = images.entry(image.number).or_insert_with(|| {
                let texture = new_texture(width, height, GL_RGBA8, GL_RGBA, pixels.cast());
                (texture, image.version)
            });
            glEnable(GL_TEXTURE_2D);
            glBindTexture(GL_TEXTURE_2D, *texture);
            if *version != image.version {
                *version = image.version;
                glTexSubImage2D(
                    GL_TEXTURE_2D,
                    0,
                    0,
                    0,
                    width,
                    height,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    pixels.cast(),
                );
            }
            set_color(color);
            glBegin(GL_QUADS);
            corners();
            glEnd();
        }
    }

    /// From here on, places are in the world of a view, until [`leave`](Self::leave).
    pub fn enter(&self, view: &View) {
        let [left, bottom, width, height] = view.area;
        // SAFETY: as above. The painter puts all of it back.
        unsafe {
            glViewport(left, bottom, width, height);
            glMatrixMode(GL_PROJECTION);
            glPushMatrix();
            glLoadMatrixf(view.projection().as_ptr());
            glMatrixMode(GL_MODELVIEW);
            glPushMatrix();
            glLoadMatrixf(view.world().as_ptr());
            glDepthFunc(GL_LEQUAL);
            glDepthMask(0);
            // Or a surface on the ground would flicker
            glEnable(GL_POLYGON_OFFSET_FILL);
            glPolygonOffset(-1.0, -4.0);
        }
    }

    pub fn leave(&self) {
        // SAFETY: as above, after `enter`.
        unsafe {
            glMatrixMode(GL_PROJECTION);
            glPopMatrix();
            glMatrixMode(GL_MODELVIEW);
            glPopMatrix();
        }
    }

    /// Whether what stands in front hides what follows.
    pub fn hide_behind_things(&self, hide: bool) {
        // SAFETY: as above.
        unsafe {
            if hide {
                glEnable(GL_DEPTH_TEST);
            } else {
                glDisable(GL_DEPTH_TEST);
            }
        }
    }

    /// A surface in the world.
    pub fn surface(&self, corners: [Vec3; 4], color: Color) {
        // SAFETY: as above.
        unsafe {
            glDisable(GL_TEXTURE_2D);
            set_color(color);
            glBegin(GL_QUADS);
            for corner in corners {
                glVertex3f(corner.x, corner.y, corner.z);
            }
            glEnd();
        }
    }

    /// A picture in the world, with `places` as for [`image`](Self::image).
    pub fn picture(&self, image: &Image, corners: [Vec3; 4], places: [Point; 4], color: Color) {
        self.textured(image, color, || {
            for (corner, place) in corners.iter().zip(places) {
                // SAFETY: as above.
                unsafe {
                    glTexCoord2f(place.x, place.y);
                    glVertex3f(corner.x, corner.y, corner.z);
                }
            }
        });
    }

    /// Draws in pixels, as on the screen, on a surface in the world that faces the camera. A pixel
    /// is as long as `unit`.
    pub fn facing(&self, camera: &Pose, at: Vec3, unit: f32, draw: impl FnOnce()) {
        let (right, down) = (camera.right * unit, camera.up * -unit);
        let matrix = [
            right.x, right.y, right.z, 0.0, down.x, down.y, down.z, 0.0, 0.0, 0.0, 0.0, 0.0, at.x,
            at.y, at.z, 1.0,
        ];
        // SAFETY: as above.
        unsafe {
            glPushMatrix();
            glMultMatrixf(matrix.as_ptr());
            draw();
            glPopMatrix();
        }
    }

    /// Text of the hook itself.
    pub fn text(&self, x: f32, y: f32, text: &str, color: Color) {
        self.text_in(Font::MONO, (self.size, 1.0), (x, y), text, color);
    }

    /// Text in characters of a size in pixels that are drawn larger by a factor.
    pub fn text_in(
        &self,
        font: Font,
        (size, stretch): (i32, f32),
        (x, y): (f32, f32),
        text: &str,
        color: Color,
    ) {
        let mut atlas = self.atlas.borrow_mut();
        // On whole pixels, or the characters blur
        let (mut x, y) = (x.round(), y.round());
        for c in text.chars() {
            // SAFETY: as above. Each character is drawn at once, because the next one may be the
            // one that empties the atlas.
            unsafe {
                let placed = atlas.place(font, size, c);
                let part = |pixel: i32| pixel as f32 / ATLAS as f32;
                let (left, top) = (part(placed.x), part(placed.y));
                let right = part(placed.x + placed.width);
                let bottom = part(placed.y + placed.height);
                let start = x - placed.before as f32 * stretch;
                let end = start + placed.width as f32 * stretch;
                let below = y + placed.height as f32 * stretch;
                glEnable(GL_TEXTURE_2D);
                glBindTexture(GL_TEXTURE_2D, atlas.texture);
                set_color(color);
                glBegin(GL_QUADS);
                for (u, v, x, y) in [
                    (left, top, start, y),
                    (left, bottom, start, below),
                    (right, bottom, end, below),
                    (right, top, end, y),
                ] {
                    glTexCoord2f(u, v);
                    glVertex2f(x, y);
                }
                glEnd();
                x += placed.advance as f32 * stretch;
            }
        }
    }
}

/// # Safety
/// An OpenGL context must be current.
unsafe fn set_color(color: Color) {
    // SAFETY: guaranteed by the caller.
    unsafe { glColor4f(color.red, color.green, color.blue, color.alpha) };
}

impl Painter {
    /// Draws over the picture and leaves the game's OpenGL state as it was.
    ///
    /// # Safety
    /// Must run right before the buffers of `dc` are swapped, with its OpenGL context current.
    pub unsafe fn paint(&mut self, dc: HDC, draw: impl FnOnce(&Canvas)) {
        let mut area = RECT::default();
        // SAFETY: guaranteed by the caller.
        unsafe {
            GetClientRect(WindowFromDC(dc), &mut area);
            self.paint_on(area.right - area.left, area.bottom - area.top, draw);
        }
    }

    /// The same, on a target of this size in pixels.
    ///
    /// # Safety
    /// The game's OpenGL context must be current.
    pub unsafe fn paint_on(&mut self, width: i32, height: i32, draw: impl FnOnce(&Canvas)) {
        // SAFETY: guaranteed by the caller.
        let context = unsafe { wglGetCurrentContext() };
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
                atlas: None,
                images: HashMap::new(),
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

            glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
            for name in [
                GL_UNPACK_ROW_LENGTH,
                GL_UNPACK_SKIP_ROWS,
                GL_UNPACK_SKIP_PIXELS,
            ] {
                glPixelStorei(name, 0);
            }
            for image in screen::take_freed() {
                if let Some((texture, _)) = resources.images.remove(&image) {
                    glDeleteTextures(1, &texture);
                }
            }
            draw(&Canvas {
                atlas: RefCell::new(resources.atlas.get_or_insert_with(|| Atlas::new())),
                images: RefCell::new(&mut resources.images),
                size: (height / 55).clamp(14, 32),
                width: width as f32,
                height: height as f32,
            });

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
