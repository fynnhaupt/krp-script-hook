//! What a script does with its objects beyond placing them: their parts, animations, textures and
//! shadows, and the karts they are on. Also lamps.

use std::marker::PhantomData;
use std::path::Path;

use crate::abi::{Api, ScriptId, Status, Str};
use crate::context::{Context, ask, check};
use crate::data::codes;
use crate::world::{Handle, WorldObject};
use crate::{Color, Pose, Result, Vec3};

codes! {
    /// Where on a kart an [attached](WorldObject::attach) object is.
    Mount {
        /// The kart itself, at [`KartState::pose`](crate::KartState::pose).
        CHASSIS = 0,
        /// The middle of the front left wheel. This and the other wheels turn.
        FRONT_LEFT_WHEEL = 1,
        /// The middle of the front right wheel.
        FRONT_RIGHT_WHEEL = 2,
        /// The middle of the rear left wheel.
        REAR_LEFT_WHEEL = 3,
        /// The middle of the rear right wheel.
        REAR_RIGHT_WHEEL = 4,
        /// The middle of the steering wheel.
        STEERING_WHEEL = 5,
        /// The driver's helmet. What is on it doesn't show in the driver's own view.
        HELMET = 6,
    }
}

/// A named part of a model, from [`WorldObject::part`]. It does nothing any more once the object is
/// gone.
#[derive(Clone)]
pub struct Part {
    object: u32,
    part: i32,
    script: ScriptId,
    api: &'static Api,
    /// The game can only be called on its main thread
    main_thread: PhantomData<*const ()>,
}

impl std::fmt::Debug for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Part")
            .field("object", &self.object)
            .field("part", &self.part)
            .finish()
    }
}

impl Part {
    /// Shows or hides it, with the parts that belong to it.
    pub fn set_visible(&mut self, is_visible: bool) {
        // SAFETY: on the main thread, which a part can't leave.
        unsafe { (self.api.show_part)(self.script, self.object, self.part, is_visible) };
    }

    /// Moves and turns it, with the parts that belong to it, away from where it is in the model or
    /// its animation. [`Pose::default`] puts it back.
    ///
    /// The position is along the axes of the part that it belongs to. It turns about its own origin.
    pub fn set_pose(&mut self, pose: &Pose) {
        // SAFETY: as above, and the pose lives until the call returns.
        unsafe { (self.api.pose_part)(self.script, self.object, self.part, pose) };
    }
}

