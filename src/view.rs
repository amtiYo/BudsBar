//! What to show: turns the state of the headphones into finished texts and colors. Knows nothing about windows.

use crate::forecast::{BANDS, Curve, Estimate, Forecast, Stretch};
use crate::lang::{Lang, fill};
use crate::models::{CaseShape, Form};
use crate::settings::{SecondLine, Seen, Settings};
use crate::status::{Charge, LEFT, Placement, RIGHT, Status, Unit, WHOLE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Headphones are not connected.
    Away,
    Charging,
    /// Taken off with enough charge: time stands still, nothing to do.
    Resting,
    /// Enough for two games or more.
    Good,
    /// Enough for one.
    LastMatch,
    /// Not enough even for one.
    Low,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Left,
    Right,
    /// Over-ear headphones, or a pair that only reports one common charge.
    Whole,
    Case(CaseShape),
}

/// What these headphones and their case look like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looks {
    pub form: Form,
    pub case: CaseShape,
}

/// What is going on while the charge is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    Away,
    Connecting,
    /// Connected, but they don't report the charge.
    Silent,
}

/// One item in the window: an earbud or the case.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub kind: Kind,
    pub percent: Option<u8>,
    pub caption: &'static str,
    pub charging: bool,
    /// Neither in the ear nor charging.
    pub idle: bool,
}

/// The bar, measured in games. It can't be cut by percentage: a battery drains unevenly,
/// so the pieces would differ in length although each one means one game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gauge {
    /// How many whole games a full charge lasts.
    pub cells: u32,
    /// Games left now, with a fraction. Never more than `cells`.
    pub left: f32,
}

impl Gauge {
    fn new(minutes: f32, full_minutes: f32, match_minutes: f32) -> Self {
        let cells = Forecast::matches(full_minutes, match_minutes).max(1);
        // The bar has exactly as many whole pieces as the title has games.
        let whole = Forecast::matches(minutes, match_minutes) as f32;
        Self { cells, left: (minutes / match_minutes).max(whole).min(cells as f32) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub level: Level,
    pub form: Form,
    /// Charge of the left and the right one from 0 to 1, and whether the earbud counts in the forecast.
    pub buds: [(f32, bool); 2],
    pub percent: Option<u8>,
    /// At least one earbud is in: there is someone to hear the signal.
    pub worn: bool,
    pub second: Option<String>,
    pub title: String,
    pub detail: String,
    pub gauge: Option<Gauge>,
    pub parts: Vec<Part>,
    pub footer: String,
    /// Data for the drain chart. None until some headphones are known.
    pub usage: Option<Usage>,
}

/// The chart: how long every ten percent of each battery lasts.
#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub batteries: Vec<Battery>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub name: &'static str,
    /// Bottom up: the first one is the last stretch, from 10% to zero.
    pub stretches: [Stretch; BANDS],
}

impl Battery {
    /// Minutes in the chosen stretch or in the whole charge.
    pub fn minutes(&self, band: Option<usize>) -> f32 {
        band.map_or(self.stretches.iter().map(|s| s.minutes).sum(), |b| self.stretches[b].minutes)
    }
}

impl Usage {
    fn new(forecast: &Forecast, status: Option<&Status>, lang: Lang) -> Self {
        let pair = match status.map(|s| s.charge) {
            Some(Charge::Pair(_)) => true,
            // The exact source may be busy while Windows reports one common charge, but each earbud is already known.
            _ => [LEFT, RIGHT].iter().any(|&side| forecast.curves[side] != Curve::default()),
        };
        let battery = |name, side| Battery { name, stretches: forecast.stretches(side) };
        Self {
            batteries: match pair {
                true => vec![battery(lang.left_bud, LEFT), battery(lang.right_bud, RIGHT)],
                false => vec![battery(lang.headphones, WHOLE)],
            },
        }
    }

