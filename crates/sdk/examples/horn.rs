//! A horn for the player's kart: H sounds it, and it is heard where the kart is. Meanwhile the
//! engine is quieter. Other scripts can sound it too, as the one in `menu.rs` does: with a message of the
//! name `sound`.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example horn`, and copy
//! `target\release\examples\horn.dll` to `scripts\horn\horn.dll` in the game's folder.

use std::f32::consts::TAU;

use krp_script_hook_sdk::{
    Context, Hotkey, Key, Playback, PlayingSound, Result, Script, Sound, SoundGroup, script,
};

const RATE: u32 = 48_000;
const SECONDS: f32 = 0.8;
/// The two tones of the horn.
const TONES: [f32; 2] = [420.0, 530.0];

struct Horn {
    sound: Sound,
    playing: Option<PlayingSound>,
}

/// At the time `t` in seconds. A few overtones make it sharp.
fn sample(t: f32) -> f32 {
    let wave = |tone: f32| (1..=5).map(move |n| (t * tone * n as f32 * TAU).sin() / n as f32);
    let sum: f32 = TONES.into_iter().flat_map(wave).sum();
    // Fades in and out, or it would click
    let edge = (t.min(SECONDS - t) / 0.02).clamp(0.0, 1.0);
    0.25 * sum * edge
}

/// At the kart, and as fast.
fn playback(context: &Context) -> Option<Playback> {
    let kart = context.player_kart()?;
    let state = context.kart_state(kart.number)?;
    Some(Playback {
        velocity: state.velocity,
        reach: 20.0,
        ..Playback::at(state.pose.position)
    })
}

impl Horn {
    fn honk(&mut self, context: &mut Context) {
        if self.playing.is_some() {
            return;
        }
        let Some(playback) = playback(context) else {
            return;
        };
        match context.play_sound(&self.sound, &playback) {
            Ok(playing) => self.playing = Some(playing),
            Err(error) => context.log().warning(error.to_string()),
        }
        // If another script has the engine, the horn sounds anyway
        let _ = context.hold_volume(None, SoundGroup::ENGINE, 0.4);
    }
}

impl Script for Horn {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::H)?;
        let samples: Vec<_> = (0..(SECONDS * RATE as f32) as u32)
            .map(|index| sample(index as f32 / RATE as f32))
            .collect();
        Ok(Self {
            sound: context.create_sound(&samples, RATE, 1)?,
            playing: None,
        })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        self.honk(context);
    }

    fn script_message(&mut self, context: &mut Context, _script: &str, name: &str, _data: &[u8]) {
        if name == "sound" {
            self.honk(context);
        }
    }

    fn frame(&mut self, context: &mut Context) {
        let Some(playing) = &mut self.playing else {
            return;
        };
        if !playing.is_playing() {
            self.playing = None;
            context.release_volume(None, SoundGroup::ENGINE);
        } else if let Some(playback) = playback(context) {
            playing.change(&playback);
        }
    }
}

script!(Horn);
