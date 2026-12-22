//! The console without the game: its lines, its input line and how keys change them.

use std::collections::VecDeque;

use crate::log::Line;

const KEPT_LINES: usize = 2000;
const KEPT_HISTORY: usize = 100;
/// Lines per notch of the mouse wheel.
const WHEEL_LINES: isize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Text(String),
    Enter,
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    Up,
    Down,
    PageUp,
    PageDown,
    /// Up is positive
    Wheel(isize),
    Tab,
}

#[derive(Default)]
pub struct Console {
    pub open: bool,
    lines: VecDeque<Line>,
    input: Vec<char>,
    cursor: usize,
    history: Vec<String>,
    /// The entry of the history that is shown, and the input it replaced
    recalled: Option<(usize, Vec<char>)>,
    /// How many rows the view is above the newest one
    scroll: usize,
    /// The size of the last view, in characters
    columns: usize,
    rows: usize,
}

/// One row of the view: a line of the log, or a part of one that is too long for a row.
#[derive(Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub line: &'a Line,
    /// The first part, which carries the source's name
    pub first: bool,
    pub text: String,
}

/// The characters that the name of a source takes in a row, with its brackets and a space.
fn name_width(line: &Line) -> usize {
    line.source.chars().count() + 3
}

fn wrap(line: &Line, columns: usize) -> Vec<Row<'_>> {
    let text: Vec<char> = line.text.chars().collect();
    let first = columns
        .saturating_sub(name_width(line))
        .max(1)
        .min(text.len());
    let (head, rest) = text.split_at(first);
    let mut rows = vec![Row {
        line,
        first: true,
        text: head.iter().collect(),
    }];
    rows.extend(rest.chunks(columns.max(1)).map(|part| Row {
        line,
        first: false,
        text: part.iter().collect(),
    }));
    rows
}

impl Console {
    pub fn push(&mut self, lines: Vec<Line>) {
        if self.scroll > 0 {
            // The view stays where the player scrolled to
            self.scroll += lines
                .iter()
                .map(|line| wrap(line, self.columns).len())
                .sum::<usize>();
        }
        self.lines.extend(lines);
        let excess = self.lines.len().saturating_sub(KEPT_LINES);
        self.lines.drain(..excess);
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.scroll = 0;
    }

    pub fn input(&self) -> String {
        self.input.iter().collect()
    }

    /// Where the next character goes, counted in characters.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_scrolled(&self) -> bool {
        self.scroll > 0
    }

    /// The rows to show, from top to bottom, for a view of this size in characters.
    pub fn view(&mut self, columns: usize, rows: usize) -> Vec<Row<'_>> {
        (self.columns, self.rows) = (columns, rows);
        // Only as many as the view can reach
        let mut all: Vec<Row> = vec![];
        for line in self.lines.iter().rev() {
            all.extend(wrap(line, columns).into_iter().rev());
            if all.len() >= rows + self.scroll {
                break;
            }
        }
        self.scroll = self.scroll.min(all.len().saturating_sub(rows));
        let mut view: Vec<_> = all.into_iter().skip(self.scroll).take(rows).collect();
        view.reverse();
        view
    }

    /// Handles a key. Returns the line to run after Enter.
    pub fn key(&mut self, key: Key, complete: impl Fn(&str) -> Vec<String>) -> Option<String> {
        let page = self.rows.saturating_sub(1).max(1) as isize;
        match key {
            Key::Text(text) => {
                for c in text.chars().filter(|c| !c.is_control()) {
                    self.input.insert(self.cursor, c);
                    self.cursor += 1;
                }
            }
            Key::Enter => return self.enter(),
            Key::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.input.remove(self.cursor);
            }
            Key::Delete if self.cursor < self.input.len() => {
                self.input.remove(self.cursor);
            }
            Key::Backspace | Key::Delete => {}
            Key::Left => self.cursor = self.cursor.saturating_sub(1),
            Key::Right => self.cursor = (self.cursor + 1).min(self.input.len()),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.input.len(),
            Key::Up => self.recall_older(),
            Key::Down => self.recall_newer(),
            Key::PageUp => self.scroll_by(page),
            Key::PageDown => self.scroll_by(-page),
            Key::Wheel(notches) => self.scroll_by(notches * WHEEL_LINES),
            Key::Tab => self.complete(complete),
        }
        None
    }

    fn scroll_by(&mut self, rows: isize) {
        self.scroll = self.scroll.saturating_add_signed(rows);
    }

    fn set_input(&mut self, input: Vec<char>) {
        self.cursor = input.len();
        self.input = input;
    }

    fn enter(&mut self) -> Option<String> {
        let line = self.input().trim().to_owned();
        self.set_input(vec![]);
        self.recalled = None;
        self.scroll = 0;
        if line.is_empty() {
            return None;
        }
        if self.history.last() != Some(&line) {
            self.history.push(line.clone());
        }
        if self.history.len() > KEPT_HISTORY {
            self.history.remove(0);
        }
        Some(line)
    }

    fn recall_older(&mut self) {
        let (index, draft) = match self.recalled.take() {
            None if self.history.is_empty() => return,
            None => (self.history.len() - 1, self.input.clone()),
            Some((index, draft)) => (index.saturating_sub(1), draft),
        };
        self.set_input(self.history[index].chars().collect());
        self.recalled = Some((index, draft));
    }

    fn recall_newer(&mut self) {
        let Some((index, draft)) = self.recalled.take() else {
            return;
        };
        if let Some(line) = self.history.get(index + 1) {
            self.set_input(line.chars().collect());
            self.recalled = Some((index + 1, draft));
        } else {
            self.set_input(draft);
        }
    }

    /// Extends the last word as far as all candidates agree.
    fn complete(&mut self, complete: impl Fn(&str) -> Vec<String>) {
        let input = self.input();
        let candidates = complete(&input);
        let Some(first) = candidates.first() else {
            return;
        };
        let mut common: Vec<char> = first.chars().collect();
        for candidate in &candidates {
            let same = common
                .iter()
                .zip(candidate.chars())
                .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
                .count();
            common.truncate(same);
        }
        let start = input
            .chars()
            .collect::<Vec<_>>()
            .iter()
            .rposition(|c| *c == ' ')
            .map_or(0, |space| space + 1);
        let mut line = self.input[..start].to_vec();
        line.extend(common);
        if candidates.len() == 1 {
            line.push(' ');
        }
        self.set_input(line);
    }
}

