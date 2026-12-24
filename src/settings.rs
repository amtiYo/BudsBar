//! Настройки и то, что программа узнала о батареях. Всё лежит в `%APPDATA%\BudsBar\BudsBar.ini`,
//! рядом с exe ничего не появляется.

use crate::forecast::{Band, Curve, Curves, DEFAULT_HOURS};
use crate::models::{Channel, Form, Model};
use crate::shell;
use std::fmt::Write;
use std::path::{Path, PathBuf};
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

/// Что программа помнит про одни наушники.
#[derive(Clone, Debug, PartialEq)]
pub struct Memory {
    /// 0 у записи из старой версии, которая знала только одни наушники.
    address: u64,
    pub form: Form,
    /// Паспортное время модели: без него выученный расход не прочитать.
    pub hours: f32,
    pub curves: Curves,
    pub last_seen: Option<Seen>,
    pub case: Option<u8>,
}

impl Memory {
    fn new(address: u64, form: Form) -> Self {
        Self { address, form, hours: DEFAULT_HOURS, curves: Curves::default(), last_seen: None, case: None }
    }
}

/// Папка программы. Больше она нигде ничего не хранит.
pub fn home() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("BudsBar")
}

#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
    pub settings: Settings,
    devices: Vec<Memory>,
}

impl Store {
    /// Настройки пользователя. Файл старой версии, который лежал рядом с exe, переезжает сам.
    pub fn open() -> Self {
        let near = std::env::current_exe().unwrap_or_default().with_file_name("BudsBar.ini");
        Self::moved(&near, home().join("BudsBar.ini"))
    }

    fn moved(old: &Path, new: PathBuf) -> Self {
        if new.exists() || !old.exists() {
            return Self::at(new);
        }
        let store = Self { path: new, ..Self::at(old.to_path_buf()) };
        // Удаляем старый, только когда новый точно на диске.
        if store.save() {
            let _ = std::fs::remove_file(old);
        }
        store
    }

    pub fn at(path: PathBuf) -> Self {
        let (settings, devices) = parse(&std::fs::read_to_string(&path).unwrap_or_default());
        Self { path, settings, devices }
    }

    pub fn save(&self) -> bool {
        if let Some(folder) = self.path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        // Через временный файл: если комп выключится на середине записи, старый останется целым.
        let temp = self.path.with_extension("tmp");
        std::fs::write(&temp, self.serialize()).and_then(|()| std::fs::rename(temp, &self.path)).is_ok()
    }

    /// Память об этих наушниках. Для новых заводится пустая.
    pub fn device(&mut self, address: u64, model: &Model) -> &mut Memory {
        let samsung = matches!(model.channel, Channel::Samsung { .. });
        let known = self.devices.iter().position(|d| d.address == address);
        let index = known.or_else(|| self.devices.iter().position(|d| d.address == 0).filter(|_| samsung));
        let index = index.unwrap_or_else(|| {
            self.devices.push(Memory::new(address, model.form));
            self.devices.len() - 1
        });
        let device = &mut self.devices[index];
        (device.address, device.form, device.hours) = (address, model.form, model.hours);
        device
    }

    /// Наушники, которые были на связи последними.
    pub fn latest(&self) -> Option<&Memory> {
        let at = |d: &Memory| d.last_seen.map_or(0.0, |s| s.at);
        self.devices.iter().max_by(|a, b| at(a).total_cmp(&at(b)))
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
        for d in &self.devices {
            let form = match d.form {
                Form::Bean => "bean",
                Form::Stem => "stem",
                Form::OverEar => "over-ear",
            };
            let _ = write!(out, "\r\n[{:012x}]\r\nform={form}\r\nhours={}\r\n", d.address, d.hours);
            if let Some(case) = d.case {
                let _ = write!(out, "case={case}\r\n");
            }
            if let Some(seen) = d.last_seen {
                let _ = write!(out, "last_seen={} {:.0}\r\n", seen.percent, seen.at);
            }
            // Десять участков шкалы снизу вверх: сколько процентов ушло и за сколько часов.
            for (key, curve) in CURVES.iter().zip(&d.curves).filter(|(_, c)| **c != Curve::default()) {
                let bands: Vec<_> = curve.bands.iter().map(|b| format!("{:.2}/{:.4}", b.drop, b.hours)).collect();
                let _ = write!(out, "{key}={}\r\n", bands.join(" "));
            }
        }
        out
    }
}

const CURVES: [&str; 3] = ["left", "right", "whole"];