    pub fn range(band: Option<usize>, lang: Lang) -> String {
        let (from, to) = band.map_or((100, 0), |b| (b * 10 + 10, b * 10));
        fill(lang.range, [("from", &lang.percent(from)), ("to", &lang.percent(to))])
    }

    pub fn note(&self, band: Option<usize>, lang: Lang) -> String {
        let measured = |s: &Stretch| s.measured;
        let shown = |b: &Battery| band.map_or(b.stretches.iter().all(measured), |i| measured(&b.stretches[i]));
        if self.batteries.iter().all(shown) {
            let percent = if band.is_some() { 10.0 } else { 100.0 };
            let rates: Vec<_> = self.batteries.iter().map(|b| rate(percent * 60.0 / b.minutes(band), lang)).collect();
            let rates = match &rates[..] {
                [left, right] => fill(lang.two_rates, [("left", left), ("right", right)]),
                rates => rates.concat(),
            };
            return fill(lang.drain, [("rate", &rates)]);
        }
        match band {
            Some(_) => lang.little_data,
            None if self.batteries.iter().any(|b| b.stretches.iter().any(measured)) => lang.empty_bar,
            None => lang.from_specs,
        }
        .into()
    }
}

/// What headphones with a known charge are doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doing {
    /// At least one is in the ear, the charge goes down.
    Playing,
    Charging,
    /// Taken off and lying around: they hardly drain, so there is no end time.
    Off,
    /// In the case, but already full, or the case itself is empty.
    InCase,
}

impl Doing {
    fn of(status: &Status) -> Self {
        let any = |test: fn(&Unit) -> bool| status.units().any(|(_, u)| u.present() && test(&u));
        if status.worn() {
            Self::Playing
        } else if any(|u| u.placement == Placement::Out && !u.charging) {
            Self::Off
        } else if any(|u| u.charging) {
            Self::Charging
        } else {
            Self::InCase
        }
    }
}

pub struct Input<'a> {
    pub lang: Lang,
    pub looks: Looks,
    pub waiting: Waiting,
    pub status: Option<&'a Status>,
    pub estimate: Option<Estimate>,
    pub case: Option<u8>,
    pub last_seen: Option<Seen>,
    pub forecast: &'a Forecast,
    pub settings: &'a Settings,
    /// Seconds since 1970.
    pub now: f64,
    /// Local time: minutes since midnight, with a fraction.
    pub clock: f32,
    /// Writes a time of day, given in minutes since midnight, the way the region does: 19:23 or 7:23 PM.
    pub tell: fn(u32) -> String,
}

pub fn build(input: &Input) -> View {
    let (Some(status), Some(estimate)) = (input.status, input.estimate) else {
        return waiting(input);
    };

    let lang = input.lang;
    let match_minutes = input.settings.match_minutes as f32;
    let matches = Forecast::matches(estimate.minutes, match_minutes);
    let doing = Doing::of(status);
    let any_worn = doing == Doing::Playing;
    // Low charge matters for headphones on the desk too: it is the best time to charge them.
    let level = match (doing, matches) {
        (Doing::Charging, _) => Level::Charging,
        (_, 0) => Level::Low,
        (_, 1) => Level::LastMatch,
        (Doing::Playing, _) => Level::Good,
        _ => Level::Resting,
    };
    let drain = if any_worn { lang.drain } else { lang.usual_drain };

    View {
        level,
        form: input.looks.form,
        buds: match status.charge {
            Charge::Pair(pair) => pair,
            Charge::Whole(unit) => [unit; 2],
        }
        .map(|u| (u.percent as f32 / 100.0, u.present() && (u.worn() || !any_worn && level != Level::Resting))),
        percent: Some(estimate.percent),
        worn: any_worn,
        // The gray icon already says that they are off, no need to write it.
        second: match input.settings.second_line {
            _ if doing == Doing::Charging => Some(lang.charging_short.into()),
            SecondLine::Matches if matches == 0 => Some(lang.charge_now.into()),
            SecondLine::Matches => Some(lang.count(lang.games, matches)),
            SecondLine::Time => Some(lang.duration_short(estimate.minutes)),
            SecondLine::Nothing => None,
        },
        title: match doing {
            Doing::Charging => lang.charging.into(),
            Doing::Off => lang.taken_off.into(),
            Doing::InCase => lang.in_case.into(),
            Doing::Playing => enough(matches, lang),
        },
        detail: lang.sentence(detail(&estimate, matches, doing, input)),
        gauge: Some(Gauge::new(estimate.minutes, input.forecast.full_minutes(estimate.side), match_minutes)),
        parts: parts(status, input),
        footer: fill(drain, [("rate", &about(rate(estimate.rate, lang), &estimate, lang))]),
        usage: Some(Usage::new(input.forecast, input.status, lang)),
    }
}

