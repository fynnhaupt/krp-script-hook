//! Reading, writing and calling into the game at addresses given as text.

use std::ffi::c_void;
use std::fmt::Write;

unsafe extern "system" {
    fn GetCurrentProcess() -> isize;
    fn ReadProcessMemory(
        process: isize,
        address: usize,
        buffer: *mut c_void,
        size: usize,
        read: *mut usize,
    ) -> i32;
    fn WriteProcessMemory(
        process: isize,
        address: usize,
        buffer: *const c_void,
        size: usize,
        written: *mut usize,
    ) -> i32;
}

/// Reads memory, or fails where a plain read would crash the game.
pub fn read(address: usize, size: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0; size];
    let mut done = 0;
    // SAFETY: the buffer holds `size` bytes; the system checks the address.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address,
            bytes.as_mut_ptr().cast(),
            size,
            &mut done,
        )
    };
    (ok != 0 && done == size).then_some(bytes)
}

/// Writes memory; `false` if the address is not writable.
///
/// # Safety
/// The game must cope with the new value.
pub unsafe fn write(address: usize, bytes: &[u8]) -> bool {
    let mut done = 0;
    // SAFETY: the buffer is a slice; the system checks the address.
    let ok = unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            address,
            bytes.as_ptr().cast(),
            bytes.len(),
            &mut done,
        )
    };
    ok != 0 && done == bytes.len()
}

fn read_u64(address: usize) -> Option<u64> {
    Some(u64::from_le_bytes(read(address, 8)?.try_into().ok()?))
}

/// The text at an address, if there is some.
pub fn text(address: usize) -> Option<String> {
    let bytes = read(address, 64).or_else(|| read(address, 8))?;
    let end = bytes.iter().position(|byte| *byte == 0)?;
    let text = std::str::from_utf8(&bytes[..end]).ok()?;
    (end >= 2 && text.bytes().all(|byte| (0x20..0x7F).contains(&byte))).then(|| text.to_owned())
}

pub fn number(text: &str) -> Option<i64> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text),
    };
    let value = match digits.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None if digits.bytes().all(|byte| byte.is_ascii_digit()) => digits.parse().ok()?,
        None => return None,
    };
    Some(sign * value)
}

/// Where the names and numbers of an address expression start from.
pub struct Origins {
    /// The image base, added to a number that starts an expression.
    pub base: usize,
    /// The local kart's vehicle object (`kart`).
    pub kart: Option<usize>,
    /// The local kart's slot (`slot`).
    pub slot: Option<usize>,
    /// The first of the kart slots (`slot1` to `slot50`).
    pub slots: usize,
    /// Memory of the probe's own to build structs in (`scratch`).
    pub scratch: usize,
}

/// Numbers from here on are addresses already, not RVAs.
const ABSOLUTE: i64 = 0x1000_0000;

pub const SLOT_SIZE: usize = 0x9ED8;

fn numbered_slot(name: &str, slots: usize) -> Option<usize> {
    let number: usize = name.strip_prefix("slot")?.parse().ok()?;
    (1..=50)
        .contains(&number)
        .then(|| slots + SLOT_SIZE * (number - 1))
}

