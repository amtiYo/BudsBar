//! Что показать: из состояния наушников делает готовые тексты и цвета. Окон не знает.

use crate::forecast::{Estimate, Forecast};
use crate::protocol::{Bud, Placement, Status};
use crate::settings::{SecondLine, Seen, Settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Наушники не подключены.
    Away,
    Charging,
    /// Хватит на две катки и больше.
    Good,
    /// Хватит на одну.
    LastMatch,
    /// Не хватит и на одну.
    Low,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Left,
    Right,
    Case,
}

/// Один предмет в окне: наушник или кейс.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub kind: Kind,
    pub percent: Option<u8>,
    pub caption: &'static str,
    pub charging: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub level: Level,
    /// Заряд левого и правого от 0 до 1 и участвует ли наушник в прогнозе.
    pub buds: [(f32, bool); 2],
    pub percent: Option<u8>,
    /// Хотя бы один наушник в ухе: есть кому слушать сигнал.
    pub worn: bool,
    pub second: Option<String>,
    pub title: String,
    pub detail: String,
    /// Заряд того, кто сядет первым, и границы каток на шкале, всё от 0 до 1.
    pub gauge: Option<(f32, Vec<f32>)>,
    pub parts: Vec<Part>,
    pub footer: String,
}

pub struct Input<'a> {
    pub connected: bool,
    pub status: Option<&'a Status>,
    pub estimate: Option<Estimate>,
    pub case: Option<u8>,
    pub last_seen: Option<Seen>,
    pub forecast: &'a Forecast,
    pub settings: &'a Settings,
    /// Секунды с 1970 года.
    pub now: f64,
    /// Местное время: минуты с полуночи, с долями.
    pub clock: f32,
}

pub fn build(input: &Input) -> View {
    let (Some(status), Some(estimate)) = (input.status, input.estimate) else {
        return waiting(input);
    };

    let match_minutes = input.settings.match_minutes as f32;
    let matches = Forecast::matches(estimate.minutes, match_minutes);
    let buds = status.buds();
    let any_worn = buds.iter().any(Bud::worn);
    let charging = !any_worn && buds.iter().any(|b| b.charging);
    let level = match matches {
        _ if charging => Level::Charging,
        0 => Level::Low,
        1 => Level::LastMatch,
        _ => Level::Good,
    };
    let marks = input.forecast.match_marks(estimate.side, match_minutes);
    let about = if estimate.trusted { "" } else { "примерно " };

    View {
        level,
        buds: buds.map(|b| (b.percent as f32 / 100.0, b.present() && (b.worn() || !any_worn))),
        percent: Some(estimate.percent),
        worn: any_worn,
        second: match input.settings.second_line {
            _ if charging => Some("заряжаются".into()),
            SecondLine::Matches if matches == 0 => Some("заряди".into()),
            SecondLine::Matches => Some(count(matches)),
            SecondLine::Time => Some(duration(estimate.minutes, "м")),
            SecondLine::Nothing => None,
        },
        title: match matches {
            _ if charging => "Заряжаются".into(),
            0 => "На катку не хватит".into(),
            1 => "Хватит на одну катку".into(),
            _ => format!("Хватит на {}", count_accusative(matches)),
        },
        detail: detail(&estimate, matches, charging, input.clock),
        gauge: Some((estimate.percent as f32 / 100.0, marks.iter().map(|m| m / 100.0).collect())),
        parts: vec![
            bud_part(Kind::Left, status.left),
            bud_part(Kind::Right, status.right),
            Part { kind: Kind::Case, percent: input.case, caption: "Кейс", charging: false },
        ],
        footer: format!("Уходит {about}{:.0}% в час", estimate.rate),
    }
}

/// Решает, когда подать сигнал: один раз за разрядку, а не на каждом колебании прогноза.
#[derive(Default)]
pub struct Alarm {
    fired_at: Option<u8>,
}

impl Alarm {
    /// Насколько заряд должен вырасти, чтобы сигнал взвёлся снова.
    const RECHARGED: u8 = 5;

    pub fn check(&mut self, v: &View) -> bool {
        let Some(percent) = v.percent else { return false };
        if self.fired_at.is_some_and(|at| percent >= at.saturating_add(Self::RECHARGED)) {
            self.fired_at = None;
        }
        let fire = v.level == Level::Low && v.worn && self.fired_at.is_none();
        if fire {
            self.fired_at = Some(percent);
        }
        fire
    }
}

fn waiting(input: &Input) -> View {
    let (title, detail) = if input.connected {
        ("Жду ответ от наушников".into(), "Обычно это пара секунд".into())
    } else {
        let detail = match input.last_seen {
            Some(seen) => format!("{} оставалось {}%", ago(input.now - seen.at), seen.percent),
            None => "Подключи их к компьютеру по Bluetooth".into(),
        };
        ("Наушники не подключены".into(), detail)
    };
    View {
        level: Level::Away,
        buds: [(0.0, false); 2],
        percent: None,
        worn: false,
        second: None,
        title,
        detail,
        gauge: None,
        parts: Vec::new(),
        footer: input.case.map_or(String::new(), |c| format!("В кейсе было {c}%")),
    }
}

