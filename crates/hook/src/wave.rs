//! Reads and writes WAV files. The engine only takes 8 and 16 bits, and places only mono sounds.

/// Sound samples, -1 to 1. Those of the channels take turns.
#[derive(Debug, PartialEq)]
pub struct Wave {
    pub rate: u32,
    pub channels: u32,
    pub samples: Vec<f32>,
}

const PCM: u16 = 1;
/// Over 20 minutes in stereo.
const MAXIMUM_SAMPLES: usize = 1 << 27;
const FLOAT: u16 = 3;
/// The real format stands further back.
const EXTENSIBLE: u16 = 0xFFFE;

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The parts of the file with their names.
fn chunks(file: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = 12;
    std::iter::from_fn(move || {
        let name = file.get(at..at + 4)?;
        let size = long(file, at + 4)? as usize;
        // Some programs leave the size of the last one open
        let end = (at + 8).saturating_add(size).min(file.len());
        let content = file.get(at + 8..end)?;
        at = end + size % 2;
        Some((name, content))
    })
}

impl Wave {
    /// Checks samples that come from a script.
    pub fn new(rate: u32, channels: u32, samples: Vec<f32>) -> Result<Self, String> {
        if !(1_000..=192_000).contains(&rate) {
            return Err(format!("{rate} samples per second are not possible"));
        }
        if !matches!(channels, 1 | 2) {
            return Err(format!(
                "a sound has 1 or 2 channels, this one has {channels}"
            ));
        }
        if samples.is_empty() || !samples.len().is_multiple_of(channels as usize) {
            return Err("there are no samples, or not the same number for each channel".into());
        }
        if samples.len() > MAXIMUM_SAMPLES {
            return Err("this sound is too long".into());
        }
        Ok(Self {
            rate,
            channels,
            samples,
        })
    }

    pub fn read(file: &[u8]) -> Result<Self, String> {
        let broken = || "this is not a WAV file, or it is damaged".to_owned();
        if file.get(0..4) != Some(b"RIFF") || file.get(8..12) != Some(b"WAVE") {
            return Err(broken());
        }
        let part = |wanted: &[u8]| {
            chunks(file)
                .find(|(name, _)| *name == wanted)
                .map(|(_, content)| content)
                .ok_or_else(broken)
        };
        let (format, data) = (part(b"fmt ")?, part(b"data")?);
        let field = |at: usize| short(format, at).ok_or_else(broken);
        let kind = match field(0)? {
            EXTENSIBLE => field(24)?,
            kind => kind,
        };
        let bits = field(14)?;
        let samples = match (kind, bits) {
            (PCM, 8) => data
                .iter()
                .map(|byte| (f32::from(*byte) - 128.0) / 128.0)
                .collect(),
            (PCM, 16) => data
                .as_chunks()
                .0
                .iter()
                .map(|bytes| f32::from(i16::from_le_bytes(*bytes)) / 32_768.0)
                .collect(),
            (PCM, 24) => data
                .as_chunks()
                .0
                .iter()
                .map(|[a, b, c]| i32::from_le_bytes([0, *a, *b, *c]) as f32 / 2_147_483_648.0)
                .collect(),
            (PCM, 32) => data
                .as_chunks()
                .0
                .iter()
                .map(|bytes| i32::from_le_bytes(*bytes) as f32 / 2_147_483_648.0)
                .collect(),
            (FLOAT, 32) => data
                .as_chunks()
                .0
                .iter()
                .map(|bytes| f32::from_le_bytes(*bytes))
                .collect(),
            _ => {
                return Err(format!(
                    "the WAV file is compressed or has {bits} bits; save it as PCM with 16 bits"
                ));
            }
        };
        Self::new(
            long(format, 4).ok_or_else(broken)?,
            u32::from(field(2)?),
            samples,
        )
    }

    /// With both sides on one channel.
    pub fn mono(&self) -> Self {
        let channels = self.channels as usize;
        Self {
            rate: self.rate,
            channels: 1,
            samples: self
                .samples
                .chunks_exact(channels)
                .map(|both| both.iter().sum::<f32>() / channels as f32)
                .collect(),
        }
    }

    /// A WAV file with 16 bits.
    pub fn write(&self) -> Vec<u8> {
        let size = 2 * self.samples.len() as u32;
        let block = 2 * self.channels as u16;
        let mut file = Vec::with_capacity(44 + size as usize);
        file.extend(b"RIFF");
        file.extend((36 + size).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16_u32.to_le_bytes());
        file.extend(PCM.to_le_bytes());
        file.extend((self.channels as u16).to_le_bytes());
        file.extend(self.rate.to_le_bytes());
        file.extend((self.rate * u32::from(block)).to_le_bytes());
        file.extend(block.to_le_bytes());
        file.extend(16_u16.to_le_bytes());
        file.extend(b"data");
        file.extend(size.to_le_bytes());
        for sample in &self.samples {
            // What isn't a number becomes 0
            let sample = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
            file.extend(sample.to_le_bytes());
        }
        file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(kind: u16, bits: u16, channels: u16, data: &[u8]) -> Vec<u8> {
        let mut file = b"RIFF\0\0\0\0WAVE".to_vec();
        // A part that nobody asked for, of odd length
        file.extend(b"LIST\x03\0\0\0abc\0");
        file.extend(b"fmt \x10\0\0\0");
        file.extend(kind.to_le_bytes());
        file.extend(channels.to_le_bytes());
        file.extend(44_100_u32.to_le_bytes());
        file.extend([0; 6]);
        file.extend(bits.to_le_bytes());
        file.extend(b"data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        file
    }

    #[test]
    fn all_sizes_of_samples_are_read() {
        let samples = |kind, bits, data: &[u8]| Wave::read(&file(kind, bits, 1, data)).unwrap();
        assert_eq!(samples(PCM, 8, &[0, 128, 192]).samples, [-1.0, 0.0, 0.5]);
        assert_eq!(samples(PCM, 16, &[0, 0x40, 0, 0x80]).samples, [0.5, -1.0]);
        assert_eq!(
            samples(PCM, 24, &[0, 0, 0x40, 0, 0, 0x80]).samples,
            [0.5, -1.0]
        );
        assert_eq!(samples(PCM, 32, &[0, 0, 0, 0xC0]).samples, [-0.5]);
        assert_eq!(samples(FLOAT, 32, &0.25_f32.to_le_bytes()).samples, [0.25]);
    }

    #[test]
    fn a_written_file_reads_the_same() {
        let wave = Wave::new(8_000, 2, vec![0.0, 1.0, -1.0, 0.0]).unwrap();
        let again = Wave::read(&wave.write()).unwrap();
        assert_eq!((again.rate, again.channels), (8_000, 2));
        assert!(
            again
                .samples
                .iter()
                .zip(&wave.samples)
                .all(|(a, b)| (a - b).abs() < 1e-3)
        );
        assert_eq!(wave.mono().samples, [0.5, -0.5]);
    }

    #[test]
    fn a_wrong_file_says_what_is_wrong() {
        let error = |file: &[u8]| Wave::read(file).unwrap_err();
        assert!(error(b"OggS").contains("not a WAV"));
        assert!(error(&file(PCM, 16, 1, &[])).contains("no samples"));
        assert!(error(&file(2, 4, 1, &[0])).contains("compressed"));
        assert!(error(&file(PCM, 8, 6, &[0; 6])).contains("6"));
    }
}
