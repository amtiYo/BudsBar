//! Тихий сигнал из двух нот. Файл не нужен: звук собирается в памяти.

use std::sync::OnceLock;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

const RATE: u32 = 44_100;
/// Bluetooth просыпается не сразу, без тишины в начале первая нота пропадает.
const LEAD_IN: f32 = 0.25;
const VOLUME: f32 = 0.14;
/// Частота и время начала каждой ноты: ми и си, вниз.
const NOTES: [(f32, f32); 2] = [(659.26, 0.0), (493.88, 0.17)];
const LENGTH: f32 = 0.9;

pub fn play() {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = WAV.get_or_init(render);
    // SND_ASYNC читает память во время игры звука, поэтому она живёт до конца программы.
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

fn render() -> Vec<u8> {
    let samples = ((LEAD_IN + LENGTH) * RATE as f32) as u32;
    let bytes = samples * 2;
    let mut wav = Vec::with_capacity(44 + bytes as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes()); // PCM
    wav.extend(1u16.to_le_bytes()); // моно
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
                let envelope = (t / 0.008).min(1.0) * (-t * 7.0).exp();
                let phase = std::f32::consts::TAU * freq * t;
                (phase.sin() + 0.18 * (2.0 * phase).sin()) * envelope
            })
            .sum();
        // Плавный конец, чтобы не щёлкнуло.
        let tail = ((LENGTH - t) / 0.05).clamp(0.0, 1.0);
        wav.extend(((value * tail * VOLUME * i16::MAX as f32) as i16).to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_is_consistent_and_quiet() {
        let wav = super::render();
        let size = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
        assert_eq!(size + 8, wav.len());
        let peak = wav[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap();
        assert!((2_000..9_000).contains(&peak), "{peak}");
    }
}
