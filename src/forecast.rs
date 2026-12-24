//! Прогноз: сколько ещё проживут наушники.
//!
//! Изношенная батарея садится неравномерно, внизу шкалы быстрее, поэтому скорость
//! считается отдельно для каждых 10% и для каждого наушника. Пока своих данных мало,
//! оценка опирается на общую скорость, а та на паспортное время модели.
//!
//! Все «сроки доверия» заданы в процентах заряда, а не в часах: полноразмерные живут
//! в десять раз дольше капелек и учатся во столько же раз медленнее.

use crate::status::Status;

pub const BANDS: usize = 10;
/// Время новых Buds2 Pro с шумодавом. Для остальных его задаёт таблица моделей.
pub const DEFAULT_HOURS: f32 = 5.0;
/// Сколько процентов разряда «стоит» паспортное время.
const PRIOR_DROP: f32 = 15.0;
/// Сколько процентов общей скорости подмешивается к каждому участку шкалы.
const BAND_PRIOR_DROP: f32 = 6.0;
/// Больше этого участок не помнит: старые данные вытесняются, износ учитывается сам.
const BAND_MEMORY_DROP: f32 = 40.0;
/// После стольких процентов наблюдений прогнозу можно верить.
const TRUST_DROP: f32 = 10.0;
/// Запас на погрешность сложения, минут: иначе ровно на границе теряется целая игра.
const ROUNDING: f32 = 0.05;
/// Если заряд уходит в десять раз медленнее паспортного, это был сон компа или наушники без дела.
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

/// Кривая вместе с паспортной скоростью, без которой её не прочитать.
#[derive(Clone, Copy)]
struct Reading<'a> {
    curve: &'a Curve,
    /// Паспортная скорость, % в час.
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

    /// Скорость около заданного процента, % в час.
    fn rate(&self, percent: u8) -> f32 {
        let band = self.curve.bands[band_of(percent)];
        let weight = BAND_PRIOR_DROP / self.prior;
        (band.drop + self.average_rate() * weight) / (band.hours + weight)
    }

    /// Минут от этого процента до нуля.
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
    /// Первый увиденный процент уже частично истрачен, по нему скорость не считаем.
    exact: bool,
    /// Сколько процентов источник перепрыгивает за раз.
    step: u8,
    /// Наушник сняли, когда от процента прошло столько секунд. Дальше они не идут.
    stopped: Option<f64>,
}

impl Anchor {
    /// Сколько секунд этот процент уже расходуется.
    fn passed(&self, now: f64) -> f64 {
        self.stopped.unwrap_or(now - self.since)
    }
}

/// Кривые левого, правого и общей батареи.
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
    /// Заряд того наушника, который сядет первым.
    pub percent: u8,
    pub minutes: f32,
    pub rate: f32,
    /// Своих данных достаточно, чтобы верить прогнозу.
    pub trusted: bool,
    /// Какая батарея сядет первой, номер из `status`.
    pub side: usize,
}

/// Десяток процентов заряда глазами прогноза.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stretch {
    pub minutes: f32,
    pub measured: bool,
}

impl Forecast {
    /// `hours`: паспортное время модели.
    pub fn new(hours: f32, curves: Curves) -> Self {
        Self { curves, prior: 100.0 / hours, anchors: [None; 3] }
    }

