//! The camera, and things that a script puts into the world.

use std::marker::PhantomData;

use crate::abi::{Api, ScriptId, Str};
use crate::context::{Context, check, fill};
use crate::data::codes;
use crate::{
    Aid, Color, Control, Image, KartState, Point, Pose, Result, SCREEN_HEIGHT, Text, Vec3,
};

/// Where a picture is seen from.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Camera {
    /// The place and the direction.
    pub pose: Pose,
    /// The field of view in degrees: how wide the picture would be on a 4:3 screen. A wider screen
    /// shows more at the sides. The game uses 75 behind the kart.
    pub field_of_view: f32,
}

impl Camera {
    /// A camera at a place that looks at another one, upright.
    pub fn looking_at(from: Vec3, at: Vec3, field_of_view: f32) -> Self {
        let up = Vec3::new(0.0, 1.0, 0.0);
        let unit = |vector: Vec3| {
            let length = vector.length();
            (length > 1e-6).then(|| vector * (1.0 / length))
        };
        let forward = unit(at - from).unwrap_or(Vec3::new(0.0, 0.0, 1.0));
        // Straight up or down, any side will do
        let right = unit(cross(up, forward)).unwrap_or(Vec3::new(1.0, 0.0, 0.0));
        Self {
            pose: Pose {
                right,
                up: cross(forward, right),
                forward,
                position: from,
            },
            field_of_view,
        }
    }

    /// Where a point of the world is on a screen of this width, in the units of
    /// [`Draw`](crate::Draw). Nothing if it is behind the camera; a point beside the picture has a
    /// place outside the screen.
    pub fn project(&self, point: Vec3, screen_width: f32) -> Option<Point> {
        let away = point - self.pose.position;
        let depth = away.dot(self.pose.forward);
        if depth < 0.01 {
            return None;
        }
        let aspect = screen_width / SCREEN_HEIGHT;
        let zoom = (self.field_of_view.to_radians() / 2.0).tan();
        // The angle belongs to a 4:3 picture. A wider one keeps its height
        let half_width = depth * zoom * (aspect * 3.0 / 4.0).max(1.0);
        let half_height = half_width / aspect;
        Some(Point {
            x: (1.0 + away.dot(self.pose.right) / half_width) / 2.0 * screen_width,
            y: (1.0 - away.dot(self.pose.up) / half_height) / 2.0 * SCREEN_HEIGHT,
        })
    }
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

/// Something to draw in the world, as the C interface takes it.
#[repr(C, u32)]
#[derive(Clone, Copy, Debug)]
pub enum WorldShape {
    /// A line that is as wide from every side.
    Line {
        /// Its ends.
        ends: [Vec3; 2],
        /// In metres.
        width: f32,
        /// The colour.
        color: Color,
    },
    /// A surface with four corners, in order around it. It shows from both sides.
    Surface {
        /// The corners.
        corners: [Vec3; 4],
        /// The picture's number, with its top left at the first corner and its bottom left at the
        /// second; `0` for none.
        image: u32,
        /// The colour, which tints a picture.
        color: Color,
    },
    /// A picture that always faces the camera.
    Sprite {
        /// Its middle.
        at: Vec3,
        /// Its width in metres.
        width: f32,
        /// Its height in metres.
        height: f32,
        /// The picture's number.
        image: u32,
        /// The colour, which tints it.
        color: Color,
    },
    /// A line of text that always faces the camera.
    Text {
        /// Its middle.
        at: Vec3,
        /// The height of the line in metres.
        height: f32,
        /// The colour.
        color: Color,
        /// The text.
        text: Str,
    },
}

/// Draws at places in the world, from [`Context::draw_in_world`].
///
/// A drawing is there for one frame, like those of [`Draw`](crate::Draw). What stands in front of
/// it hides it, unless it goes [through walls](Self::through_walls). With the game's HDR option on,
/// nothing hides it.
#[derive(Clone, Copy)]
pub struct WorldDraw<'a> {
    context: &'a Context,
    through_walls: bool,
}

