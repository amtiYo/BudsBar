//! The problem report: a text to paste into an issue. It never goes anywhere by itself and has
//! no Bluetooth addresses in it. Always in English, so that anyone can help.

use crate::bluetooth::Device;
use crate::lang::Lang;
use crate::link::{Headset, Source};
use crate::models::{Channel, Form};
use crate::shell::{Edge, Windows};
use crate::status::{Charge, Placement, Status, Unit};
use std::fmt::Write;
use std::path::PathBuf;

pub struct Facts<'a> {
    pub windows: Windows,
    pub adapter: bool,
    pub headset: Option<&'a Headset>,
    pub status: Option<(Status, Source)>,
    /// What the program says in its window: the title and the line under it.
    pub shown: (&'a str, &'a str),
    /// Connected devices among which the headphones were looked for.
    pub devices: Vec<Device>,
    /// The last refusal when connecting to the headphones, a Winsock code.
    pub refusal: i32,
    pub bar: Option<(Edge, i32, f32)>,
    pub widget: &'static str,
    /// Tag of the interface language: the texts on the screen are in it.
    pub language: &'static str,
    pub crash: Option<String>,
}

pub fn write(f: &Facts) -> String {
    let mut out = format!("BudsBar {}\r\n", env!("CARGO_PKG_VERSION"));
    let mut line = |name: &str, value: &str| out.push_str(&format!("{name}: {value}\r\n"));
    line("Windows", &f.windows.to_string());
    line("Bluetooth", if f.adapter { "on" } else { "no adapter" });
    match f.headset {
        Some(h) => {
            line("Headphones", &format!("{} ({}, {})", h.name, form(h.model.look.form), channel(h.model.channel)))
        }
        None => line("Headphones", "not found"),
    }
    for d in &f.devices {
        line("Connected", &format!("{}, class {:06X}", d.name, d.class));
    }
    if let Some((status, source)) = &f.status {
        line("Charge", &charge(status));
        line("Source", &format!("{}, step {}%", source_name(*source), status.step));
    }
    if f.refusal != 0 {
        line("Channel refused", &f.refusal.to_string());
    }
    line("On screen", &format!("{}. {}", f.shown.0, f.shown.1));
    match f.bar {
        Some((edge, thickness, scale)) => {
            line("Taskbar", &format!("{}, thickness {thickness}, scale {:.0}%", side(edge), scale * 100.0))
        }
        None => line("Taskbar", "not found"),
    }
    line("Language", f.language);
    line("Widget", f.widget);
    if let Some(crash) = &f.crash {
        line("Last crash", crash);
    }
    out
}

fn form(form: Form) -> &'static str {
    match form {
        Form::Bean => "earbuds",
        Form::Stem => "stems",
        Form::OverEar => "over-ear",
    }
}

fn channel(channel: Channel) -> &'static str {
    match channel {
        Channel::Samsung { .. } => "Samsung",
        Channel::Apple => "Apple",
        Channel::Open => "other",
    }
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::Samsung => "Samsung channel",
        Source::FastPair => "Fast Pair",
        Source::Apple => "Apple broadcast",
        Source::Windows => "Windows",
    }
}

fn side(edge: Edge) -> &'static str {
    match edge {
        Edge::Left => "left",
        Edge::Top => "top",
        Edge::Right => "right",
        Edge::Bottom => "bottom",
    }
}

fn charge(status: &Status) -> String {
    let unit = |name: &str, u: Unit| {
        let place = match u.placement {
            _ if !u.present() => return format!("{name} offline"),
            _ if u.charging => "charging",
            Placement::Worn => "in ear",
            Placement::Out => "out",
            Placement::InCase => "in case",
            Placement::Offline => "offline",
        };
        format!("{name} {}% {place}", u.percent)
    };
    let mut text = match status.charge {
        Charge::Pair([left, right]) => format!("{}, {}", unit("left", left), unit("right", right)),
        Charge::Whole(whole) => format!("common {}%", whole.percent),
    };
    if let Some(case) = status.case {
        let _ = write!(text, ", case {case}%");
    }
    text
}

// ---------------------------------------------------------------- crashes

fn crash_file() -> PathBuf {
    crate::settings::home().join("crash.txt")
}

/// After a crash the program closes silently: a window on top of a game would only make it worse.
/// The reason stays in a file and gets into the next report.
pub fn remember_crashes() {
    std::panic::set_hook(Box::new(|info| {
        let file = crash_file();
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, format!("BudsBar {}, {info}", env!("CARGO_PKG_VERSION")));
    }));
}

pub fn last_crash() -> Option<String> {
    let file = crash_file();
    let text = std::fs::read_to_string(&file).ok()?;
    let age = file.metadata().ok()?.modified().ok()?.elapsed().map_or(0.0, |d| d.as_secs_f64());
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(format!("{}, {text}", Lang::ENGLISH.ago(age)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::recognize;

    fn facts() -> Facts<'static> {
        Facts {
            windows: Windows { build: 26100, revision: 4652, release: "24H2".into() },
            adapter: true,
            headset: None,
            status: None,
            shown: ("Headphones not connected", "Connect them to this PC over Bluetooth"),
            devices: Vec::new(),
            refusal: 0,
            bar: Some((Edge::Bottom, 48, 1.0)),
            widget: "full",
            language: "en",
            crash: None,
        }
    }

    #[test]
    fn tells_where_the_charge_came_from_and_hides_the_address() {
        let model = recognize("Galaxy Buds2 Pro", 0, None).unwrap();
        let headset = Headset::new(0xA1B2C3D4E5F6, "Galaxy Buds2 Pro".into(), model);
        let status = Status::whole(81);
        let text = write(&Facts {
            headset: Some(&headset),
            status: Some((status, Source::Windows)),
            refusal: 10048,
            ..facts()
        });
        assert!(text.contains("Headphones: Galaxy Buds2 Pro (earbuds, Samsung)\r\n"), "{text}");
        assert!(
            text.contains("Charge: common 81%\r\nSource: Windows, step 1%\r\nChannel refused: 10048\r\n"),
            "{text}"
        );
        assert!(text.contains("Windows: 24H2, build 26100.4652\r\n"), "{text}");
        assert!(!text.to_uppercase().contains("A1B2C3"), "the address is private: {text}");
    }

    /// The headphones are connected, but the program didn't recognize them: these lines are enough to add them.
    #[test]
    fn lists_devices_it_did_not_recognize() {
        let devices = vec![Device { address: 0xA1B2C3D4E5F6, name: "XYZ-1".into(), class: 0x240404, connected: true }];
        let text = write(&Facts { devices, ..facts() });
        assert!(text.contains("Headphones: not found\r\nConnected: XYZ-1, class 240404\r\n"), "{text}");
        assert!(!text.contains("A1B2C3"));
    }
}
