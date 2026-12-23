//! Настройки и то, что программа узнала о батарее. Всё лежит в одном ini рядом с exe,
//! а если туда нельзя писать (например, Program Files), то в %LOCALAPPDATA%.

use crate::forecast::{Band, Curve, Forecast};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecondLine {
    Matches,
    Time,
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub second_line: SecondLine,
    pub match_minutes: u32,
    pub signal: bool,
    pub hide_when_away: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { second_line: SecondLine::Matches, match_minutes: 40, signal: true, hide_when_away: false }
    }
}

pub const MATCH_RANGE: std::ops::RangeInclusive<u32> = 10..=90;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub percent: u8,
    /// Секунды с 1970 года.
    pub at: f64,
}

#[derive(Clone, Default, Debug)]
pub struct Store {
    pub settings: Settings,
    pub curves: [Curve; 2],
    pub last_seen: Option<Seen>,
    pub case: Option<u8>,
}

impl Store {
    pub fn load() -> Self {
        std::fs::read_to_string(path()).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self) {
        // Через временный файл: если комп выключится на середине записи, старый останется целым.
        let (path, temp) = (path(), path().with_extension("tmp"));
        if std::fs::write(&temp, self.serialize()).is_ok() {
            let _ = std::fs::rename(temp, path);
        }
    }

    pub fn forecast(&self) -> Forecast {
        let mut forecast = Forecast::default();
        forecast.curves = self.curves.clone();
        forecast
    }

    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "second_line" => {
                    s.settings.second_line = match value {
                        "time" => SecondLine::Time,
                        "nothing" => SecondLine::Nothing,
                        _ => SecondLine::Matches,
                    }
                }
                "match_minutes" => {
                    if let Ok(v) = value.parse::<u32>() {
                        s.settings.match_minutes = v.clamp(*MATCH_RANGE.start(), *MATCH_RANGE.end());
                    }
                }
                "signal" => s.settings.signal = value != "0",
                "hide_when_away" => s.settings.hide_when_away = value == "1",
                "left" => s.curves[0] = parse_curve(value),
                "right" => s.curves[1] = parse_curve(value),
                "case" => s.case = value.parse().ok().filter(|v| *v <= 100),
                "last_seen" => {
                    s.last_seen = value.split_once(' ').and_then(|(p, at)| {
                        Some(Seen { percent: p.parse().ok().filter(|v| *v <= 100)?, at: at.parse().ok()? })
                    })
                }
                _ => {}
            }
        }
        s
    }

    fn serialize(&self) -> String {
        let s = &self.settings;
        let line = match s.second_line {
            SecondLine::Matches => "matches",
            SecondLine::Time => "time",
            SecondLine::Nothing => "nothing",
        };
        let mut out = format!(
            "second_line={line}\r\nmatch_minutes={}\r\nsignal={}\r\nhide_when_away={}\r\n",
            s.match_minutes, s.signal as u8, s.hide_when_away as u8,
        );
        if let Some(case) = self.case {
            let _ = write!(out, "case={case}\r\n");
        }
        if let Some(seen) = self.last_seen {
            let _ = write!(out, "last_seen={} {:.0}\r\n", seen.percent, seen.at);
        }
        // Десять участков шкалы снизу вверх: сколько процентов ушло и за сколько часов.
        for (key, curve) in ["left", "right"].iter().zip(&self.curves) {
            let bands: Vec<_> = curve.bands.iter().map(|b| format!("{:.2}/{:.4}", b.drop, b.hours)).collect();
            let _ = write!(out, "{key}={}\r\n", bands.join(" "));
        }
        out
    }
}

fn parse_curve(value: &str) -> Curve {
    let mut curve = Curve::default();
    for (band, part) in curve.bands.iter_mut().zip(value.split(' ')) {
        let Some((drop, hours)) = part.split_once('/') else { continue };
        if let (Ok(drop), Ok(hours)) = (drop.parse::<f32>(), hours.parse::<f32>()) {
            if (0.0..=1000.0).contains(&drop) && (0.0..=100.0).contains(&hours) {
                *band = Band { drop, hours };
            }
        }
    }
    curve
}

fn path() -> &'static PathBuf {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let near = std::env::current_exe().unwrap_or_default().with_file_name("BudsBar.ini");
        let writable = std::fs::OpenOptions::new().append(true).create(true).open(&near).is_ok();
        match std::env::var_os("LOCALAPPDATA") {
            Some(local) if !writable => {
                let dir = PathBuf::from(local).join("BudsBar");
                let _ = std::fs::create_dir_all(&dir);
                dir.join("BudsBar.ini")
            }
            _ => near,
        }
    })
}

const RUN: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Сюда Диспетчер задач пишет, что пользователь выключил автозапуск.
const APPROVED: windows::core::PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE: windows::core::PCWSTR = w!("BudsBar");

fn autostart_command() -> HSTRING {
    HSTRING::from(format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()))
}

pub fn autostart() -> bool {
    unsafe {
        let mut buf = [0u16; 1024];
        let mut size = size_of_val(&buf) as u32;
        let read = RegGetValueW(
            HKEY_CURRENT_USER, RUN, VALUE, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size),
        );
        let len = (size as usize / 2).saturating_sub(1).min(buf.len());
        if read != ERROR_SUCCESS || buf[..len] != autostart_command()[..] {
            return false;
        }
        let mut flags = [0u8; 12];
        let mut size = flags.len() as u32;
        let read = RegGetValueW(
            HKEY_CURRENT_USER, APPROVED, VALUE, RRF_RT_REG_BINARY, None, Some(flags.as_mut_ptr() as _), Some(&mut size),
        );
        read != ERROR_SUCCESS || flags[0] & 1 == 0
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, VALUE);
        if on {
            let command = autostart_command();
            let bytes = (command.len() + 1) * 2;
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER, RUN, VALUE, REG_SZ.0, Some(command.as_ptr() as _), bytes as u32,
            );
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, VALUE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_round_trip() {
        let mut store = Store::default();
        store.settings =
            Settings { second_line: SecondLine::Time, match_minutes: 35, signal: false, hide_when_away: true };
        store.curves[1].bands[3] = Band { drop: 10.0, hours: 0.25 };
        store.case = Some(64);
        store.last_seen = Some(Seen { percent: 42, at: 1_798_000_000.0 });
        let back = Store::parse(&store.serialize());
        assert_eq!(back.settings, store.settings);
        assert_eq!(back.curves, store.curves);
        assert_eq!((back.case, back.last_seen), (store.case, store.last_seen));
    }

    #[test]
    fn garbage_falls_back_to_defaults() {
        let s = Store::parse("match_minutes=9999\nsecond_line=???\nleft=a/b 1/ -5/2\ncase=300\nlast_seen=7\n\u{0}=");
        assert_eq!(s.settings.match_minutes, 90);
        assert_eq!(s.settings.second_line, SecondLine::Matches);
        assert_eq!(s.curves[0], Curve::default());
        assert_eq!((s.case, s.last_seen), (None, None));
    }
}
