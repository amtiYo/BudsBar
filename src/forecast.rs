//! The forecast: how long the headphones are going to last.
//!
//! A worn battery drains unevenly, faster at the bottom, so the speed is kept separately
//! for every 10% and for each earbud. Until there is enough data of its own, the estimate
//! leans on the overall speed, and that one on the battery life from the specs.
//!
//! All the "trust periods" are given in percent of charge, not in hours: over-ear headphones
//! last ten times longer than earbuds and learn that many times slower.

use crate::status::Status;

pub const BANDS: usize = 10;
/// A new pair of Buds2 Pro with noise cancelling. For the others the table of models sets it.
pub const DEFAULT_HOURS: f32 = 5.0;
/// How many percent of discharge the time from the specs is "worth".
const PRIOR_DROP: f32 = 15.0;
/// How many percent of the overall speed are mixed into each part of the charge.
const BAND_PRIOR_DROP: f32 = 6.0;
/// A part remembers no more than this: old data gets pushed out, and wear is accounted for by itself.
const BAND_MEMORY_DROP: f32 = 40.0;
/// After observing this many percent the forecast can be trusted.
const TRUST_DROP: f32 = 10.0;
/// Allowance for rounding errors, in minutes: otherwise a whole game gets lost right on the border.
const ROUNDING: f32 = 0.05;
/// A drain ten times slower than in the specs means that the PC slept or the headphones lay idle.
const TOO_SLOW: f32 = 10.0;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Band {
    pub drop: f32,
    pub hours: f32,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Curve {
    pub bands: [Band; BANDS],
}

/// A curve with the speed from the specs, without which it can't be read.
#[derive(Clone, Copy)]
struct Reading<'a> {
    curve: &'a Curve,
    /// Speed from the specs, % an hour.
    prior: f32,
}

impl Curve {
    fn learn(&mut self, percent: u8, drop: f32, hours: f32, prior: f32) {
        let band = &mut self.bands[band_of(percent)];
        band.drop += drop;
        band.hours += hours;
        let memory = BAND_MEMORY_DROP / prior;
        if band.hours > memory {
            let keep = memory / band.hours;
            band.drop *= keep;
            band.hours *= keep;
        }
    }

    fn observed_hours(&self) -> f32 {
        self.bands.iter().map(|b| b.hours).sum()
    }
}

impl Reading<'_> {
    fn average_rate(&self) -> f32 {
        let drop: f32 = self.curve.bands.iter().map(|b| b.drop).sum();
        (drop + PRIOR_DROP) / (self.curve.observed_hours() + PRIOR_DROP / self.prior)
    }

    /// Speed around the given percentage, % an hour.
    fn rate(&self, percent: u8) -> f32 {
        let band = self.curve.bands[band_of(percent)];
        let weight = BAND_PRIOR_DROP / self.prior;
        (band.drop + self.average_rate() * weight) / (band.hours + weight)
    }

    /// Minutes from this percentage to zero.
    fn minutes(&self, percent: u8) -> f32 {
        (1..=percent).map(|p| 60.0 / self.rate(p)).sum()
    }
}

fn band_of(percent: u8) -> usize {
    (percent.saturating_sub(1) as usize / 10).min(BANDS - 1)
}

#[derive(Clone, Copy, Debug)]
struct Anchor {
    percent: u8,
    since: f64,
    /// The first percent seen is partly spent already, it can't be used for the speed.
    exact: bool,
    /// How many percent the source jumps at a time.
    step: u8,
    /// The earbud was taken out this many seconds after the percent began. They don't go on.
    stopped: Option<f64>,
}

impl Anchor {
    /// How many seconds this percent has been in use.
    fn passed(&self, now: f64) -> f64 {
        self.stopped.unwrap_or(now - self.since)
    }
}

/// Curves of the left, the right and the common battery.
pub type Curves = [Curve; 3];

#[derive(Clone, Debug)]
pub struct Forecast {
    pub curves: Curves,
    prior: f32,
    anchors: [Option<Anchor>; 3],
}

impl Default for Forecast {
    fn default() -> Self {
        Self::new(DEFAULT_HOURS, Curves::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// Charge of the earbud that will run out first.
    pub percent: u8,
    pub minutes: f32,
    pub rate: f32,
    /// There is enough own data to trust the forecast.
    pub trusted: bool,
    /// The battery that will run out first, an index from `status`.
    pub side: usize,
}

/// Ten percent of the charge as the forecast sees them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stretch {
    pub minutes: f32,
    pub measured: bool,
}

impl Forecast {
    /// `hours`: battery life of the model from the specs.
    pub fn new(hours: f32, curves: Curves) -> Self {
        Self { curves, prior: 100.0 / hours, anchors: [None; 3] }
    }

    fn read(&self, side: usize) -> Reading<'_> {
        Reading { curve: &self.curves[side], prior: self.prior }
    }

