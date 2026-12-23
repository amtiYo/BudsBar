//! Google Fast Pair: открытый протокол, по которому наушники разных марок сообщают заряд телефону.
//! <https://developers.google.com/nearby/fast-pair/specifications/extensions/deviceinformation>
//!
//! Сообщение: `группа | код | длина (u16 BE) | данные`. Нужно одно: «заряд обновился».
//! Оно приходит само при подключении и при каждом изменении, отправлять ничего не надо.

use crate::status::{Placement, Status, Unit};
use windows::core::GUID;

pub const SERVICE: GUID = GUID::from_u128(0xdf21fe2c_2515_4fdb_8886_f12c4d67927c);

const DEVICE_INFORMATION: u8 = 0x03;
const BATTERY: u8 = 0x03;
/// Настоящие сообщения короче сотни байт. Больше бывает, только если поток сбился.
const LONGEST: usize = 1024;

#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
}

impl Reader {
    pub fn push(&mut self, bytes: &[u8]) -> Option<Status> {
        self.buf.extend_from_slice(bytes);
        let mut latest = None;
        while let [group, code, high, low, rest @ ..] = &self.buf[..] {
            let length = u16::from_be_bytes([*high, *low]) as usize;
            if length > LONGEST {
                self.buf.clear();
                break;
            }
            if rest.len() < length {
                break;
            }
            if (*group, *code) == (DEVICE_INFORMATION, BATTERY) {
                latest = battery(&rest[..length]).or(latest);
            }
            self.buf.drain(..4 + length);
        }
        latest
    }
}

/// Старший бит значит «заряжается», остальные семь дают процент, 127 значит «неизвестно».
fn battery(values: &[u8]) -> Option<Status> {
    let unit = |value: u8| match value & 0x7F {
        percent @ 0..=100 => {
            let charging = value & 0x80 != 0;
            let placement = if charging { Placement::InCase } else { Placement::Worn };
            Unit { percent, placement, charging }
        }
        _ => Unit::ABSENT,
    };
    match *values {
        [whole] if unit(whole).present() => Some(Status::whole(whole & 0x7F)),
        [left, right, ref case @ ..] => {
            let (left, right) = (unit(left), unit(right));
            let case = case.first().map(|c| unit(*c)).filter(Unit::present).map(|c| c.percent);
            (left.present() || right.present()).then(|| Status::pair(left, right, case))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Charge;

    #[test]
    fn reads_the_example_from_the_spec() {
        let mut reader = Reader::default();
        // Перед зарядом приходит номер модели, а сам пакет разрезан посередине.
        assert_eq!(reader.push(&[3, 1, 0, 3, 0xAA, 0xBB, 0xCC, 3, 3, 0]), None);
        let status = reader.push(&[3, 0x57, 0x41, 0x7F]).unwrap();
        let Charge::Pair([left, right]) = status.charge else { panic!() };
        assert_eq!((left.percent, right.percent, status.case), (87, 65, None));
        assert!(left.worn() && reader.buf.is_empty());
    }

    #[test]
    fn charging_and_missing_buds() {
        let status = Reader::default().push(&[3, 3, 0, 3, 0x80 | 40, 0x7F, 90]).unwrap();
        let Charge::Pair([left, right]) = status.charge else { panic!() };
        assert!(left.charging && !right.present());
        assert_eq!(status.case, Some(90));
        assert_eq!(Reader::default().push(&[3, 3, 0, 3, 0x7F, 0x7F, 0x7F]), None);
    }

    #[test]
    fn single_battery_and_garbage() {
        assert_eq!(Reader::default().push(&[3, 3, 0, 1, 70]), Some(Status::whole(70)));
        let mut reader = Reader::default();
        assert_eq!(reader.push(&[0xFF; 64]), None);
        assert_eq!(reader.push(&[3, 3, 0, 1, 70]), Some(Status::whole(70)), "после сбоя читает дальше");
    }
}