/// Decides when to give the signal: once per discharge, not on every wobble of the forecast.
#[derive(Default)]
pub struct Alarm {
    fired_at: Option<u8>,
}

impl Alarm {
    /// How much the charge has to grow before the signal is armed again.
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
    let lang = input.lang;
    let (title, detail) = match input.waiting {
        Waiting::Connecting => (lang.connecting, lang.connecting_hint.into()),
        Waiting::Silent => (lang.unknown, lang.unknown_hint.into()),
        Waiting::Away => {
            let detail = match input.last_seen {
                Some(seen) => {
                    let (percent, ago) = (lang.percent(seen.percent), lang.ago(input.now - seen.at));
                    lang.sentence(fill(lang.last_seen, [("percent", &percent), ("ago", &ago)]))
                }
                None => lang.away_hint.into(),
            };
            (lang.away, detail)
        }
    };
    View {
        level: Level::Away,
        form: input.looks.form,
        buds: [(0.0, false); 2],
        percent: None,
        worn: false,
        second: None,
        title: title.into(),
        detail,
        gauge: None,
        parts: Vec::new(),
        footer: input.case.map_or(String::new(), |c| fill(lang.case_was, [("percent", &lang.percent(c))])),
        usage: input.last_seen.map(|_| Usage::new(input.forecast, None, lang)),
    }
}

fn enough(matches: u32, lang: Lang) -> String {
    match matches {
        0 => lang.not_enough.into(),
        1 => lang.enough_for_one.into(),
        n => lang.count(lang.enough, n),
    }
}

/// While the forecast is rough, every number derived from it says so.
fn about(value: String, e: &Estimate, lang: Lang) -> String {
    if e.trusted { value } else { fill(lang.about, [("n", &value)]) }
}

fn detail(e: &Estimate, matches: u32, doing: Doing, input: &Input) -> String {
    let lang = input.lang;
    let exact = lang.duration(e.minutes);
    let time = about(exact.clone(), e, lang);
    match (doing, matches) {
        (Doing::Charging, 0) => lang.not_yet.into(),
        (Doing::Charging, 1) => lang.already_for_one.into(),
        (Doing::Charging, n) => lang.count(lang.already, n),
        (Doing::Off, 0) => lang.charge_while_off.into(),
        (Doing::InCase, 0) => lang.not_enough.into(),
        // When they run out depends on when they are put on again: a time of day would be a lie here.
        (Doing::Off | Doing::InCase, n) => fill(lang.enough_with_time, [("enough", &enough(n, lang)), ("time", &time)]),
        (Doing::Playing, 0) => fill(lang.charge_soon, [("time", &exact)]),
        // Over-ear headphones last a day and longer, a time of day would only confuse.
        (Doing::Playing, _) if e.minutes >= 12.0 * 60.0 => fill(lang.left, [("time", &time)]),
        (Doing::Playing, _) => {
            let end = (input.clock + e.minutes) as u32 % (24 * 60);
            fill(lang.left_until, [("time", &time), ("clock", &(input.tell)(end))])
        }
    }
}

