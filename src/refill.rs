//! How the headphones charge in the case. A closed case cuts them off from the PC, so nobody tells the charge:
//! it is worked out from the last one and from how fast these headphones charged before.

use crate::forecast::Band;
use crate::status::{Charge, LEFT, Placement, RIGHT, Status, WHOLE};

/// Above this a battery takes less and less, so that it doesn't wear out.
const SLOW_FROM: u8 = 80;
/// How many times longer one percent takes there. On a pair of Buds2 Pro: 1.1% a minute against 2.5%.
const SLOWDOWN: f32 = 2.4;
/// Hours per percent until something is known: a careful guess, most earbuds charge faster.
const EXPECTED: f32 = 1.0 / (1.5 * 60.0);
/// How many percent of charging the guess is worth.
const EXPECTED_WEIGHT: f32 = 10.0;
/// Percents a minute that a case can really give. Slower means that the headphones were used in between.
const SANE: std::ops::RangeInclusive<f32> = 0.7..=10.0;
/// The start of a percent is known only to a percent, that is too rough for a shorter piece.
const LONG_ENOUGH: f32 = 8.0;
/// After this many hours nobody knows whether they still lie there.
const FORGET_HOURS: f64 = 12.0;
/// A case with this charge gives nothing.
const EMPTY_CASE: u8 = 5;

/// A battery in the case.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inside {
    pub percent: u8,
    /// Seconds since 1970 when it got to this percent.
    pub since: f64,
    /// It got there before our eyes. Otherwise it may have been there for a while.
    pub exact: bool,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Refill {
    /// Percents and the hours they took. One of the slow percents counts as `SLOWDOWN` of them.
    pub speed: Band,
    pub inside: [Option<Inside>; 3],
}

/// What is in the case now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refilled {
    /// Left and right. The same number twice if there is one battery.
    pub percents: [u8; 2],
    /// Until both are full. None when they already are.
    pub minutes: Option<f32>,
}

impl Refilled {
    /// Of the battery that has less.
    pub fn lower(&self) -> u8 {
        self.percents[0].min(self.percents[1])
    }
}

/// How much charging one percent takes, in the fast percents.
fn work(percent: u8) -> f32 {
    if percent > SLOW_FROM { SLOWDOWN } else { 1.0 }
}

impl Refill {
    /// Takes in a new state, with the last known charge of the case. Returns true if there is something new to remember.
    pub fn observe(&mut self, status: &Status, now: f64) -> bool {
        let before = self.clone();
        // One common number came instead of two or the other way round: they are out of the case.
        match status.charge {
            Charge::Pair(_) => self.inside[WHOLE] = None,
            Charge::Whole(_) => (self.inside[LEFT], self.inside[RIGHT]) = (None, None),
        }
        for (side, unit) in status.units() {
            // An earbud under a closed lid is silent, but it is still there.
            if !unit.present() {
                continue;
            }
            let old = self.inside[side];
            if let Some(old) = old.filter(|old| unit.percent > old.percent) {
                self.learn(old, unit.percent, status.step, now);
            }
            // A pair of Buds2 Pro once said "not charging" right before the lid closes, though the case has charge
            // and an earbud had just gained a percent. So with such a case the place is enough.
            let supplied = unit.percent == 100 || status.case.is_some_and(|c| c > EMPTY_CASE);
            let charges = unit.charging || unit.placement == Placement::InCase && supplied;
            self.inside[side] = match old {
                _ if !charges => None,
                Some(old) if old.percent == unit.percent => Some(old),
                old => Some(Inside { percent: unit.percent, since: now, exact: old.is_some() }),
            };
        }
        *self != before
    }

    fn learn(&mut self, from: Inside, to: u8, step: u8, now: f64) {
        // When it became full is unknown, only that it had already happened.
        if to >= 100 {
            return;
        }
        let done: f32 = (from.percent + 1..=to).map(work).sum();
        let hours = ((now - from.since) / 3600.0) as f32;
        let precise = from.exact || done >= LONG_ENOUGH * step as f32;
        if precise && hours > 0.0 && SANE.contains(&(done / hours / 60.0)) {
            self.speed.learn(done, hours);
        }
    }

