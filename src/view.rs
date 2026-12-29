//! What to show: turns the state of the headphones into finished texts and colors. Knows nothing about windows.

use crate::forecast::{BANDS, Curve, Estimate, Forecast, Stretch};
use crate::lang::{Lang, fill};
use crate::models::{CaseShape, Form};
use crate::refill::Refilled;
use crate::settings::{Percents, SecondLine, Seen, Settings};
use crate::status::{Charge, LEFT, Placement, RIGHT, Status, Unit, WHOLE};
use crate::wear::Wear;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Headphones are not connected.
    Away,
    Charging,
    /// Taken off with enough charge: time stands still, nothing to do.
    Resting,
    /// Enough for two games or more, or for twice the time of the warning.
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

/// The bar, measured in games or in hours. It can't be cut by percentage: a battery drains unevenly,
/// so the pieces would differ in length although each one means the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gauge {
    /// How many whole games or hours a full charge lasts.
    pub cells: u32,
    /// How many are left now, with a fraction. Never more than `cells`.
    pub left: f32,
}

impl Gauge {
    fn new(minutes: f32, full_minutes: f32, piece: f32) -> Self {
        let cells = Forecast::matches(full_minutes, piece).max(1);
        // The bar has exactly as many whole pieces as the title has games.
        let whole = Forecast::matches(minutes, piece) as f32;
        Self { cells, left: (minutes / piece).max(whole).min(cells as f32) }
    }
}

/// Earbuds further apart than this, in percent, get a color each. Closer ones share the color of the weaker:
/// they run out almost together, and two colors would only flicker around a threshold.
const APART: u8 = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// Of the headphones as a whole: the earbud that runs out first decides.
    pub level: Level,
    /// Of the left and the right one. They differ from `level` only when the charges are far apart.
    pub levels: [Level; 2],
    pub form: Form,
    /// Charge of the left and the right one from 0 to 1, and whether the earbud counts in the forecast.
    pub buds: [(f32, bool); 2],
    pub percent: Option<u8>,
    /// At least one earbud is in: there is someone to hear the signal.
    pub worn: bool,
    /// The lines on the widget. There is always `percent` for those who can't see them.
    pub first: Option<String>,
    pub second: Option<String>,
    pub title: String,
    pub detail: String,
    pub gauge: Option<Gauge>,
    pub parts: Vec<Part>,
    pub footer: String,
    /// Data for the drain chart. None until some headphones are known.
    pub usage: Option<Usage>,
}

impl View {
    /// Itself with the charge somewhere on the way to another state: a new change goes on from what is seen.
    pub fn toward(&self, to: &Self, done: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * done;
        let mut seen = to.clone();
        for (bud, from) in seen.buds.iter_mut().zip(self.buds) {
            bud.0 = mix(from.0, bud.0);
        }
        if let (Some(gauge), Some(from)) = (&mut seen.gauge, self.gauge)
            && gauge.cells == from.cells
        {
            gauge.left = mix(from.left, gauge.left);
        }
        seen
    }
}

