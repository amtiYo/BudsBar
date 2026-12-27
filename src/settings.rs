//! The settings and what the program has learned about batteries. It is all in `%APPDATA%\BudsBar\BudsBar.ini`,
//! nothing appears next to the exe.

use crate::forecast::{Band, Curve, Curves, DEFAULT_HOURS};
use crate::lang::Lang;
use crate::models::{Channel, Form, Model};
use crate::refill::{Inside, Refill};
use crate::wear::{Mark, Wear};
use std::fmt::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecondLine {
    Matches,
    Time,
    Nothing,
}

/// What the time left can be counted in, besides hours and minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Game,
    Episode,
    Video,
    Podcast,
    Chapter,
    Workout,
    Trip,
}

impl Activity {
    pub const ALL: [Self; 7] =
        [Self::Game, Self::Episode, Self::Video, Self::Podcast, Self::Chapter, Self::Workout, Self::Trip];
    /// How long they last until the user says otherwise.
    const MINUTES: [u32; Self::ALL.len()] = [40, 25, 15, 45, 30, 60, 30];
    /// Names for the file. The length of a game was there first and keeps its old key.
    const NAMES: [&str; Self::ALL.len()] = ["game", "episode", "video", "podcast", "chapter", "workout", "trip"];
    const KEYS: [&str; Self::ALL.len()] = [
        "match_minutes",
        "episode_minutes",
        "video_minutes",
        "podcast_minutes",
        "chapter_minutes",
        "workout_minutes",
        "trip_minutes",
    ];
}

/// Which percentage stands on the widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Percents {
    /// Of the earbud that will run out first.
    One,
    Both,
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Count what is left in hours and minutes. Otherwise in games or another `activity`.
    pub in_time: bool,
    pub activity: Activity,
    /// Minutes that one game, episode and so on lasts, in the order of `Activity`.
    pub lengths: [u32; Activity::ALL.len()],
    /// How many minutes before the end to warn those who count in time.
    pub warn_minutes: u32,
    pub percents: Percents,
    pub second_line: SecondLine,
    /// The widget stands at the far end of the taskbar and not by the clock.
    pub corner: bool,
    /// The number in the row of widgets of different programs, see `barkit::neighbors::Rank`. TwinkleBar begins with 20.
    pub order: u32,
    pub signal: bool,
    /// How loud the signal sounds, in percent of the loudest one and to a tenth: this way the slider moves smoothly.
    pub volume: f32,
    pub hide_when_away: bool,
    pub auto_update: bool,
    /// None follows Windows.
    pub language: Option<Lang>,
}

impl Settings {
    pub fn lang(&self) -> Lang {
        self.language.unwrap_or_else(Lang::system)
    }

    /// What the second line of the widget shows: games only make sense for those who count in them.
    pub fn second(&self) -> SecondLine {
        if self.second_line == SecondLine::Matches && self.in_time { SecondLine::Time } else { self.second_line }
    }

    /// Minutes in one game or whatever is chosen.
    pub fn length(&self) -> u32 {
        self.lengths[self.activity as usize]
    }

    /// With less than this left it is time to charge: one game or the chosen number of minutes.
    pub fn enough_minutes(&self) -> u32 {
        if self.in_time { self.warn_minutes } else { self.length() }
    }

    pub fn change_volume(&mut self, by: f32) {
        self.volume = audible(self.volume + by);
    }

    pub fn change_enough(&mut self, by: i32) {
        let minutes = if self.in_time { &mut self.warn_minutes } else { &mut self.lengths[self.activity as usize] };
        *minutes = in_range(minutes.saturating_add_signed(by));
    }
}

/// The signal never gets silent this way: there is a switch for that.
pub const QUIETEST: f32 = 10.0;

pub fn audible(volume: f32) -> f32 {
    ((volume * 10.0).round() / 10.0).clamp(QUIETEST, 100.0)
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            in_time: true,
            activity: Activity::Game,
            lengths: Activity::MINUTES,
            warn_minutes: 30,
            percents: Percents::One,
            second_line: SecondLine::Matches,
            corner: false,
            order: 10,
            signal: true,
            volume: 66.0,
            hide_when_away: false,
            auto_update: true,
            language: None,
        }
    }
}

