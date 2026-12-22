//! The game uses Windows' ANSI functions, so its texts are in the code page of the system.

use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};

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

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn keeps_plain_text() {
        assert_eq!(decode(br"C:\Users\Driver"), r"C:\Users\Driver");
        assert_eq!(decode(b""), "");
    }
}
