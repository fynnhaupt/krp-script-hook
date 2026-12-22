//! What the hook itself shows over the picture: a notice and the pointer.

use krp_script_hook_sdk::{Color, Point, SCREEN_HEIGHT};

use crate::paint::Canvas;

const NOTICE_BACKGROUND: Color = Color::rgb(0.45, 0.08, 0.08).alpha(0.92);
const TEXT: Color = Color::rgb(0.92, 0.92, 0.92);

/// A message at the top of the screen.
pub fn notice(canvas: &Canvas, text: &str) {
    let (width, height) = (canvas.character_width(), canvas.character_height());
    canvas.rectangle(0.0, 0.0, canvas.width, height * 2.0, NOTICE_BACKGROUND);
    let x = (canvas.width - text.chars().count() as f32 * width) / 2.0;
    canvas.text(x.max(width), height / 2.0, text, TEXT);
}

/// An arrow whose tip is at a place, in the scripts' units.
pub fn pointer(canvas: &Canvas, (x, y): (f32, f32)) {
    let scale = canvas.height / SCREEN_HEIGHT;
    // Two halves, as each must be convex
    let left = [(0.0, 0.0), (0.0, 26.0), (7.0, 20.0), (7.0, 7.0)];
    let right = [(0.0, 0.0), (7.0, 7.0), (7.0, 20.0), (19.0, 19.0)];
    let arrow = |shift_x: f32, shift_y: f32, color| {
        for half in [left, right] {
            let corner = |(dx, dy): (f32, f32)| Point {
                x: (x + dx + shift_x) * scale,
                y: (y + dy + shift_y) * scale,
            };
            canvas.quad(half.map(corner), color);
        }
    };
    for (shift_x, shift_y) in [(-1.5, -1.5), (-1.5, 1.5), (1.5, -1.5), (1.5, 1.5)] {
        arrow(shift_x, shift_y, Color::BLACK);
    }
    arrow(0.0, 0.0, Color::WHITE);
}