impl WorldDraw<'_> {
    /// The same, but what is drawn also shows through walls and karts.
    pub fn through_walls(self) -> Self {
        Self {
            through_walls: true,
            ..self
        }
    }

    fn shape(&self, shape: WorldShape) {
        let Context { api, script, .. } = self.context;
        // SAFETY: on the main thread, and the shape lives until the call returns.
        unsafe { (api.draw_in_world)(*script, &shape, self.through_walls) };
    }

    /// Draws a line, with a width in metres.
    pub fn line(&self, from: Vec3, to: Vec3, width: f32, color: Color) {
        self.shape(WorldShape::Line {
            ends: [from, to],
            width,
            color,
        });
    }

    /// Fills a triangle, which shows from both sides.
    pub fn triangle(&self, [a, b, c]: [Vec3; 3], color: Color) {
        self.surface([a, b, c, c], color);
    }

    /// Fills a surface with four corners, in order around it. It shows from both sides.
    pub fn surface(&self, corners: [Vec3; 4], color: Color) {
        self.shape(WorldShape::Surface {
            corners,
            image: 0,
            color,
        });
    }

    /// Draws the edges of a box, given by its middle, its axes and its size along them.
    pub fn box_edges(&self, middle: &Pose, size: Vec3, width: f32, color: Color) {
        let corner = |right: bool, up: bool, forward: bool| {
            let side =
                |is_far: bool, length: f32| if is_far { length / 2.0 } else { -length / 2.0 };
            middle.point(Vec3::new(
                side(right, size.x),
                side(up, size.y),
                side(forward, size.z),
            ))
        };
        for (a, b) in [(false, false), (false, true), (true, false), (true, true)] {
            self.line(corner(false, a, b), corner(true, a, b), width, color);
            self.line(corner(a, false, b), corner(a, true, b), width, color);
            self.line(corner(a, b, false), corner(a, b, true), width, color);
        }
    }

    /// Draws a line of text that always faces the camera, with its middle at a place and its
    /// height in metres.
    pub fn text(&self, at: Vec3, height: f32, color: Color, text: &str) {
        self.shape(WorldShape::Text {
            at,
            height,
            color,
            text: Str::new(text),
        });
    }

    /// Draws a picture that always faces the camera, with its middle at a place and its size in
    /// metres. [`Color::WHITE`] leaves its colours as they are.
    pub fn sprite(&self, image: &Image, at: Vec3, width: f32, height: f32, tint: Color) {
        self.shape(WorldShape::Sprite {
            at,
            width,
            height,
            image: image.info.image,
            color: tint,
        });
    }

    /// Draws a picture onto a surface: its top left at the first corner, then its bottom left, its
    /// bottom right and its top right.
    pub fn image(&self, image: &Image, corners: [Vec3; 4], tint: Color) {
        self.shape(WorldShape::Surface {
            corners,
            image: image.info.image,
            color: tint,
        });
    }
}

/// What a [`WorldObject`] is made of, as the C interface takes it.
#[repr(C, u32)]
#[derive(Clone, Copy, Debug)]
pub enum ObjectShape {
    /// A box, by its size.
    Box {
        /// Along its axes, in metres.
        size: Vec3,
        /// The colour. Alpha counts as the opacity.
        color: Color,
    },
    /// A ball.
    Ball {
        /// In metres.
        radius: f32,
        /// The colour. Alpha counts as the opacity.
        color: Color,
    },
    /// An upright cylinder.
    Cylinder {
        /// In metres.
        radius: f32,
        /// In metres.
        height: f32,
        /// The colour. Alpha counts as the opacity.
        color: Color,
    },
    /// A model file of the game's.
    Model {
        /// A relative path starts at the script's folder.
        path: Str,
    },
    /// An invisible box that karts run into.
    SolidBox {
        /// Along its axes, in metres.
        size: Vec3,
    },
}

/// The way back to something that the hook keeps for the script. Dropping it frees the thing.
pub(crate) struct Handle {
    pub(crate) number: u32,
    pub(crate) script: ScriptId,
    pub(crate) api: &'static Api,
    /// It is freed on the game's main thread
    main_thread: PhantomData<*const ()>,
}

impl Handle {
    pub(crate) fn number(&self) -> u32 {
        self.number
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: on the main thread, because a handle can't leave it.
        unsafe { (self.api.free_object)(self.script, self.number) };
    }
}

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.number.fmt(f)
    }
}