/// From a short video to a long film.
fn in_range(minutes: u32) -> u32 {
    minutes.clamp(5, 180)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub percent: u8,
    /// Seconds since 1970.
    pub at: f64,
}

/// What the program remembers about one pair of headphones.
#[derive(Clone, Debug, PartialEq)]
pub struct Memory {
    /// 0 in a record of the old version that knew only one pair.
    address: u64,
    pub form: Form,
    /// Battery life from the specs: the learned drain can't be read without it.
    pub hours: f32,
    pub curves: Curves,
    pub last_seen: Option<Seen>,
    pub case: Option<u8>,
    /// How they charge and what lies in the case.
    pub refill: Refill,
    pub wear: Wear,
}

impl Memory {
    fn new(address: u64, form: Form) -> Self {
        let (curves, refill, wear) = Default::default();
        Self { address, form, hours: DEFAULT_HOURS, curves, last_seen: None, case: None, refill, wear }
    }
}

/// The folder of the program. It keeps nothing anywhere else.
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
    /// The user's settings. The file of the old version, which lived next to the exe, moves by itself.
    pub fn open() -> Self {
        let near = std::env::current_exe().unwrap_or_default().with_file_name("BudsBar.ini");
        Self::moved(&near, home().join("BudsBar.ini"))
    }

    fn moved(old: &Path, new: PathBuf) -> Self {
        if new.exists() || !old.exists() {
            return Self::at(new);
        }
        let store = Self { path: new, ..Self::at(old.to_path_buf()) };
        // Remove the old one only when the new one is surely on the disk.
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
        // Through a temporary file: if the PC goes off in the middle of writing, the old one stays intact.
        let temp = self.path.with_extension("tmp");
        std::fs::write(&temp, self.serialize()).and_then(|()| std::fs::rename(temp, &self.path)).is_ok()
    }

    /// The memory of these headphones. New ones get an empty one.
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

    /// The number of these headphones in the file, for the log: it has no addresses.
    pub fn number(&self, address: u64) -> usize {
        self.devices.iter().position(|d| d.address == address).map_or(0, |i| i + 1)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The headphones that were connected last.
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
        let percents = match s.percents {
            Percents::One => "one",
            Percents::Both => "both",
            Percents::Nothing => "nothing",
        };
        let mut out = String::new();
        for (key, value) in [
            ("warn_minutes", s.warn_minutes),
            ("corner", s.corner as u32),
            ("order", s.order),
            ("signal", s.signal as u32),
            ("hide_when_away", s.hide_when_away as u32),
            ("auto_update", s.auto_update as u32),
        ] {
            let _ = write!(out, "{key}={value}\r\n");
        }
        let _ = write!(out, "volume={}\r\n", s.volume);
        for (key, minutes) in Activity::KEYS.iter().zip(s.lengths) {
            let _ = write!(out, "{key}={minutes}\r\n");
        }
        let (count_in, activity) = (if s.in_time { "time" } else { "activity" }, Activity::NAMES[s.activity as usize]);
        let _ = write!(out, "count_in={count_in}\r\nactivity={activity}\r\n");
        let _ = write!(out, "percents={percents}\r\nsecond_line={line}\r\n");
        if let Some(lang) = s.language {
            let _ = write!(out, "language={}\r\n", lang.tag);
        }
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
            let Refill { speed, inside } = &d.refill;
            if *speed != Band::default() {
                let _ = write!(out, "refill={:.2}/{:.4}\r\n", speed.drop, speed.hours);
            }
            // The left one, the right one and the common battery: the percent and since when.
            if inside.iter().any(Option::is_some) {
                let inside = inside.map(|i| i.map_or("-".into(), |i| format!("{}/{:.0}", i.percent, i.since)));
                let _ = write!(out, "in_case={}\r\n", inside.join(" "));
            }
            // Months since 1970 and how many minutes each battery lasted then.
            if !d.wear.marks.is_empty() {
                let mark = |m: &Mark| {
                    let minutes = m.minutes.map(|v| v.map_or("-".into(), |v| format!("{v:.0}")));
                    format!("{}:{}", m.month, minutes.join("/"))
                };
                let marks: Vec<_> = d.wear.marks.iter().map(mark).collect();
                let _ = write!(out, "wear={}\r\n", marks.join(" "));
            }
            // Ten parts of the charge bottom up: how many percent went and in how many hours.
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
    // Before 0.5 there were only games. Whoever has a file from then keeps them.
    let mut s = Settings { in_time: !text.contains("second_line="), ..Default::default() };
    let mut devices: Vec<Memory> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(address) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            // A broken address must not give its data to a neighbor.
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
            "percents" => {
                s.percents = match value {
                    "both" => Percents::Both,
                    "nothing" => Percents::Nothing,
                    _ => Percents::One,
                }
            }
            "warn_minutes" => s.warn_minutes = value.parse().map_or(s.warn_minutes, in_range),
            "count_in" => s.in_time = value != "activity",
            "activity" => {
                let named = Activity::NAMES.iter().position(|n| *n == value);
                s.activity = named.map_or(s.activity, |i| Activity::ALL[i]);
            }
            "corner" => s.corner = value == "1",
            "order" => s.order = value.parse().unwrap_or(s.order),
            "signal" => s.signal = value != "0",
            "volume" => s.volume = value.parse().ok().filter(|v: &f32| v.is_finite()).map_or(s.volume, audible),
            "hide_when_away" => s.hide_when_away = value == "1",
            "auto_update" => s.auto_update = value != "0",
            "language" => s.language = Lang::find(value),
            _ if Activity::KEYS.contains(&key) => {
                for (minutes, _) in s.lengths.iter_mut().zip(Activity::KEYS).filter(|(_, k)| *k == key) {
                    *minutes = value.parse().map_or(*minutes, in_range);
                }
            }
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
                    "refill" => device.refill.speed = parse_band(value).unwrap_or_default(),
                    "wear" => device.wear.marks = value.split(' ').filter_map(parse_mark).collect(),
                    "in_case" => {
                        for (inside, part) in device.refill.inside.iter_mut().zip(value.split(' ')) {
                            *inside = parse_inside(part);
                        }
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
        *band = parse_band(part).unwrap_or_default();
    }
    curve
}

