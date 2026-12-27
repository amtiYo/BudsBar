//! A short signal: two notes, twice. No file is needed: the sound is built in memory.

use std::sync::Mutex;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
use windows::core::PCWSTR;

const RATE: u32 = 44_100;
/// Bluetooth doesn't wake at once, without silence at the start the first notes get lost.
const LEAD_IN: f32 = 0.6;
/// The amplitude at 100%: a bit more and the notes that overlap would clip. The usual volume is half of that,
/// about 10 dB above the notifications of Windows: it has to get through the sound of a game.
const LOUDEST: f32 = 0.6;
/// Loudness grows as the intensity to the power of 0.3, so as the amplitude to the power of 0.6: ten decibels more
/// sound twice as loud. Stevens, 1955, and the ANSI S3.4 model agree on it: <https://pmc.ncbi.nlm.nih.gov/articles/PMC5736394/>.
const LOUDNESS: f32 = 0.6;
/// Frequency and start time of each note: E and B, going down. The ear is more sensitive up here,
/// and there is less of a game in the way. The second time is for those who missed the first one.
const NOTES: [(f32, f32); 4] = [(1318.51, 0.0), (987.77, 0.17), (1318.51, 0.75), (987.77, 0.92)];
const LENGTH: f32 = 2.2;

/// `volume` is in percent of the loudness: 50 sounds half as loud as 100.
pub fn play(volume: f32) {
    static WAV: Mutex<(f32, Vec<u8>)> = Mutex::new((0.0, Vec::new()));
    let Ok(mut kept) = WAV.lock() else { return };
    // SND_ASYNC reads the memory while the sound plays, so it is kept, and replaced only after the sound is stopped.
    unsafe {
        if kept.0 != volume {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_SYNC);
            *kept = (volume, render(volume));
        }
        let wav = &kept.1;
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

fn amplitude(volume: f32) -> f32 {
    LOUDEST * (volume / 100.0).clamp(0.0, 1.0).powf(1.0 / LOUDNESS)
}

fn render(volume: f32) -> Vec<u8> {
    let amplitude = amplitude(volume);
    let samples = ((LEAD_IN + LENGTH) * RATE as f32) as u32;
    let bytes = samples * 2;
    let mut wav = Vec::with_capacity(44 + bytes as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes()); // PCM
    wav.extend(1u16.to_le_bytes()); // mono
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    for i in 0..samples {
        let t = i as f32 / RATE as f32 - LEAD_IN;
        let value: f32 = NOTES
            .iter()
            .filter(|(_, start)| t >= *start)
            .map(|(freq, start)| {
                let t = t - start;
                let envelope = (t / 0.008).min(1.0) * (-t * 5.0).exp();
                let phase = std::f32::consts::TAU * freq * t;
                (phase.sin() + 0.18 * (2.0 * phase).sin()) * envelope
            })
            .sum();
        // A smooth end, to avoid a click.
        let tail = ((LENGTH - t) / 0.05).clamp(0.0, 1.0);
        wav.extend(((value * tail * amplitude * i16::MAX as f32) as i16).to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::amplitude;
    use crate::settings::{QUIETEST, Settings};

    #[test]
    fn half_the_volume_sounds_half_as_loud() {
        let decibels = |from, to| 20.0 * (amplitude(to) / amplitude(from)).log10();
        for (from, to) in [(100.0, 50.0), (50.0, 25.0), (20.0, 10.0)] {
            assert!((decibels(from, to) + 10.0).abs() < 0.1, "{from} -> {to}: {}", decibels(from, to));
        }
        // The usual volume is the one that was there before the slider.
        assert!((amplitude(Settings::default().volume) - 0.3).abs() < 0.001);
        // Nobody hears a single step, even where the steps are the largest.
        assert!(decibels(QUIETEST, QUIETEST + 0.1) < 0.2);
    }

    #[test]
    fn wav_is_consistent_and_never_clips() {
        let peak = |volume| {
            let wav = super::render(volume);
            let size = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
            assert_eq!(size + 8, wav.len());
            wav[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap()
        };
        let peaks = [QUIETEST, Settings::default().volume, 100.0].map(peak);
        assert!((300..1_000).contains(&peaks[0]), "{peaks:?}");
        assert!((9_000..16_000).contains(&peaks[1]), "{peaks:?}");
        // A cut off top would stand right at the edge.
        assert!((18_000..32_000).contains(&peaks[2]), "{peaks:?}");
    }
}
