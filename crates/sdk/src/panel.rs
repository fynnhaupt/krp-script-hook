//! A window with buttons and the like, made from drawing and input.

use std::ops::RangeInclusive;

use crate::{Align, Color, Context, Focus, Font, Mouse, Point, Result, SCREEN_HEIGHT};

const TITLE_HEIGHT: f32 = 40.0;
const ROW: f32 = 34.0;
const GAP: f32 = 8.0;
const MARGIN: f32 = 14.0;
const TEXT: f32 = 24.0;

const BACKGROUND: Color = Color::rgb(0.07, 0.07, 0.1).alpha(0.92);
const TITLE: Color = Color::rgb(0.14, 0.15, 0.2);
const WIDGET: Color = Color::rgb(0.2, 0.21, 0.28);
const HOVERED: Color = Color::rgb(0.28, 0.3, 0.4);
const ACCENT: Color = Color::rgb(0.3, 0.6, 1.0);
const LABEL: Color = Color::rgb(0.92, 0.92, 0.94);

/// A window that the player can move, with widgets below each other.
///
/// Keep it in the script and call [`show`](Self::show) in every frame while it is open:
///
/// ```no_run
/// # use krp_script_hook_sdk::{Context, Panel};
/// # struct Menu { panel: Panel, is_open: bool, lights: bool, volume: f32 }
/// # impl Menu {
/// fn frame(&mut self, context: &mut Context) {
///     if self.is_open {
///         let shown = self.panel.show(context, |ui| {
///             ui.label("Settings");
///             ui.checkbox("Lights", &mut self.lights);
///             ui.slider("Volume", &mut self.volume, 0.0..=1.0);
///             if ui.button("Say hello") {
///                 ui.context().log().info("hello");
///             }
///         });
///         match shown {
///             Ok(still_open) => self.is_open = still_open,
///             Err(error) => {
///                 context.log().warning(format!("no menu: {error}"));
///                 self.is_open = false;
///             }
///         }
///     }
/// }
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Panel {
    title: String,
    at: Point,
    width: f32,
    /// As it was in the last frame, which is how high the background is
    height: f32,
    /// The widget that the mouse holds or that takes the typed text, by its place in the panel
    held: Option<usize>,
    typing: Option<usize>,
    /// Where the mouse holds the title bar
    moved_from: Option<Point>,
}

