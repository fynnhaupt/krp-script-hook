//! What the scripts draw into the world in a frame. The painter goes through the list right after
//! the engine has drawn the world, with the same cameras: `docs/research/world-drawing.md`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Color, Font, Point, Pose, Vec3, WorldShape};

use crate::game;
use crate::paint::Canvas;
use crate::screen;
use crate::vehicle::cross;

const MAXIMUM_SHAPES: usize = 50_000;

const VIEWPORTS: usize = 0x970CC0;
const VIEWPORT_SIZE: usize = 1872;
const VIEWPORT_COUNT: usize = 10;
/// Leads to a pointer to what the engine draws on.
const TARGET: usize = 0x976D60;

/// A [`WorldShape`] with a text of its own.
enum Item {
    Line {
        ends: [Vec3; 2],
        width: f32,
        color: Color,
    },
    Surface {
        corners: [Vec3; 4],
        image: u32,
        color: Color,
    },
    Sprite {
        at: Vec3,
        width: f32,
        height: f32,
        image: u32,
        color: Color,
    },
    Text {
        at: Vec3,
        height: f32,
        color: Color,
        text: String,
    },
}

thread_local! {
    /// By script, each with whether it shows through walls.
    static ITEMS: RefCell<BTreeMap<ScriptId, Vec<(bool, Item)>>> = RefCell::default();
}

/// A picture of the world: the part of the target it has, and its camera.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// From the left, from below, width and height, in pixels
    pub area: [i32; 4],
    pub camera: Pose,
    /// How wide and how high the picture is at a distance of 1 from its middle
    pub half: (f32, f32),
    pub near: f32,
    pub far: f32,
}

impl View {
    fn new(area: [i32; 4], camera: Pose, field_of_view: f32, near: f32, far: f32) -> Self {
        const NARROW: f32 = 4.0 / 3.0;
        let aspect = area[2] as f32 / area[3] as f32;
        let zoom = (field_of_view.to_radians() / 2.0).tan();
        let wide = zoom * (aspect / NARROW).max(1.0);
        Self {
            area,
            camera,
            half: (wide, wide / aspect),
            // As the engine changes it with the zoom
            near: near * 10.0_f32.to_radians().tan() / wide,
            far,
        }
    }

    /// Column by column, as OpenGL takes it.
    pub fn projection(&self) -> [f32; 16] {
        let mut matrix = [0.0; 16];
        let depth = self.far - self.near;
        matrix[0] = 1.0 / self.half.0;
        matrix[5] = 1.0 / self.half.1;
        matrix[10] = (self.far + self.near) / depth;
        matrix[11] = 1.0;
        matrix[14] = -2.0 * self.far * self.near / depth;
        matrix
    }

    /// Column by column: from the world to the camera.
    pub fn world(&self) -> [f32; 16] {
        let Pose {
            right,
            up,
            forward,
            position,
        } = self.camera;
        let away = |axis: Vec3| -position.dot(axis);
        [
            right.x,
            up.x,
            forward.x,
            0.0,
            right.y,
            up.y,
            forward.y,
            0.0,
            right.z,
            up.z,
            forward.z,
            0.0,
            away(right),
            away(up),
            away(forward),
            1.0,
        ]
    }

    /// How many pixels a metre is at a place; nothing behind the camera.
    fn pixels(&self, at: Vec3) -> Option<f32> {
        let depth = (at - self.camera.position).dot(self.camera.forward);
        (depth > 0.0).then(|| self.area[3] as f32 / (2.0 * self.half.1 * depth))
    }
}

/// The size of what the engine draws on.
pub fn target_size() -> Option<(i32, i32)> {
    // SAFETY: static data, null until the graphics are there.
    unsafe {
        let place: usize = game::read(TARGET);
        if place == 0 {
            return None;
        }
        let target = (place as *const usize).read();
        if target == 0 {
            return None;
        }
        Some((
            ((target + 24) as *const i32).read(),
            ((target + 28) as *const i32).read(),
        ))
    }
}

fn views(width: i32, height: i32) -> Vec<View> {
    (0..VIEWPORT_COUNT)
        .map(|index| VIEWPORTS + VIEWPORT_SIZE * index)
        .filter_map(|viewport| {
            // SAFETY: the viewports are static data, and one in use has a view.
            unsafe {
                let view: usize = game::read(viewport + 48);
                if game::read::<i32>(viewport) == 0
                    || game::read::<i32>(viewport + 8) != 0
                    || view == 0
                {
                    return None;
                }
                let part = |offset: usize| game::read::<f32>(viewport + offset);
                let area = [
                    part(28) * width as f32,
                    part(36) * height as f32,
                    part(20) * width as f32,
                    part(24) * height as f32,
                ]
                .map(|length| length.round() as i32);
                let matrix = ((view + 0x60) as *const [[f32; 4]; 3]).read();
                let column =
                    |index: usize| Vec3::new(matrix[0][index], matrix[1][index], matrix[2][index]);
                let camera = Pose {
                    right: column(0),
                    up: column(1),
                    forward: column(2),
                    position: column(3),
                };
                let field_of_view = ((view + 4) as *const f32).read();
                (area[2] > 0 && area[3] > 0)
                    .then(|| View::new(area, camera, field_of_view, part(104), part(112)))
            }
        })
        .collect()
}

