//! A server script that tells drivers when they have left the track with all four wheels, and
//! writes down where. It only warns: where a kart is comes from the player's own game, which can
//! be a changed one.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example server_track_limits`, and
//! copy `target\release\examples\server_track_limits.dll` to
//! `scripts\server_track_limits\server_track_limits.dll` in the server's folder, the one with its
//! `server.ini`.

use std::collections::BTreeMap;

use krp_script_hook_sdk::server::{Context, Script};
use krp_script_hook_sdk::{KartState, Result, Surface, server_script};

/// A driver who comes back for a shorter time than this, in seconds, isn't told again.
const BACK: f32 = 3.0;

struct TrackLimits {
    /// By race number, how many seconds ago those who were told have been off the track last
    told: BTreeMap<i32, f32>,
}

/// Whether no wheel is on the track or in the air.
fn is_off(state: &KartState) -> bool {
    state.wheels.iter().all(|wheel| {
        let is_beside = [Surface::GRASS, Surface::SAND, Surface::SOIL, Surface::TURF];
        wheel.on_ground && is_beside.contains(&wheel.surface)
    })
}

impl Script for TrackLimits {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self {
            told: BTreeMap::new(),
        })
    }

    fn frame(&mut self, context: &mut Context) {
        for since in self.told.values_mut() {
            *since += context.elapsed();
        }
        self.told.retain(|_, since| *since < BACK);
        for kart in context.karts() {
            let Some(state) = context.kart_state(kart.number) else {
                continue;
            };
            if !is_off(&state) {
                continue;
            }
            if self.told.insert(kart.number, 0.0).is_some() {
                continue;
            }
            let Some(player) = context.player_with_number(kart.number) else {
                continue;
            };
            if let Some(place) = context.track_position(kart.pose.position) {
                context.log().info(format!(
                    "{} (#{}) left the track {:.0} m along it, {:.1} m beside its middle",
                    player.name, kart.number, place.along, place.beside
                ));
            }
            if let Err(error) = context.send_chat_to(player.id, "Stay on the track!") {
                context.log().warning(error.to_string());
            }
        }
    }
}

server_script!(TrackLimits);
