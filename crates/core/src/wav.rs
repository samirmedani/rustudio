//! Files of the soundboard: 48 kHz, two channels, 16 bits. The window writes them, the agent reads
//! them.

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const RATE: u32 = 48_000;
/// Longest sound accepted.
pub const MAX_SECONDS: usize = 5 * 60;
const FRAME: usize = 4;

fn header(bytes: u32) -> [u8; 44] {
    let mut h = [0; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&2u16.to_le_bytes());
    h[24..28].copy_from_slice(&RATE.to_le_bytes());
    h[28..32].copy_from_slice(&(RATE * FRAME as u32).to_le_bytes());
    h[32..34].copy_from_slice(&(FRAME as u16).to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&bytes.to_le_bytes());
    h
}

pub fn write(path: &Path, sound: &[[f32; 2]]) -> io::Result<()> {
    let sound = &sound[..sound.len().min(MAX_SECONDS * RATE as usize)];
    let mut file = BufWriter::new(File::create(path)?);
    file.write_all(&header((sound.len() * FRAME) as u32))?;
    for x in sound.as_flattened() {
        file.write_all(&((x * 32_767.).round() as i16).to_le_bytes())?;
    }
    file.flush()
}

/// Opens a file made by [`write`], and returns the size of its sound. Anything else is refused.
fn open(path: &Path) -> io::Result<(File, usize)> {
    let mut file = File::open(path)?;
    let mut start = [0; 44];
    file.read_exact(&mut start)?;
    let bytes = u32::from_le_bytes([start[40], start[41], start[42], start[43]]);
    if start != header(bytes) || bytes as usize > MAX_SECONDS * RATE as usize * FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((file, bytes as usize))
}

/// Highest level of each part of a sound, from 0 to 1, to draw it. Of a long part, only the start is
/// read.
pub fn outline(path: &Path, parts: usize) -> io::Result<Vec<f32>> {
    const MOST: usize = RATE as usize / 10;
    let (mut file, bytes) = open(path)?;
    let mut buffer = vec![0; MOST * FRAME];
    let place = |i: usize| bytes / FRAME * i / parts;
    (0..parts)
        .map(|i| {
            file.seek(SeekFrom::Start((44 + place(i) * FRAME) as u64))?;
            let part = &mut buffer[..(place(i + 1) - place(i)).min(MOST) * FRAME];
            file.read_exact(part)?;
            let samples = part.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)));
            Ok(samples.fold(0f32, |top, x| top.max(x.abs())) / 32_768.)
        })
        .collect()
}

pub fn read(path: &Path) -> io::Result<Vec<[i16; 2]>> {
    let (file, bytes) = open(path)?;
    let mut data = Vec::with_capacity(bytes);
    file.take(bytes as u64).read_to_end(&mut data)?;
    let sample = |b: &[u8]| i16::from_le_bytes([b[0], b[1]]);
    Ok(data.as_chunks::<FRAME>().0.iter().map(|f| [sample(&f[..2]), sample(&f[2..])]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_survives_the_trip_and_other_files_are_refused() {
        let path = std::env::temp_dir().join(format!("rustudio-wav-{}.wav", std::process::id()));
        write(&path, &[[0., 1.], [-1., 0.5], [2., -9.]]).unwrap();
        assert_eq!(read(&path).unwrap(), [[0, 32_767], [-32_767, 16_384], [32_767, -32_768]]);
        let steps: Vec<[f32; 2]> = (0..96_000).map(|i| [0., if i < 48_000 { 0.25 } else { -0.5 }]).collect();
        write(&path, &steps).unwrap();
        let drawn = outline(&path, 8).unwrap();
        assert!(drawn[..4].iter().all(|x| (x - 0.25).abs() < 1e-3), "{drawn:?}");
        assert!(drawn[4..].iter().all(|x| (x - 0.5).abs() < 1e-3), "{drawn:?}");
        write(&path, &[[0.5; 2]; 3]).unwrap();
        assert_eq!(outline(&path, 6).unwrap().len(), 6, "shorter than the drawing");
        std::fs::write(&path, [b'x'; 60]).unwrap();
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        std::fs::write(&path, b"short").unwrap();
        assert!(read(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
