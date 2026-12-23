//! F9 shows a rear mirror at the top of the screen and takes it away again. Ctrl+F9 shows the race
//! from behind the next kart on the track, and after the last one from the game's own camera.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example mirror`, and copy
//! `target\release\examples\mirror.dll` to `scripts\mirror\mirror.dll` in the game's folder.

use krp_script_hook_sdk::{
    Color, Context, Event, Hotkey, Inset, Key, Picture, Point, Result, Script, Viewpoint, script,
};

const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 160.0;
const TOP: f32 = 30.0;

#[derive(Default)]
struct Mirror {
    glass: Option<Inset>,
    /// The kart that the main picture follows
    watched: Option<i32>,
}

/// Where the mirror hangs.
fn corner(context: &Context) -> Point {
    Point {
        x: (context.draw().width() - WIDTH) / 2.0,
        y: TOP,
    }
}

fn hang(context: &mut Context) -> Result<Option<Inset>> {
    let Some(kart) = context.player_kart().filter(|kart| kart.on_track) else {
        return Ok(None);
    };
    let picture = Picture {
        corner: corner(context),
        width: WIDTH,
        height: HEIGHT,
        from: Viewpoint::looking_back(kart.number),
        is_mirrored: true,
    };
    context.create_inset(&picture).map(Some)
}

impl Mirror {
    fn watch_next(&mut self, context: &mut Context) -> Result<()> {
        let mut karts: Vec<i32> = context
            .karts()
            .iter()
            .filter(|kart| kart.on_track && !kart.is_player)
            .map(|kart| kart.number)
            .collect();
        karts.sort_unstable();
        let next = karts
            .into_iter()
            .find(|kart| self.watched.is_none_or(|watched| *kart > watched));
        self.watched = next;
        if let Some(kart) = next {
            context.hold_viewpoint(&Viewpoint::Behind { kart })
        } else {
            context.release_camera();
            Ok(())
        }
    }
}

impl Script for Mirror {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F9)?;
        context.register_hotkey(Hotkey {
            ctrl: true,
            ..Hotkey::new(Key::F9)
        })?;
        Ok(Self::default())
    }

    fn hotkey(&mut self, context: &mut Context, hotkey: Hotkey) {
        let result = if hotkey.ctrl {
            self.watch_next(context)
        } else if self.glass.take().is_some() {
            Ok(())
        } else {
            hang(context).map(|glass| self.glass = glass)
        };
        if let Err(error) = result {
            context.log().warning(error.to_string());
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        // Or the mirror would hang over the menu of the pit
        if matches!(event, Event::Left | Event::Closed) {
            *self = Self::default();
            context.release_camera();
        }
    }

    fn frame(&mut self, context: &mut Context) {
        if self.glass.is_none() {
            return;
        }
        // The frame around the glass
        let Point { x, y } = corner(context);
        let draw = context.draw();
        for (start, end) in [
            ((x, y), (x + WIDTH, y)),
            ((x, y + HEIGHT), (x + WIDTH, y + HEIGHT)),
            ((x, y), (x, y + HEIGHT)),
            ((x + WIDTH, y), (x + WIDTH, y + HEIGHT)),
        ] {
            draw.line(start, end, 6.0, Color::BLACK);
        }
    }
}

script!(Mirror);