fn parts(status: &Status, input: &Input) -> Vec<Part> {
    let part = |kind, unit| part(kind, unit, input.lang);
    let mut parts = match status.charge {
        Charge::Pair([left, right]) => vec![part(Kind::Left, left), part(Kind::Right, right)],
        Charge::Whole(unit) => vec![part(Kind::Whole, unit)],
    };
    if input.looks.form != Form::OverEar && input.case.is_some() {
        let kind = Kind::Case(input.looks.case);
        parts.push(Part { kind, percent: input.case, caption: input.lang.case, charging: false, idle: false });
    }
    parts
}

fn part(kind: Kind, unit: Unit, lang: Lang) -> Part {
    // Left and right are clear from the place and the shape, so the caption only tells what is unusual.
    let caption = match unit.placement {
        _ if unit.charging => lang.bud_charging,
        _ if kind == Kind::Whole => lang.headphones,
        Placement::Worn if kind == Kind::Left => lang.left_bud,
        Placement::Worn => lang.right_bud,
        Placement::Out => lang.bud_out,
        Placement::InCase => lang.bud_in_case,
        Placement::Offline => lang.bud_offline,
    };
    Part {
        kind,
        percent: unit.present().then_some(unit.percent),
        caption,
        charging: unit.charging,
        idle: !unit.worn() && !unit.charging,
    }
}

