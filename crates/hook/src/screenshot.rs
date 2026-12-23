//! Saves pictures of the screen, as the game's own key does. From `docs/research/launch.md`.

use std::fs;
use std::path::Path;

use crate::ansi;
use crate::game;
use crate::vehicle::Refusal;

const TAKE: i32 = 29;
/// Width and height of the picture. Both are 0 if the game was started minimized, and then the
/// engine call ends the game.
const SIZE: usize = 0x66B9C8;
/// A picture is saved at the end of this frame.
const IS_TAKING: usize = 0x621A48;
/// The engine's buffer for a whole path has 272 bytes, and the file's name takes 15 of them.
const LONGEST: usize = 250;
/// The engine names the pictures `screen000` to `screen999` and then saves no more.
const MOST: usize = 1000;
const ENDINGS: [&str; 2] = ["jpg", "tga"];

fn is_full(folder: &Path, most: usize) -> bool {
    (0..most).all(|number| {
        ENDINGS
            .iter()
            .any(|ending| folder.join(format!("screen{number:03}.{ending}")).exists())
    })
}

pub fn take(folder: &Path) -> Result<(), Refusal> {
    if !has_picture() {
        return Err("the game has no picture, as it was started minimized".into());
    }
    // SAFETY: static data of the hooked game.
    if unsafe { game::read::<i32>(IS_TAKING) } != 0 {
        return Err("another screenshot is already being taken in this frame".into());
    }
    let shown = folder.display();
    fs::create_dir_all(folder).map_err(|error| Refusal::Failed(format!("{shown}: {error}")))?;
    let path = ansi::path(folder)
        .filter(|path| path.as_bytes().len() <= LONGEST)
        .ok_or_else(|| Refusal::Failed(format!("the game can't use the path {shown}")))?;
    if is_full(folder, MOST) {
        return Err(Refusal::Failed(format!("{shown} has {MOST} pictures")));
    }
    // SAFETY: the engine copies the text, which its buffer has room for, and there is a picture.
    unsafe { game::engine()(TAKE, path.as_ptr()) };
    Ok(())
}

fn has_picture() -> bool {
    if !game::is_hooked() {
        return false;
    }
    // SAFETY: static data.
    let [width, height] = unsafe { game::read::<[i32; 2]>(SIZE) };
    width > 0 && height > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_full_when_no_number_is_free() {
        let folder =
            std::env::temp_dir().join(format!("krp-script-hook-full-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("screen000.jpg"), "").unwrap();
        assert!(!is_full(&folder, 2));
        fs::write(folder.join("screen001.tga"), "").unwrap();
        assert!(is_full(&folder, 2));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn without_the_game_there_is_no_picture() {
        assert!(take(Path::new("nowhere")).is_err());
        assert!(!Path::new("nowhere").exists());
    }
}
