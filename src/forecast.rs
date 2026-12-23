//! Прогноз: сколько ещё проживут наушники.
//!
//! Изношенная батарея садится неравномерно, внизу шкалы быстрее, поэтому скорость
//! считается отдельно для каждых 10% и для каждого наушника. Пока своих данных мало,
//! оценка опирается на общую скорость, а та на стартовое предположение.

use crate::protocol::{Bud, Status};

const BANDS: usize = 10;
/// Стартовая скорость, % в час: Buds2 Pro с шумодавом рассчитаны на 5 часов.
const PRIOR_RATE: f32 = 20.0;
/// Сколько часов наблюдений «стоит» стартовое предположение.
const PRIOR_HOURS: f32 = 0.75;
/// Сколько часов общей скорости подмешивается к каждому участку шкалы.
const BAND_PRIOR_HOURS: f32 = 0.3;
/// Больше этого участок не помнит: старые данные вытесняются, износ учитывается сам.
const BAND_MEMORY_HOURS: f32 = 2.0;
/// Запас на погрешность сложения, минут: иначе ровно на границе теряется целая катка.
const ROUNDING: f32 = 0.05;
/// Если процент держится дольше, это был сон компа или наушники без дела.
const MAX_HOURS_PER_PERCENT: f32 = 0.5;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Band {
    pub drop: f32,
    pub hours: f32,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Curve {
    pub bands: [Band; BANDS],
}

impl Curve {
    fn learn(&mut self, percent: u8, drop: f32, hours: f32) {
        let band = &mut self.bands[band_of(percent)];
        band.drop += drop;
        band.hours += hours;
        if band.hours > BAND_MEMORY_HOURS {
            let keep = BAND_MEMORY_HOURS / band.hours;
            band.drop *= keep;
            band.hours *= keep;
        }
    }

    fn observed_hours(&self) -> f32 {
        self.bands.iter().map(|b| b.hours).sum()
    }

    fn average_rate(&self) -> f32 {
        let drop: f32 = self.bands.iter().map(|b| b.drop).sum();
        (drop + PRIOR_RATE * PRIOR_HOURS) / (self.observed_hours() + PRIOR_HOURS)
    }

    /// Скорость около заданного процента, % в час.
    pub fn rate(&self, percent: u8) -> f32 {
        let band = self.bands[band_of(percent)];
        (band.drop + self.average_rate() * BAND_PRIOR_HOURS) / (band.hours + BAND_PRIOR_HOURS)
    }

    /// Минут от этого процента до нуля.
    pub fn minutes(&self, percent: u8) -> f32 {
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
    /// Первый увиденный процент уже частично истрачен, по нему скорость не считаем.
    exact: bool,
}

#[derive(Clone, Default, Debug)]
pub struct Forecast {
    pub curves: [Curve; 2],
    anchors: [Option<Anchor>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// Заряд того наушника, который сядет первым.
    pub percent: u8,
    pub minutes: f32,
    pub rate: f32,
    /// Своих данных достаточно, чтобы верить прогнозу.
    pub trusted: bool,
    /// Какой наушник сядет первым: 0 левый, 1 правый.
    pub side: usize,
}

impl Forecast {
    /// Учитывает новое состояние. `now` в секундах. Возвращает true, если модель изменилась.
    pub fn observe(&mut self, status: &Status, now: f64) -> bool {
        let mut learned = false;
        for (side, bud) in status.buds().into_iter().enumerate() {
            let anchor = &mut self.anchors[side];
            if !bud.worn() || !bud.present() {
                *anchor = None;
                continue;
            }
            let fresh = Anchor { percent: bud.percent, since: now, exact: false };
            match *anchor {
                None => *anchor = Some(fresh),
                Some(old) if bud.percent == old.percent => {}
                Some(old) if bud.percent > old.percent => *anchor = Some(fresh),
                Some(old) => {
                    let drop = (old.percent - bud.percent) as f32;
                    let hours = ((now - old.since) / 3600.0) as f32;
                    let sane = hours > 0.0 && hours / drop <= MAX_HOURS_PER_PERCENT;
                    if old.exact && sane {
                        self.curves[side].learn(old.percent, drop, hours);
                        learned = true;
                    }
                    *anchor = Some(Anchor { exact: true, ..fresh });
                }
            }
        }
        learned
    }

    /// Связь пропала: отсчёт текущего процента больше не верен.
    pub fn pause(&mut self) {
        self.anchors = [None; 2];
    }

    pub fn estimate(&self, status: &Status, now: f64) -> Option<Estimate> {
        let buds = status.buds();
        let any_worn = buds.iter().any(Bud::worn);
        buds.iter()
            .enumerate()
            .filter(|(_, b)| b.present() && (b.worn() || !any_worn))
            .map(|(side, bud)| {
                let curve = &self.curves[side];
                let rate = curve.rate(bud.percent);
                // Текущий процент уже частично истрачен, но не больше чем целиком.
                let spent = self.anchors[side]
                    .map_or(0.0, |a| ((now - a.since) / 60.0) as f32)
                    .clamp(0.0, 60.0 / rate);
                Estimate {
                    percent: bud.percent,
                    minutes: (curve.minutes(bud.percent) - spent).max(0.0),
                    rate,
                    trusted: curve.observed_hours() >= 0.5,
                    side,
                }
            })
            .min_by(|a, b| a.minutes.total_cmp(&b.minutes))
    }

    pub fn matches(minutes: f32, match_minutes: f32) -> u32 {
        ((minutes + ROUNDING) / match_minutes) as u32
    }

    /// Проценты, на которых заканчивается каждая следующая катка, считая от нуля.
    pub fn match_marks(&self, side: usize, match_minutes: f32) -> Vec<f32> {
        let curve = &self.curves[side];
        let (mut marks, mut spent) = (Vec::new(), 0.0);
        for percent in 1..=100u8 {
            let step = 60.0 / curve.rate(percent);
            let next = (marks.len() + 1) as f32 * match_minutes;
            if spent + step >= next - ROUNDING {
                marks.push(percent as f32 - 1.0 + (next - spent) / step);
            }
            spent += step;
        }
        marks
    }
}

/// Обратный отсчёт для показа. Прогноз уточняется с каждым процентом и прыгал бы на несколько
/// минут, а отсчёт идёт как часы и плавно подтягивается к новой оценке.
#[derive(Default)]
pub struct Countdown {
    shown: Option<(f32, f64)>,
}

impl Countdown {
    /// За столько минут расхождение с прогнозом сокращается втрое.
    const SETTLE: f32 = 8.0;

    pub fn update(&mut self, estimate: f32, now: f64) -> f32 {
        let value = match self.shown {
            None => estimate,
            Some((minutes, at)) => {
                let passed = ((now - at) / 60.0).max(0.0) as f32;
                let expected = minutes - passed;
                let error = estimate - expected;
                // Большая разница значит, что сменился наушник или комп спал: догонять нечего.
                if error.abs() > (estimate * 0.1).max(12.0) || passed > 10.0 {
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
        self.shown = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Placement;

    fn worn(percent: u8) -> Bud {
        Bud { percent, placement: Placement::Worn, charging: false }
    }

    fn both(left: u8, right: u8) -> Status {
        Status { left: worn(left), right: worn(right), case: None }
    }

    /// Разряжает оба наушника с заданной скоростью (% в час) и возвращает время.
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
        assert!((e.minutes - 150.0).abs() < 15.0, "ждали около 150 минут: {e:?}");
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
        assert!(e.minutes < 40.0, "последние 30% сгорают за полчаса: {e:?}");
        assert!(f.curves[0].rate(80) < 26.0);
    }

    #[test]
    fn weakest_worn_bud_decides() {
        let f = Forecast::default();
        assert_eq!(f.estimate(&both(80, 35), 0.0).unwrap().side, 1);
        // Левый лежит в кейсе почти пустой, но играем в правом.
        let mut one = both(5, 60);
        one.left.placement = Placement::InCase;
        assert_eq!(f.estimate(&one, 0.0).unwrap().percent, 60);
    }

    #[test]
    fn ignores_sleep_and_charging() {
        let mut f = Forecast::default();
        f.observe(&both(80, 80), 0.0);
        f.observe(&both(79, 79), 100.0);
        f.observe(&both(78, 78), 100.0 + 8.0 * 3600.0); // комп спал ночь
        assert_eq!(f.curves[0], Curve::default());
        f.observe(&both(100, 100), 40_000.0); // зарядились
        assert_eq!(f.curves[0], Curve::default());
    }

    #[test]
    fn time_goes_down_between_percents() {
        let mut f = Forecast::default();
        f.observe(&both(50, 50), 0.0);
        let before = f.estimate(&both(50, 50), 0.0).unwrap().minutes;
        let after = f.estimate(&both(50, 50), 90.0).unwrap().minutes;
        assert!((before - after - 1.5).abs() < 0.01);
        // Процент завис: прогноз не уходит ниже следующего процента.
        let stuck = f.estimate(&both(50, 50), 9_000.0).unwrap().minutes;
        assert!((before - stuck - 3.0).abs() < 0.01);
    }

    #[test]
    fn marks_match_the_estimate() {
        let f = Forecast::default();
        let marks = f.match_marks(0, 40.0);
        assert_eq!(marks.len(), 7); // 300 минут по 40, последняя катка не влезает целиком
        assert!((marks[0] - 100.0 / 7.5).abs() < 0.1);
    }

    #[test]
    fn countdown_runs_like_a_clock() {
        let mut c = Countdown::default();
        assert_eq!(c.update(250.0, 0.0), 250.0);
        // Прогноз застыл на проценте, а потом просел на 6 минут: на экране ровный ход.
        let mut last = 250.0;
        for minute in 1..=30 {
            let estimate = if minute < 5 { 247.0 } else { 244.0 - (minute as f32 - 5.0) };
            let shown = c.update(estimate, minute as f64 * 60.0);
            assert!((0.0..=2.0).contains(&(last - shown)), "минута {minute}: {last} -> {shown}");
            last = shown;
        }
        assert!((last - 219.0).abs() < 1.0, "отсчёт догнал прогноз: {last}");
    }

    #[test]
    fn countdown_jumps_when_everything_changed() {
        let mut c = Countdown::default();
        c.update(250.0, 0.0);
        assert_eq!(c.update(40.0, 60.0), 40.0);
        assert_eq!(c.update(39.0, 4_000.0), 39.0);
    }
}
