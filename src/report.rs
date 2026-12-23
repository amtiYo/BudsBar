//! Отчёт о проблеме: текст, который можно вставить в чат автору. Сам он никуда не уходит,
//! адресов Bluetooth в нём нет.

use crate::link::{Device, Headset, Source};
use crate::models::{Channel, Form};
use crate::shell::{Edge, Windows};
use crate::status::{Charge, Placement, Status, Unit};
use crate::view;
use std::fmt::Write;
use std::path::PathBuf;

pub struct Facts<'a> {
    pub windows: Windows,
    pub adapter: bool,
    pub headset: Option<&'a Headset>,
    pub status: Option<(Status, Source)>,
    /// Что программа пишет в окне: заголовок и строка под ним.
    pub shown: (&'a str, &'a str),
    /// Подключённые устройства, среди которых искали наушники.
    pub devices: Vec<Device>,
    /// Последний отказ при подключении к каналу наушников, код Winsock.
    pub refusal: i32,
    pub bar: Option<(Edge, i32, f32)>,
    pub widget: String,
    pub crash: Option<String>,
}

pub fn write(f: &Facts) -> String {
    let mut out = format!("BudsBar {}\r\n", env!("CARGO_PKG_VERSION"));
    let mut line = |name: &str, value: &str| out.push_str(&format!("{name}: {value}\r\n"));
    line("Windows", &f.windows.to_string());
    line("Bluetooth", if f.adapter { "есть" } else { "адаптер не найден" });
    match f.headset {
        Some(h) => line("Наушники", &format!("{} ({}, {})", h.name, form(h.model.form), channel(h.model.channel))),
        None => line("Наушники", "не найдены"),
    }
    for d in &f.devices {
        line("Подключено", &format!("{}, класс {:06X}", d.name, d.class));
    }
    if let Some((status, source)) = &f.status {
        line("Заряд", &charge(status));
        line("Источник", &format!("{}, шаг {}%", source_name(*source), status.step));
    }
    if f.refusal != 0 {
        line("Отказ канала", &f.refusal.to_string());
    }
    line("На экране", &format!("{}. {}", f.shown.0, f.shown.1));
    match f.bar {
        Some((edge, thickness, scale)) => {
            line("Панель", &format!("{}, толщина {thickness}, масштаб {:.0}%", side(edge), scale * 100.0))
        }
        None => line("Панель", "не найдена"),
    }
    line("Виджет", &f.widget);
    if let Some(crash) = &f.crash {
        line("Последний сбой", crash);
    }
    out
}

fn form(form: Form) -> &'static str {
    match form {
        Form::Bean => "капли",
        Form::Stem => "с ножкой",
        Form::OverEar => "полноразмерные",
    }
}

fn channel(channel: Channel) -> &'static str {
    match channel {
        Channel::Samsung { .. } => "Samsung",
        Channel::Apple => "Apple",
        Channel::Open => "прочие",
    }
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::Samsung => "канал Samsung",
        Source::FastPair => "Fast Pair",
        Source::Apple => "эфир Apple",
        Source::Windows => "Windows",
    }
}

fn side(edge: Edge) -> &'static str {
    match edge {
        Edge::Left => "слева",
        Edge::Top => "сверху",
        Edge::Right => "справа",
        Edge::Bottom => "снизу",
    }
}

fn charge(status: &Status) -> String {
    let unit = |name: &str, u: Unit| {
        let place = match u.placement {
            _ if !u.present() => return format!("{name} не на связи"),
            _ if u.charging => "заряжается",
            Placement::Worn => "в ухе",
            Placement::Out => "не в ухе",
            Placement::InCase => "в кейсе",
            Placement::Offline => "не на связи",
        };
        format!("{name} {}% {place}", u.percent)
    };
    let mut text = match status.charge {
        Charge::Pair([left, right]) => format!("{}, {}", unit("левый", left), unit("правый", right)),
        Charge::Whole(whole) => format!("общий {}%", whole.percent),
    };
    if let Some(case) = status.case {
        let _ = write!(text, ", кейс {case}%");
    }
    text
}

// ---------------------------------------------------------------- сбои

fn crash_file() -> PathBuf {
    crate::settings::home().join("crash.txt")
}

/// При сбое программа закрывается молча: окно поверх игры сделало бы только хуже.
/// Причина остаётся в файле и попадает в следующий отчёт.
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
    Some(format!("{}, {text}", view::ago(age).to_lowercase()))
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
            shown: ("Наушники не подключены", "Подключи их к компьютеру по Bluetooth"),
            devices: Vec::new(),
            refusal: 0,
            bar: Some((Edge::Bottom, 48, 1.0)),
            widget: "полный".into(),
            crash: None,
        }
    }

    #[test]
    fn tells_where_the_charge_came_from_and_hides_the_address() {
        let model = recognize("Galaxy Buds2 Pro", 0, None).unwrap();
        let headset = Headset::new(0xA1B2C3D4E5F6, "Galaxy Buds2 Pro".into(), model);
        let status = Status::whole(81);
        let text = write(&Facts { headset: Some(&headset), status: Some((status, Source::Windows)), refusal: 10048, ..facts() });
        assert!(text.contains("Наушники: Galaxy Buds2 Pro (капли, Samsung)\r\n"), "{text}");
        assert!(text.contains("Заряд: общий 81%\r\nИсточник: Windows, шаг 1%\r\nОтказ канала: 10048\r\n"), "{text}");
        assert!(text.contains("Windows: 24H2, сборка 26100.4652\r\n"), "{text}");
        assert!(!text.to_uppercase().contains("A1B2C3"), "адрес не для чужих глаз: {text}");
    }

    /// Наушники подключены, но программа их не узнала: по этим строкам их можно добавить.
    #[test]
    fn lists_devices_it_did_not_recognize() {
        let devices = vec![Device { address: 0xA1B2C3D4E5F6, name: "XYZ-1".into(), class: 0x240404 }];
        let text = write(&Facts { devices, ..facts() });
        assert!(text.contains("Наушники: не найдены\r\nПодключено: XYZ-1, класс 240404\r\n"), "{text}");
        assert!(!text.contains("A1B2C3"));
    }
}