/// Over-ear headphones use 2–3% an hour: whole percents are too coarse for them.
fn rate(per_hour: f32, lang: Lang) -> String {
    let n = if per_hour < 9.5 { format!("{per_hour:.1}").replace('.', lang.decimal) } else { format!("{per_hour:.0}") };
    lang.percent(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forecast::Band;

    const LOOKS: Looks = Looks { form: Form::Bean, case: CaseShape::Square };

    fn bud(percent: u8) -> Unit {
        Unit { percent, placement: Placement::Worn, charging: false }
    }

    fn tell(minutes: u32) -> String {
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }

    fn show_in(lang: Lang, status: &Status, forecast: &Forecast, looks: Looks) -> View {
        build(&Input {
            lang,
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
            tell,
        })
    }

    fn show(status: &Status, forecast: &Forecast, looks: Looks) -> View {
        show_in(Lang::ENGLISH, status, forecast, looks)
    }

    fn view(left: Unit, right: Unit) -> View {
        show(&Status::pair(left, right, None), &Forecast::default(), LOOKS)
    }

    #[test]
    fn full_size_headphones_have_one_battery() {
        let looks = Looks { form: Form::OverEar, case: CaseShape::Pocket };
        let v = show(&Status::whole(80), &Forecast::new(30.0, Default::default()), looks);
        assert_eq!((v.level, v.percent, v.title.as_str()), (Level::Good, Some(80), "Enough for 36 games"));
        assert_eq!((v.detail.as_str(), v.footer.as_str()), ("About 24 h left", "Uses about 3.3% an hour"));
        assert_eq!(v.parts.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Whole], "they have no case");
    }

    #[test]
    fn says_how_many_matches() {
        // 20% an hour, 40 minutes a game: 61% is 183 minutes, which is 4 games.
        let v = view(bud(61), bud(90));
        assert_eq!((v.level, v.percent, v.second.as_deref()), (Level::Good, Some(61), Some("4 games")));
        assert_eq!(v.title, "Enough for 4 games");
        assert_eq!(v.detail, "About 3 h 3 min left, until 19:23");
        assert_eq!(v.footer, "Uses about 20% an hour");
    }

    #[test]
    fn every_language_builds_whole_sentences() {
        let status = Status::pair(bud(61), bud(90), None);
        let say = |tag| {
            let v = show_in(Lang::find(tag).unwrap(), &status, &Forecast::default(), LOOKS);
            [v.title, v.detail, v.footer]
        };
        assert_eq!(say("ru"), ["Хватит на 4 игры", "Ещё примерно 3 ч 3 мин, до 19:23", "Расход примерно 20% в час"]);
        assert_eq!(
            say("uk"),
            ["Вистачить на 4 гри", "Ще приблизно 3 год 3 хв, до 19:23", "Витрата приблизно 20% на годину"]
        );
        assert_eq!(
            say("de"),
            ["Reicht für 4 Spiele", "Noch etwa 3 Std. 3 Min., bis 19:23", "Verbrauch etwa 20\u{a0}% pro Stunde"]
        );
        for lang in Lang::all() {
            let v = show_in(lang, &status, &Forecast::default(), LOOKS);
            let texts = [v.title, v.detail, v.footer, v.second.unwrap(), Usage::range(Some(3), lang)];
            assert!(texts.iter().all(|t| !t.contains(['{', '}'])), "{}: {texts:?}", lang.tag);
        }
    }

    #[test]
    fn gauge_counts_the_same_matches_as_the_title() {
        // The top and the middle of the charge drain at different speeds.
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
        assert_eq!(full.left, full.cells as f32, "a full charge fills the whole bar");
    }

    #[test]
    fn warns_before_and_at_the_end() {
        let v = view(bud(20), bud(20));
        assert_eq!((v.level, v.title.as_str()), (Level::LastMatch, "Enough for one game"));
        let v = view(bud(10), bud(30));
        assert_eq!((v.level, v.second.as_deref()), (Level::Low, Some("charge now")));
        assert_eq!(v.detail, "30 min left, better charge now");
    }

    #[test]
    fn charging_in_case_does_not_alarm() {
        let mut low = bud(12);
        low.placement = Placement::InCase;
        low.charging = true;
        let v = view(low, low);
        assert_eq!((v.level, v.detail.as_str()), (Level::Charging, "Not enough for a game yet"));
        assert_eq!(v.parts[0].caption, "Charging");
    }

    fn placed(percent: u8, placement: Placement, charging: bool) -> Unit {
        Unit { percent, placement, charging }
    }

    #[test]
    fn both_off_means_time_stands_still() {
        let out = |percent| placed(percent, Placement::Out, false);
        let v = view(out(61), out(90));
        assert_eq!((v.level, v.percent, v.second.as_deref()), (Level::Resting, Some(61), Some("4 games")));
        assert_eq!((v.title.as_str(), v.detail.as_str()), ("Taken off", "Enough for 4 games, about 3 h 3 min"));
        assert_eq!(v.footer, "Usually uses about 20% an hour");
        assert_eq!(v.buds.map(|b| b.1), [false, false], "both are gray");
        // Low charge: a good time to charge them, but there is nobody to beep at.
        let v = view(out(10), out(30));
        assert_eq!((v.level, v.second.as_deref()), (Level::Low, Some("charge now")));
        assert_eq!(v.detail, "Not enough for a game, time to charge");
        assert!(!Alarm::default().check(&v));
        // One is in the ear: playing as usual.
        let v = view(bud(61), out(20));
        assert_eq!((v.level, v.title.as_str()), (Level::Good, "Enough for 4 games"));
        assert_eq!((v.parts[0].idle, v.parts[1].idle), (false, true));
    }

    #[test]
    fn in_case_is_not_always_charging() {
        let full = placed(100, Placement::InCase, false);
        let filling = placed(80, Placement::InCase, true);
        let v = view(full, full);
        assert_eq!((v.level, v.title.as_str(), v.second.as_deref()), (Level::Resting, "In the case", Some("7 games")));
        // One is full already, the other is not.
        assert_eq!(view(full, filling).title, "Charging");
        // One on the desk, one in the case: the pair is not charging, the captions tell the rest.
        let v = view(placed(40, Placement::Out, false), filling);
        assert_eq!((v.title.as_str(), v.parts[0].caption, v.parts[1].caption), ("Taken off", "Not in ear", "Charging"));
    }

    #[test]
    fn end_time_stands_still_while_minutes_go() {
        let forecast = Forecast::default();
        let settings = Settings::default();
        let status = Status::pair(bud(50), bud(50), None);
        let detail = |minutes, clock| {
            let estimate = Estimate { percent: 50, minutes, rate: 25.0, trusted: true, side: 0 };
            build(&Input {
                lang: Lang::ENGLISH,
                looks: LOOKS,
                waiting: Waiting::Away,
                status: Some(&status),
                estimate: Some(estimate),
                case: None,
                last_seen: None,
                forecast: &forecast,
                settings: &settings,
                now: 0.0,
                clock,
                tell,
            })
            .detail
        };
        assert_eq!(detail(251.0, 601.9), "4 h 11 min left, until 14:12");
        assert_eq!(detail(250.0, 602.9), "4 h 10 min left, until 14:12");
        assert_eq!(detail(120.0, 23.0 * 60.0), "2 h left, until 01:00");
    }

    #[test]
    fn alarm_fires_once_per_discharge() {
        let mut alarm = Alarm::default();
        let mut at = |p: u8| alarm.check(&view(bud(p), bud(p)));
        assert_eq!([15, 13, 12, 14, 11].map(&mut at), [false, true, false, false, false]);
        // Charged and drained again.
        assert_eq!([60, 12].map(&mut at), [false, true]);
        let mut out = bud(5);
        out.placement = Placement::Out;
        assert!(!Alarm::default().check(&view(out, out)), "headphones on the desk, nobody to beep at");
    }

    /// The chart shows exactly what the time on the widget is made of.
    #[test]
    fn usage_adds_up_to_the_forecast() {
        const EN: Lang = Lang::ENGLISH;
        let mut forecast = Forecast::default();
        let usage = |f: &Forecast| show(&Status::pair(bud(80), bud(80), None), f, LOOKS).usage.unwrap();
        let fresh = usage(&forecast);
        assert_eq!(fresh.batteries.iter().map(|b| b.name).collect::<Vec<_>>(), ["Left", "Right"]);
        assert_eq!(fresh.note(None, EN), "From the specs for now, will adjust");

        // The last ten percent of the left one go in 12 minutes, the rest has not been seen yet.
        forecast.curves[LEFT].bands[0] = Band { drop: 40.0, hours: 0.8 };
        let some = usage(&forecast);
        let left = &some.batteries[0];
        assert!((left.minutes(None) - forecast.full_minutes(LEFT)).abs() < 0.01);
        assert!(left.minutes(Some(0)) < 16.0 && left.stretches[0].measured && !left.stretches[1].measured);
        assert_eq!(some.note(None, EN), "Empty bar: little data yet");
        assert_eq!(some.note(Some(0), EN), "Little data yet, this is a guess", "nothing is known about the right one");

        for side in [LEFT, RIGHT] {
            forecast.curves[side].bands = [Band { drop: 15.0, hours: 1.0 }; BANDS];
        }
        assert_eq!(usage(&forecast).note(Some(4), EN), "Uses 15% and 15% an hour");
        assert_eq!(
            [None, Some(0), Some(9)].map(|b| Usage::range(b, EN)),
            ["From 100% to 0%", "From 10% to 0%", "From 100% to 90%"]
        );
    }

    #[test]
    fn usage_stays_when_headphones_are_away() {
        let mut forecast = Forecast::default();
        let settings = Settings::default();
        let away = |forecast: &Forecast, last_seen| {
            build(&Input {
                lang: Lang::ENGLISH,
                looks: LOOKS,
                waiting: Waiting::Away,
                status: None,
                estimate: None,
                case: None,
                last_seen,
                forecast,
                settings: &settings,
                now: 0.0,
                clock: 0.0,
                tell,
            })
            .usage
        };
        assert_eq!(away(&forecast, None), None, "there is nothing to show yet");
        let seen = Some(Seen { percent: 42, at: 0.0 });
        assert_eq!(away(&forecast, seen).unwrap().batteries[0].name, "Headphones");
        forecast.curves[RIGHT].bands[5] = Band { drop: 10.0, hours: 0.7 };
        assert_eq!(away(&forecast, seen).unwrap().batteries.len(), 2);
    }
}