fn parse_band(value: &str) -> Option<Band> {
    let (drop, hours) = value.split_once('/')?;
    let (drop, hours) = (drop.parse().ok()?, hours.parse().ok()?);
    ((0.0..=1000.0).contains(&drop) && (0.0..=100.0).contains(&hours)).then_some(Band { drop, hours })
}

fn parse_mark(value: &str) -> Option<Mark> {
    let (month, rest) = value.split_once(':')?;
    let mut values = rest.split('/').map(|v| v.parse().ok().filter(|v| (1.0..=20_000.0).contains(v)));
    let minutes = std::array::from_fn(|_| values.next().flatten());
    Some(Mark { month: month.parse().ok()?, minutes })
}

fn parse_inside(value: &str) -> Option<Inside> {
    let (percent, since) = value.split_once('/')?;
    let percent = percent.parse().ok().filter(|p| *p <= 100)?;
    Some(Inside { percent, since: since.parse().ok()?, exact: false })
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
        store.settings = Settings {
            in_time: false,
            activity: Activity::Chapter,
            lengths: [35, 25, 5, 180, 20, 60, 45],
            warn_minutes: 20,
            percents: Percents::Both,
            second_line: SecondLine::Time,
            corner: true,
            order: 20,
            signal: false,
            volume: 85.3,
            hide_when_away: true,
            auto_update: false,
            language: Lang::find("pt-BR"),
        };
        let sony = recognize("WH-1000XM5", 0, None).unwrap();
        store.device(0xA1, &galaxy()).curves[1].bands[3] = Band { drop: 10.0, hours: 0.25 };
        store.device(0xA1, &galaxy()).case = Some(64);
        let inside = |percent| Some(Inside { percent, since: 1_798_000_000.0, exact: false });
        store.device(0xA1, &galaxy()).refill =
            Refill { speed: Band { drop: 30.0, hours: 0.25 }, inside: [inside(40), None, inside(7)] };
        let mark = |month, left| Mark { month, minutes: [Some(left), None, Some(90.0)] };
        store.device(0xA1, &galaxy()).wear = Wear { marks: vec![mark(680, 250.0), mark(683, 231.0)] };
        store.device(0xB2, &sony).last_seen = Some(Seen { percent: 42, at: 1_798_000_000.0 });
        store.device(0xB2, &sony).curves[2].bands[0] = Band { drop: 3.0, hours: 1.5 };
        let (settings, devices) = parse(&store.serialize());
        assert_eq!(settings, store.settings);
        assert_eq!(devices, store.devices);
        assert_eq!((store.latest().unwrap().form, devices[1].hours), (Form::OverEar, sony.hours));
    }

    #[test]
    fn garbage_falls_back_to_defaults() {
        let text = "match_minutes=9999\nactivity=???\nvideo_minutes=-\nsecond_line=???\nleft=a/b 1/ -5/2\ncase=300\nlast_seen=7\nrefill=1\nin_case=300/1 5/x 7\nwear=x 5 :7 y:1/2/3\n[xyz]\ncase=5\n\u{0}=";
        let (settings, devices) = parse(text);
        assert_eq!((settings.lengths[0], settings.second_line), (180, SecondLine::Matches));
        assert_eq!(devices, [Memory::new(0, Form::Bean)]);
    }

    #[test]
    fn volume_stays_audible() {
        let read = |text| parse(text).0.volume;
        assert_eq!(["", "volume=x", "volume=NaN", "volume=inf"].map(read), [66.0; 4]);
        assert_eq!(["volume=-5", "volume=0", "volume=42.34", "volume=900"].map(read), [10.0, 10.0, 42.3, 100.0]);
        let mut settings = Settings { volume: 95.0, ..Default::default() };
        settings.change_volume(10.0);
        assert_eq!(settings.volume, 100.0);
        settings.change_volume(-200.0);
        assert_eq!(settings.volume, QUIETEST);
    }

    #[test]
    fn only_old_files_count_in_games_by_themselves() {
        let games = |text| !parse(text).0.in_time;
        assert!(games("second_line=time\r\nmatch_minutes=40\r\n"));
        assert!(!games(""));
        assert!(!games("match_minutes=40\r\ncount_in=time\r\nsecond_line=matches\r\n"));
        let mut settings = Settings::default();
        assert_eq!((settings.second(), settings.enough_minutes()), (SecondLine::Time, 30));
        settings.change_enough(-100);
        assert_eq!((settings.warn_minutes, settings.length()), (5, 40));
        settings.in_time = false;
        assert_eq!((settings.second(), settings.enough_minutes()), (SecondLine::Matches, 40));
        // Every activity remembers its own length.
        settings.activity = Activity::Episode;
        settings.change_enough(5);
        assert_eq!(settings.enough_minutes(), 30);
        settings.activity = Activity::Game;
        assert_eq!(settings.enough_minutes(), 40);
    }

    /// The file of the first version lay next to the exe and knew only one pair of headphones.
    #[test]
    fn old_file_moves_and_keeps_what_was_learned() {
        let folder = folder("move");
        let (old, new) = (folder.join("old.ini"), folder.join("home").join("BudsBar.ini"));
        std::fs::write(
            &old,
            "second_line=time\r\nhide_when_away=1\r\ncase=98\r\nlast_seen=82 1798028585\r\nleft=0/0 9.00/0.8056\r\n",
        )
        .unwrap();
        let mut store = Store::moved(&old, new.clone());
        assert!(new.exists() && !old.exists());
        assert_eq!((store.settings.second_line, store.settings.hide_when_away), (SecondLine::Time, true));
        // Other headphones don't take the old memory, the first Samsung ones do.
        let airpods = recognize("AirPods", 0, None).unwrap();
        assert_eq!(store.device(0xC3, &airpods).case, None);
        let device = store.device(0xA1, &galaxy()).clone();
        assert_eq!((device.case, device.curves[0].bands[1].drop), (Some(98), 9.0));
        assert!(store.save());
        assert_eq!(Store::moved(&old, new).device(0xA1, &galaxy()), &device);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