/// Adds to the world of this frame.
///
/// # Safety
/// The shape's text must be valid.
pub unsafe fn draw(script: ScriptId, shape: &WorldShape, through_walls: bool) {
    let item = match *shape {
        WorldShape::Line { ends, width, color } => Item::Line { ends, width, color },
        WorldShape::Surface {
            corners,
            image,
            color,
        } => Item::Surface {
            corners,
            image,
            color,
        },
        WorldShape::Sprite {
            at,
            width,
            height,
            image,
            color,
        } => Item::Sprite {
            at,
            width,
            height,
            image,
            color,
        },
        WorldShape::Text {
            at,
            height,
            color,
            text,
        } => Item::Text {
            at,
            height,
            color,
            // SAFETY: guaranteed by the caller.
            text: unsafe { text.read() },
        },
    };
    ITEMS.with_borrow_mut(|items| {
        let items = items.entry(script).or_default();
        if items.len() < MAXIMUM_SHAPES {
            items.push((through_walls, item));
        }
    });
}

pub fn has_items() -> bool {
    ITEMS.with_borrow(|items| items.values().any(|items| !items.is_empty()))
}

pub fn clear() {
    ITEMS.with_borrow_mut(|items| items.values_mut().for_each(Vec::clear));
}

/// Forgets a script that was stopped.
pub fn remove(script: ScriptId) {
    ITEMS.with_borrow_mut(|items| items.remove(&script));
}

/// The corners of a line that is as wide as given when seen from a place.
fn ribbon([from, to]: [Vec3; 2], width: f32, seen_from: Vec3) -> Option<[Vec3; 4]> {
    let aside = |at: Vec3| {
        let across = cross(to - from, seen_from - at);
        let length = across.length();
        (length > 1e-9).then(|| across * (width / 2.0 / length))
    };
    let (start, end) = (aside(from)?, aside(to)?);
    Some([from + start, from - start, to - end, to + end])
}

/// Draws the list into each picture of the world.
pub fn paint(canvas: &Canvas) {
    const WHOLE: [Point; 4] = [
        Point { x: 0.0, y: 0.0 },
        Point { x: 0.0, y: 1.0 },
        Point { x: 1.0, y: 1.0 },
        Point { x: 1.0, y: 0.0 },
    ];
    ITEMS.with_borrow(|scripts| {
        for view in views(canvas.width as i32, canvas.height as i32) {
            canvas.enter(&view);
            for (script, items) in scripts {
                for (through_walls, item) in items {
                    canvas.hide_behind_things(!through_walls);
                    match item {
                        Item::Line { ends, width, color } => {
                            if let Some(corners) = ribbon(*ends, *width, view.camera.position) {
                                canvas.surface(corners, *color);
                            }
                        }
                        Item::Surface {
                            corners,
                            image: 0,
                            color,
                        } => canvas.surface(*corners, *color),
                        Item::Surface {
                            corners,
                            image,
                            color,
                        } => screen::with_image(*script, *image, |image| {
                            canvas.picture(image, *corners, WHOLE, *color);
                        }),
                        Item::Sprite {
                            at,
                            width,
                            height,
                            image,
                            color,
                        } => screen::with_image(*script, *image, |image| {
                            let right = view.camera.right * (width / 2.0);
                            let up = view.camera.up * (height / 2.0);
                            let corners = [
                                *at - right + up,
                                *at - right - up,
                                *at + right - up,
                                *at + right + up,
                            ];
                            canvas.picture(image, corners, WHOLE, *color);
                        }),
                        Item::Text {
                            at,
                            height,
                            color,
                            text,
                        } => {
                            let Some(pixels) = view.pixels(*at) else {
                                continue;
                            };
                            let (size, stretch) = screen::pixels(*height, pixels);
                            let width = screen::line_width(Font::BOLD, (size, stretch), text);
                            // One pixel of the text in the world
                            let unit = height / (size as f32 * stretch);
                            canvas.facing(&view.camera, *at, unit, || {
                                let corner = (-width / 2.0, -(size as f32 * stretch) / 2.0);
                                canvas.text_in(Font::BOLD, (size, stretch), corner, text, *color);
                            });
                        }
                    }
                }
            }
            canvas.leave();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        let camera = Pose::upright(Vec3::new(0.0, 1.0, 0.0), 0.0);
        View::new([0, 0, 1600, 900], camera, 90.0, 0.1, 1000.0)
    }

    #[test]
    fn a_picture_keeps_its_height_when_it_is_wider() {
        let half = view().half;
        assert!((half.1 - 0.75).abs() < 1e-5, "{half:?}");
        assert!((half.0 - 0.75 * 16.0 / 9.0).abs() < 1e-5, "{half:?}");
        let pixels = view().pixels(Vec3::new(0.0, 1.0, 10.0)).unwrap();
        assert!((pixels - 60.0).abs() < 1e-3, "{pixels}");
        assert_eq!(view().pixels(Vec3::new(0.0, 1.0, -1.0)), None);
    }

    #[test]
    fn a_line_turns_to_the_camera() {
        let ends = [Vec3::new(-5.0, 0.0, 10.0), Vec3::new(5.0, 0.0, 10.0)];
        let corners = ribbon(ends, 0.2, Vec3::default()).unwrap();
        for corner in corners {
            // Seen from the front, the width is up and down
            assert!((corner.y.abs() - 0.1).abs() < 1e-6, "{corner:?}");
            assert!((corner.z - 10.0).abs() < 1e-6, "{corner:?}");
        }
        let above = ribbon(ends, 0.2, Vec3::new(0.0, 50.0, 10.0)).unwrap();
        assert!(above.iter().all(|corner| corner.y.abs() < 1e-6));
        assert!(ribbon([ends[0], ends[0]], 0.2, Vec3::default()).is_none());
    }
}
