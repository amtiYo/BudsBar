//! A log of the drain, to check the forecast against what really happened.
//!
//! It is off until somebody creates an empty `history.txt` next to the settings and restarts the program.
//! One line for every change: seconds since 1970, the number of the headphones in the settings and their
//! batteries, `95w` for worn, `95o` for taken out, `95c` for charging. `cargo run --example accuracy` reads it.

use crate::status::{Charge, Placement, Status, Unit};
use std::io::Write;
use std::path::{Path, PathBuf};

const NAME: &str = "history.txt";

pub struct History {
    path: Option<PathBuf>,
    last: String,
}

impl History {
    pub fn beside(settings: &Path) -> Self {
        Self { path: Some(settings.with_file_name(NAME)).filter(|p| p.exists()), last: String::new() }
    }

    /// `None`: the headphones have disconnected.
    pub fn record(&mut self, now: f64, device: usize, status: Option<&Status>) {
        let Some(path) = &self.path else { return };
        let state = status.map_or("away".into(), |s| {
            let units: Vec<_> = s.units().map(|(_, u)| write(u)).collect();
            format!("{device} {}", units.join(" "))
        });
        if state == self.last {
            return;
        }
        let file = std::fs::OpenOptions::new().append(true).open(path);
        if file.and_then(|mut f| f.write_all(format!("{now:.0} {state}\n").as_bytes())).is_ok() {
            self.last = state;
        }
    }
}

fn write(unit: Unit) -> String {
    let place = match unit {
        Unit { charging: true, .. } | Unit { placement: Placement::InCase, .. } => 'c',
        Unit { placement: Placement::Worn, .. } => 'w',
        Unit { placement: Placement::Out, .. } => 'o',
        Unit { placement: Placement::Offline, .. } => '-',
    };
    format!("{}{place}", unit.percent)
}

/// One line of the log: when, which headphones and their state. `None` instead of the state: disconnected.
pub fn parse(line: &str) -> Option<(f64, Option<(usize, Status)>)> {
    let mut parts = line.split_whitespace();
    let at = parts.next()?.parse().ok()?;
    let device = parts.next()?;
    if device == "away" {
        return Some((at, None));
    }
    let units: Vec<Unit> = parts.map(read).collect::<Option<_>>()?;
    let charge = match units[..] {
        [left, right] => Charge::Pair([left, right]),
        [whole] => Charge::Whole(whole),
        _ => return None,
    };
    Some((at, Some((device.parse().ok()?, Status { charge, case: None, step: 1 }))))
}

fn read(text: &str) -> Option<Unit> {
    let (percent, place) = text.split_at_checked(text.len().checked_sub(1)?)?;
    let (placement, charging) = match place {
        "w" => (Placement::Worn, false),
        "o" => (Placement::Out, false),
        "c" => (Placement::InCase, true),
        "-" => (Placement::Offline, false),
        _ => return None,
    };
    Some(Unit { percent: percent.parse().ok().filter(|p| *p <= 100)?, placement, charging })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_what_it_reads_and_only_on_request() {
        let folder = std::env::temp_dir().join(format!("budsbar-history-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let settings = folder.join("BudsBar.ini");
        let worn = |percent| Unit { percent, placement: Placement::Worn, charging: false };
        let status = Status::pair(worn(81), Unit { placement: Placement::Out, ..worn(80) }, None);

        History::beside(&settings).record(100.0, 1, Some(&status));
        assert!(!folder.join(NAME).exists(), "nobody asked for the log");

        std::fs::write(folder.join(NAME), "").unwrap();
        let mut history = History::beside(&settings);
        history.record(100.0, 1, Some(&status));
        history.record(160.0, 1, Some(&status)); // nothing has changed
        history.record(200.4, 1, None);
        history.record(300.0, 2, Some(&Status::whole(70)));
        let text = std::fs::read_to_string(folder.join(NAME)).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(text, "100 1 81w 80o\n200 away\n300 2 70w\n");
        let lines: Vec<_> = text.lines().map(|l| parse(l).unwrap()).collect();
        assert_eq!(lines, [(100.0, Some((1, status))), (200.0, None), (300.0, Some((2, Status::whole(70))))]);
        for broken in ["", "abc", "100", "100 1", "100 1 5", "100 1 200w", "100 1 5w 5w 5w", "100 1 ю"] {
            assert_eq!(parse(broken), None, "{broken}");
        }
    }
}