#[cfg(test)]
mod tests {
    use krp_script_hook_sdk::abi::Level;

    use super::*;

    fn nothing(_: &str) -> Vec<String> {
        vec![]
    }

    fn press(console: &mut Console, keys: impl IntoIterator<Item = Key>) -> Option<String> {
        keys.into_iter()
            .fold(None, |_, key| console.key(key, nothing))
    }

    fn text(text: &str) -> Key {
        Key::Text(text.to_owned())
    }

    fn lines(texts: &[&str]) -> Vec<Line> {
        texts
            .iter()
            .map(|text| Line {
                source: "a".to_owned(),
                level: Level::Info,
                text: (*text).to_owned(),
            })
            .collect()
    }

    fn view(console: &mut Console, columns: usize, rows: usize) -> Vec<String> {
        console
            .view(columns, rows)
            .into_iter()
            .map(|row| row.text)
            .collect()
    }

    #[test]
    fn edits_the_line_at_the_cursor() {
        let mut console = Console::default();
        press(
            &mut console,
            [
                text("helo"),
                Key::Left,
                text("l"),
                Key::Home,
                Key::Delete,
                text("H"),
            ],
        );
        press(&mut console, [Key::End, text("!?"), Key::Backspace]);
        assert_eq!(console.input(), "Hello!");
        assert_eq!(press(&mut console, [Key::Enter]).as_deref(), Some("Hello!"));
        assert_eq!(console.input(), "");
    }

    #[test]
    fn an_empty_line_runs_nothing() {
        let mut console = Console::default();
        assert_eq!(press(&mut console, [text("  "), Key::Enter]), None);
    }

    #[test]
    fn the_history_gives_lines_back_and_keeps_the_draft() {
        let mut console = Console::default();
        press(
            &mut console,
            [text("one"), Key::Enter, text("two"), Key::Enter],
        );
        press(&mut console, [text("draft"), Key::Up]);
        assert_eq!(console.input(), "two");
        press(&mut console, [Key::Up, Key::Up]);
        assert_eq!(console.input(), "one");
        press(&mut console, [Key::Down, Key::Down]);
        assert_eq!(console.input(), "draft");
    }

    #[test]
    fn tab_completes_as_far_as_the_candidates_agree() {
        let mut console = Console::default();
        let candidates = |line: &str| match line {
            "s" => vec!["start".to_owned(), "stop".to_owned()],
            "sta" => vec!["start".to_owned()],
            "start H" => vec!["hello".to_owned()],
            _ => vec![],
        };
        console.key(text("s"), candidates);
        console.key(Key::Tab, candidates);
        assert_eq!(console.input(), "st");
        console.key(text("a"), candidates);
        console.key(Key::Tab, candidates);
        assert_eq!(console.input(), "start ");
        console.key(text("H"), candidates);
        console.key(Key::Tab, candidates);
        assert_eq!(console.input(), "start hello ");
    }

    #[test]
    fn long_lines_wrap() {
        let mut console = Console::default();
        console.push(lines(&["123456789", ""]));
        // "[a] " takes four columns of the first row
        assert_eq!(view(&mut console, 8, 10), ["1234", "56789", ""]);
    }

    #[test]
    fn scrolls_and_stays_there_while_lines_come() {
        let mut console = Console::default();
        console.push(lines(&["1", "2", "3", "4", "5"]));
        assert_eq!(view(&mut console, 20, 3), ["3", "4", "5"]);
        press(&mut console, [Key::PageUp]);
        assert_eq!(view(&mut console, 20, 3), ["1", "2", "3"]);
        press(&mut console, [Key::Wheel(-1), Key::Wheel(1)]);
        assert_eq!(view(&mut console, 20, 3), ["1", "2", "3"]);
        console.push(lines(&["6"]));
        assert_eq!(view(&mut console, 20, 3), ["1", "2", "3"]);
        press(&mut console, [Key::PageDown, Key::PageDown]);
        assert_eq!(view(&mut console, 20, 3), ["4", "5", "6"]);
    }
}
