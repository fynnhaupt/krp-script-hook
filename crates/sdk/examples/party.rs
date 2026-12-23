//! F9 lets it rain confetti over the kart, puts a coloured trail behind it and turns the smoke of all
//! tyres pink, and ends that again. Every valid lap throws up sparks where the kart is.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example party`, and copy
//! `target\release\examples\party.dll` to `scripts\party\party.dll` in the game's folder.

use krp_script_hook_sdk::{
    Color, Context, EffectLook, Event, GameEffect, Hotkey, Key, Mount, ParticleImage, ParticleLook,
    Particles, Pose, Result, Script, Trail, TrailLook, Vec3, script,
};

const PINK: Color = Color::rgb(1.0, 0.3, 0.7);
/// Above the kart, seen from it
const CLOUD: Vec3 = Vec3::new(0.0, 5.0, 3.0);
/// Between the rear wheels, a bit above the ground
const TAIL: Vec3 = Vec3::new(0.0, 0.03, -0.5);

struct Show {
    _confetti: Vec<Particles>,
    _trail: Trail,
}

#[derive(Default)]
struct Party {
    show: Option<Show>,
    sparks: Option<Particles>,
}

fn begin(context: &mut Context, kart: i32) -> Result<Show> {
    let above = Pose::upright(CLOUD, 0.0);
    let mut confetti = vec![];
    for color in [Color::RED, Color::GREEN, Color::BLUE, Color::YELLOW] {
        let look = ParticleLook {
            start_color: color,
            end_color: color,
            ..ParticleLook::CONFETTI
        };
        let mut source = context.create_particles(ParticleImage::PLAIN, &look, &above)?;
        source.attach(kart, Mount::CHASSIS, &above)?;
        confetti.push(source);
    }
    let mut trail = context.create_trail(&TrailLook {
        color: PINK.alpha(0.7),
        width: 0.3,
        life: 10.0,
    })?;
    trail.attach(kart, Mount::CHASSIS, &Pose::upright(TAIL, 0.0))?;
    context.hold_effect(
        GameEffect::SMOKE,
        &EffectLook {
            amount: 2.0,
            color: PINK,
            ..EffectLook::default()
        },
    )?;
    Ok(Show {
        _confetti: confetti,
        _trail: trail,
    })
}

/// Throws up sparks where the kart is.
fn celebrate(context: &mut Context, kart: i32) -> Result<Option<Particles>> {
    let Some(state) = context.kart_state(kart) else {
        return Ok(None);
    };
    let look = ParticleLook {
        // Only the burst
        rate: 0.0,
        life: 2.0,
        velocity: Vec3::new(0.0, 8.0, 0.0),
        ..ParticleLook::SPARKS
    };
    let mut sparks = context.create_particles(ParticleImage::GLOWING, &look, &state.pose)?;
    sparks.burst(500);
    Ok(Some(sparks))
}

impl Script for Party {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Key::F9)?;
        Ok(Self::default())
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        if self.show.take().is_some() {
            context.release_effect(GameEffect::SMOKE);
            return;
        }
        let Some(kart) = context.player_kart() else {
            return;
        };
        match begin(context, kart.number) {
            Ok(show) => self.show = Some(show),
            Err(error) => context.log().warning(error.to_string()),
        }
    }

    fn event(&mut self, context: &mut Context, event: &Event) {
        match event {
            Event::Lap(lap) if lap.is_valid => match celebrate(context, lap.number) {
                Ok(sparks) => self.sparks = sparks,
                Err(error) => context.log().warning(error.to_string()),
            },
            // The kart is gone, and the hook has already taken away the rest
            Event::Closed => *self = Self::default(),
            _ => {}
        }
    }
}

script!(Party);