/// Something that stays in the world until it is dropped, from [`Context::create_box`],
/// [`Context::load_model`] and the like.
///
/// What is visible has no effect on karts, and stays when the track closes, also in the menus. A
/// [solid box](Context::create_solid_box) is the other way round: karts run into it, nobody sees
/// it, and it is gone for good when the track closes.
#[derive(Debug)]
pub struct WorldObject(pub(crate) Handle);

impl WorldObject {
    /// Moves and turns it. One that is [on a kart](Self::attach) comes off it.
    pub fn place(&mut self, pose: &Pose) {
        // SAFETY: on the main thread, and the pose lives until the call returns.
        unsafe { (self.0.api.place_object)(self.0.script, self.0.number, pose) };
    }

    /// How much of it is visible, from 0 to 1.
    pub fn set_opacity(&mut self, opacity: f32) {
        // SAFETY: on the main thread.
        unsafe { (self.0.api.fade_object)(self.0.script, self.0.number, opacity) };
    }

    /// Sets how strongly a [solid box](Context::create_solid_box) holds back a kart that slides
    /// along it, in newtons at each place where they touch, up to 10,000.
    ///
    /// A new box has 300, which can turn a kart towards it and stop it. At 0 it slides along as
    /// on ice, so that suits a wall that leads karts.
    pub fn set_friction(&mut self, friction: f32) -> Result<()> {
        let Handle { api, script, .. } = self.0;
        // SAFETY: on the main thread.
        let status = unsafe { (api.set_friction)(script, self.0.number, friction) };
        check(script, api.last_error, status)
    }
}

codes! {
    /// What a [ray](Context::cast_ray) hit or a kart [touches](Context::contacts).
    HitKind {
        /// The ground.
        GROUND = 0,
        /// A wall of the track.
        WALL = 1,
        /// A cone, a tyre stack or another object on the track.
        OBJECT = 2,
        /// A solid box of a script.
        SOLID_BOX = 3,
        /// A kart.
        KART = 4,
        /// Something else.
        OTHER = 5,
    }
}

/// A place where a ray went into something.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RayHit {
    /// How far from the start, in metres.
    pub distance: f32,
    /// The place.
    pub point: Vec3,
    /// Where the surface points there.
    pub normal: Vec3,
    /// What it is.
    pub kind: HitKind,
    /// The kart's number, if it is one.
    pub kart: i32,
}

/// Which parts and paints a kart and its driver have: the names of their folders and files, as the
/// game knows them. Take one from a kart with [`Context::kart_look`] and change what you want.
///
/// A bodywork or helmet that is empty or doesn't fit the kart is replaced by one that does. An empty
/// paint leaves a part white. Each name has at most 31 bytes in the code page of the player's Windows:
/// one per character in most languages, two in Japanese, Chinese and Korean.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KartLook {
    /// The kart, such as `c_kf1`.
    pub kart: Text<96>,
    /// The bodywork.
    pub bodywork: Text<96>,
    /// The kart's paint; one that starts with `*` belongs to the bodywork.
    pub paint: Text<96>,
    /// The intake silencer.
    pub intake: Text<96>,
    /// Its paint.
    pub intake_paint: Text<96>,
    /// The helmet.
    pub helmet: Text<96>,
    /// Its paint.
    pub helmet_paint: Text<96>,
    /// The suit's paint.
    pub suit_paint: Text<96>,
    /// The font of the name on the suit.
    pub suit_font: Text<96>,
    /// The dash.
    pub dash: Text<96>,
    /// Its paint.
    pub dash_paint: Text<96>,
    /// The name on the suit.
    pub name: Text<96>,
    /// The number on the plates.
    pub plate_number: i32,
    /// The plates have the colour of the kart's class instead of white.
    pub has_colored_plates: bool,
}

/// What the driver of a [`SpawnedKart`] does. It stays until the script says something else.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KartControls {
    /// From -1 (left) to 1 (right).
    pub steer: f32,
    /// 0 to 1.
    pub throttle: f32,
    /// 0 to 1.
    pub brake: f32,
    /// 0 to 1, for karts with a lever of its own for the front.
    pub front_brakes: f32,
    /// 0 to 1; `0` is engaged.
    pub clutch: f32,
}

/// A simulated kart of the script's own, from [`Context::spawn_kart`]. Dropping it removes it.
///
/// It has a [number](Self::number), with which everything works that takes a kart's number, such
/// as [`Context::kart_state`], [`Context::place_kart`] and [`Context::set_kart_value`]. It exists
/// on this computer only and is gone when the event closes. The session doesn't know it until
/// [`enter_session`](Self::enter_session).
#[derive(Debug)]
pub struct SpawnedKart(Handle);

