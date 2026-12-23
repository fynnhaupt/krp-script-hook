//! A camera to fly around with: Ctrl+Shift+F1 turns it on and off. W, A, S and D fly, E and Q go
//! up and down, Shift is faster, dragging the mouse looks around and its wheel zooms. P saves a
//! screenshot into the script's folder `pictures`. While it flies, nobody drives the kart, and the
//! game's dash and names are gone.
//!
//! Build it with `cargo build --release -p krp-script-hook-sdk --example free_camera`, and copy
//! `target\release\examples\free_camera.dll` to `scripts\free_camera\free_camera.dll` in the
//! game's folder.

use krp_script_hook_sdk::{
    Camera, Context, Focus, Hotkey, HudPart, Key, Result, Script, Vec3, script,
};

/// In metres per second.
const SPEED: f32 = 8.0;
const FAST: f32 = 40.0;
/// In degrees for each unit that the mouse is dragged.
const TURN: f32 = 0.15;

/// What would only be in the way of the camera.
const HIDDEN: [HudPart; 2] = [HudPart::DASH, HudPart::NAMES];

/// Where the camera is and where it looks, in degrees.
struct Flight {
    position: Vec3,
    heading: f32,
    pitch: f32,
    field_of_view: f32,
    last_mouse: Option<(f32, f32)>,
}

impl Flight {
    fn from(camera: &Camera) -> Self {
        Self {
            position: camera.pose.position,
            heading: camera.pose.heading(),
            pitch: camera.pose.forward.y.asin().to_degrees(),
            field_of_view: camera.field_of_view,
            last_mouse: None,
        }
    }

    fn look(&mut self, context: &Context) {
        let Some(mouse) = context.mouse() else {
            return;
        };
        self.field_of_view = (self.field_of_view - 4.0 * mouse.wheel).clamp(10.0, 120.0);
        let last = self.last_mouse.take();
        if mouse.left.is_down {
            if let Some((x, y)) = last {
                self.heading += TURN * (mouse.x - x);
                self.pitch = (self.pitch - TURN * (mouse.y - y)).clamp(-89.0, 89.0);
            }
            self.last_mouse = Some((mouse.x, mouse.y));
        }
    }

    fn fly(&mut self, context: &Context) -> Camera {
        let (sin, cos) = self.pitch.to_radians().sin_cos();
        let (east, north) = self.heading.to_radians().sin_cos();
        let forward = Vec3::new(east * cos, sin, north * cos);
        let right = Vec3::new(north, 0.0, -east);
        let up = Vec3::new(0.0, 1.0, 0.0);

        let axis = |more, less| {
            let is_down = |key| f32::from(u8::from(context.key(key).is_down));
            is_down(more) - is_down(less)
        };
        let speed = if context.key(Key::LEFT_SHIFT).is_down {
            FAST
        } else {
            SPEED
        };
        let way = forward * axis(Key::W, Key::S)
            + right * axis(Key::D, Key::A)
            + up * axis(Key::E, Key::Q);
        self.position = self.position + way * (speed * context.elapsed());
        Camera::looking_at(self.position, self.position + forward, self.field_of_view)
    }
}

struct FreeCamera {
    flight: Option<Flight>,
}

impl FreeCamera {
    fn start(&mut self, context: &mut Context, camera: &Camera) -> Result<()> {
        context.take_input(Focus::EVERYTHING)?;
        self.flight = Some(Flight::from(camera));
        for part in HIDDEN {
            // It flies as well while another script has them
            let _ = context.hold_hud(part, false);
        }
        Ok(())
    }

    fn land(&mut self, context: &mut Context) {
        self.flight = None;
        context.release_camera();
        context.release_watch_point();
        context.release_input();
        for part in HIDDEN {
            context.release_hud(part);
        }
    }
}

impl Script for FreeCamera {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_hotkey(Hotkey {
            ctrl: true,
            shift: true,
            ..Hotkey::new(Key::F1)
        })?;
        Ok(Self { flight: None })
    }

    fn hotkey(&mut self, context: &mut Context, _hotkey: Hotkey) {
        if self.flight.is_some() {
            self.land(context);
        } else if let Some(camera) = context.camera()
            && let Err(error) = self.start(context, &camera)
        {
            context.log().warning(error.to_string());
            self.land(context);
        }
    }

    fn frame(&mut self, context: &mut Context) {
        let Some(flight) = &mut self.flight else {
            return;
        };
        flight.look(context);
        let camera = flight.fly(context);
        if let Err(error) = context.hold_camera(&camera) {
            context.log().warning(error.to_string());
            self.land(context);
            return;
        }
        // On a full server the karts there could be missing otherwise. While the player's own kart
        // is on the track, the server sends those around it.
        if !context.player_kart().is_some_and(|kart| kart.on_track) {
            let _ = context.hold_watch_point(camera.pose.position);
        }
        if context.key(Key::P).was_pressed
            && let Err(error) = context.take_screenshot("pictures")
        {
            context.log().warning(error.to_string());
        }
    }
}

script!(FreeCamera);