    /// Only if everything that has a battery lies in the case. `case` is its last known charge.
    pub fn estimate(&self, case: Option<u8>, now: f64) -> Option<Refilled> {
        let batteries = match self.inside {
            [Some(left), Some(right), _] => [left, right],
            [_, _, Some(whole)] => [whole, whole],
            _ => return None,
        };
        if case.is_some_and(|c| c <= EMPTY_CASE) {
            return None;
        }
        let speed = self.speed.time(EXPECTED, EXPECTED_WEIGHT);
        let mut result = Refilled { percents: [100; 2], minutes: None };
        for (battery, filled) in batteries.into_iter().zip(&mut result.percents) {
            let hours = (now - battery.since) / 3600.0;
            if !(0.0..=FORGET_HOURS).contains(&hours) {
                return None;
            }
            let mut left = hours as f32;
            let mut percent = battery.percent;
            while percent < 100 && left >= work(percent + 1) * speed {
                percent += 1;
                left -= work(percent) * speed;
            }
            *filled = percent;
            if percent < 100 {
                let rest = (percent + 1..=100).map(work).sum::<f32>() * speed - left;
                result.minutes = Some(result.minutes.unwrap_or(0.0).max(rest * 60.0));
            }
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Unit;

    fn unit(percent: u8, placement: Placement) -> Unit {
        Unit { percent, placement, charging: placement == Placement::InCase && percent < 100 }
    }

    fn both(left: u8, right: u8, placement: Placement) -> Status {
        Status::pair(unit(left, placement), unit(right, placement), None)
    }

    const MINUTE: f64 = 60.0;

    #[test]
    fn charge_grows_under_the_closed_lid() {
        let mut refill = Refill::default();
        assert_eq!(refill.estimate(None, 0.0), None);
        assert!(refill.observe(&both(40, 50, Placement::InCase), 0.0));
        assert!(!refill.observe(&both(40, 50, Placement::InCase), 30.0), "nothing new");
        // 1.5% a minute until these headphones are known.
        let now = refill.estimate(Some(64), 20.5 * MINUTE).unwrap();
        assert_eq!(now.percents, [70, 80], "each has its own charge");
        // Ten fast percents and twenty slow ones are left.
        assert!((now.minutes.unwrap() - (10.0 + 20.0 * SLOWDOWN) / 1.5).abs() < 1.0);
        let mut last = 0;
        for minute in 0..200 {
            let now = refill.estimate(None, minute as f64 * MINUTE).unwrap();
            assert!(now.lower() >= last);
            assert_eq!(now.minutes.is_none(), now.lower() == 100);
            last = now.lower();
        }
        assert_eq!(last, 100);
        // An empty case gives nothing, and by tomorrow they may be anywhere.
        assert_eq!(refill.estimate(Some(3), 20.0 * MINUTE), None);
        assert_eq!(refill.estimate(None, 13.0 * 60.0 * MINUTE), None);
    }

    #[test]
    fn full_time_agrees_with_the_percent() {
        let mut refill = Refill::default();
        refill.observe(&both(40, 50, Placement::InCase), 0.0);
        let rest = refill.estimate(None, 0.0).unwrap().minutes.unwrap() as f64;
        assert!(refill.estimate(None, (rest - 0.5) * MINUTE).unwrap().lower() < 100);
        assert_eq!(refill.estimate(None, (rest + 0.5) * MINUTE).unwrap().lower(), 100);
        let later = refill.estimate(None, 10.0 * MINUTE).unwrap().minutes.unwrap() as f64;
        assert!((rest - later - 10.0).abs() < 0.05, "it goes like a clock: {rest} -> {later}");
    }

    #[test]
    fn learns_from_what_happened_under_the_lid() {
        let mut refill = Refill::default();
        for day in 0..4 {
            let start = day as f64 * 86_400.0;
            refill.observe(&both(30, 30, Placement::InCase), start);
            refill.observe(&both(60, 60, Placement::InCase), start + 10.0 * MINUTE);
            refill.observe(&both(60, 60, Placement::Worn), start + 11.0 * MINUTE);
        }
        refill.observe(&both(30, 30, Placement::InCase), 1e6);
        let now = refill.estimate(None, 1e6 + 10.0 * MINUTE).unwrap().lower();
        assert!((54..=60).contains(&now), "3% a minute: {now}");
    }

    #[test]
    fn does_not_learn_what_it_did_not_see() {
        let after = |to: u8, minutes: f64, from: Placement| {
            let mut refill = Refill::default();
            refill.observe(&both(40, 40, from), 0.0);
            refill.observe(&both(to, to, Placement::InCase), minutes * MINUTE);
            refill.speed
        };
        assert_ne!(after(70, 12.0, Placement::InCase), Band::default());
        assert_eq!(after(100, 25.0, Placement::InCase), Band::default(), "full, but nobody knows since when");
        assert_eq!(after(70, 300.0, Placement::InCase), Band::default(), "used with a phone in between");
        assert_eq!(after(42, 1.0, Placement::InCase), Band::default(), "too short to be precise");
        assert_eq!(after(70, 12.0, Placement::Worn), Band::default(), "was not in the case");
    }

    #[test]
    fn a_charged_case_charges_whatever_they_say() {
        let closed_with = |case| {
            let mut refill = Refill::default();
            refill.observe(&both(31, 20, Placement::InCase), 0.0);
            let idle = Unit { charging: false, ..unit(43, Placement::InCase) };
            refill.observe(&Status::pair(idle, unit(31, Placement::InCase), case), 5.0 * MINUTE);
            refill.estimate(case, 7.0 * MINUTE)
        };
        assert!(closed_with(Some(100)).unwrap().lower() > 31);
        assert_eq!(closed_with(Some(3)), None, "the case is empty");
        assert_eq!(closed_with(None), None, "nobody knows what the case has");
    }

    #[test]
    fn both_have_to_be_in_the_case() {
        let mut refill = Refill::default();
        let inside = unit(40, Placement::InCase);
        refill.observe(&Status::pair(inside, unit(60, Placement::Worn), None), 0.0);
        assert_eq!(refill.estimate(None, 60.0), None);
        // The lid closes over the left one, later the right one joins it.
        refill.observe(&Status::pair(Unit::ABSENT, unit(55, Placement::Worn), None), 60.0);
        refill.observe(&Status::pair(Unit::ABSENT, unit(55, Placement::InCase), None), 600.0);
        assert!(refill.estimate(None, 600.0).unwrap().lower() > 50);
        // The case doesn't charge them: it is empty.
        let idle = Unit { charging: false, ..inside };
        refill.observe(&Status::pair(idle, idle, None), 700.0);
        assert_eq!(refill.estimate(None, 800.0), None);
        // Back in use, and Windows tells only one number.
        refill.observe(&both(40, 40, Placement::InCase), 900.0);
        refill.observe(&Status::whole(40), 1_000.0);
        assert_eq!(refill.estimate(None, 1_000.0), None);
    }
}
