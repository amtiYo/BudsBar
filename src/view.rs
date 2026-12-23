//! Что показать: из состояния наушников делает готовые тексты и цвета. Окон не знает.

use crate::forecast::{Estimate, Forecast};
use crate::models::{CaseShape, Form};
use crate::settings::{SecondLine, Seen, Settings};
use crate::status::{Charge, Placement, Status, Unit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Наушники не подключены.
    Away,
    Charging,
    /// Хватит на две игры и больше.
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
    /// Полноразмерные или пара, у которой известен только общий заряд.
    Whole,
    Case(CaseShape),
}

/// Как выглядят эти наушники и их кейс.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looks {
    pub form: Form,
    pub case: CaseShape,
}

/// Что с наушниками, пока заряд неизвестен.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    Away,
    Connecting,
    /// Подключены, но заряд не сообщают.
    Silent,
}

/// Один предмет в окне: наушник или кейс.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub kind: Kind,
    pub percent: Option<u8>,
    pub caption: &'static str,
    pub charging: bool,
}

/// Шкала в играх. Делить её по процентам нельзя: батарея садится неравномерно,
/// и куски вышли бы разной длины, хотя каждый означает одну игру.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gauge {
    /// На сколько целых игр хватает полной зарядки.
    pub cells: u32,
    /// Сколько игр осталось сейчас, с долями. Не больше, чем `cells`.
    pub left: f32,
}

impl Gauge {
    fn new(minutes: f32, full_minutes: f32, match_minutes: f32) -> Self {
        let cells = Forecast::matches(full_minutes, match_minutes).max(1);
        // Целых кусков на шкале ровно столько, сколько игр в заголовке.
        let whole = Forecast::matches(minutes, match_minutes) as f32;
        Self { cells, left: (minutes / match_minutes).max(whole).min(cells as f32) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub level: Level,
    pub form: Form,
    /// Заряд левого и правого от 0 до 1 и участвует ли наушник в прогнозе.
    pub buds: [(f32, bool); 2],
    pub percent: Option<u8>,
    /// Хотя бы один наушник в ухе: есть кому слушать сигнал.
    pub worn: bool,
    pub second: Option<String>,
    pub title: String,
    pub detail: String,
    pub gauge: Option<Gauge>,
    pub parts: Vec<Part>,
    pub footer: String,
}

pub struct Input<'a> {
    pub looks: Looks,
    pub waiting: Waiting,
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
    let any_worn = status.worn();
    let charging = !any_worn && status.units().any(|(_, u)| u.charging);
    let level = match matches {
        _ if charging => Level::Charging,
        0 => Level::Low,
        1 => Level::LastMatch,
        _ => Level::Good,
    };
    let about = if estimate.trusted { "" } else { "примерно " };

    View {
        level,
        form: input.looks.form,
        buds: match status.charge {
            Charge::Pair(pair) => pair,
            Charge::Whole(unit) => [unit; 2],
        }
        .map(|u| (u.percent as f32 / 100.0, u.present() && (u.worn() || !any_worn))),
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
            0 => "На игру не хватит".into(),
            1 => "Хватит на одну игру".into(),
            _ => format!("Хватит на {}", count_accusative(matches)),
        },
        detail: detail(&estimate, matches, charging, input.clock),
        gauge: Some(Gauge::new(estimate.minutes, input.forecast.full_minutes(estimate.side), match_minutes)),
        parts: parts(status, input),
        footer: format!("Расход {about}{}% в час", rate(estimate.rate)),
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
    let (title, detail) = match input.waiting {
        Waiting::Connecting => ("Подключение к наушникам".into(), "Обычно это пара секунд".into()),
        Waiting::Silent => ("Заряд неизвестен".into(), "Эта модель не сообщает его компьютеру".into()),
        Waiting::Away => {
            let detail = match input.last_seen {
                Some(seen) => format!("{} оставалось {}%", ago(input.now - seen.at), seen.percent),
                None => "Подключи их к компьютеру по Bluetooth".into(),
            };
            ("Наушники не подключены".into(), detail)
        }
    };
    View {
        level: Level::Away,
        form: input.looks.form,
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
            0 => "На игру пока не хватит".into(),
            n => format!("Уже хватит на {}", count_accusative(n)),
        };
    }
    let left = duration(e.minutes, "мин");
    if matches == 0 {
        return format!("Осталось {left}, лучше зарядить сейчас");
    }
    let about = if e.trusted { "" } else { "примерно " };
    // Полноразмерным хватает на сутки и больше, время на часах тут только запутает.
    if e.minutes >= 12.0 * 60.0 {
        return format!("Ещё {about}{left}");
    }
    let end = (clock + e.minutes) as u32 % (24 * 60);
    format!("Ещё {about}{left}, до {:02}:{:02}", end / 60, end % 60)
}

fn parts(status: &Status, input: &Input) -> Vec<Part> {
    let mut parts = match status.charge {
        Charge::Pair([left, right]) => vec![part(Kind::Left, left), part(Kind::Right, right)],
        Charge::Whole(unit) => vec![part(Kind::Whole, unit)],
    };
    if input.looks.form != Form::OverEar && input.case.is_some() {
        let kind = Kind::Case(input.looks.case);
        parts.push(Part { kind, percent: input.case, caption: "Кейс", charging: false });
    }
    parts
}

