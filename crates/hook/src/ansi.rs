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

/// A path for the game, which finds only files whose names its code page has. Windows may know
/// another one by a short name.
pub fn path(path: &Path) -> Option<CString> {
    let exact = |path: &str| Some(encode(path)).filter(|name| decode(name.as_bytes()) == path);
    let name = path.to_string_lossy();
    exact(&name).or_else(|| {
        let long: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut short = vec![0_u16; 1024];
        // SAFETY: the name ends with a zero, and the buffer has the size given.
        let size = unsafe {
            GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), short.len() as u32) as usize
        };
        exact(&String::from_utf16_lossy(short.get(..size)?)).filter(|_| size > 0)
    })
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
    fn there_and_back() {
        assert_eq!(decode(encode("Kart 7").as_bytes()), "Kart 7");
        assert_eq!(encode("a\0b").as_bytes(), b"ab");
        assert_eq!(text(b"ab\0cd"), "ab");
    }
}