/// Works out an address: an RVA, `kart`, `slot`, `slot1`, `scratch` or a pointer to follow in `[…]`, then offsets.
/// Examples: `0x60BDB8`, `kart+0x24CC0`, `[[0x95A090]+0x8]+0x10`.
pub fn address(expression: &str, origins: &Origins) -> Option<usize> {
    let (start, mut rest) = if let Some(inner) = expression.strip_prefix('[') {
        let mut depth = 1;
        let end = inner.find(|c| {
            depth += match c {
                '[' => 1,
                ']' => -1,
                _ => 0,
            };
            depth == 0
        })?;
        let pointer = read_u64(address(&inner[..end], origins)?)?;
        (pointer as usize, &inner[end + 1..])
    } else {
        let end = expression.find(['+', '-']).unwrap_or(expression.len());
        let start = match &expression[..end] {
            "kart" => origins.kart?,
            "slot" => origins.slot?,
            "scratch" => origins.scratch,
            name if name.starts_with("slot") => numbered_slot(name, origins.slots)?,
            digits => match number(digits)? {
                value if value >= ABSOLUTE => value as usize,
                value => origins.base.checked_add_signed(value as isize)?,
            },
        };
        (start, &expression[end..])
    };
    let mut address = start;
    while !rest.is_empty() {
        let end = rest[1..].find(['+', '-']).map_or(rest.len(), |end| end + 1);
        let offset = number(&rest[1..end])?;
        address = match rest.as_bytes()[0] {
            b'+' => address.checked_add_signed(offset as isize)?,
            b'-' => address.checked_add_signed(-offset as isize)?,
            _ => return None,
        };
        rest = &rest[end..];
    }
    Some(address)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Type {
    I8,
    I16,
    I32,
    I64,
    U32,
    U64,
    F32,
    F64,
    Text,
}

impl Type {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "i8" => Self::I8,
            "i16" => Self::I16,
            "i32" => Self::I32,
            "i64" => Self::I64,
            "u32" => Self::U32,
            "u64" => Self::U64,
            "f32" => Self::F32,
            "f64" => Self::F64,
            "text" => Self::Text,
            _ => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            Self::I8 | Self::Text => 1,
            Self::I16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::I64 | Self::U64 | Self::F64 => 8,
        }
    }

    pub fn encode(self, value: &str) -> Option<Vec<u8>> {
        Some(match self {
            Self::I8 => (number(value)? as i8).to_le_bytes().to_vec(),
            Self::I16 => (number(value)? as i16).to_le_bytes().to_vec(),
            Self::I32 | Self::U32 => (number(value)? as i32).to_le_bytes().to_vec(),
            Self::I64 | Self::U64 => number(value)?.to_le_bytes().to_vec(),
            Self::F32 => value.parse::<f32>().ok()?.to_le_bytes().to_vec(),
            Self::F64 => value.parse::<f64>().ok()?.to_le_bytes().to_vec(),
            Self::Text => [value.as_bytes(), &[0]].concat(),
        })
    }

    fn decode(self, bytes: &[u8]) -> String {
        macro_rules! values {
            ($type:ty) => {
                bytes
                    .as_chunks::<{ size_of::<$type>() }>()
                    .0
                    .iter()
                    .map(|chunk| <$type>::from_le_bytes(*chunk).to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
        }
        match self {
            Self::I8 => values!(i8),
            Self::I16 => values!(i16),
            Self::I32 => values!(i32),
            Self::I64 => values!(i64),
            Self::U32 => values!(u32),
            Self::U64 => values!(u64),
            Self::F32 => values!(f32),
            Self::F64 => values!(f64),
            Self::Text => {
                let end = bytes.iter().position(|byte| *byte == 0);
                String::from_utf8_lossy(&bytes[..end.unwrap_or(bytes.len())]).into_owned()
            }
        }
    }

    /// Reads `count` values (for text: bytes) as text.
    pub fn peek(self, address: usize, count: usize) -> Option<String> {
        Some(self.decode(&read(address, self.size().checked_mul(count)?)?))
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origins() -> Origins {
        Origins {
            base: 0x1_4000_0000,
            kart: Some(0x5000),
            slot: None,
            slots: 0x1000,
            scratch: 0x2000,
        }
    }

    #[test]
    fn a_number_is_an_rva_unless_it_is_an_address_already() {
        assert_eq!(address("0x10", &origins()), Some(0x1_4000_0010));
        assert_eq!(address("0x140000010", &origins()), Some(0x1_4000_0010));
    }

    #[test]
    fn offsets_add_up() {
        assert_eq!(address("kart+0x20-4+2", &origins()), Some(0x501E));
        assert_eq!(address("slot2+4", &origins()), Some(0x1000 + 0x9ED8 + 4));
    }

    #[test]
    fn pointers_are_followed() {
        let target = [7_u64, 8];
        let pointer = &raw const target as usize;
        let expression = format!("[{:#x}]+8", &raw const pointer as usize);
        let found = address(&expression, &origins()).unwrap();
        assert_eq!(Type::I64.peek(found, 1).as_deref(), Some("8"));
    }

    #[test]
    fn what_cannot_be_read_is_refused() {
        assert_eq!(read(8, 4), None);
        for expression in [
            "", "slot", "slot0", "slot51", "bike", "[0x10", "0x10+", "0x10+z",
        ] {
            assert_eq!(address(expression, &origins()), None, "{expression:?}");
        }
    }

    #[test]
    fn values_are_written_as_they_are_read() {
        let bytes = [
            Type::F32.encode("1.5").unwrap(),
            Type::F32.encode("-2").unwrap(),
        ]
        .concat();
        assert_eq!(Type::F32.decode(&bytes), "1.5 -2");
        assert_eq!(Type::Text.decode(&Type::Text.encode("ab").unwrap()), "ab");
    }
}
