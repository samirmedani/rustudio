//! Reads the audio files Windows knows: MP3, AAC, WAV, FLAC, WMA, the sound of a video…

use rustudio_dsp::resample::Resampler;
use std::path::Path;
use windows::Win32::Media::MediaFoundation::*;
use windows::core::{HSTRING, Result};

/// Rate of every sound of Rustudio.
pub const RATE: u32 = 48_000;

/// Media Foundation, as long as the object lives.
struct Foundation;

impl Foundation {
    fn start() -> Result<Self> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE).map(|()| Self) }
    }
}

impl Drop for Foundation {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

/// Two channels from any number of them.
fn stereo(frame: &[f32]) -> [f32; 2] {
    match *frame {
        [] => [0.; 2],
        [x] => [x; 2],
        [l, r] => [l, r],
        // Centre in the middle, surrounds on their side, no low-frequency channel.
        ref all => {
            let mut out = [all[0], all[1]];
            let rest = match all.len() {
                4 => &all[2..],
                n => {
                    out.iter_mut().for_each(|x| *x += 0.707 * all[2]);
                    if n > 4 { &all[4..] } else { &[] }
                }
            };
            for (i, x) in rest.iter().enumerate() {
                out[i % 2] += 0.707 * x;
            }
            out.map(|x| x * 0.707)
        }
    }
}

/// Reads at most `limit` frames of a file, in stereo at 48 kHz.
pub fn decode(path: &Path, limit: usize) -> Result<Vec<[f32; 2]>> {
    const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    unsafe {
        let _foundation = Foundation::start()?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None)?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(AUDIO, true)?;
        let wanted = MFCreateMediaType()?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        reader.SetCurrentMediaType(AUDIO, None, &wanted)?;
        let format = || -> Result<(u32, usize)> {
            let kind = reader.GetCurrentMediaType(AUDIO)?;
            let rate = kind.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
            Ok((rate, kind.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?.max(1) as usize))
        };
        let converter = |rate: u32| (rate != RATE).then(|| [(); 2].map(|()| Resampler::new(rate, RATE)));
        let (rate, mut channels) = format()?;
        let mut convert = converter(rate);
        let mut out: Vec<[f32; 2]> = Vec::new();
        while out.len() < limit {
            let (mut flags, mut sample) = (0, None);
            reader.ReadSample(AUDIO, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                let (rate, n) = format()?;
                (convert, channels) = (converter(rate), n);
            }
            if let Some(sample) = sample {
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut data, mut size) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut data, None, Some(&mut size))?;
                let sound = std::slice::from_raw_parts(data.cast::<f32>(), size as usize / 4);
                for frame in sound.chunks_exact(channels) {
                    let [l, r] = stereo(frame).map(|x| if x.is_finite() { x } else { 0. });
                    match &mut convert {
                        None => out.push([l, r]),
                        Some([left, right]) => {
                            // Both channels give as many samples, at the same moments.
                            let at = out.len();
                            left.push(l, |x| out.push([x, 0.]));
                            let mut i = at;
                            right.push(r, |x| {
                                out[i][1] = x;
                                i += 1;
                            });
                        }
                    }
                }
                buffer.Unlock()?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        out.truncate(limit);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::com::Com;

    /// WAV file in 16 bits.
    fn wav(rate: u32, channels: u16, samples: impl Iterator<Item = i16>) -> Vec<u8> {
        let data: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
        let mut out = b"RIFF".to_vec();
        out.extend((36 + data.len() as u32).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0");
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend((rate * u32::from(channels) * 2).to_le_bytes());
        out.extend((channels * 2).to_le_bytes());
        out.extend(b"\x10\0data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    #[test]
    fn a_file_becomes_stereo_at_48_khz() {
        let _com = Com::new();
        let dir = std::env::temp_dir().join(format!("rustudio-decode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (rate, channels) in [(48_000, 2), (44_100, 1), (22_050, 2)] {
            let path = dir.join(format!("{rate}.wav"));
            let tone = |i: u32| {
                let t = (i / u32::from(channels)) as f32 / rate as f32;
                // Only on the left when there are two channels.
                let on = channels == 1 || i.is_multiple_of(2);
                if on { ((std::f32::consts::TAU * 500. * t).sin() * 16_384.) as i16 } else { 0 }
            };
            std::fs::write(&path, wav(rate, channels, (0..rate * u32::from(channels)).map(tone))).unwrap();
            let sound = decode(&path, usize::MAX).unwrap();
            assert!(sound.len().abs_diff(48_000) < 50, "{rate}: {}", sound.len());
            let peak = |c: usize| sound[1_000..].iter().fold(0f32, |m, f| m.max(f[c].abs()));
            assert!((peak(0) - 0.5).abs() < 0.01, "{rate}: {}", peak(0));
            assert!(if channels == 1 { peak(1) == peak(0) } else { peak(1) < 0.001 });
            assert_eq!(decode(&path, 1_000).unwrap().len(), 1_000);
        }
        std::fs::write(dir.join("text.mp3"), "not a sound").unwrap();
        assert!(decode(&dir.join("text.mp3"), 100).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn surround_sound_fits_in_two_channels() {
        assert_eq!(stereo(&[0.5]), [0.5; 2]);
        let centre = stereo(&[0., 0., 1., 0., 0., 0.]);
        assert!(centre[0] == centre[1] && centre[0] > 0.4);
        assert_eq!(stereo(&[0., 0., 0., 1., 0., 0.]), [0.; 2], "low-frequency channel");
        assert!(stereo(&[0., 0., 0., 0., 1., 0.])[0] > 0. && stereo(&[0., 0., 0., 1.])[1] > 0.);
    }
}
