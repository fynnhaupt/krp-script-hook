//! A menu that opens with Ctrl+F6: it changes a text over the picture.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example menu`, and copy
//! `target\release\examples\menu.dll` to `scripts\menu\menu.dll` in the game's folder.

use krp_script_hook_sdk::{
    Align, Color, Context, Font, Hotkey, Key, Panel, Result, Script, script,
};

struct Menu {
    panel: Panel,
    is_open: bool,
    text: String,
    is_shown: bool,
    size: f32,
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
            let (font, align) = (Font::BOLD, Align::CENTER);
            draw.text_with(at, self.size, Color::YELLOW, font, align, &self.text);
        }
        if !self.is_open {
            return;
        }
        let shown = self.panel.show(context, |ui| {
            ui.checkbox("Show the text", &mut self.is_shown);
            ui.slider("Size", &mut self.size, 20.0..=200.0);
            if ui.text_field("Text", &mut self.text) {
                ui.context().log().info("the text has changed");
            }
            ui.space();
            if ui.button("Reset") {
                self.text = "Hello".to_owned();
                self.size = 60.0;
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