/// Everything here but [`detach`](Self::detach) needs an object that shows, so a
/// [solid box](Context::create_solid_box) gives an error.
impl WorldObject {
    fn check(&self, status: Status) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        check(script, api.last_error, status)
    }

    /// A part of the model by its name in the model file, in capitals or not. Nothing if there is
    /// none.
    pub fn part(&self, name: &str) -> Option<Part> {
        let Handle {
            script,
            api,
            number: object,
            ..
        } = self.0;
        let part = ask(|out| {
            // SAFETY: on the main thread, with a place for the answer.
            unsafe { (api.find_part)(script, object, Str::new(name), out) }
        })?;
        Some(Part {
            object,
            part,
            script,
            api,
            main_thread: PhantomData,
        })
    }

    /// Adds the animations of an `.anm` file, for [`set_animation`](Self::set_animation). A relative
    /// path starts at the script's [folder](Context::folder), and then at the game's, such as
    /// `driver\driver_stand.anm`. The parts in it go by their names, which must be those of the
    /// model's.
    pub fn load_animation(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref().to_string_lossy();
        let Handle { script, api, .. } = self.0;
        // SAFETY: on the main thread, and the text lives until the call returns.
        self.check(unsafe { (api.load_animation)(script, self.0.number, Str::new(&path)) })
    }

    /// Shows a moment of an animation by its name in the file, from `0`, its start, to `1`, its end.
    /// It stays there, so go on with it in every frame.
    ///
    /// One animation shows at a time. What another one moved and this one doesn't stays where it
    /// was.
    pub fn set_animation(&mut self, name: &str, position: f32) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: as above.
        self.check(unsafe {
            (api.set_animation)(script, self.0.number, Str::new(name), position)
        })
    }

    /// Shows another picture of a texture that has several, by its name in the model file. `0` is
    /// the main one; a number that is too high shows the last.
    pub fn set_texture_frame(&mut self, texture: &str, frame: u32) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: as above.
        self.check(unsafe {
            (api.set_texture_frame)(script, self.0.number, Str::new(texture), frame)
        })
    }

    /// Adds light of its own to a texture, as on a lit lamp, so that it shows in the dark. It doesn't
    /// light anything else. [`Color::BLACK`] is none. The parts of the colour may go up to 10; alpha
    /// has no effect.
    pub fn set_glow(&mut self, texture: &str, color: Color) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: as above.
        self.check(unsafe { (api.set_glow)(script, self.0.number, Str::new(texture), color) })
    }

    /// Puts a `.pnt` file on the model. It replaces the textures of the same names; the others stay
    /// as they are, also from a paint before it. A relative path starts at the script's
    /// [folder](Context::folder).
    pub fn set_paint(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref().to_string_lossy();
        let Handle { script, api, .. } = self.0;
        // SAFETY: as above.
        self.check(unsafe { (api.set_paint)(script, self.0.number, Str::new(&path)) })
    }

    /// Fixes it to a place on a kart, by the kart's number: also on other players' karts, on
    /// [spawned ones](crate::SpawnedKart::number) and in a replay. From then on it moves with the
    /// kart, without a delay. The pose is seen from the mount: with the default one, the object's
    /// origin is on it.
    ///
    /// While the kart doesn't show, neither does the object. When the kart is gone for good, because
    /// its driver has left or the event closes, the object is no longer attached and stays hidden
    /// until it is attached, [detached](Self::detach) or [placed](Self::place) again.
    pub fn attach(&mut self, kart: i32, mount: Mount, pose: &Pose) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: as above.
        self.check(unsafe { (api.attach_object)(script, self.0.number, kart, mount, pose) })
    }

    /// Takes it off the kart. It stays where it is. [`place`](Self::place) takes it off too.
    pub fn detach(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.0.api.detach_object)(self.0.script, self.0.number) };
    }

    /// Lets the model cast a shadow, or not. Only for objects from
    /// [`Context::load_model`].
    ///
    /// The shadow falls away from the sun onto the ground and other things, unless the player has
    /// switched shadows off. The model is drawn a second time for it, so choose this for a few
    /// objects that need it.
    pub fn cast_shadow(&mut self, casts: bool) -> Result<()> {
        let Handle { script, api, .. } = self.0;
        // SAFETY: on the main thread.
        self.check(unsafe { (api.cast_shadow)(script, self.0.number, casts) })
    }
}

/// How a [`Lamp`] shines.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LampLight {
    /// Where it is.
    pub position: Vec3,
    /// Its colour and strength. The parts may go up to 100; a lamp at night that lights a kart well
    /// has about 4. Alpha has no effect.
    pub color: Color,
    /// How far it has its full strength, in metres. Beyond, it gets weaker; at 16 times as far
    /// nothing is left.
    pub radius: f32,
    /// Where it shines, if it has an angle.
    pub direction: Vec3,
    /// How wide its beam is, in degrees up to 180. With `0` it shines to all sides.
    pub angle: f32,
}

/// A lamp of the script's own, from [`Context::create_lamp`]. Dropping it switches it off.
#[derive(Debug)]
pub struct Lamp(Handle);

impl Lamp {
    /// Changes how it shines, and moves it.
    pub fn set(&mut self, light: &LampLight) {
        // SAFETY: on the main thread, and the light lives until the call returns.
        unsafe { (self.0.api.set_lamp)(self.0.script, self.0.number, light) };
    }
}

impl Context {
    /// Puts a lamp into the world. It has no body: give it one with a [`WorldObject`] that
    /// [glows](WorldObject::set_glow).
    ///
    /// **The ground of the game's own tracks takes no light from lamps**, and neither do walls,
    /// fences and trees: a lamp lights karts and other models. So lamps can't make a track drivable
    /// at night. Each model gets the light as a whole, by its distance.
    ///
    /// All scripts together have 64 lamps. They are gone when the event closes.
    pub fn create_lamp(&mut self, light: &LampLight) -> Result<Lamp> {
        let mut number = 0;
        // SAFETY: on the main thread, with a place for the answer; the light lives until the call
        // returns.
        let status = unsafe { (self.api.create_lamp)(self.script, light, &mut number) };
        self.check(status)?;
        Ok(Lamp(self.handle(number)))
    }
}
