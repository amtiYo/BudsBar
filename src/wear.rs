//! How the battery life changes over the months. The curves of the forecast forget old data, so once a month
//! a single number is put aside from them.

use crate::forecast::{BOTTOM, Curves};

/// Seconds in an average month. The calendar doesn't matter here, only how much time has passed.
const MONTH: f64 = 30.4375 * 86_400.0;
/// The difference between neighboring months is mostly habits and measuring errors.
const SOONEST: u32 = 2;
/// Three years: headphones rarely live longer.
const KEEP: usize = 36;

/// What the batteries could do in one month.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Months since 1970.
    pub month: u32,
    /// Minutes from 100% to 20% for the left, the right and the common battery. The bottom is left out:
    /// it is rarely seen, and a guess must not look like wear.
    pub minutes: [Option<f32>; 3],
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Wear {
    /// Old ones first.
    pub marks: Vec<Mark>,
}

/// The difference between the first month and the last one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change<const N: usize> {
    pub months: u32,
    /// -12: the charge lasts 12% less.
    pub percent: [i32; N],
}

impl Wear {
    /// Remembers how long the charge lasts this month. A later measurement replaces an earlier one.
    pub fn note(&mut self, curves: &Curves, now: f64) {
        let minutes = std::array::from_fn(|side| {
            let bands = &curves[side].bands[BOTTOM..];
            bands.iter().all(|b| b.measured()).then(|| bands.iter().map(|b| b.hours / b.drop * 600.0).sum())
        });
        if minutes == [None; 3] {
            return;
        }
        let mark = Mark { month: (now / MONTH) as u32, minutes };
        // The clock of the PC may have been wrong: nothing can come from the future.
        self.marks.retain(|m| m.month < mark.month);
        self.marks.push(mark);
        let extra = self.marks.len().saturating_sub(KEEP);
        self.marks.drain(..extra);
    }

    /// Compares the months when all of these batteries were measured. None until there is something to compare.
    pub fn change<const N: usize>(&self, sides: [usize; N]) -> Option<Change<N>> {
        let mut known = self.marks.iter().filter(|m| sides.iter().all(|&side| m.minutes[side].is_some()));
        let (first, last) = (known.next()?, known.next_back()?);
        let months = last.month.checked_sub(first.month).filter(|m| *m >= SOONEST)?;
        let percent = sides.map(|side| match (first.minutes[side], last.minutes[side]) {
            (Some(before), Some(after)) => ((after / before - 1.0) * 100.0).round() as i32,
            _ => 0,
        });
        Some(Change { months, percent })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forecast::{BANDS, Band};
    use crate::status::{LEFT, RIGHT};

    /// Both earbuds spend this many hours on every ten percent.
    fn curves(left: f32, right: f32) -> Curves {
        let mut curves = Curves::default();
        curves[LEFT].bands = [Band { drop: 10.0, hours: left }; BANDS];
        curves[RIGHT].bands = [Band { drop: 10.0, hours: right }; BANDS];
        curves
    }

    #[test]
    fn compares_the_first_month_with_the_last() {
        let mut wear = Wear::default();
        wear.note(&curves(0.5, 0.5), 100.5 * MONTH);
        wear.note(&curves(0.6, 0.6), 100.9 * MONTH);
        assert_eq!((wear.marks.len(), wear.change([LEFT])), (1, None), "one mark a month");
        wear.note(&curves(0.5, 0.5), 101.5 * MONTH);
        assert_eq!(wear.change([LEFT]), None, "too soon to judge");
        wear.note(&curves(0.54, 0.63), 106.5 * MONTH);
        assert_eq!(wear.change([LEFT, RIGHT]), Some(Change { months: 6, percent: [-10, 5] }));
        // The right one was measured later: they are compared over the same time.
        wear.marks[0].minutes[RIGHT] = None;
        assert_eq!(wear.change([LEFT, RIGHT]).unwrap().months, 5);
        assert_eq!(wear.change([LEFT]).unwrap().months, 6);
    }

    #[test]
    fn a_guess_is_not_wear() {
        let mut wear = Wear::default();
        let mut some = curves(0.5, 0.5);
        some[LEFT].bands[5] = Band::default();
        some[RIGHT].bands[0] = Band::default();
        wear.note(&some, 100.5 * MONTH);
        assert!(wear.marks[0].minutes[LEFT].is_none(), "the middle was not measured");
        assert!((wear.marks[0].minutes[RIGHT].unwrap() - 240.0).abs() < 0.1, "the bottom doesn't matter");
        wear.note(&Curves::default(), 105.0 * MONTH);
        assert_eq!(wear.marks.len(), 1);
    }

    #[test]
    fn does_not_grow_forever() {
        let mut wear = Wear::default();
        for month in 0..100 {
            wear.note(&curves(0.5, 0.5), (month as f64 + 0.5) * MONTH);
        }
        assert_eq!((wear.marks.len(), wear.change([LEFT]).unwrap().months), (KEEP, KEEP as u32 - 1));
        // The clock went back.
        wear.note(&curves(0.5, 0.5), 70.5 * MONTH);
        assert_eq!(wear.marks.last().unwrap().month, 70);
    }
}