fn detail(e: &Estimate, matches: u32, charging: bool, clock: f32) -> String {
    if charging {
        return match matches {
            0 => "На катку пока не хватит".into(),
            n => format!("Уже хватит на {}", count_accusative(n)),
        };
    }
    let left = duration(e.minutes, "мин");
    if matches == 0 {
        return format!("Осталось {left}, лучше зарядить сейчас");
    }
    let end = (clock + e.minutes) as u32 % (24 * 60);
    let about = if e.trusted { "" } else { "примерно " };
    format!("Ещё {about}{left}, до {:02}:{:02}", end / 60, end % 60)
}

fn bud_part(kind: Kind, bud: Bud) -> Part {
    // Лево и право видно по месту и форме, поэтому подпись говорит только о необычном.
    let caption = match bud.placement {
        _ if bud.charging => "Заряжается",
        Placement::Worn if kind == Kind::Left => "Левый",
        Placement::Worn => "Правый",
        Placement::Out => "Не в ухе",
        Placement::InCase => "В кейсе",
        Placement::Offline => "Не на связи",
    };
    Part { kind, percent: bud.present().then_some(bud.percent), caption, charging: bud.charging }
}

fn duration(minutes: f32, unit: &str) -> String {
    match minutes as u32 {
        0 => "меньше минуты".into(),
        m if m < 60 => format!("{m} мин"),
        m if m % 60 == 0 => format!("{} ч", m / 60),
        m => format!("{} ч {} {unit}", m / 60, m % 60),
    }
}

fn ago(seconds: f64) -> String {
    match (seconds / 60.0).max(0.0) as u32 {
        0 => "Только что".into(),
        m @ 1..60 => format!("{m} мин назад"),
        m @ 60..1440 => format!("{} ч назад", m / 60),
        m => format!("{} дн назад", m / 1440),
    }
}

fn count(n: u32) -> String {
    format!("{n} {}", plural(n, "катка", "катки", "каток"))
}

fn count_accusative(n: u32) -> String {
    if n == 1 { "одну катку".into() } else { format!("{n} {}", plural(n, "катку", "катки", "каток")) }
}

fn plural(n: u32, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bud(percent: u8) -> Bud {
        Bud { percent, placement: Placement::Worn, charging: false }
    }

    fn view(left: Bud, right: Bud) -> View {
        let status = Status { left, right, case: None };
        let forecast = Forecast::default();
        build(&Input {
            connected: true,
            status: Some(&status),
            estimate: forecast.estimate(&status, 0.0),
            case: Some(64),
            last_seen: None,
            forecast: &forecast,
            settings: &Settings::default(),
            now: 0.0,
            clock: 16.0 * 60.0 + 20.0,
        })
    }

    #[test]
    fn says_how_many_matches() {
        // 20% в час, катка 40 минут: на 61% выходит 183 минуты, это 4 катки.
        let v = view(bud(61), bud(90));
        assert_eq!((v.level, v.percent, v.second.as_deref()), (Level::Good, Some(61), Some("4 катки")));
        assert_eq!(v.title, "Хватит на 4 катки");
        assert_eq!(v.detail, "Ещё примерно 3 ч 3 мин, до 19:23");
        assert_eq!(v.footer, "Уходит примерно 20% в час");
    }

    #[test]
    fn warns_before_and_at_the_end() {
        let v = view(bud(20), bud(20));
        assert_eq!((v.level, v.title.as_str()), (Level::LastMatch, "Хватит на одну катку"));
        let v = view(bud(10), bud(30));
        assert_eq!((v.level, v.second.as_deref()), (Level::Low, Some("заряди")));
        assert_eq!(v.detail, "Осталось 30 мин, лучше зарядить сейчас");
    }

    #[test]
    fn charging_in_case_does_not_alarm() {
        let mut low = bud(12);
        low.placement = Placement::InCase;
        low.charging = true;
        let v = view(low, low);
        assert_eq!((v.level, v.detail.as_str()), (Level::Charging, "На катку пока не хватит"));
        assert_eq!(v.parts[0].caption, "Заряжается");
    }

    #[test]
    fn words_agree_with_numbers() {
        let words: Vec<_> = [1, 2, 5, 11, 12, 21, 22].map(count).into();
        assert_eq!(words, ["1 катка", "2 катки", "5 каток", "11 каток", "12 каток", "21 катка", "22 катки"]);
    }

    #[test]
    fn time_is_exact_to_the_minute() {
        let e = |minutes| Estimate { percent: 50, minutes, rate: 25.0, trusted: true, side: 0 };
        assert_eq!(duration(251.9, "м"), "4 ч 11 м");
        assert_eq!(duration(180.2, "мин"), "3 ч");
        assert_eq!(duration(0.4, "м"), "меньше минуты");
        assert_eq!(detail(&e(251.0), 6, false, 601.9), "Ещё 4 ч 11 мин, до 14:12");
        // Время идёт, а момент окончания стоит на месте.
        assert_eq!(detail(&e(250.0), 6, false, 602.9), "Ещё 4 ч 10 мин, до 14:12");
        assert_eq!(detail(&e(120.0), 3, false, 23.0 * 60.0), "Ещё 2 ч, до 01:00");
    }

    #[test]
    fn alarm_fires_once_per_discharge() {
        let mut alarm = Alarm::default();
        let mut at = |p: u8| alarm.check(&view(bud(p), bud(p)));
        assert_eq!([15, 13, 12, 14, 11].map(&mut at), [false, true, false, false, false]);
        // Зарядил и снова посадил.
        assert_eq!([60, 12].map(&mut at), [false, true]);
        let mut out = bud(5);
        out.placement = Placement::Out;
        assert!(!Alarm::default().check(&view(out, out)), "наушники на столе, пищать некому");
    }
}