fn parse(text: &str) -> (Settings, Vec<Memory>) {
    let mut s = Settings::default();
    let mut devices: Vec<Memory> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(address) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            // Испорченный адрес не должен отдать свои данные соседу.
            let address = u64::from_str_radix(address, 16).unwrap_or(u64::MAX);
            devices.push(Memory::new(address, Form::Bean));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "second_line" => {
                s.second_line = match value {
                    "time" => SecondLine::Time,
                    "nothing" => SecondLine::Nothing,
                    _ => SecondLine::Matches,
                }
            }
            "match_minutes" => {
                if let Ok(v) = value.parse::<u32>() {
                    s.match_minutes = v.clamp(*MATCH_RANGE.start(), *MATCH_RANGE.end());
                }
            }
            "signal" => s.signal = value != "0",
            "hide_when_away" => s.hide_when_away = value == "1",
            _ => {
                if devices.is_empty() {
                    devices.push(Memory::new(0, Form::Bean));
                }
                let Some(device) = devices.last_mut() else { continue };
                match key {
                    "form" => {
                        device.form = match value {
                            "stem" => Form::Stem,
                            "over-ear" => Form::OverEar,
                            _ => Form::Bean,
                        }
                    }
                    "hours" => {
                        device.hours = value.parse().ok().filter(|h| (1.0..=200.0).contains(h)).unwrap_or(DEFAULT_HOURS)
                    }
                    "case" => device.case = value.parse().ok().filter(|v| *v <= 100),
                    "last_seen" => {
                        device.last_seen = value.split_once(' ').and_then(|(p, at)| {
                            Some(Seen { percent: p.parse().ok().filter(|v| *v <= 100)?, at: at.parse().ok()? })
                        })
                    }
                    _ => {
                        if let Some(side) = CURVES.iter().position(|c| *c == key) {
                            device.curves[side] = parse_curve(value);
                        }
                    }
                }
            }
        }
    }
    devices.retain(|d| d.address != u64::MAX);
    (s, devices)
}

pub fn parse_curve(value: &str) -> Curve {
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

const RUN: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Сюда Диспетчер задач пишет, что пользователь выключил автозапуск.
const APPROVED: windows::core::PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE: windows::core::PCWSTR = w!("BudsBar");

fn autostart_command() -> HSTRING {
    HSTRING::from(format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()))
}

/// Команда, записанная в автозапуск под нашим именем.
fn autostart_entry() -> Option<String> {
    shell::registry_text(HKEY_CURRENT_USER, RUN, VALUE)
}

pub fn autostart() -> bool {
    if autostart_entry().is_none_or(|entry| entry != autostart_command().to_string_lossy()) {
        return false;
    }
    let mut flags = [0u8; 12];
    let mut size = flags.len() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER, APPROVED, VALUE, RRF_RT_REG_BINARY, None, Some(flags.as_mut_ptr() as _), Some(&mut size),
        )
    };
    read != ERROR_SUCCESS || flags[0] & 1 == 0
}

/// Программу перенесли в другую папку, а автозапуск остался на старую: исправляем адрес.
pub fn repair_autostart() {
    if let Some(entry) = autostart_entry() {
        if !Path::new(entry.trim_matches('"')).exists() {
            set_autostart(true);
        }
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
    use crate::models::recognize;

    fn galaxy() -> Model {
        recognize("Galaxy Buds2 Pro", 0, None).unwrap()
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("budsbar-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn survives_round_trip() {
        let mut store = Store::at(PathBuf::new());
        store.settings =
            Settings { second_line: SecondLine::Time, match_minutes: 35, signal: false, hide_when_away: true };
        let sony = recognize("WH-1000XM5", 0, None).unwrap();
        store.device(0xA1, &galaxy()).curves[1].bands[3] = Band { drop: 10.0, hours: 0.25 };
        store.device(0xA1, &galaxy()).case = Some(64);
        store.device(0xB2, &sony).last_seen = Some(Seen { percent: 42, at: 1_798_000_000.0 });
        store.device(0xB2, &sony).curves[2].bands[0] = Band { drop: 3.0, hours: 1.5 };
        let (settings, devices) = parse(&store.serialize());
        assert_eq!(settings, store.settings);
        assert_eq!(devices, store.devices);
        assert_eq!((store.latest().unwrap().form, devices[1].hours), (Form::OverEar, sony.hours));
    }

    #[test]
    fn garbage_falls_back_to_defaults() {
        let text = "match_minutes=9999\nsecond_line=???\nleft=a/b 1/ -5/2\ncase=300\nlast_seen=7\n[xyz]\ncase=5\n\u{0}=";
        let (settings, devices) = parse(text);
        assert_eq!((settings.match_minutes, settings.second_line), (90, SecondLine::Matches));
        assert_eq!(devices, [Memory::new(0, Form::Bean)]);
    }

    /// Файл первой версии лежал рядом с exe и знал только одни наушники.
    #[test]
    fn old_file_moves_and_keeps_what_was_learned() {
        let folder = folder("move");
        let (old, new) = (folder.join("old.ini"), folder.join("home").join("BudsBar.ini"));
        std::fs::write(&old, "second_line=time\r\nhide_when_away=1\r\ncase=98\r\nlast_seen=82 1798028585\r\nleft=0/0 9.00/0.8056\r\n").unwrap();
        let mut store = Store::moved(&old, new.clone());
        assert!(new.exists() && !old.exists());
        assert_eq!((store.settings.second_line, store.settings.hide_when_away), (SecondLine::Time, true));
        // Чужие наушники старую память не забирают, а первые Samsung забирают.
        let airpods = recognize("AirPods", 0, None).unwrap();
        assert_eq!(store.device(0xC3, &airpods).case, None);
        let device = store.device(0xA1, &galaxy()).clone();
        assert_eq!((device.case, device.curves[0].bands[1].drop), (Some(98), 9.0));
        assert!(store.save());
        assert_eq!(Store::moved(&old, new).device(0xA1, &galaxy()), &device);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
