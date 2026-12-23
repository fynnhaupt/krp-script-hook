//! A menu that opens with Ctrl+F6: it changes a text over the picture, and sounds the horn of the
//! script in `horn.rs` with a message, if that one runs.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example menu`, and copy
//! `target\release\examples\menu.dll` to `scripts\menu\menu.dll` in the game's folder.

use krp_script_hook_sdk::{
    Align, Color, Context, Font, Hotkey, Key, Panel, Result, Script, script,
};

const FONTS: [(&str, Font); 3] = [
    ("Normal", Font::NORMAL),
    ("Bold", Font::BOLD),
    ("Mono", Font::MONO),
];

struct Menu {
    panel: Panel,
    is_open: bool,
    text: String,
    is_shown: bool,
    size: f32,
    color: Color,
    /// The place in the list
    font: usize,
    page: usize,
}

impl Script for Menu {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Hotkey {
            ctrl: true,
            ..Hotkey::new(Key::F6)
        })?;
        Ok(Self {
            panel: Panel::new("Text over the picture"),
            is_open: false,
            text: "Hello".to_owned(),
            is_shown: true,
            size: 60.0,
            color: Color::YELLOW,
            font: 1,
            page: 0,
        })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        self.is_open = !self.is_open;
        if !self.is_open {
            self.panel.close(context);
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if self.is_shown {
            let draw = context.draw();
            let at = (draw.width() / 2.0, 40.0);
            let (_, font) = FONTS[self.font];
            draw.text_with(at, self.size, self.color, font, Align::CENTER, &self.text);
        }
        if !self.is_open {
            return;
        }
        let shown = self.panel.show(context, |ui| {
            ui.tabs(&mut self.page, &["Text", "Look", "Horn"]);
            match self.page {
                0 => {
                    ui.checkbox("Show the text", &mut self.is_shown);
                    if ui.text_field("Text", &mut self.text) {
                        ui.context().log().info("the text has changed");
                    }
                }
                1 => {
                    ui.slider("Size", &mut self.size, 20.0..=200.0);
                    ui.choice("Font", &mut self.font, &FONTS.map(|(name, _)| name));
                    ui.color("Colour", &mut self.color);
                }
                _ if !ui.context().runs_script("horn") => ui.label("The script horn doesn't run"),
                _ => {
                    if ui.button("Sound the horn")
                        && let Err(error) =
                            ui.context().send_script_message_to("horn", "sound", &[])
                    {
                        ui.context().log().warning(error.to_string());
                    }
                }
            }
        });
        self.is_open = shown.unwrap_or_else(|error| {
            context
                .log()
                .warning(format!("the menu can't open: {error}"));
            false
        });
    }
}

script!(Menu);