impl SpawnedKart {
    /// Its number, which is negative and never used again.
    pub fn number(&self) -> i32 {
        -(self.0.number as i32)
    }

    /// Sets what its driver does. The clutch, the gears and the idle work by themselves.
    pub fn drive(&mut self, controls: KartControls) {
        // SAFETY: on the main thread.
        unsafe { (self.0.api.drive_kart)(self.0.script, self.number(), controls) };
    }

    /// Sets one more thing that its driver does: the [`STARTER`](Control::STARTER) with `1` to start
    /// and `-1` to stop the engine, [`TUCK`](Control::TUCK) with `0` or `1`, and the
    /// [gestures](Context::hold_control). All stay until the script says something else, but a
    /// gesture other than a raised arm is done once. `0` for any gesture ends the one that runs.
    ///
    /// One that can't start at the moment, because the driver is tucked in or shifts, is left out.
    pub fn set_control(&mut self, control: Control, value: f32) -> Result<()> {
        let Handle { api, script, .. } = self.0;
        // SAFETY: on the main thread.
        let status = unsafe { (api.set_control)(script, self.number(), control, value) };
        check(script, api.last_error, status)
    }

    /// Switches a driving aid on or off. A new kart has [`AUTO_IDLE`](Aid::AUTO_IDLE), and with a
    /// gearbox [`AUTO_SHIFT`](Aid::AUTO_SHIFT), [`SHIFT_HELP`](Aid::SHIFT_HELP) and
    /// [`AUTO_CLUTCH`](Aid::AUTO_CLUTCH). Without automatic shifting,
    /// [`Context::shift`] changes the gears.
    pub fn set_aid(&mut self, aid: Aid, is_on: bool) -> Result<()> {
        let Handle { api, script, .. } = self.0;
        // SAFETY: on the main thread.
        let status = unsafe { (api.set_aid)(script, self.number(), aid, is_on) };
        check(script, api.last_error, status)
    }

    /// Lets it take part in the session with a name and a race number that no other driver has.
    /// From then on it is in [`Context::standings`] and [`Context::drivers`], and its laps, splits
    /// and penalties count and come as events like those of a player. The laps go by the game's
    /// rules: a lap needs both splits, the speed trap and all checkpoints, and the kart must not
    /// have been off the track in between, as in the pit. In a race, a missed checkpoint brings a
    /// time penalty, and the lap keeps its time. If anything else is missing there, the lap doesn't
    /// count, and its time runs on into the next one. In other sessions, a lap that lacks any of
    /// these counts, but has no time.
    ///
    /// By its race number it is found only in the results: everything about the kart itself, such
    /// as [`Context::kart_state`], still takes its [number](Self::number), and it is in neither
    /// [`Context::karts`] nor [`Event::DriverJoined`](crate::Event::DriverJoined).
    ///
    /// It takes part until [`leave_session`](Self::leave_session), or until the session ends or
    /// starts again. For the next session, enter it again on
    /// [`Event::SessionStarted`](crate::Event::SessionStarted). A race started with
    /// [`Context::start_session`] has all karts on the grid by the order in which they enter, so
    /// put it on the next place of [`Context::grid`] yourself. Nothing judges its start.
    ///
    /// In a race, the first to complete the laps wins: the others finish when they cross the line
    /// next. If the winner leaves the session before anybody else has finished, the race goes on.
    /// The game itself waits only for the player: once he is out of the race, no lap counts any
    /// more, and a timed session ends when he has finished his last lap, also for a kart that still
    /// drives one.
    ///
    /// Nothing of it gets into the player's profile, and the game leaves out its automatic
    /// export of the results of a session in which such a kart took part.
    ///
    /// # Errors
    ///
    /// Works only while the player [is alone](Context::is_alone), in a session that isn't over. The
    /// name has at most 31 bytes in the code page of the player's Windows, as in [`KartLook`], the
    /// number is from 1 to 999, and a session has at most 50 drivers.
    pub fn enter_session(&mut self, name: &str, race_number: i32) -> Result<()> {
        let Handle { api, script, .. } = self.0;
        // SAFETY: on the main thread, and the name lives until the call returns.
        let status =
            unsafe { (api.enter_session)(script, self.number(), Str::new(name), race_number) };
        check(script, api.last_error, status)
    }