    /// Takes in a new state. `now` is in seconds. Returns true if the model has changed.
    pub fn observe(&mut self, status: &Status, now: f64) -> bool {
        let mut learned = false;
        for (side, unit) in status.units() {
            let anchor = &mut self.anchors[side];
            if !unit.worn() || !unit.present() {
                // An earbud on the desk waits where it stopped. In a charger or with a new percentage everything starts over.
                *anchor = anchor
                    .filter(|a| unit.present() && !unit.charging && a.percent == unit.percent)
                    .map(|a| Anchor { stopped: Some(a.passed(now)), ..a });
                continue;
            }
            // Put on again. This percent says nothing about the speed: the earbud drained a bit on the desk too.
            if let Some(Anchor { stopped: Some(passed), .. }) = *anchor {
                *anchor = anchor.map(|a| Anchor { since: now - passed, exact: false, stopped: None, ..a });
            }
            let fresh = Anchor { percent: unit.percent, since: now, exact: false, step: status.step, stopped: None };
            match *anchor {
                None => *anchor = Some(fresh),
                Some(old) if unit.percent == old.percent => {}
                Some(old) if unit.percent > old.percent => *anchor = Some(fresh),
                Some(old) => {
                    let drop = (old.percent - unit.percent) as f32;
                    let hours = ((now - old.since) / 3600.0) as f32;
                    let sane = hours > 0.0 && hours / drop <= TOO_SLOW / self.prior;
                    if old.exact && sane {
                        self.curves[side].learn(old.percent, drop, hours, self.prior);
                        learned = true;
                    }
                    let step = if sane { fresh.step.max(drop as u8) } else { fresh.step };
                    *anchor = Some(Anchor { exact: true, step, ..fresh });
                }
            }
        }
        learned
    }

    /// The headphones have disconnected: time without them doesn't count.
    pub fn pause(&mut self) {
        self.anchors = [None; 3];
    }

    pub fn estimate(&self, status: &Status, now: f64) -> Option<Estimate> {
        let any_worn = status.worn();
        status
            .units()
            .filter(|(_, u)| u.present() && (u.worn() || !any_worn))
            .map(|(side, unit)| {
                let curve = self.read(side);
                let rate = curve.rate(unit.percent);
                // The current percent is partly spent, but never more than all of it.
                // With sources that jump by 10% much more time passes within one step.
                let spent = self.anchors[side].map_or(0.0, |a| {
                    let passed = (a.passed(now) / 60.0) as f32;
                    passed.clamp(0.0, 60.0 / rate * a.step as f32)
                });
                Estimate {
                    percent: unit.percent,
                    minutes: (curve.minutes(unit.percent) - spent).max(0.0),
                    rate,
                    trusted: curve.curve.observed_hours() >= TRUST_DROP / self.prior,
                    side,
                }
            })
            .min_by(|a, b| a.minutes.total_cmp(&b.minutes))
    }

    pub fn matches(minutes: f32, match_minutes: f32) -> u32 {
        ((minutes + ROUNDING) / match_minutes) as u32
    }

    /// How many minutes every ten percent last, bottom up. They add up to `full_minutes`.
    pub fn stretches(&self, side: usize) -> [Stretch; BANDS] {
        let reading = self.read(side);
        std::array::from_fn(|band| Stretch {
            minutes: 600.0 / reading.rate(band as u8 * 10 + 1),
            // There is more observed than mixed in from the overall speed.
            measured: reading.curve.bands[band].hours >= BAND_PRIOR_DROP / self.prior,
        })
    }

    /// How many minutes a full battery lasts.
    pub fn full_minutes(&self, side: usize) -> f32 {
        self.read(side).minutes(100)
    }
}

/// A countdown to show. The forecast gets refined with every percent and would jump by several
/// minutes, while the countdown runs like a clock and moves smoothly towards the new estimate.
#[derive(Default)]
pub struct Countdown {
    shown: Option<(f32, f64)>,
    /// The headphones are off, the countdown stands. This is the gap between it and the forecast at that moment.
    held: Option<f32>,
}

impl Countdown {
    /// In this many minutes the gap to the forecast shrinks to a third.
    const SETTLE: f32 = 8.0;

    /// A gap that can't be caught up with: another earbud took over or the PC slept.
    fn too_far(error: f32, estimate: f32) -> bool {
        error.abs() > (estimate * 0.1).max(12.0)
    }

    /// While the headphones are off the number stays, unless the forecast itself changes.
    pub fn hold(&mut self, estimate: f32, now: f64) -> f32 {
        let ahead = self.held.unwrap_or_else(|| {
            let ahead = self.shown.map_or(0.0, |(minutes, at)| minutes - ((now - at) / 60.0) as f32 - estimate);
            if Self::too_far(ahead, estimate) { 0.0 } else { ahead }
        });
        let value = (estimate + ahead).max(0.0);
        (self.shown, self.held) = (Some((value, now)), Some(ahead));
        value
    }