impl Panel {
    /// Makes a panel near the top left of the screen.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            at: Point { x: 60.0, y: 120.0 },
            width: 420.0,
            height: TITLE_HEIGHT,
            held: None,
            typing: None,
            moved_from: None,
        }
    }

    /// Puts its top left corner elsewhere.
    pub fn at(mut self, at: impl Into<Point>) -> Self {
        self.at = at.into();
        self
    }

    /// Changes its width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Shows the panel in this frame. The function adds the widgets, from top to bottom.
    ///
    /// The panel takes the [mouse](Focus::MOUSE), so the player can go on driving, and everything
    /// while a text field is edited. It fails if another script has the input.
    ///
    /// Show only one panel at a time: a script has the input once, so two would take the typed text
    /// and the clicks from each other.
    ///
    /// Returns `false` once the player closes the panel with the cross. If the script stops
    /// showing it by itself, it must call [`close`](Self::close).
    pub fn show(&mut self, context: &mut Context, add: impl FnOnce(&mut Ui)) -> Result<bool> {
        context.take_input(if self.typing.is_some() {
            Focus::EVERYTHING
        } else {
            Focus::MOUSE
        })?;
        let mouse = context.mouse().unwrap_or_default();
        self.drag(&mouse, context.draw().width());

        let Panel { at, width, .. } = *self;
        let draw = context.draw();
        draw.rectangle(at, width, self.height, BACKGROUND);
        draw.rectangle(at, width, TITLE_HEIGHT, TITLE);
        let text_at = (at.x + MARGIN, at.y + (TITLE_HEIGHT - TEXT) / 2.0);
        draw.text_with(text_at, TEXT, LABEL, Font::BOLD, Align::LEFT, &self.title);
        let cross = self.cross();
        let is_over_cross = cross.contains(&mouse);
        let color = if is_over_cross { Color::RED } else { LABEL };
        let Point { x, y } = cross.center();
        for side in [-7.0, 7.0] {
            draw.line((x - side, y - 7.0), (x + side, y + 7.0), 2.5, color);
        }

        if mouse.left.was_pressed {
            self.held = None;
            self.typing = None;
        }
        let typed = if self.typing.is_some() {
            context.typed_text()
        } else {
            String::new()
        };
        let mut ui = Ui {
            context,
            mouse,
            typed,
            area: Area {
                at: Point {
                    x: at.x + MARGIN,
                    y: at.y + TITLE_HEIGHT + GAP,
                },
                width: width - 2.0 * MARGIN,
                height: ROW,
            },
            count: 0,
            held: self.held,
            typing: self.typing,
        };
        add(&mut ui);
        self.held = ui.held.filter(|_| mouse.left.is_down);
        self.typing = ui.typing;
        self.height = ui.area.at.y - at.y;

        let closed = mouse.left.was_pressed && is_over_cross;
        if closed {
            self.close(context);
        }
        Ok(!closed)
    }

    /// Gives the input back to the game. Call it when the script stops showing the panel.
    pub fn close(&mut self, context: &mut Context) {
        self.held = None;
        self.typing = None;
        self.moved_from = None;
        context.release_input();
    }

    fn cross(&self) -> Area {
        Area {
            at: Point {
                x: self.at.x + self.width - TITLE_HEIGHT,
                y: self.at.y,
            },
            width: TITLE_HEIGHT,
            height: TITLE_HEIGHT,
        }
    }

    fn drag(&mut self, mouse: &Mouse, screen_width: f32) {
        let title = Area {
            at: self.at,
            width: self.width,
            height: TITLE_HEIGHT,
        };
        if mouse.left.was_pressed && title.contains(mouse) && !self.cross().contains(mouse) {
            self.moved_from = Some(Point {
                x: mouse.x - self.at.x,
                y: mouse.y - self.at.y,
            });
        }
        if let Some(held) = self.moved_from {
            // The title bar stays where the mouse can reach it
            self.at = Point {
                x: (mouse.x - held.x).clamp(TITLE_HEIGHT - self.width, screen_width - TITLE_HEIGHT),
                y: (mouse.y - held.y).clamp(0.0, SCREEN_HEIGHT - TITLE_HEIGHT),
            };
        }
        if !mouse.left.is_down {
            self.moved_from = None;
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Area {
    at: Point,
    width: f32,
    height: f32,
}

impl Area {
    fn contains(&self, mouse: &Mouse) -> bool {
        (self.at.x..self.at.x + self.width).contains(&mouse.x)
            && (self.at.y..self.at.y + self.height).contains(&mouse.y)
    }

    fn center(&self) -> Point {
        Point {
            x: self.at.x + self.width / 2.0,
            y: self.at.y + self.height / 2.0,
        }
    }
}

/// Adds widgets to a [`Panel`]. Widgets are told apart by their order, so keep it while the player
/// uses one.
pub struct Ui<'a> {
    context: &'a mut Context,
    mouse: Mouse,
    typed: String,
    /// Where the next widget goes
    area: Area,
    count: usize,
    held: Option<usize>,
    typing: Option<usize>,
}

impl Ui<'_> {
    /// The context of the callback that shows the panel.
    pub fn context(&mut self) -> &mut Context {
        self.context
    }

    /// Leaves some room.
    pub fn space(&mut self) {
        self.area.at.y += ROW / 2.0;
    }

    /// A line of text.
    pub fn label(&mut self, text: &str) {
        self.next();
        self.text(0.0, LABEL, text);
        self.advance();
    }

    /// A button. Returns `true` when it is clicked.
    pub fn button(&mut self, text: &str) -> bool {
        let widget = self.next();
        let color = self.color(widget);
        let draw = self.context.draw();
        draw.rectangle(self.area.at, self.area.width, ROW, color);
        let at = (self.area.center().x, self.area.at.y + (ROW - TEXT) / 2.0);
        draw.text_with(at, TEXT, LABEL, Font::NORMAL, Align::CENTER, text);
        let clicked = self.is_clicked(widget);
        self.advance();
        clicked
    }

    /// A box to tick. Returns `true` when it changes.
    pub fn checkbox(&mut self, text: &str, value: &mut bool) -> bool {
        const BOX: f32 = 22.0;
        let widget = self.next();
        let color = self.color(widget);
        let Point { x, y } = self.area.at;
        let y = y + (ROW - BOX) / 2.0;
        let clicked = self.is_clicked(widget);
        *value ^= clicked;
        let draw = self.context.draw();
        draw.rectangle((x, y), BOX, BOX, color);
        if *value {
            draw.rectangle((x + 5.0, y + 5.0), BOX - 10.0, BOX - 10.0, ACCENT);
        }
        self.text(BOX + GAP, LABEL, text);
        self.advance();
        clicked
    }

    /// A number between two limits, to drag. Returns `true` when it changes.
    pub fn slider(&mut self, text: &str, value: &mut f32, range: RangeInclusive<f32>) -> bool {
        let widget = self.next();
        let color = self.color(widget);
        self.hold(widget);
        let (start, end) = (*range.start(), *range.end());
        let Area { at, width, .. } = self.area;
        let before = *value;
        if self.held == Some(widget) {
            let part = ((self.mouse.x - at.x) / width).clamp(0.0, 1.0);
            *value = start + (end - start) * part;
        }
        let part = if end > start {
            ((*value - start) / (end - start)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let draw = self.context.draw();
        draw.rectangle(at, width, ROW, color);
        draw.rectangle(at, width * part, ROW, ACCENT.alpha(0.55));
        let right = (at.x + width - GAP, at.y + (ROW - TEXT) / 2.0);
        let number = format!("{value:.2}");
        draw.text_with(right, TEXT, LABEL, Font::MONO, Align::RIGHT, &number);
        self.text(GAP, LABEL, text);
        self.advance();
        *value != before
    }

    /// A line of text to edit after a click on it. The hint shows while it is empty. Returns
    /// `true` when the player presses Enter.
    pub fn text_field(&mut self, hint: &str, value: &mut String) -> bool {
        let widget = self.next();
        let color = self.color(widget);
        if self.is_clicked(widget) {
            self.typing = Some(widget);
        }
        let is_edited = self.typing == Some(widget);
        let entered = is_edited && edit(value, &std::mem::take(&mut self.typed));
        if entered {
            self.typing = None;
        }
        let Area { at, width, .. } = self.area;
        let draw = self.context.draw();
        draw.rectangle(at, width, ROW, color);
        if is_edited {
            draw.rectangle((at.x, at.y + ROW - 2.0), width, 2.0, ACCENT);
        }
        // The end of a long text stays visible
        let room = width - 2.0 * GAP - 4.0;
        let mut start = value.len();
        let mut used = 0.0;
        for (at, c) in value.char_indices().rev() {
            used += draw.text_width(TEXT, Font::NORMAL, c.encode_utf8(&mut [0; 4]));
            if used > room {
                break;
            }
            start = at;
        }
        let shown = &value[start..];
        if is_edited {
            let x = at.x + GAP + draw.text_width(TEXT, Font::NORMAL, shown) + 1.0;
            draw.rectangle((x, at.y + 6.0), 2.0, ROW - 12.0, LABEL);
        }
        if value.is_empty() && !is_edited {
            self.text(GAP, LABEL.alpha(0.45), hint);
        } else {
            self.text(GAP, LABEL, shown);
        }
        self.advance();
        entered
    }

    fn next(&mut self) -> usize {
        self.count += 1;
        self.count - 1
    }

    fn advance(&mut self) {
        self.area.at.y += ROW + GAP;
    }

    fn text(&self, indent: f32, color: Color, text: &str) {
        let Point { x, y } = self.area.at;
        let at = (x + indent, y + (ROW - TEXT) / 2.0);
        self.context.draw().text(at, TEXT, color, text);
    }

    fn color(&self, widget: usize) -> Color {
        let is_free = self.held.is_none_or(|held| held == widget);
        if is_free && self.area.contains(&self.mouse) {
            HOVERED
        } else {
            WIDGET
        }
    }

    fn hold(&mut self, widget: usize) {
        if self.mouse.left.was_pressed && self.area.contains(&self.mouse) {
            self.held = Some(widget);
        }
    }

    /// Pressed and let go on the same widget.
    fn is_clicked(&mut self, widget: usize) -> bool {
        self.hold(widget);
        self.held == Some(widget) && self.mouse.left.was_released && self.area.contains(&self.mouse)
    }
}

/// Applies typed characters to a text; `true` once Enter is among them.
fn edit(value: &mut String, typed: &str) -> bool {
    for c in typed.chars() {
        match c {
            '\r' => return true,
            '\u{8}' => {
                value.pop();
            }
            c if !c.is_control() => value.push(c),
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Button;

    #[test]
    fn typing_edits_the_end_of_a_text() {
        let mut text = "Käse".to_owned();
        assert!(!edit(&mut text, "\u{8}\u{8}n\t"));
        assert_eq!(text, "Kän");
        assert!(edit(&mut text, "!\rignored"));
        assert_eq!(text, "Kän!");
    }

    #[test]
    fn the_title_bar_moves_the_panel_and_stays_in_reach() {
        let mouse = |x, y, was_pressed| Mouse {
            x,
            y,
            left: Button {
                is_down: true,
                was_pressed,
                was_released: false,
            },
            ..Mouse::default()
        };
        let mut panel = Panel::new("Test").at((100.0, 100.0));
        panel.drag(&mouse(110.0, 110.0, true), 1920.0);
        panel.drag(&mouse(210.0, 160.0, false), 1920.0);
        assert_eq!((panel.at.x, panel.at.y), (200.0, 150.0));
        panel.drag(&mouse(5000.0, -300.0, false), 1920.0);
        assert_eq!((panel.at.x, panel.at.y), (1920.0 - TITLE_HEIGHT, 0.0));
        // Let go, and a press below the title bar doesn't take it again
        panel.drag(&Mouse::default(), 1920.0);
        let before = panel.at;
        panel.drag(&mouse(before.x + 5.0, 300.0, true), 1920.0);
        assert_eq!(panel.at, before);
    }
}
