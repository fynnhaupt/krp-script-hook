//! What the hook itself shows over the picture: the console and a notice.

use krp_script_hook_sdk::abi::Level;
use krp_script_hook_sdk::{Color, Point, SCREEN_HEIGHT};

use crate::console::Console;
use crate::log::{HOOK, Line};
use crate::paint::Canvas;

const BACKGROUND: Color = Color::rgb(0.05, 0.05, 0.07).alpha(0.88);
const INPUT_BACKGROUND: Color = Color::rgb(0.12, 0.12, 0.16).alpha(0.95);
const NOTICE_BACKGROUND: Color = Color::rgb(0.45, 0.08, 0.08).alpha(0.92);
const TEXT: Color = Color::rgb(0.92, 0.92, 0.92);
const FAINT: Color = Color::rgb(0.55, 0.55, 0.6);
const WARNING: Color = Color::rgb(1.0, 0.8, 0.3);
const ERROR: Color = Color::rgb(1.0, 0.42, 0.38);
const HOOK_NAME: Color = Color::rgb(0.7, 0.7, 0.75);
/// The colours of the scripts' names
const NAMES: [Color; 8] = [
    Color::rgb(0.40, 0.76, 1.0),
    Color::rgb(0.55, 0.9, 0.5),
    Color::rgb(1.0, 0.62, 0.35),
    Color::rgb(0.85, 0.6, 1.0),
    Color::rgb(0.35, 0.9, 0.85),
    Color::rgb(1.0, 0.6, 0.78),
    Color::rgb(0.9, 0.88, 0.45),
    Color::rgb(0.65, 0.72, 1.0),
];
/// The part of the screen that the console covers
const PART: f32 = 0.5;
const SUGGESTIONS: usize = 8;

/// Always the same colour for the same name.
fn name_color(name: &str) -> Color {
    if name == HOOK {
        return HOOK_NAME;
    }
    let sum = name.bytes().fold(7_usize, |sum, byte| {
        sum.wrapping_mul(31).wrapping_add(byte.into())
    });
    NAMES[sum % NAMES.len()]
}

fn text_color(line: &Line) -> Color {
    match line.level {
        Level::Info => TEXT,
        Level::Warning => WARNING,
        Level::Error => ERROR,
    }
}

pub fn console(canvas: &Canvas, console: &mut Console, suggestions: &[String]) {
    let (width, height) = (canvas.character_width(), canvas.character_height());
    let margin = width;
    let columns = ((canvas.width - 2.0 * margin) / width).max(1.0) as usize;
    let rows = ((canvas.height * PART) / height).max(2.0) as usize - 1;
    let input_top = rows as f32 * height + margin;
    canvas.rectangle(0.0, 0.0, canvas.width, input_top, BACKGROUND);
    let scrolled = console.is_scrolled();
    let view = console.view(columns, rows);
    // The newest line is right above the input
    let empty = rows - view.len();
    for (index, row) in view.iter().enumerate() {
        let y = margin / 2.0 + (empty + index) as f32 * height;
        let mut x = margin;
        if row.first {
            let name = format!("[{}] ", row.line.source);
            canvas.text(x, y, &name, name_color(&row.line.source));
            x += name.chars().count() as f32 * width;
        }
        canvas.text(x, y, &row.text, text_color(row.line));
    }
    if scrolled {
        let hint = "PageDown for newer lines";
        let x = canvas.width - margin - hint.len() as f32 * width;
        canvas.rectangle(
            x - margin,
            0.0,
            canvas.width - x + margin,
            height,
            INPUT_BACKGROUND,
        );
        canvas.text(x, 0.0, hint, FAINT);
    }

    canvas.rectangle(
        0.0,
        input_top,
        canvas.width,
        height + margin,
        INPUT_BACKGROUND,
    );
    let y = input_top + margin / 2.0;
    let input: Vec<char> = console.input().chars().collect();
    // A long input scrolls so that the cursor stays in the picture
    let room = columns.saturating_sub(3).max(1);
    let start = console.cursor().saturating_sub(room);
    let shown: String = input.iter().skip(start).take(room).collect();
    let x = margin + 2.0 * width;
    canvas.text(margin, y, ">", FAINT);
    canvas.text(x, y, &shown, TEXT);
    let cursor = x + (console.cursor() - start) as f32 * width;
    canvas.rectangle(cursor, y, (width / 6.0).max(1.0), height, TEXT);

    if !input.is_empty() && !suggestions.is_empty() {
        let mut list: String = suggestions
            .iter()
            .take(SUGGESTIONS)
            .map(|name| format!("{name}  "))
            .collect();
        if suggestions.len() > SUGGESTIONS {
            list.push_str("...");
        }
        let y = input_top + height + margin;
        let list = list.trim_end();
        let list_width = (list.chars().count() + 4) as f32 * width;
        canvas.rectangle(0.0, y, list_width, height, BACKGROUND);
        canvas.text(x, y, list, FAINT);
    }
}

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