fn part(kind: Kind, unit: Unit) -> Part {
    // Лево и право видно по месту и форме, поэтому подпись говорит только о необычном.
    let caption = match unit.placement {
        _ if unit.charging => "Заряжается",
        _ if kind == Kind::Whole => "Наушники",
        Placement::Worn if kind == Kind::Left => "Левый",
        Placement::Worn => "Правый",
        Placement::Out => "Не в ухе",
        Placement::InCase => "В кейсе",
        Placement::Offline => "Не на связи",
    };
    Part { kind, percent: unit.present().then_some(unit.percent), caption, charging: unit.charging }
}

/// У полноразмерных расход 2–3% в час: целых процентов там мало.
fn rate(per_hour: f32) -> String {
    if per_hour < 9.5 { format!("{per_hour:.1}").replace('.', ",") } else { format!("{per_hour:.0}") }
}

pub fn duration(minutes: f32, unit: &str) -> String {
    match minutes as u32 {
        0 => "меньше минуты".into(),
        m if m < 60 => format!("{m} мин"),
        m if m % 60 == 0 => format!("{} ч", m / 60),
        m => format!("{} ч {} {unit}", m / 60, m % 60),
    }
}

pub fn ago(seconds: f64) -> String {
    match (seconds / 60.0).max(0.0) as u32 {
        0 => "Только что".into(),
        m @ 1..60 => format!("{m} мин назад"),
        m @ 60..1440 => format!("{} ч назад", m / 60),
        m => format!("{} дн назад", m / 1440),
    }
}

fn count(n: u32) -> String {
    format!("{n} {}", plural(n, "игра", "игры", "игр"))
}

fn count_accusative(n: u32) -> String {
    if n == 1 { "одну игру".into() } else { format!("{n} {}", plural(n, "игру", "игры", "игр")) }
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

    const LOOKS: Looks = Looks { form: Form::Bean, case: CaseShape::Square };

    fn bud(percent: u8) -> Unit {
        Unit { percent, placement: Placement::Worn, charging: false }
    }

    fn show(status: &Status, forecast: &Forecast, looks: Looks) -> View {
        build(&Input {
            looks,
            waiting: Waiting::Away,
            status: Some(status),
            estimate: forecast.estimate(status, 0.0),
            case: Some(64),
            last_seen: None,
            forecast,
            settings: &Settings::default(),
            now: 0.0,
            clock: 16.0 * 60.0 + 20.0,
        })
    }

    fn view(left: Unit, right: Unit) -> View {
        show(&Status::pair(left, right, None), &Forecast::default(), LOOKS)
    }

    #[test]
    fn full_size_headphones_have_one_battery() {
        let looks = Looks { form: Form::OverEar, case: CaseShape::Pocket };
        let v = show(&Status::whole(80), &Forecast::new(30.0, Default::default()), looks);
        assert_eq!((v.level, v.percent, v.title.as_str()), (Level::Good, Some(80), "Хватит на 36 игр"));
        assert_eq!((v.detail.as_str(), v.footer.as_str()), ("Ещё примерно 24 ч", "Расход примерно 3,3% в час"));
        assert_eq!(v.parts.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Whole], "кейса у них нет");
    }

    #[test]
    fn says_how_many_matches() {
        // 20% в час, игра 40 минут: на 61% выходит 183 минуты, это 4 игры.
        let v = view(bud(61), bud(90));
        assert_eq!((v.level, v.percent, v.second.as_deref()), (Level::Good, Some(61), Some("4 игры")));
        assert_eq!(v.title, "Хватит на 4 игры");
        assert_eq!(v.detail, "Ещё примерно 3 ч 3 мин, до 19:23");
        assert_eq!(v.footer, "Расход примерно 20% в час");
    }

    #[test]
    fn gauge_counts_the_same_matches_as_the_title() {
        // Верх и середина шкалы садятся с разной скоростью.
        let mut curves = crate::forecast::Curves::default();
        for (i, hours) in [(6, 0.7), (7, 2.0), (8, 0.4)] {
            curves[0].bands[i] = crate::forecast::Band { drop: 20.0, hours };
            curves[1].bands[i] = crate::forecast::Band { drop: 20.0, hours };
        }
        let forecast = Forecast::new(5.0, curves);
        let mut previous = 0.0;
        for percent in 1..=100 {
            let status = Status::pair(bud(percent), bud(percent), None);
            let gauge = show(&status, &forecast, LOOKS).gauge.unwrap();
            let minutes = forecast.estimate(&status, 0.0).unwrap().minutes;
            assert_eq!(gauge.left as u32, Forecast::matches(minutes, 40.0).min(gauge.cells), "{percent}%");
            assert!(gauge.left >= previous && gauge.left <= gauge.cells as f32, "{percent}%");
            previous = gauge.left;
        }
        let full = show(&Status::pair(bud(100), bud(100), None), &forecast, LOOKS).gauge.unwrap();
        assert_eq!(full.left, full.cells as f32, "полный заряд заполняет шкалу целиком");
    }

    #[test]
    fn warns_before_and_at_the_end() {
        let v = view(bud(20), bud(20));
        assert_eq!((v.level, v.title.as_str()), (Level::LastMatch, "Хватит на одну игру"));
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
        assert_eq!((v.level, v.detail.as_str()), (Level::Charging, "На игру пока не хватит"));
        assert_eq!(v.parts[0].caption, "Заряжается");
    }

    #[test]
    fn words_agree_with_numbers() {
        let words: Vec<_> = [1, 2, 5, 11, 12, 21, 22].map(count).into();
        assert_eq!(words, ["1 игра", "2 игры", "5 игр", "11 игр", "12 игр", "21 игра", "22 игры"]);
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
