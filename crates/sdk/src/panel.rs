//! A window with buttons and the like, made from drawing and input.

use std::ops::RangeInclusive;

use crate::{Align, Color, Context, Focus, Font, Mouse, Point, Result, SCREEN_HEIGHT};

const TITLE_HEIGHT: f32 = 40.0;
const ROW: f32 = 34.0;
const GAP: f32 = 8.0;
const MARGIN: f32 = 14.0;
const TEXT: f32 = 24.0;
/// How many options of a list show at once
const MOST_OPTIONS: usize = 8;
/// The most widgets that one is made of, each with a number of its own
const PARTS: usize = 4;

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
    open: Option<Open>,
    /// Where the mouse holds the title bar
    moved_from: Option<Point>,
}

/// The one widget that shows what it has to choose from below it.
#[derive(Clone, Copy, Debug)]
struct Open {
    widget: usize,
    /// The first option that shows, which the wheel moves by parts too
    first: f32,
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
            open: None,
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
            open: self.open,
        };
        add(&mut ui);
        self.held = ui.held.filter(|_| mouse.left.is_down);
        self.typing = ui.typing;
        self.open = ui.open;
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
        self.open = None;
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
    open: Option<Open>,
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
        let color = self.background(widget);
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
        let color = self.background(widget);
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
        self.drag(widget, text, value, range, ACCENT)
    }

    fn drag(
        &mut self,
        widget: usize,
        text: &str,
        value: &mut f32,
        range: RangeInclusive<f32>,
        fill: Color,
    ) -> bool {
        let color = self.background(widget);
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
        draw.rectangle(at, width * part, ROW, fill.alpha(0.55));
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
        let color = self.background(widget);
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

    /// One of several pages, by its place in the names. Show the widgets of the chosen one below it.
    /// Returns `true` when the player changes to another.
    ///
    /// ```no_run
    /// # use krp_script_hook_sdk::Ui;
    /// # fn add(ui: &mut Ui, page: &mut usize, name: &mut String, volume: &mut f32) {
    /// ui.tabs(page, &["Driver", "Sound"]);
    /// match page {
    ///     0 => _ = ui.text_field("Name", name),
    ///     _ => _ = ui.slider("Volume", volume, 0.0..=1.0),
    /// }
    /// # }
    /// ```
    pub fn tabs(&mut self, selected: &mut usize, names: &[impl AsRef<str>]) -> bool {
        const SPACE: f32 = 2.0;
        let row = self.area;
        let step = (row.width + SPACE) / names.len().max(1) as f32;
        let before = *selected;
        for (index, name) in names.iter().enumerate() {
            let widget = self.next();
            self.area = Area {
                at: Point {
                    x: row.at.x + index as f32 * step,
                    y: row.at.y,
                },
                width: step - SPACE,
                height: ROW,
            };
            let color = self.background(widget);
            if self.is_clicked(widget) {
                *selected = index;
            }
            let Area { at, width, .. } = self.area;
            let middle = (self.area.center().x, at.y + (ROW - TEXT) / 2.0);
            let name = self.cut(name.as_ref(), width - GAP);
            let draw = self.context.draw();
            draw.rectangle(at, width, ROW, color);
            if *selected == index {
                draw.rectangle((at.x, at.y + ROW - 4.0), width, 4.0, ACCENT);
            }
            draw.text_with(middle, TEXT, LABEL, Font::NORMAL, Align::CENTER, name);
        }
        self.area = row;
        self.advance();
        let has_changed = *selected != before;
        if has_changed {
            // The numbers belong to other widgets on another page
            self.typing = None;
            self.open = None;
        }
        has_changed
    }

    /// One of several options, by its place among them. A click opens the list, which the wheel
    /// scrolls if it is long. Returns `true` when the player chooses another one.
    ///
    /// ```no_run
    /// # use krp_script_hook_sdk::Ui;
    /// # fn add(ui: &mut Ui, tyres: &mut usize) {
    /// ui.choice("Tyres", tyres, &["Dry", "Wet"]);
    /// # }
    /// ```
    pub fn choice(
        &mut self,
        text: &str,
        selected: &mut usize,
        options: &[impl AsRef<str>],
    ) -> bool {
        let widget = self.next();
        let color = self.background(widget);
        // So that the chosen one is in the middle
        let first = selected.saturating_sub(MOST_OPTIONS / 2) as f32;
        let is_open = self.toggle(widget, first);
        let Area { at, width, .. } = self.area;
        let draw = self.context.draw();
        draw.rectangle(at, width, ROW, color);
        let (x, y) = (at.x + width - GAP - 7.0, at.y + ROW / 2.0);
        let tip = if is_open { -4.0 } else { 4.0 };
        for side in [-7.0, 7.0] {
            draw.line((x + side, y - tip), (x, y + tip), 2.5, LABEL);
        }
        let right = x - 7.0 - GAP;
        let left = at.x + GAP + draw.text_width(TEXT, Font::NORMAL, text) + GAP;
        let value = options.get(*selected).map_or("", AsRef::as_ref);
        let value = self.cut(value, right - left);
        let place = (right, at.y + (ROW - TEXT) / 2.0);
        draw.text_with(place, TEXT, LABEL, Font::NORMAL, Align::RIGHT, value);
        self.text(GAP, LABEL, text);
        self.advance();
        is_open && !options.is_empty() && self.options(widget + 1, selected, options)
    }

    /// The open list of a choice.
    fn options(
        &mut self,
        widget: usize,
        selected: &mut usize,
        options: &[impl AsRef<str>],
    ) -> bool {
        const BAR: f32 = 6.0;
        let shown = options.len().min(MOST_OPTIONS);
        // Right below the choice
        self.area.at.y -= GAP;
        self.area.height = shown as f32 * ROW;
        let is_free = self.held.is_none_or(|held| held == widget);
        let is_over = is_free && self.area.contains(&self.mouse);
        let first = self.open.as_mut().map_or(0, |open| {
            let turned = if is_over { self.mouse.wheel } else { 0.0 };
            open.first = (open.first - turned).clamp(0.0, (options.len() - shown) as f32);
            open.first.round() as usize
        });
        let Area { at, width, height } = self.area;
        let row = ((self.mouse.y - at.y) / ROW) as usize;
        for (place, option) in options.iter().skip(first).take(shown).enumerate() {
            let y = at.y + place as f32 * ROW;
            let is_hovered = is_over && place == row;
            let color = if is_hovered { HOVERED } else { TITLE };
            let option = self.cut(option.as_ref(), width - 3.0 * GAP - BAR);
            let draw = self.context.draw();
            draw.rectangle((at.x, y), width, ROW, color);
            if first + place == *selected {
                draw.rectangle((at.x, y), 4.0, ROW, ACCENT);
            }
            draw.text(
                (at.x + 2.0 * GAP, y + (ROW - TEXT) / 2.0),
                TEXT,
                LABEL,
                option,
            );
        }
        if shown < options.len() {
            let part = |count: usize| height * count as f32 / options.len() as f32;
            let place = (at.x + width - BAR, at.y + part(first));
            let draw = self.context.draw();
            draw.rectangle(place, BAR, part(shown), HOVERED);
        }
        let before = *selected;
        if self.is_clicked(widget) {
            *selected = first + row.min(shown - 1);
            self.open = None;
        }
        self.area.at.y += height + GAP;
        self.area.height = ROW;
        *selected != before
    }

    /// A colour. A click opens a slider for each of red, green and blue; how much it covers stays.
    /// Returns `true` when it changes.
    pub fn color(&mut self, text: &str, value: &mut Color) -> bool {
        const FIELD: f32 = 60.0;
        let widget = self.next();
        let color = self.background(widget);
        let is_open = self.toggle(widget, 0.0);
        let Area { at, width, .. } = self.area;
        let draw = self.context.draw();
        draw.rectangle(at, width, ROW, color);
        let place = (at.x + width - FIELD - 5.0, at.y + 5.0);
        draw.rectangle(place, FIELD, ROW - 10.0, value.alpha(1.0));
        self.text(GAP, LABEL, text);
        self.advance();
        if !is_open {
            return false;
        }
        let mut has_changed = false;
        for (part, (name, value, fill)) in [
            ("R", &mut value.red, Color::RED),
            ("G", &mut value.green, Color::GREEN),
            ("B", &mut value.blue, Color::BLUE),
        ]
        .into_iter()
        .enumerate()
        {
            has_changed |= self.drag(widget + 1 + part, name, value, 0.0..=1.0, fill);
        }
        has_changed
    }

    /// A bar that shows how far something is, from `0` to `1`.
    pub fn progress(&mut self, text: &str, part: f32) {
        self.next();
        // Nothing for what isn't a number
        let part = if part > 0.0 { part.min(1.0) } else { 0.0 };
        let Area { at, width, .. } = self.area;
        let draw = self.context.draw();
        draw.rectangle(at, width, ROW, TITLE);
        draw.rectangle(at, width * part, ROW, ACCENT.alpha(0.55));
        self.text(GAP, LABEL, text);
        self.advance();
    }

    /// The number of the next widget. Those behind it are for its parts, so that what follows keeps
    /// its number when a widget opens.
    fn next(&mut self) -> usize {
        self.count += 1;
        (self.count - 1) * PARTS
    }

    /// Opens or closes a widget at a click, and returns whether it is open.
    fn toggle(&mut self, widget: usize, first: f32) -> bool {
        let is_open = self.open.is_some_and(|open| open.widget == widget);
        if !self.is_clicked(widget) {
            return is_open;
        }
        self.open = (!is_open).then_some(Open { widget, first });
        !is_open
    }

    /// As much of a text as fits.
    fn cut<'t>(&self, text: &'t str, room: f32) -> &'t str {
        let draw = self.context.draw();
        let width = |text: &str| draw.text_width(TEXT, Font::NORMAL, text);
        if width(text) <= room {
            return text;
        }
        let mut used = 0.0;
        let end = text.char_indices().find_map(|(at, c)| {
            used += width(c.encode_utf8(&mut [0; 4]));
            (used > room).then_some(at)
        });
        &text[..end.unwrap_or(text.len())]
    }

    fn advance(&mut self) {
        self.area.at.y += ROW + GAP;
    }

    fn text(&self, indent: f32, color: Color, text: &str) {
        let Point { x, y } = self.area.at;
        let at = (x + indent, y + (ROW - TEXT) / 2.0);
        self.context.draw().text(at, TEXT, color, text);
    }

    fn background(&self, widget: usize) -> Color {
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
    use std::cell::{Cell, RefCell};
    use std::ffi::c_char;
    use std::marker::PhantomData;

    use super::*;
    use crate::Button;
    use crate::abi::{self, Api, ScriptId, Status, Str};
    use crate::draw::Shape;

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

    thread_local! {
        static MOUSE: Cell<Mouse> = Cell::default();
        /// The texts on the screen, with the middle of their height
        static TEXTS: RefCell<Vec<(String, Point)>> = RefCell::default();
        /// The coloured surfaces: the corner, the size and the colour
        static SURFACES: RefCell<Vec<(Point, Point, Color)>> = RefCell::default();
    }

    unsafe extern "C" fn unused() {
        panic!("a panel doesn't need this function");
    }

    unsafe extern "C" fn take_input(_: ScriptId, _: Focus) -> Status {
        abi::OK
    }

    unsafe extern "C" fn mouse(_: ScriptId, out: *mut Mouse) -> Status {
        // SAFETY: the context passes a place for the answer.
        unsafe { out.write(MOUSE.get()) };
        abi::OK
    }

    unsafe extern "C" fn typed_text(_: ScriptId, _: *mut c_char, _: usize) -> usize {
        0
    }

    unsafe extern "C" fn screen_width(_: ScriptId) -> f32 {
        1920.0
    }

    /// 12 for each character of a row.
    unsafe extern "C" fn text_width(_: ScriptId, _: Font, size: f32, text: Str) -> f32 {
        // SAFETY: the context passes a valid text.
        unsafe { text.read() }.chars().count() as f32 * size / 2.0
    }

    unsafe extern "C" fn draw(_: ScriptId, shape: *const Shape) {
        // SAFETY: the context passes a shape with a valid text.
        match unsafe { &*shape } {
            Shape::Text { at, size, text, .. } => {
                // SAFETY: as above.
                let text = unsafe { text.read() };
                let middle = (at.x, at.y + size / 2.0).into();
                TEXTS.with_borrow_mut(|texts| texts.push((text, middle)));
            }
            Shape::Quad { corners, color, .. } => {
                let [from, _, to, _] = *corners;
                let size = (to.x - from.x, to.y - from.y).into();
                SURFACES.with_borrow_mut(|surfaces| surfaces.push((from, size, *color)));
            }
        }
    }

    /// The hook's functions, of which only those that a panel needs do something.
    fn api() -> &'static Api {
        const COUNT: usize = size_of::<Api>() / size_of::<unsafe extern "C" fn()>();
        // SAFETY: the interface is a version of the size of a pointer and then only functions, and
        // the ones that aren't replaced below are never called.
        let api: Api = unsafe { std::mem::transmute([unused as unsafe extern "C" fn(); COUNT]) };
        Box::leak(Box::new(Api {
            version: abi::VERSION,
            take_input,
            mouse,
            typed_text,
            screen_width,
            text_width,
            draw,
            ..api
        }))
    }

    /// A player who looks at a panel and uses the mouse on it.
    struct Player<F> {
        context: Context,
        panel: Panel,
        add: F,
    }

    impl<F: FnMut(&mut Ui)> Player<F> {
        fn new(add: F) -> Self {
            let context = Context {
                api: api(),
                script: 1,
                elapsed: 0.0,
                main_thread: PhantomData,
            };
            let mut player = Self {
                context,
                panel: Panel::new("Test"),
                add,
            };
            player.frame(Mouse::default());
            player
        }

        fn frame(&mut self, mouse: Mouse) {
            MOUSE.set(mouse);
            TEXTS.take();
            SURFACES.take();
            self.panel.show(&mut self.context, &mut self.add).unwrap();
        }

        fn press(&mut self, x: f32, y: f32) {
            let left = Button {
                is_down: true,
                was_pressed: true,
                was_released: false,
            };
            self.frame(Mouse {
                x,
                y,
                left,
                ..Mouse::default()
            });
        }

        fn release(&mut self, x: f32, y: f32) {
            let left = Button {
                was_released: true,
                ..Button::default()
            };
            self.frame(Mouse {
                x,
                y,
                left,
                ..Mouse::default()
            });
            // The picture after it
            self.frame(Mouse {
                x,
                y,
                ..Mouse::default()
            });
        }

        /// Clicks on a text. The last one, if there are several.
        fn click(&mut self, text: &str) {
            let Point { x, y } = place(text);
            self.press(x, y);
            self.release(x, y);
        }
    }

    fn texts() -> Vec<String> {
        // Without the title
        TEXTS.with_borrow(|texts| texts[1..].iter().map(|(text, _)| text.clone()).collect())
    }

    fn place(text: &str) -> Point {
        TEXTS.with_borrow(|texts| {
            let found = texts.iter().rev().find(|(shown, _)| shown == text);
            found
                .unwrap_or_else(|| panic!("{text} isn't in {texts:?}"))
                .1
        })
    }

    #[test]
    fn a_choice_opens_a_list_and_closes_with_the_chosen_option() {
        let selected = Cell::new(1);
        let changes = Cell::new(0);
        let mut player = Player::new(|ui| {
            let mut value = selected.get();
            if ui.choice("Sky", &mut value, &["Sun", "Clouds", "Rain"]) {
                changes.set(changes.get() + 1);
            }
            selected.set(value);
            ui.label("Below");
        });
        assert_eq!(texts(), ["Clouds", "Sky", "Below"]);
        let below = place("Below").y;
        player.click("Sky");
        assert_eq!(texts(), ["Clouds", "Sky", "Sun", "Clouds", "Rain", "Below"]);
        // The list pushes down what follows
        assert!(place("Below").y > place("Rain").y);
        player.click("Rain");
        assert_eq!(texts(), ["Rain", "Sky", "Below"]);
        assert_eq!((selected.get(), changes.get()), (2, 1));
        assert_eq!(place("Below").y, below);
        // The same one again is no change, and a second click on the choice closes it too
        player.click("Sky");
        player.click("Rain");
        player.click("Sky");
        player.click("Sky");
        assert_eq!(texts(), ["Rain", "Sky", "Below"]);
        assert_eq!((selected.get(), changes.get()), (2, 1));
    }

    #[test]
    fn a_long_list_shows_the_chosen_option_and_scrolls_with_the_wheel() {
        let options: Vec<_> = (0..50).map(|number| format!("Track {number}")).collect();
        let selected = Cell::new(20);
        let mut player = Player::new(|ui| {
            let mut value = selected.get();
            ui.choice("Track", &mut value, &options);
            selected.set(value);
        });
        player.click("Track");
        assert_eq!(texts()[2..], options[16..24]);
        let Point { x, y } = place("Track 23");
        let turn = |wheel| Mouse {
            x,
            y,
            wheel,
            ..Mouse::default()
        };
        player.frame(turn(-3.0));
        assert_eq!(texts()[2..], options[19..27]);
        player.frame(turn(-100.0));
        assert_eq!(texts()[2..], options[42..]);
        player.frame(turn(200.0));
        assert_eq!(texts()[2..], options[..8]);
        player.click("Track 5");
        assert_eq!(selected.get(), 5);
        // Beside the list the wheel does nothing
        player.click("Track");
        player.frame(Mouse {
            wheel: -3.0,
            ..Mouse::default()
        });
        assert_eq!(texts()[2..], options[1..9]);
    }

    #[test]
    fn a_choice_without_options_or_with_a_wrong_one_is_empty() {
        let mut player = Player::new(|ui| {
            ui.choice("None", &mut 3, &[""; 0]);
            ui.choice("Wrong", &mut 3, &["One"]);
        });
        player.click("None");
        assert_eq!(texts(), ["", "None", "", "Wrong"]);
        player.click("Wrong");
        assert_eq!(texts(), ["", "None", "", "Wrong", "One"]);
    }

    #[test]
    fn a_long_option_is_cut_to_its_room() {
        let long = "x".repeat(100);
        let mut player = Player::new(|ui| {
            ui.choice("Name", &mut 0, &[&long]);
        });
        player.click("Name");
        for text in &texts() {
            assert!(text.len() < 33, "{text}");
        }
    }

    #[test]
    fn only_one_list_is_open_and_it_stays_the_same_one() {
        let color = Cell::new(Color::BLACK);
        let mut player = Player::new(|ui| {
            let mut value = color.get();
            ui.color("Paint", &mut value);
            color.set(value);
            ui.choice("First", &mut 0, &["a", "b"]);
            ui.choice("Second", &mut 0, &["c", "d"]);
        });
        player.click("Paint");
        assert!(texts().contains(&"R".to_owned()));
        // It moves up as the colour closes, and is still the open one
        player.click("Second");
        assert_eq!(texts(), ["Paint", "a", "First", "c", "Second", "c", "d"]);
        player.click("First");
        assert_eq!(texts(), ["Paint", "a", "First", "a", "b", "c", "Second"]);
    }

    #[test]
    fn a_colour_has_a_slider_for_each_part() {
        let color = Cell::new(Color::BLACK.alpha(0.3));
        let mut player = Player::new(|ui| {
            let mut value = color.get();
            let has_changed = ui.color("Paint", &mut value);
            assert_eq!(has_changed, value != color.get());
            color.set(value);
        });
        player.click("Paint");
        let Point { x, y } = place("G");
        // Far to the right, also beyond the end
        player.press(x, y);
        let left = Button {
            is_down: true,
            ..Button::default()
        };
        player.frame(Mouse {
            x: 5000.0,
            y,
            left,
            ..Mouse::default()
        });
        player.release(5000.0, y);
        let Color {
            red,
            green,
            blue,
            alpha,
        } = color.get();
        assert_eq!((red, green, blue, alpha), (0.0, 1.0, 0.0, 0.3));
        // The field shows it, covering fully
        let green = Color::rgb(0.0, 1.0, 0.0);
        assert!(
            SURFACES.with_borrow(|surfaces| surfaces.iter().any(|(.., color)| *color == green))
        );
    }

    #[test]
    fn tabs_change_the_page_and_close_what_was_open_on_it() {
        let page = Cell::new(0);
        let mut player = Player::new(|ui| {
            let mut value = page.get();
            let has_changed = ui.tabs(&mut value, &["Sky", "Kart"]);
            assert_eq!(has_changed, value != page.get());
            page.set(value);
            let name = ["Rain", "Tyres"][value];
            ui.choice(name, &mut 0, &["a", "b"]);
        });
        player.click("Rain");
        assert_eq!(texts(), ["Sky", "Kart", "a", "Rain", "a", "b"]);
        player.click("Kart");
        assert_eq!(texts(), ["Sky", "Kart", "a", "Tyres"]);
        // Let go beside them
        let (sky, kart) = (place("Sky"), place("Kart"));
        player.press(kart.x, kart.y);
        player.release(kart.x, kart.y + 100.0);
        assert_eq!(page.get(), 1);
        player.press(sky.x, sky.y);
        player.release(kart.x, kart.y);
        player.press(kart.x, kart.y);
        player.release(sky.x, sky.y);
        assert_eq!(page.get(), 1);
        player.click("Sky");
        assert_eq!(page.get(), 0);
        assert!(sky.x < kart.x);
    }

    #[test]
    fn a_progress_bar_is_as_wide_as_its_part() {
        for (part, expected) in [
            (0.0, 0.0),
            (0.25, 98.0),
            (1.0, 392.0),
            (7.0, 392.0),
            (-1.0, 0.0),
            (f32::NAN, 0.0),
        ] {
            Player::new(|ui| ui.progress("Fuel", part));
            let bar = SURFACES.with_borrow(|surfaces| surfaces.last().unwrap().1);
            assert_eq!(bar.x, expected, "{part}");
        }
    }
}