/// The chart: how long every ten percent of each battery lasts.
#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub batteries: Vec<Battery>,
    /// How the battery life has changed over the months. None until there is something to compare.
    pub wear: Option<String>,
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
    fn new(input: &Input, status: Option<&Status>) -> Self {
        let (forecast, lang) = (input.forecast, input.lang);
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
            wear: input.wear.and_then(|w| worn_out(w, pair, lang)),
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

/// "Battery life over 6 months: −12% and −5%".
fn worn_out(wear: &Wear, pair: bool, lang: Lang) -> Option<String> {
    let say = |percent: i32| {
        let sign = match percent {
            ..0 => "−",
            0 => "",
            1.. => "+",
        };
        lang.percent(format!("{sign}{}", percent.abs()))
    };
    let (months, change) = if pair {
        let change = wear.change([LEFT, RIGHT])?;
        let [left, right] = change.percent.map(say);
        (change.months, fill(lang.two_rates, [("left", &left), ("right", &right)]))
    } else {
        let change = wear.change([WHOLE])?;
        (change.months, say(change.percent[0]))
    };
    Some(fill(lang.wear, [("n", &months.to_string()), ("change", &change)]))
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
    /// The headphones charge in the case: what is there now, by our own count.
    pub refilled: Option<Refilled>,
    pub wear: Option<&'a Wear>,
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
    let settings = input.settings;
    let matches = Forecast::matches(estimate.minutes, settings.enough_minutes() as f32);
    let doing = Doing::of(status);
    let any_worn = doing == Doing::Playing;
    // Low charge matters for headphones on the desk too: it is the best time to charge them.
    let level_for = |matches| match (doing, matches) {
        (Doing::Charging, _) => Level::Charging,
        (_, 0) => Level::Low,
        (_, 1) => Level::LastMatch,
        (Doing::Playing, _) => Level::Good,
        _ => Level::Resting,
    };
    let level = level_for(matches);
    let units = match status.charge {
        Charge::Pair(pair) => pair,
        Charge::Whole(unit) => [unit; 2],
    };
    let apart = units.iter().all(Unit::present) && units[0].percent.abs_diff(units[1].percent) >= APART;
    let levels = [LEFT, RIGHT].map(|side| {
        if !apart || side == estimate.side {
            return level;
        }
        let minutes = input.forecast.minutes_left(side, units[side].percent);
        // The other one is never worse than the one that runs out first.
        level_for(Forecast::matches(minutes, settings.enough_minutes() as f32).max(matches))
    });
    let drain = if any_worn { lang.drain } else { lang.usual_drain };
    let (percents, to_full) = match doing {
        Doing::Charging => while_charging(input.refilled.and_then(|r| r.minutes), input),
        _ => (settings.percents, None),
    };

    View {
        level,
        levels,
        form: input.looks.form,
        buds: [LEFT, RIGHT].map(|side| {
            let u = units[side];
            let counts = u.worn() || !any_worn && levels[side] != Level::Resting;
            (u.percent as f32 / 100.0, u.present() && counts)
        }),
        percent: Some(estimate.percent),
        worn: any_worn,
        first: match (percents, status.charge) {
            (Percents::Nothing, _) => None,
            (Percents::Both, Charge::Pair([left, right])) if left.present() && right.present() => {
                Some(lang.percent(format!("{}  {}", left.percent, right.percent)))
            }
            _ => Some(lang.percent(estimate.percent)),
        },
        // The gray icon already says that they are off, no need to write it.
        second: match settings.second() {
            SecondLine::Nothing => None,
            // The green icon says that they charge.
            _ if doing == Doing::Charging => to_full,
            SecondLine::Matches if matches == 0 => Some(lang.charge_now.into()),
            SecondLine::Matches => Some(lang.count(lang.words(settings.activity).count, matches)),
            SecondLine::Time => Some(lang.duration_short(estimate.minutes)),
        },
        title: match doing {
            Doing::Charging => lang.charging.into(),
            Doing::Off => lang.taken_off.into(),
            Doing::InCase => lang.in_case.into(),
            Doing::Playing if settings.in_time => fill(lang.time_left, [("time", &lang.duration(estimate.minutes))]),
            Doing::Playing => enough(matches, input),
        },
        detail: lang.sentence(match settings.in_time {
            true => detail_in_time(&estimate, matches, doing, input),
            false => detail(&estimate, matches, doing, input),
        }),
        gauge: Some(Gauge::new(
            estimate.minutes,
            input.forecast.full_minutes(estimate.side),
            if settings.in_time { 60.0 } else { settings.length() as f32 },
        )),
        parts: parts(status, input),
        footer: match input.refilled.and_then(|r| r.minutes) {
            Some(minutes) if doing == Doing::Charging => full_at(minutes, input),
            _ => fill(drain, [("rate", &about(rate(estimate.rate, lang), &estimate, lang))]),
        },
        usage: Some(Usage::new(input, input.status)),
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
            if let Some(refilled) = input.refilled {
                return filling(refilled, input);
            }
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
        levels: [Level::Away; 2],
        form: input.looks.form,
        buds: [(0.0, false); 2],
        percent: None,
        worn: false,
        first: None,
        second: None,
        title: title.into(),
        detail,
        gauge: None,
        parts: Vec::new(),
        footer: case_was(input),
        usage: input.last_seen.map(|_| Usage::new(input, None)),
    }
}

/// What the widget shows while they charge: the chosen charge, or without it the time until both are full.
/// Until that time is known the charge takes its place.
fn while_charging(minutes: Option<f32>, input: &Input) -> (Percents, Option<String>) {
    match (input.settings.percents, minutes) {
        (Percents::Nothing, _) if input.settings.second() == SecondLine::Nothing => (Percents::Nothing, None),
        (Percents::Nothing, Some(minutes)) => {
            (Percents::Nothing, Some(format!("~{}", input.lang.duration_short(minutes.max(1.0)))))
        }
        (Percents::Nothing, None) => (Percents::Both, None),
        (chosen, _) => (chosen, None),
    }
}

/// They charge in the closed case and are silent: the charge by our own count is what matters here.
fn filling(refilled: Refilled, input: &Input) -> View {
    let lang = input.lang;
    let [left, right] = refilled.percents;
    // The sign goes outside: in Turkish the percent sign stands first.
    let about = |percent| format!("~{}", lang.percent(percent));
    let (shown, second) = while_charging(refilled.minutes, input);
    View {
        buds: refilled.percents.map(|p| (p as f32 / 100.0, true)),
        percent: Some(refilled.lower()),
        first: match shown {
            Percents::Nothing => None,
            Percents::Both if left != right => Some(format!("~{}", lang.percent(format!("{left}  ~{right}")))),
            _ => Some(about(refilled.lower())),
        },
        second,
        title: match left == right {
            true => about(left),
            false => fill(lang.two_rates, [("left", &about(left)), ("right", &about(right))]),
        },
        detail: refilled.minutes.map_or(lang.in_case.into(), |minutes| full_at(minutes, input)),
        ..waiting(&Input { refilled: None, ..*input })
    }
}

fn case_was(input: &Input) -> String {
    let lang = input.lang;
    input.case.map_or(String::new(), |case| fill(lang.case_was, [("percent", &lang.percent(case))]))
}

fn enough(matches: u32, input: &Input) -> String {
    let text = if matches == 0 { input.lang.not_enough } else { input.lang.enough };
    input.lang.pieces(text, input.settings.activity, matches)
}

/// While the forecast is rough, every number derived from it says so.
fn about(value: String, e: &Estimate, lang: Lang) -> String {
    if e.trusted { value } else { fill(lang.about, [("n", &value)]) }
}

fn detail(e: &Estimate, matches: u32, doing: Doing, input: &Input) -> String {
    let lang = input.lang;
    let exact = lang.duration(e.minutes);
    let time = about(exact.clone(), e, lang);
    let say = |text| lang.pieces(text, input.settings.activity, matches);
    match (doing, matches) {
        (Doing::Charging, 0) => say(lang.not_yet),
        (Doing::Charging, _) => say(lang.already),
        (Doing::Off, 0) => say(lang.charge_while_off),
        (Doing::InCase, 0) => say(lang.not_enough),
        // When they run out depends on when they are put on again: a time of day would be a lie here.
        (Doing::Off | Doing::InCase, _) => {
            fill(lang.enough_with_time, [("enough", &say(lang.enough)), ("time", &time)])
        }
        (Doing::Playing, 0) => fill(lang.charge_soon, [("time", &exact)]),
        // Over-ear headphones last a day and longer, a time of day would only confuse.
        (Doing::Playing, _) if e.minutes >= 12.0 * 60.0 => fill(lang.left, [("time", &time)]),
        (Doing::Playing, _) => fill(lang.left_until, [("time", &time), ("clock", &end(e, input))]),
    }
}

/// The same for those who count in time. The title of playing headphones already tells the time.
fn detail_in_time(e: &Estimate, matches: u32, doing: Doing, input: &Input) -> String {
    let lang = input.lang;
    let exact = lang.duration(e.minutes);
    let time = about(exact.clone(), e, lang);
    match (doing, matches) {
        (Doing::Charging, _) => fill(lang.already_time, [("time", &time)]),
        (Doing::Off, 0) => fill(lang.charge_soon, [("time", &exact)]),
        (Doing::Off | Doing::InCase, _) => fill(lang.left, [("time", &time)]),
        // Over-ear headphones last a day and longer, a time of day would only confuse.
        (Doing::Playing, _) if e.minutes >= 12.0 * 60.0 => {
            let full = lang.duration(input.forecast.full_minutes(e.side));
            fill(lang.full_charge, [("time", &about(full, e, lang))])
        }
        (Doing::Playing, _) => {
            let text = match matches {
                0 => lang.charge_by,
                _ if e.trusted => lang.until,
                _ => lang.until_about,
            };
            fill(text, [("clock", &end(e, input))])
        }
    }
}

/// The time of day when the charge runs out.
fn end(e: &Estimate, input: &Input) -> String {
    clock_in(e.minutes, input)
}

fn full_at(minutes: f32, input: &Input) -> String {
    fill(input.lang.full_at, [("clock", &clock_in(minutes, input))])
}

fn clock_in(minutes: f32, input: &Input) -> String {
    (input.tell)((input.clock + minutes) as u32 % (24 * 60))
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
    use crate::wear::Mark;

    const LOOKS: Looks = Looks { form: Form::Bean, case: CaseShape::Square };

    fn bud(percent: u8) -> Unit {
        Unit { percent, placement: Placement::Worn, charging: false }
    }

    fn tell(minutes: u32) -> String {
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }

    fn show_in(lang: Lang, status: &Status, forecast: &Forecast, looks: Looks) -> View {
        show_with(lang, status, forecast, looks, &Settings { in_time: false, ..Default::default() })
    }

    fn show_with(lang: Lang, status: &Status, forecast: &Forecast, looks: Looks, settings: &Settings) -> View {
        build(&Input {
            lang,
            looks,
            waiting: Waiting::Away,
            status: Some(status),
            estimate: forecast.estimate(status, 0.0),
            case: Some(64),
            last_seen: None,
            refilled: None,
            wear: None,
            forecast,
            settings,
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
        assert_eq!((v.detail.as_str(), v.footer.as_str()), ("About 24 h left", "Drain: about 3.3% per hour"));
        assert_eq!(v.parts.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Whole], "they have no case");
    }

    #[test]
    fn says_how_many_matches() {
        // 20% an hour, 40 minutes a game: 61% is 183 minutes, which is 4 games.
        let v = view(bud(61), bud(90));
        assert_eq!((v.level, v.percent, v.second.as_deref()), (Level::Good, Some(61), Some("4 games")));
        assert_eq!(v.title, "Enough for 4 games");
        assert_eq!(v.detail, "About 3 h 3 min left, until 19:23");
        assert_eq!(v.footer, "Drain: about 20% per hour");
    }

    #[test]
    fn counts_in_time() {
        let forecast = Forecast::default();
        let show = |status: &Status| show_with(Lang::ENGLISH, status, &forecast, LOOKS, &Settings::default());
        let say = |status: &Status| {
            let v = show(status);
            (v.level, v.title, v.detail, v.second.unwrap_or_default())
        };
        let line = |level, title: &str, detail: &str, second: &str| (level, title.into(), detail.into(), second.into());
        // 20% an hour: five hours in a full charge, five pieces of the bar.
        let status = Status::pair(bud(61), bud(90), None);
        assert_eq!(say(&status), line(Level::Good, "3 h 3 min left", "Until about 19:23", "3 h 3 m"));
        let gauge = show(&status).gauge.unwrap();
        assert_eq!((gauge.cells, (gauge.left * 60.0).round()), (5, 183.0));
        // It warns half an hour before the end, and gets yellow an hour before it.
        let low = |percent| Status::pair(bud(percent), bud(percent), None);
        assert_eq!(say(&low(18)).0, Level::LastMatch);
        let detail = "Charging recommended, lasts until 16:47";
        assert_eq!(say(&low(9)), line(Level::Low, "27 min left", detail, "27 min"));

        let both = |unit| Status::pair(unit, unit, None);
        let off = |percent| both(placed(percent, Placement::Out, false));
        assert_eq!(say(&off(61)), line(Level::Resting, "Taken off", "About 3 h 3 min left", "3 h 3 m"));
        assert_eq!(say(&off(9)).2, "27 min left, charging recommended");
        let filling = both(placed(40, Placement::InCase, true));
        assert_eq!(say(&filling).2, "Enough for about 2 h");
    }

    #[test]
    fn widget_shows_the_chosen_percentages() {
        let show = |status: &Status, percents| {
            let settings = Settings { percents, ..Default::default() };
            let v = show_with(Lang::ENGLISH, status, &Forecast::default(), LOOKS, &settings);
            (v.first, v.percent)
        };
        let pair = Status::pair(bud(61), bud(90), None);
        assert_eq!(show(&pair, Percents::One), (Some("61%".into()), Some(61)));
        assert_eq!(show(&pair, Percents::Both), (Some("61  90%".into()), Some(61)));
        assert_eq!(show(&pair, Percents::Nothing), (None, Some(61)));
        // There is nothing to put on the other side of the dot.
        assert_eq!(show(&Status::whole(70), Percents::Both).0, Some("70%".into()));
        let gone = Unit { placement: Placement::Offline, ..bud(0) };
        assert_eq!(show(&Status::pair(bud(61), gone, None), Percents::Both).0, Some("61%".into()));
    }

    #[test]
    fn widget_shows_the_charge_or_the_time_while_charging() {
        let inside = |percent| Unit { percent, placement: Placement::InCase, charging: true };
        let status = Status::pair(inside(41), inside(38), None);
        let (forecast, refilled) = (Forecast::default(), Some(Refilled { percents: [65, 53], minutes: Some(25.0) }));
        let show = |refilled, percents, second_line| {
            let settings = Settings { percents, second_line, ..Default::default() };
            let away = Input {
                lang: Lang::ENGLISH,
                looks: LOOKS,
                waiting: Waiting::Away,
                status: None,
                estimate: None,
                case: None,
                last_seen: None,
                refilled,
                wear: None,
                forecast: &forecast,
                settings: &settings,
                now: 0.0,
                clock: 0.0,
                tell,
            };
            let open = Input { status: Some(&status), estimate: forecast.estimate(&status, 0.0), ..away };
            [&open, &away].map(build).map(|v| match (v.first, v.second) {
                (Some(_), Some(_)) => panic!("one line is enough"),
                (first, second) => first.or(second).unwrap_or_default(),
            })
        };
        let full = Some(Refilled { percents: [100; 2], minutes: None });
        assert_eq!(show(refilled, Percents::One, SecondLine::Time), ["38%", "~53%"]);
        assert_eq!(show(refilled, Percents::Both, SecondLine::Time), ["41  38%", "~65  ~53%"]);
        assert_eq!(show(refilled, Percents::Nothing, SecondLine::Time), ["~25 min"; 2]);
        assert_eq!(show(full, Percents::Nothing, SecondLine::Time), ["41  38%", "~100%"], "no time to tell");
        assert_eq!(show(refilled, Percents::Nothing, SecondLine::Nothing), ["", ""], "only the icon is wanted");
    }

    #[test]
    fn every_language_builds_whole_sentences() {
        let status = Status::pair(bud(61), bud(90), None);
        let say = |tag| {
            let v = show_in(Lang::find(tag).unwrap(), &status, &Forecast::default(), LOOKS);
            [v.title, v.detail, v.footer]
        };
        assert_eq!(
            say("ru"),
            ["Хватит на 4 игры", "Осталось примерно 3 ч 3 мин, до 19:23", "Расход примерно 20% в час"]
        );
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
            let v = show_with(lang, &status, &Forecast::default(), LOOKS, &Settings::default());
            let texts = [v.title, v.detail, v.second.unwrap()];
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
        assert_eq!(v.detail, "30 min left, charging recommended");
    }

    #[test]
    fn earbuds_far_apart_have_their_own_colors() {
        let v = view(bud(10), bud(70));
        assert_eq!((v.level, v.levels), (Level::Low, [Level::Low, Level::Good]));
        let v = view(bud(70), bud(20));
        assert_eq!((v.level, v.levels), (Level::LastMatch, [Level::Good, Level::LastMatch]));
        // Both are low, however far apart.
        assert_eq!(view(bud(1), bud(21)).levels, [Level::Low, Level::LastMatch]);
        // Close ones look the same, although the second would be enough for one more game.
        assert_eq!(view(bud(10), bud(29)).levels, [Level::Low; 2]);
        // Taken off: only the one that needs it calls to charge.
        let v = view(placed(10, Placement::Out, false), placed(70, Placement::Out, false));
        assert_eq!((v.levels, v.buds.map(|b| b.1)), ([Level::Low, Level::Resting], [true, false]));
        // In the charging case both stay green.
        let v = view(placed(10, Placement::InCase, true), placed(70, Placement::InCase, true));
        assert_eq!(v.levels, [Level::Charging; 2]);
    }

    #[test]
    fn charging_in_case_does_not_alarm() {
        let mut low = bud(12);
        low.placement = Placement::InCase;
        low.charging = true;
        let v = view(low, low);
        assert_eq!((v.level, v.detail.as_str()), (Level::Charging, "Not enough for one game yet"));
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
        assert_eq!(v.footer, "Usual drain: about 20% per hour");
        assert_eq!(v.buds.map(|b| b.1), [false, false], "both are gray");
        // Low charge: a good time to charge them, but there is nobody to beep at.
        let v = view(out(10), out(30));
        assert_eq!((v.level, v.second.as_deref()), (Level::Low, Some("charge now")));
        assert_eq!(v.detail, "Not enough for one game, charging required");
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
        let settings = Settings { in_time: false, ..Default::default() };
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
                refilled: None,
                wear: None,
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

    #[test]
    fn tells_how_the_battery_life_has_changed() {
        let mark = |month, left, right, whole| Mark { month, minutes: [left, right, whole] };
        let wear = |marks| Wear { marks };
        let say = |wear: &Wear, pair| worn_out(wear, pair, Lang::ENGLISH);
        let pair = wear(vec![mark(680, Some(250.0), Some(250.0), None), mark(686, Some(220.0), Some(255.0), None)]);
        assert_eq!(say(&pair, true).unwrap(), "Battery life over 6 months: −12% and +2%");
        assert_eq!(say(&pair, false), None);
        let one = wear(vec![mark(680, None, None, Some(1200.0)), mark(683, None, None, Some(1200.0))]);
        assert_eq!(say(&one, false).unwrap(), "Battery life over 3 months: 0%");
        assert_eq!(say(&Wear::default(), true), None);
    }

    /// The chart shows exactly what the time on the widget is made of.
    #[test]
    fn usage_adds_up_to_the_forecast() {
        const EN: Lang = Lang::ENGLISH;
        let mut forecast = Forecast::default();
        let usage = |f: &Forecast| show(&Status::pair(bud(80), bud(80), None), f, LOOKS).usage.unwrap();
        let fresh = usage(&forecast);
        assert_eq!(fresh.batteries.iter().map(|b| b.name).collect::<Vec<_>>(), ["Left", "Right"]);
        assert_eq!(fresh.note(None, EN), "Based on specifications, will be refined");

        // The last ten percent of the left one go in 12 minutes, the rest has not been seen yet.
        forecast.curves[LEFT].bands[0] = Band { drop: 40.0, hours: 0.8 };
        let some = usage(&forecast);
        let left = &some.batteries[0];
        assert!((left.minutes(None) - forecast.full_minutes(LEFT)).abs() < 0.01);
        assert!(left.minutes(Some(0)) < 16.0 && left.stretches[0].measured && !left.stretches[1].measured);
        assert_eq!(some.note(None, EN), "Empty bar: not enough data");
        assert_eq!(some.note(Some(0), EN), "Limited data, this is an estimate", "nothing is known about the right one");

        for side in [LEFT, RIGHT] {
            forecast.curves[side].bands = [Band { drop: 15.0, hours: 1.0 }; BANDS];
        }
        assert_eq!(usage(&forecast).note(Some(4), EN), "Drain: 15% and 15% per hour");
        assert_eq!(
            [None, Some(0), Some(9)].map(|b| Usage::range(b, EN)),
            ["From 100% to 0%", "From 10% to 0%", "From 100% to 90%"]
        );
    }

    #[test]
    fn closed_case_shows_the_charge_by_our_own_count() {
        let (forecast, settings) = (Forecast::default(), Settings::default());
        let away = |waiting, refilled| {
            build(&Input {
                lang: Lang::ENGLISH,
                looks: LOOKS,
                waiting,
                status: None,
                estimate: None,
                case: Some(64),
                last_seen: Some(Seen { percent: 42, at: 0.0 }),
                refilled,
                wear: None,
                forecast: &forecast,
                settings: &settings,
                now: 900.0,
                clock: 16.0 * 60.0,
                tell,
            })
        };
        let say = |v: View| (v.first, v.second, v.detail, v.footer);
        let filling = away(Waiting::Away, Some(Refilled { percents: [65, 53], minutes: Some(25.0) }));
        assert_eq!((filling.level, filling.percent), (Level::Away, Some(53)));
        assert_eq!(filling.buds, [(0.65, true), (0.53, true)], "each icon has its own level");
        assert_eq!(filling.title, "~65% and ~53%");
        let line = |first: Option<&str>, second: Option<&str>, detail: &str, footer: &str| {
            (first.map(String::from), second.map(String::from), detail.into(), footer.into())
        };
        let texts = line(Some("~53%"), None, "Full at ~16:25", "Last known case charge: 64%");
        assert_eq!(say(filling), texts);
        let full = away(Waiting::Away, Some(Refilled { percents: [100; 2], minutes: None }));
        assert_eq!(full.title, "~100%");
        let texts = line(Some("~100%"), None, "In the case", "Last known case charge: 64%");
        assert_eq!(say(full), texts);
        let texts = line(None, None, "Last known charge: 42%, 15 min ago", "Last known case charge: 64%");
        assert_eq!(say(away(Waiting::Away, None)), texts);
        // Connected again: no guesses.
        assert_eq!(away(Waiting::Connecting, Some(Refilled { percents: [65, 53], minutes: Some(25.0) })).first, None);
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
                refilled: None,
                wear: None,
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