    /// Takes it out of the session, with its laps. The kart stays on the track.
    pub fn leave_session(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.0.api.leave_session)(self.0.script, self.number()) };
    }
}

/// How a [`Ghost`] stands and what its driver does. Make it from a pose, or from the
/// [`KartState`] of a real kart.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GhostPose {
    /// The same point as [`KartState::pose`].
    pub pose: Pose,
    /// From -1 (left) to 1 (right).
    pub steering: f32,
    /// 0 to 1.
    pub throttle: f32,
    /// 0 to 1.
    pub brake: f32,
    /// How far the front wheels have turned, in degrees.
    pub front_wheels: f32,
    /// How far the rear wheels have turned, in degrees.
    pub rear_wheels: f32,
    /// How fast the wheels turn, in radians per second. Fast ones look blurred.
    pub wheel_speed: f32,
    /// What the driver does besides.
    pub driver: DriverPose,
}

codes! {
    /// What the driver of a [`Ghost`] does with a hand.
    Gesture {
        /// Both hands are on the steering wheel.
        NONE = 0,
        /// Raises the right arm.
        RAISE_ARM = 3,
        /// Complains.
        COMPLAIN = 4,
        /// Cheers.
        CHEER = 5,
        /// Is angry.
        ANGRY = 6,
        /// Shows a thumb up.
        THUMBS_UP = 7,
        /// Pulls a tear-off from the visor.
        TEAR_OFF = 8,
        /// Covers the air intake.
        COVER_INTAKE = 10,
    }
}

/// The driver of a [`Ghost`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriverPose {
    /// What a hand does.
    pub gesture: Gesture,
    /// How far the gesture is, from 0 to 1. Let it run to 1 for the whole movement.
    pub gesture_progress: f32,
    /// How far the head is turned, from -1 (left) to 1 (right).
    pub look: f32,
    /// How far the head leans to the side, from -1 (left) to 1 (right).
    pub lean: f32,
    /// How far the driver is tucked in, from 0 to 1.
    pub tuck: f32,
    /// There is no driver, and the kart is empty.
    pub is_absent: bool,
}

impl From<Pose> for GhostPose {
    fn from(pose: Pose) -> Self {
        Self {
            pose,
            ..Self::default()
        }
    }
}

impl From<&KartState> for GhostPose {
    /// The wheels' angles aren't known: add them up from their speeds, or leave them.
    fn from(state: &KartState) -> Self {
        Self {
            pose: state.pose,
            steering: state.steering,
            throttle: state.throttle,
            brake: state.brake,
            wheel_speed: state.wheels[0].angular_speed,
            driver: DriverPose {
                tuck: f32::from(u8::from(state.is_tucked)),
                ..DriverPose::default()
            },
            ..Self::default()
        }
    }
}

/// A kart that is only a picture, from [`Context::create_ghost`]. Nothing touches it and it makes
/// no sound. Dropping it removes it; it is also gone when the event closes.
#[derive(Debug)]
pub struct Ghost(Handle);

impl Ghost {
    /// Shows it at a place. It stays there until the next call.
    pub fn place(&mut self, pose: &GhostPose) {
        // SAFETY: on the main thread, and the pose lives until the call returns.
        unsafe { (self.0.api.place_ghost)(self.0.script, self.0.number, pose) };
    }

    /// How much of it is visible, from 0 to 1.
    pub fn set_opacity(&mut self, opacity: f32) {
        // SAFETY: on the main thread.
        unsafe { (self.0.api.fade_object)(self.0.script, self.0.number, opacity) };
    }
}

