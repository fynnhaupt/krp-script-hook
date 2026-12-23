//! The game uses Windows' ANSI functions, so its texts are in the code page of the system.

use std::ffi::CString;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar, WideCharToMultiByte};
use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

pub fn decode(bytes: &[u8]) -> String {
    let mut wide = vec![0; bytes.len()];
    // SAFETY: both buffers have the sizes given; a text never gets longer in UTF-16.
    let count = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    String::from_utf16_lossy(&wide[..count.max(0) as usize])
}

/// The text of a field, which ends at a zero.
pub fn text(field: &[u8]) -> String {
    let end = field.iter().position(|byte| *byte == 0);
    decode(&field[..end.unwrap_or(field.len())])
}

/// A text for the game. What its code page doesn't have becomes a question mark.
pub fn encode(text: &str) -> CString {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut bytes = vec![0_u8; wide.len() * 4];
    // SAFETY: both buffers have the sizes given.
    let count = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            wide.len() as i32,
            bytes.as_mut_ptr(),
            bytes.len() as i32,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    bytes.truncate(count.max(0) as usize);
    bytes.retain(|byte| *byte != 0);
    CString::new(bytes).unwrap_or_default()
}

/// A line of text for the game that must fit into this many bytes, without the zero at its end.
pub fn line(text: &str, most: usize) -> Result<CString, String> {
    if text.chars().any(char::is_control) {
        return Err("a line can't have line breaks".into());
    }
    let line = encode(text);
    if line.as_bytes().len() > most {
        return Err(format!("{text:?} takes more than {most} bytes"));
    }
    Ok(line)
}

/// As much of a text from its start as fits into this many bytes for the game.
pub fn cut(text: &str, most: usize) -> String {
    let mut size = 0;
    text.chars()
        .take_while(|character| {
            size += encode(character.encode_utf8(&mut [0; 4])).as_bytes().len();
            size <= most
        })
        .collect()
}

/// A path for the game, which finds only files whose names its code page has. Windows may know
/// another one by a short name.
pub fn path(path: &Path) -> Option<CString> {
    let exact = |path: &str| Some(encode(path)).filter(|name| decode(name.as_bytes()) == path);
    let name = path.to_string_lossy();
    exact(&name).or_else(|| exact(&short(path)?))
}

/// A path that has only ASCII, if need be by the short name that Windows may know for it.
pub fn plain_path(path: &Path) -> Option<String> {
    let name = path.to_string_lossy().into_owned();
    if name.is_ascii() {
        return Some(name);
    }
    short(path).filter(|name| name.is_ascii())
}

/// The path with short names, as far as Windows has them. None if there is no such file.
fn short(path: &Path) -> Option<String> {
    let long: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut short = vec![0_u16; 1024];
    // SAFETY: the name ends with a zero, and the buffer has the size given.
    let size = unsafe {
        GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), short.len() as u32) as usize
    };
    let name = String::from_utf16_lossy(short.get(..size)?);
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_plain_text() {
        assert_eq!(decode(br"C:\Users\Driver"), r"C:\Users\Driver");
        assert_eq!(decode(b""), "");
    }

    #[test]
    fn a_path_the_game_cannot_name_is_none() {
        let name = |text: &str| path(Path::new(text));
        assert!(name(r"C:\Users\Driver\horn.wav").is_some());
        assert!(name("C:\\nowhere\\\u{4e00}.wav").is_none());
    }

    #[test]
    fn a_plain_path_never_has_an_umlaut() {
        assert_eq!(plain_path(Path::new(r"C:\a b")).as_deref(), Some(r"C:\a b"));
        assert_eq!(plain_path(Path::new("C:\\nowhere\\\u{e4}")), None);
        let file = std::env::temp_dir().join(format!("krp-\u{e4}-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        // None on a drive without short names
        if let Some(plain) = plain_path(&file) {
            assert!(plain.is_ascii() && Path::new(&plain).exists(), "{plain}");
        }
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_line_must_fit() {
        assert_eq!(line(&"x".repeat(99), 99).unwrap().as_bytes().len(), 99);
        assert!(line(&"x".repeat(100), 99).is_err());
        assert!(line("two\nlines", 99).is_err());
    }

    #[test]
    fn a_text_is_cut_to_what_fits() {
        assert_eq!(cut("Kart 7", 6), "Kart 7");
        assert_eq!(cut("Kart 7", 4), "Kart");
        // Becomes a question mark or some bytes, depending on the PC
        let long = cut(&"\u{4e00}".repeat(100), 99);
        assert!((24..=99).contains(&long.chars().count()));
        assert!(line(&long, 99).is_ok());
    }

    #[test]
    fn there_and_back() {
        assert_eq!(decode(encode("Kart 7").as_bytes()), "Kart 7");
        assert_eq!(encode("a\0b").as_bytes(), b"ab");
        assert_eq!(text(b"ab\0cd"), "ab");
    }
}