    fn read(&self, side: usize) -> Reading<'_> {
        Reading { curve: &self.curves[side], prior: self.prior }
    }

    /// Учитывает новое состояние. `now` в секундах. Возвращает true, если модель изменилась.
    pub fn observe(&mut self, status: &Status, now: f64) -> bool {
        let mut learned = false;
        for (side, unit) in status.units() {
            let anchor = &mut self.anchors[side];
            if !unit.worn() || !unit.present() {
                // Лежащий наушник ждёт на том же месте, а в зарядке или с новым процентом всё начнётся заново.
                *anchor = anchor
                    .filter(|a| unit.present() && !unit.charging && a.percent == unit.percent)
                    .map(|a| Anchor { stopped: Some(a.passed(now)), ..a });
                continue;
            }
            // Снова надели. Скорость по этому проценту не считаем: пока наушник лежал, он тоже чуть садился.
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

    /// Наушники отключились: время без них в расход не идёт.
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
                // Текущий процент уже частично истрачен, но не больше чем целиком.
                // У источников, которые прыгают по 10%, внутри шага проходит куда больше времени.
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

    /// Сколько минут держится каждый десяток процентов, снизу вверх. В сумме это `full_minutes`.
    pub fn stretches(&self, side: usize) -> [Stretch; BANDS] {
        let reading = self.read(side);
        std::array::from_fn(|band| Stretch {
            minutes: 600.0 / reading.rate(band as u8 * 10 + 1),
            // Своих наблюдений в числе больше, чем подмешанной общей скорости.
            measured: reading.curve.bands[band].hours >= BAND_PRIOR_DROP / self.prior,
        })
    }

    /// На сколько минут хватает полностью заряженной батареи.
    pub fn full_minutes(&self, side: usize) -> f32 {
        self.read(side).minutes(100)
    }
}

/// Обратный отсчёт для показа. Прогноз уточняется с каждым процентом и прыгал бы на несколько
/// минут, а отсчёт идёт как часы и плавно подтягивается к новой оценке.
#[derive(Default)]
pub struct Countdown {
    shown: Option<(f32, f64)>,
    /// Наушники сняты, отсчёт стоит. Здесь разница между показанным и прогнозом на этот момент.
    held: Option<f32>,
}

impl Countdown {
    /// За столько минут расхождение с прогнозом сокращается втрое.
    const SETTLE: f32 = 8.0;

    /// Расхождение, которое уже не догнать: сменился наушник или комп спал.
    fn too_far(error: f32, estimate: f32) -> bool {
        error.abs() > (estimate * 0.1).max(12.0)
    }

    /// Пока наушники сняты: число не меняется, если не изменился сам прогноз.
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
        // Сколько наушники пролежали, в отсчёт не входит.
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
        assert!(f.read(LEFT).rate(80) < 26.0);
    }

    #[test]
    fn weakest_worn_bud_decides() {
        let f = Forecast::default();
        assert_eq!(f.estimate(&both(80, 35), 0.0).unwrap().side, RIGHT);
        // Левый лежит в кейсе почти пустой, но играем в правом.
        let left = Unit { placement: Placement::InCase, ..worn(5) };
        let one = Status { charge: Charge::Pair([left, worn(60)]), ..both(5, 60) };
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

    /// Снял, полежали, надел: время стоит и продолжается с того же места.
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
            assert!((shown - before).abs() < 0.01, "на {at} с: {before} -> {shown}");
        }
        f.observe(&both(50, 50), 7_300.0);
        let after = c.update(minutes(&f, &both(50, 50), 7_300.0), 7_300.0);
        assert!((after - before).abs() < 0.01, "{before} -> {after}");
        // Дальше снова идёт, а время на столе не попадает в выученный расход.
        let later = c.update(minutes(&f, &both(50, 50), 7_330.0), 7_330.0);
        assert!((after - later - 0.5).abs() < 0.05, "{after} -> {later}");
        f.observe(&both(49, 49), 7_360.0);
        assert_eq!(f.curves[0], Curve::default());
        // Пока лежали, сели на процент: время честно уменьшилось.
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

    /// Полноразмерные на 30 часов: медленнее, но учатся по тем же правилам.
    #[test]
    fn long_living_headphones_learn_too() {
        let mut f = Forecast::new(30.0, Curves::default());
        assert!((f.estimate(&Status::whole(100), 0.0).unwrap().minutes - 1800.0).abs() < 1.0);
        let mut now = 0.0;
        for p in (20..=100).rev() {
            f.observe(&Status::whole(p), now);
            now += 3600.0 * 0.2; // на деле 20 часов вместо 30
        }
        let e = f.estimate(&Status::whole(100), now).unwrap();
        assert_eq!((e.side, e.trusted), (WHOLE, true));
        assert!((e.minutes - 1200.0).abs() < 90.0, "{e:?}");
    }

    /// AirPods сообщают заряд десятками, а время всё равно должно идти.
    #[test]
    fn coarse_source_keeps_ticking() {
        let mut f = Forecast::default();
        let status = |p| Status { step: 10, ..both(p, p) };
        f.observe(&status(80), 0.0);
        let at = |f: &Forecast, minutes: f64| f.estimate(&status(80), minutes * 60.0).unwrap().minutes;
        assert!((at(&f, 0.0) - at(&f, 25.0) - 25.0).abs() < 0.1);
        assert!((at(&f, 0.0) - at(&f, 300.0) - 30.0).abs() < 0.1, "не дальше следующего шага");
    }

    /// Windows не говорит, с каким шагом модель сообщает заряд: видно по первому падению.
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