impl Context {
    /// Where the last picture of the world was seen from.
    pub fn camera(&self) -> Option<Camera> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.camera)(self.script, out) })
    }

    /// Where a point of the world is on the screen, in the units of [`Draw`](crate::Draw), as the
    /// last picture showed it. Nothing if it is behind the camera. While the script holds the
    /// camera, use [`Camera::project`] with that, which isn't a frame behind.
    pub fn on_screen(&self, point: Vec3) -> Option<Point> {
        self.camera()?.project(point, self.draw().width())
    }

    /// Shows the world from this camera, and hears it from there, until
    /// [`release_camera`](Self::release_camera) or the end of the event. Call it in every frame to
    /// move it.
    ///
    /// The player's kart is shown from outside meanwhile. The game doesn't draw its sky below the
    /// horizon, so from high up the world ends in black.
    ///
    /// One script has the camera at a time; for others this fails with
    /// [`Error::Taken`](crate::Error::Taken).
    pub fn hold_camera(&mut self, camera: &Camera) -> Result<()> {
        // SAFETY: on the main thread, and the camera lives until the call returns.
        self.check(unsafe { (self.api.hold_camera)(self.script, camera) })
    }

    /// Gives the camera back to the game, if this script has it.
    pub fn release_camera(&mut self) {
        // SAFETY: on the main thread.
        unsafe { (self.api.release_camera)(self.script) }
    }

    /// The names of the track's and the kart's cameras, such as `Trackside` and `Nose`. A name's
    /// place in the list is the number for [`game_camera`](Self::game_camera). The first one picks
    /// a camera along the track by itself.
    pub fn game_cameras(&self) -> Vec<String> {
        (0..)
            .map_while(|index| {
                // SAFETY: on the main thread, with room for as many bytes as it says.
                let name: Vec<u8> = fill(|out: *mut u8, room| unsafe {
                    (self.api.game_camera_name)(self.script, index, out.cast(), room)
                });
                (!name.is_empty()).then(|| String::from_utf8_lossy(&name).into_owned())
            })
            .collect()
    }

    /// Where one of the [game's cameras](Self::game_cameras) is right now, for the player's kart
    /// on the track. Those along the track pan and zoom.
    pub fn game_camera(&self, index: usize) -> Option<Camera> {
        let index = i32::try_from(index).ok()?;
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.game_camera)(self.script, index, out) })
    }

    /// Draws at places in the world, for this frame. As with [`draw`](Self::draw), only what
    /// [`Script::frame`](crate::Script::frame) and [`Script::hotkey`](crate::Script::hotkey) draw
    /// shows up, and nothing in the main menu.
    pub fn draw_in_world(&self) -> WorldDraw<'_> {
        WorldDraw {
            context: self,
            through_walls: false,
        }
    }

    fn create(&mut self, shape: ObjectShape, pose: &Pose) -> Result<WorldObject> {
        let mut number = 0;
        // SAFETY: on the main thread, with a place for the answer; the rest lives until the call
        // returns.
        let status = unsafe { (self.api.create_object)(self.script, &shape, pose, &mut number) };
        self.check(status)?;
        Ok(WorldObject(self.handle(number)))
    }

    pub(crate) fn handle(&self, number: u32) -> Handle {
        Handle {
            number,
            script: self.script,
            api: self.api,
            main_thread: PhantomData,
        }
    }

    /// Puts a box into the world, with its middle at the pose. Size in metres along its axes.
    pub fn create_box(&mut self, pose: &Pose, size: Vec3, color: Color) -> Result<WorldObject> {
        self.create(ObjectShape::Box { size, color }, pose)
    }

    /// Puts a ball into the world. Radius in metres.
    pub fn create_ball(&mut self, at: Vec3, radius: f32, color: Color) -> Result<WorldObject> {
        self.create(ObjectShape::Ball { radius, color }, &Pose::upright(at, 0.0))
    }

    /// Puts a cylinder into the world, with its middle at the pose. Radius and height in metres.
    pub fn create_cylinder(
        &mut self,
        pose: &Pose,
        radius: f32,
        height: f32,
        color: Color,
    ) -> Result<WorldObject> {
        let shape = ObjectShape::Cylinder {
            radius,
            height,
            color,
        };
        self.create(shape, pose)
    }

    /// Puts a model into the world, from an `.edf`, `.hrc` or `.map` file. A relative path starts
    /// at the script's [folder](Self::folder), and then at the game's, such as
    /// `misc\objs\cone.edf`.
    ///
    /// A texture whose name in the file contains `MIRROR` is a mirror.
    ///
    /// Loading a large one stops the game for a moment, so do it in the pit or before the start.
    pub fn load_model(
        &mut self,
        path: impl AsRef<std::path::Path>,
        pose: &Pose,
    ) -> Result<WorldObject> {
        let path = path.as_ref().to_string_lossy();
        let path = Str::new(&path);
        self.create(ObjectShape::Model { path }, pose)
    }

    /// Puts an invisible box on the track that karts run into, with its middle at the pose. Size in
    /// metres along its axes. Put a [visible](Self::create_box) one there too.
    ///
    /// Only karts simulated on this computer run into it: the player's and [spawned
    /// ones](Self::spawn_kart). Moving it doesn't push them.
    pub fn create_solid_box(&mut self, pose: &Pose, size: Vec3) -> Result<WorldObject> {
        self.create(ObjectShape::SolidBox { size }, pose)
    }

    /// Everything solid on a straight way of a length, the nearest first: ground, walls, objects,
    /// solid boxes and karts. Each kart is there once, with its nearest part.
    ///
    /// The [ground](Self::ground) below a point is cheaper to ask for.
    pub fn cast_ray(&self, from: Vec3, direction: Vec3, length: f32) -> Vec<RayHit> {
        // SAFETY: on the main thread, with room for as many as it says.
        fill(|out, room| unsafe {
            (self.api.cast_ray)(self.script, from, direction, length, out, room)
        })
    }

    /// The parts and paints of a kart by its number.
    pub fn kart_look(&self, kart: i32) -> Option<KartLook> {
        // SAFETY: on the main thread, with a place for the answer.
        self.ask(|out| unsafe { (self.api.kart_look)(self.script, kart, out) })
    }

    /// Puts a simulated kart with a driver on the ground at a place, with a heading in degrees.
    /// [`SpawnedKart::drive`] drives it.
    ///
    /// It needs an event with the player in it, and ground at the place, or this fails. Loading a
    /// kart stops the game for about half a second, so do it in the pit or before the start. Up to
    /// ten or so cost no frame rate; with thirty the game can hang.
    pub fn spawn_kart(
        &mut self,
        look: &KartLook,
        position: Vec3,
        heading: f32,
    ) -> Result<SpawnedKart> {
        let mut number = 0;
        // SAFETY: on the main thread, with a place for the answer; the look lives until the call
        // returns.
        let status =
            unsafe { (self.api.spawn_kart)(self.script, look, position, heading, &mut number) };
        self.check(status)?;
        Ok(SpawnedKart(self.handle(number)))
    }

    /// Makes a kart that is only a picture, also in a replay. It shows up when it is first
    /// [placed](Ghost::place).
    ///
    /// Loading it stops the game for about half a second, so do it in the pit or before the start.
    pub fn create_ghost(&mut self, look: &KartLook) -> Result<Ghost> {
        let mut number = 0;
        // SAFETY: as above.
        let status = unsafe { (self.api.create_ghost)(self.script, look, &mut number) };
        self.check(status)?;
        Ok(Ghost(self.handle(number)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_points() {
        let camera = Camera::looking_at(Vec3::default(), Vec3::new(0.0, 0.0, 5.0), 90.0);
        let on = |x, y, z, width| {
            let point = camera.project(Vec3::new(x, y, z), width)?;
            Some((point.x.round(), point.y.round()))
        };
        assert_eq!(on(0.0, 0.0, 10.0, 1920.0), Some((960.0, 540.0)));
        // 45° to the side is the edge at 4:3, and further in on a wider screen
        assert_eq!(on(10.0, 0.0, 10.0, 1440.0), Some((1440.0, 540.0)));
        assert_eq!(on(10.0, 0.0, 10.0, 1920.0), Some((1680.0, 540.0)));
        // The height stays
        assert_eq!(on(0.0, 7.5, 10.0, 1440.0), Some((720.0, 0.0)));
        assert_eq!(on(0.0, 7.5, 10.0, 1920.0), Some((960.0, 0.0)));
        assert_eq!(on(0.0, 0.0, -1.0, 1920.0), None);
    }

    #[test]
    fn looks_straight_down() {
        let down = Camera::looking_at(Vec3::new(3.0, 9.0, 4.0), Vec3::new(3.0, 0.0, 4.0), 60.0);
        assert_eq!(down.pose.forward, Vec3::new(0.0, -1.0, 0.0));
        assert!((down.pose.up.length() - 1.0).abs() < 1e-6);
        assert!(down.pose.up.dot(down.pose.forward).abs() < 1e-6);
    }
}
