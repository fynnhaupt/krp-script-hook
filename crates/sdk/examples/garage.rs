//! A panel for the pit, open with Ctrl+F4: loads and saves setups, shows how worn the tyre sets of the
//! type on the kart are, and puts another one on.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example garage`, and copy
//! `target\release\examples\garage.dll` to `scripts\garage\garage.dll` in the game's folder.

use krp_script_hook_sdk::{
    Context, Hotkey, Key, Panel, Result, SavedSetup, Script, TyreSet, script,
};

/// More setups have no room on the screen.
const MOST_SHOWN: usize = 12;

struct Garage {
    panel: Panel,
    is_open: bool,
    setups: Vec<SavedSetup>,
    sets: Vec<TyreSet>,
    /// For the next setup to save
    name: String,
    /// What came of the last click
    note: String,
}

/// What the player wants from the panel in this frame.
enum Wish {
    Load(String),
    LoadDefault,
    Save,
    Fit(usize),
    Renew(usize),
}

/// How worn a set is on average, in percent.
fn wear(set: &TyreSet) -> f32 {
    let zones = set.wear.as_flattened();
    100.0 * zones.iter().sum::<f32>() / zones.len() as f32
}

impl Garage {
    /// Files and tyres are asked for only when something may have changed, not in every frame.
    fn look(&mut self, context: &Context) {
        self.setups = context.saved_setups();
        self.sets = context.tyre_sets();
    }

    fn fulfil(&mut self, context: &mut Context, wish: Wish) {
        let result = match wish {
            Wish::Load(name) => context.load_setup(&name),
            Wish::LoadDefault => context.load_default_setup(),
            // Never replaces one: the player gets the error and can take another name
            Wish::Save => context.save_setup(self.name.trim()),
            Wish::Fit(set) => context.fit_tyre_set(set),
            Wish::Renew(set) => context.renew_tyre_set(set),
        };
        self.note = result.map_or_else(|error| error.to_string(), |()| "Done".to_owned());
        self.look(context);
    }
}

impl Script for Garage {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Hotkey {
            ctrl: true,
            ..Hotkey::new(Key::F4)
        })?;
        Ok(Self {
            panel: Panel::new("Garage").width(500.0),
            is_open: false,
            setups: vec![],
            sets: vec![],
            name: String::new(),
            note: String::new(),
        })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        self.is_open = !self.is_open;
        self.note.clear();
        if self.is_open {
            self.look(context);
        } else {
            self.panel.close(context);
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if !self.is_open {
            return;
        }
        let mut wish = None;
        let shown = self.panel.show(context, |ui| {
            for setup in self.setups.iter().take(MOST_SHOWN) {
                let mark = if setup.is_loaded { "* " } else { "" };
                if ui.button(&format!("{mark}{}", setup.name)) {
                    wish = Some(Wish::Load(setup.name.to_string()));
                }
            }
            if ui.button("The kart's own setup") {
                wish = Some(Wish::LoadDefault);
            }
            if ui.text_field("Name, then Enter to save", &mut self.name) {
                wish = Some(Wish::Save);
            }
            ui.space();
            let fitted = self.sets.iter().find(|set| set.is_fitted);
            let tyre_type = fitted.map(|set| set.tyre_type);
            for (number, set) in self.sets.iter().enumerate() {
                if Some(set.tyre_type) != tyre_type {
                    continue;
                }
                let text = format!("{}: {:.0} % worn", set.name, wear(set));
                if set.is_fitted {
                    if ui.button(&format!("Renew {text}")) {
                        wish = Some(Wish::Renew(number));
                    }
                } else if ui.button(&text) {
                    wish = Some(Wish::Fit(number));
                }
            }
            ui.space();
            ui.label(&self.note);
        });
        self.is_open = shown.unwrap_or_else(|error| {
            context
                .log()
                .warning(format!("the panel can't open: {error}"));
            false
        });
        if let Some(wish) = wish {
            self.fulfil(context, wish);
        }
    }
}

script!(Garage);
