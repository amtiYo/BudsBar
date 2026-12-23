//! Состояние наушников, одинаковое для всех моделей и источников.

/// Номер места, у которого своя батарея и своя кривая разряда.
pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;
/// Полноразмерные или те, что сообщают один процент на оба наушника.
pub const WHOLE: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Offline,
    Worn,
    Out,
    InCase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub percent: u8,
    pub placement: Placement,
    pub charging: bool,
}

impl Unit {
    pub const ABSENT: Self = Self { percent: 0, placement: Placement::Offline, charging: false };

    pub fn worn(&self) -> bool {
        self.placement == Placement::Worn && !self.charging
    }

    pub fn present(&self) -> bool {
        self.placement != Placement::Offline && self.percent > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    Pair([Unit; 2]),
    Whole(Unit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub charge: Charge,
    /// Последний заряд кейса, который знают наушники. Приходит не всегда.
    pub case: Option<u8>,
    /// С какой точностью источник сообщает заряд: по одному проценту или, например, по десять.
    pub step: u8,
}

impl Status {
    pub fn pair(left: Unit, right: Unit, case: Option<u8>) -> Self {
        Self { charge: Charge::Pair([left, right]), case, step: 1 }
    }

    pub fn whole(percent: u8) -> Self {
        let unit = Unit { percent: percent.min(100), placement: Placement::Worn, charging: false };
        Self { charge: Charge::Whole(unit), case: None, step: 1 }
    }

    /// Батареи вместе с номерами мест.
    pub fn units(&self) -> impl Iterator<Item = (usize, Unit)> {
        let units = match self.charge {
            Charge::Pair([left, right]) => [Some((LEFT, left)), Some((RIGHT, right))],
            Charge::Whole(unit) => [Some((WHOLE, unit)), None],
        };
        units.into_iter().flatten()
    }

    pub fn worn(&self) -> bool {
        self.units().any(|(_, u)| u.worn())
    }
}
