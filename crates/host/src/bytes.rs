//! Reads what the game keeps in its memory and sends around: numbers of four bytes, and structs
//! of them. An offset outside the bytes is a mistake of the caller and panics.

use krp_script_hook_sdk::{Pose, Text, Vec3};

use crate::ansi;

pub fn int(data: &[u8], offset: usize) -> i32 {
    let bytes = data[offset..offset + 4].try_into();
    i32::from_le_bytes(bytes.unwrap_or_default())
}

pub fn float(data: &[u8], offset: usize) -> f32 {
    f32::from_bits(int(data, offset) as u32)
}

pub fn vector(data: &[u8], offset: usize) -> Vec3 {
    let [x, y, z] = [0, 4, 8].map(|part| float(data, offset + part));
    Vec3::new(x, y, z)
}

/// A matrix of three rows, 16 bytes each. Its columns are the axes and the position.
pub fn pose(data: &[u8], offset: usize) -> Pose {
    let column = |column: usize| {
        let [x, y, z] = [0, 16, 32].map(|row| float(data, offset + row + 4 * column));
        Vec3::new(x, y, z)
    };
    Pose {
        right: column(0),
        up: column(1),
        forward: column(2),
        position: column(3),
    }
}

/// The text of a field, which ends at a zero.
pub fn text<const N: usize>(field: &[u8]) -> Text<N> {
    Text::from(ansi::text(field).as_str())
}