    pub fn update(&mut self, estimate: f32, now: f64) -> f32 {
        // The time the headphones spent on the desk is not part of the countdown.
        if self.held.take().is_some() {
            self.shown = self.shown.map(|(minutes, _)| (minutes, now));
        }
        let value = match self.shown {
            None => estimate,
            Some((minutes, at)) => {
                let passed = ((now - at) / 60.0).max(0.0) as f32;
                let expected = minutes - passed;
                let error = estimate - expected;
                if Self::too_far(error, estimate) || passed > 10.0 {
                    estimate
                } else {
                    expected + error * (1.0 - (-passed / Self::SETTLE).exp())
                }
            }
        }
        .max(0.0);
        self.shown = Some((value, now));
        value
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::{Charge, LEFT, Placement, RIGHT, Unit, WHOLE};

    fn worn(percent: u8) -> Unit {
        Unit { percent, placement: Placement::Worn, charging: false }
    }

    fn both(left: u8, right: u8) -> Status {
        Status::pair(worn(left), worn(right), None)
    }

    /// Drains both earbuds at the given speed (% an hour) and returns the time.
    fn drain(f: &mut Forecast, from: u8, to: u8, mut now: f64, rate: impl Fn(u8) -> f64) -> f64 {
        for p in (to..=from).rev() {
            f.observe(&both(p, p), now);
            now += 3600.0 / rate(p);
        }
        now
    }

    #[test]
    fn starts_from_prior() {
        let e = Forecast::default().estimate(&both(100, 100), 0.0).unwrap();
        assert!((e.minutes - 300.0).abs() < 1.0, "{e:?}");
        assert!(!e.trusted);
    }

    #[test]
    fn learns_real_speed_after_one_discharge() {
        let mut f = Forecast::default();
        let mut now = 0.0;
        for _ in 0..3 {
            now = drain(&mut f, 100, 5, now, |_| 40.0);
            f.pause();
        }
        let e = f.estimate(&both(100, 100), now).unwrap();
        assert!((e.minutes - 150.0).abs() < 15.0, "expected about 150 minutes: {e:?}");
        assert!(e.trusted);
    }

    #[test]
    fn learns_that_worn_battery_collapses_at_the_end() {
        let mut f = Forecast::default();
        let mut now = 0.0;
        for _ in 0..4 {
            now = drain(&mut f, 100, 1, now, |p| if p > 30 { 20.0 } else { 60.0 });
            f.pause();
        }
        let e = f.estimate(&both(30, 30), now).unwrap();
        assert!(e.minutes < 40.0, "the last 30% burn in half an hour: {e:?}");
        assert!(f.read(LEFT).rate(80) < 26.0);
    }

    #[test]
    fn weakest_worn_bud_decides() {
        let f = Forecast::default();
        assert_eq!(f.estimate(&both(80, 35), 0.0).unwrap().side, RIGHT);
        // The left one lies in the case almost empty, but the right one is playing.
        let left = Unit { placement: Placement::InCase, ..worn(5) };
        let one = Status { charge: Charge::Pair([left, worn(60)]), ..both(5, 60) };
        assert_eq!(f.estimate(&one, 0.0).unwrap().percent, 60);
    }

    #[test]
    fn ignores_sleep_and_charging() {
        let mut f = Forecast::default();
        f.observe(&both(80, 80), 0.0);
        f.observe(&both(79, 79), 100.0);
        f.observe(&both(78, 78), 100.0 + 8.0 * 3600.0); // the PC slept for a night
        assert_eq!(f.curves[0], Curve::default());
        f.observe(&both(100, 100), 40_000.0); // charged
        assert_eq!(f.curves[0], Curve::default());
    }

    #[test]
    fn time_goes_down_between_percents() {
        let mut f = Forecast::default();
        f.observe(&both(50, 50), 0.0);
        let before = f.estimate(&both(50, 50), 0.0).unwrap().minutes;
        let after = f.estimate(&both(50, 50), 90.0).unwrap().minutes;
        assert!((before - after - 1.5).abs() < 0.01);
        // The percentage got stuck: the forecast doesn't go below the next percent.
        let stuck = f.estimate(&both(50, 50), 9_000.0).unwrap().minutes;
        assert!((before - stuck - 3.0).abs() < 0.01);
    }

    #[test]
    fn full_charge_lasts_as_long_as_the_estimate_says() {
        let mut f = Forecast::default();
        let now = drain(&mut f, 100, 60, 0.0, |p| if p > 80 { 25.0 } else { 12.0 });
        f.pause();
        let e = f.estimate(&both(100, 100), now).unwrap();
        assert_eq!(e.minutes, f.full_minutes(e.side));
    }

    #[test]
    fn countdown_runs_like_a_clock() {
        let mut c = Countdown::default();
        assert_eq!(c.update(250.0, 0.0), 250.0);
        // The forecast froze on a percent and then dropped by 6 minutes: the screen shows a steady pace.
        let mut last = 250.0;
        for minute in 1..=30 {
            let estimate = if minute < 5 { 247.0 } else { 244.0 - (minute as f32 - 5.0) };
            let shown = c.update(estimate, minute as f64 * 60.0);
            assert!((0.0..=2.0).contains(&(last - shown)), "minute {minute}: {last} -> {shown}");
            last = shown;
        }
        assert!((last - 219.0).abs() < 1.0, "the countdown caught up with the forecast: {last}");
    }

    /// Taken off, left on the desk, put on: time stands still and goes on from the same place.
    #[test]
    fn time_stands_still_while_both_are_off() {
        let off = |p| {
            let unit = Unit { placement: Placement::Out, ..worn(p) };
            Status::pair(unit, unit, None)
        };
        let (mut f, mut c) = (Forecast::default(), Countdown::default());
        let minutes = |f: &Forecast, status: &Status, now: f64| f.estimate(status, now).unwrap().minutes;
        f.observe(&both(50, 50), 0.0);
        c.update(minutes(&f, &both(50, 50), 0.0), 0.0);
        let before = c.update(minutes(&f, &both(50, 50), 120.0), 120.0);
        for at in [120.0, 1_800.0, 7_200.0] {
            f.observe(&off(50), at);
            let shown = c.hold(minutes(&f, &off(50), at), at);
            assert!((shown - before).abs() < 0.01, "at {at} s: {before} -> {shown}");
        }
        f.observe(&both(50, 50), 7_300.0);
        let after = c.update(minutes(&f, &both(50, 50), 7_300.0), 7_300.0);
        assert!((after - before).abs() < 0.01, "{before} -> {after}");
        // It runs again, and the time on the desk doesn't get into the learned drain.
        let later = c.update(minutes(&f, &both(50, 50), 7_330.0), 7_330.0);
        assert!((after - later - 0.5).abs() < 0.05, "{after} -> {later}");
        f.observe(&both(49, 49), 7_360.0);
        assert_eq!(f.curves[0], Curve::default());
        // One percent went while they lay there: the time honestly got shorter.
        f.observe(&off(48), 9_000.0);
        assert!(c.hold(minutes(&f, &off(48), 9_000.0), 9_000.0) < later);
    }

    #[test]
    fn countdown_jumps_when_everything_changed() {
        let mut c = Countdown::default();
        c.update(250.0, 0.0);
        assert_eq!(c.update(40.0, 60.0), 40.0);
        assert_eq!(c.update(39.0, 4_000.0), 39.0);
    }

    /// 30-hour over-ear headphones: slower, but they learn by the same rules.
    #[test]
    fn long_living_headphones_learn_too() {
        let mut f = Forecast::new(30.0, Curves::default());
        assert!((f.estimate(&Status::whole(100), 0.0).unwrap().minutes - 1800.0).abs() < 1.0);
        let mut now = 0.0;
        for p in (20..=100).rev() {
            f.observe(&Status::whole(p), now);
            now += 3600.0 * 0.2; // really 20 hours instead of 30
        }
        let e = f.estimate(&Status::whole(100), now).unwrap();
        assert_eq!((e.side, e.trusted), (WHOLE, true));
        assert!((e.minutes - 1200.0).abs() < 90.0, "{e:?}");
    }

    /// AirPods report the charge in tens, and the time has to run anyway.
    #[test]
    fn coarse_source_keeps_ticking() {
        let mut f = Forecast::default();
        let status = |p| Status { step: 10, ..both(p, p) };
        f.observe(&status(80), 0.0);
        let at = |f: &Forecast, minutes: f64| f.estimate(&status(80), minutes * 60.0).unwrap().minutes;
        assert!((at(&f, 0.0) - at(&f, 25.0) - 25.0).abs() < 0.1);
        assert!((at(&f, 0.0) - at(&f, 300.0) - 30.0).abs() < 0.1, "no further than the next step");
    }

    /// Windows doesn't say in what steps the model reports its charge: the first drop shows it.
    #[test]
    fn step_is_noticed_by_itself() {
        let mut f = Forecast::new(30.0, Curves::default());
        for (percent, hour) in [(90, 0.0), (80, 3.0), (70, 6.0)] {
            f.observe(&Status::whole(percent), hour * 3600.0);
        }
        let at = |hour: f64| f.estimate(&Status::whole(70), hour * 3600.0).unwrap().minutes;
        assert!((at(6.0) - at(8.0) - 120.0).abs() < 1.0);
    }
}
