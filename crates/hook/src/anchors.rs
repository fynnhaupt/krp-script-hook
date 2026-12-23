//! What particles and trails of scripts come from: a place, a kart or an object.

use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::{Mount, Pose};

use crate::vehicle::{self, Refusal};
use crate::{mounts, objects};

/// The poses are seen from the kart or the object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// What it was on is gone, or it never was on anything.
    Nothing,
    Place(Pose),
    Kart {
        kart: i32,
        mount: Mount,
        pose: Pose,
    },
    Object {
        script: ScriptId,
        object: u32,
        pose: Pose,
    },
}

impl Anchor {
    pub fn on_kart(kart: i32, mount: Mount, pose: &Pose) -> Result<Self, Refusal> {
        let pose = vehicle::check_pose(pose)?;
        mounts::check(kart, mount)?;
        Ok(Self::Kart { kart, mount, pose })
    }

    pub fn on_object(script: ScriptId, object: u32, pose: &Pose) -> Result<Self, Refusal> {
        let pose = vehicle::check_pose(pose)?;
        objects::model(script, object)?;
        Ok(Self::Object {
            script,
            object,
            pose,
        })
    }

    /// Where it is now, unless what it is on doesn't show.
    pub fn find(&self) -> Option<Pose> {
        match self {
            Self::Nothing => None,
            Self::Place(pose) => Some(*pose),
            Self::Kart { kart, mount, pose } => {
                let place = mounts::find(*kart, *mount)?;
                Some(mounts::on(&place.pose, pose))
            }
            Self::Object {
                script,
                object,
                pose,
            } => Some(mounts::on(&objects::pose(*script, *object)?, pose)),
        }
    }

    /// Whether what it is on is gone for good. Another driver can get the kart's number.
    pub fn is_gone(&self) -> bool {
        match self {
            Self::Kart { kart, .. } => !mounts::is_there(*kart),
            Self::Object { script, object, .. } => objects::model(*script, *object).is_err(),
            Self::Nothing | Self::Place(_) => false,
        }
    }
}
