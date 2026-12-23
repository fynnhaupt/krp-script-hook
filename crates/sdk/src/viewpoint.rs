//! Places to see the world from, and second pictures of it.

use crate::abi::Status;
use crate::context::{Context, fill};
use crate::draw::Point;
use crate::world::{Camera, Handle};
use crate::{Pose, Result};

/// A place to see the world from. One on a kart follows it by itself, without a delay.
///
/// A kart is given by its number: also those of other players, [spawned
/// ones](crate::SpawnedKart::number) and the karts of a replay. While it isn't on the track, the
/// picture stays where it was last.
#[repr(C, u32)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Viewpoint {
    /// A camera at a place of the world.
    World(Camera),
    /// A camera that is fixed to a kart. Its pose is seen from [`KartState::pose`].
    ///
    /// [`KartState::pose`]: crate::KartState::pose
    OnKart {
        /// The kart's number.
        kart: i32,
        /// The camera: [`Pose::upright`] with a heading of 180 looks back.
        camera: Camera,
    },
    /// Behind a kart, as the game shows the player's own from outside.
    Behind {
        /// The kart's number.
        kart: i32,
    },
    /// From the eyes of a kart's driver, as the game's view from the cockpit without the movements
    /// of the head.
    ///
    /// The driver's own helmet can be in the way: hide it with
    /// [`hold_hidden`](Context::hold_hidden).
    Cockpit {
        /// The kart's number.
        kart: i32,
    },
    /// One of the cameras of the track or the kart from [`Context::kart_cameras`]. Not for spawned
    /// karts.
    Game {
        /// The kart's number.
        kart: i32,
        /// Its place in the list.
        index: i32,
    },
}

impl From<Camera> for Viewpoint {
    fn from(camera: Camera) -> Self {
        Self::World(camera)
    }
}

impl Viewpoint {
    /// A camera on a kart that looks back over the driver, for a mirror.
    pub fn looking_back(kart: i32) -> Self {
        Self::OnKart {
            kart,
            camera: Camera {
                pose: Pose::upright(crate::Vec3::new(0.0, 0.95, -0.55), 180.0),
                field_of_view: 60.0,
            },
        }
    }
}

/// How an [`Inset`] looks: a rectangle of the screen, in the units of [`Draw`](crate::Draw), and
/// what it shows. It ends at the edges of the screen.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    /// Its top left corner.
    pub corner: Point,
    /// Its width.
    pub width: f32,
    /// Its height.
    pub height: f32,
    /// Where it is seen from. As for every [`Camera`], a rectangle that is wider than 4:3 shows more
    /// at the sides.
    pub from: Viewpoint,
    /// Left and right are swapped, as in a mirror. Only the texts and pictures that
    /// scripts draw into the world, and that always face the camera, stay readable.
    pub is_mirrored: bool,
}

/// A second picture of the world on the screen, from [`Context::create_inset`]. Dropping it removes
/// it.
#[derive(Debug)]
pub struct Inset(Handle);

impl Inset {
    /// Moves it and changes what it shows. Fails if the event has closed, which ends it.
    pub fn set(&mut self, picture: &Picture) -> Result<()> {
        let Handle { api, script, .. } = self.0;
        // SAFETY: on the main thread, and the picture lives until the call returns.
        let status: Status = unsafe { (api.set_inset)(script, self.0.number(), picture) };
        crate::context::check(script, api.last_error, status)
    }
}

impl Context {
    /// Shows the world from a viewpoint, as [`hold_camera`](Self::hold_camera) does from a camera,
    /// until [`release_camera`](Self::release_camera) or the end of the event. It follows its kart
    /// by itself, so one call is enough.
    ///
    /// Fails if the viewpoint can't be worked out at the moment, such as for a kart in the pit.
    pub fn hold_viewpoint(&mut self, viewpoint: &Viewpoint) -> Result<()> {
        // SAFETY: on the main thread, and the viewpoint lives until the call returns.
        self.check(unsafe { (self.api.hold_viewpoint)(self.script, viewpoint) })
    }

    /// Where a viewpoint is right now. Nothing if its kart isn't on the track.
    pub fn viewpoint(&self, viewpoint: &Viewpoint) -> Option<Camera> {
        // SAFETY: as above, with a place for the answer.
        self.ask(|out| unsafe { (self.api.viewpoint)(self.script, viewpoint, out) })
    }

    /// The names of the cameras for [`Viewpoint::Game`]: those along the track, and those on this
    /// kart. The first one picks a camera along the track by itself. Empty for a spawned kart.
    pub fn kart_cameras(&self, kart: i32) -> Vec<String> {
        (0..)
            .map_while(|index| {
                // SAFETY: on the main thread, with room for as many bytes as it says.
                let name: Vec<u8> = fill(|out: *mut u8, room| unsafe {
                    (self.api.kart_camera_name)(self.script, kart, index, out.cast(), room)
                });
                (!name.is_empty()).then(|| String::from_utf8_lossy(&name).into_owned())
            })
            .collect()
    }

    /// Shows a second picture of the world in a rectangle of the screen, such as a mirror or another
    /// driver's view, until it is dropped or the event closes. It lies over the game's main picture
    /// and below its HUD and what scripts [draw](Self::draw). It stays in the pit, behind the menu:
    /// drop it at [`Event::Left`](crate::Event::Left) if it shouldn't.
    ///
    /// **Each one makes every frame take about half as long again**, also a small one, as the game
    /// draws the whole world once more. All scripts together have four. They don't work with a VR headset.
    pub fn create_inset(&mut self, picture: &Picture) -> Result<Inset> {
        let mut number = 0;
        // SAFETY: on the main thread, with a place for the answer; the picture lives until the call
        // returns.
        let status = unsafe { (self.api.create_inset)(self.script, picture, &mut number) };
        self.check(status)?;
        Ok(Inset(self.handle(number)))
    }
}
