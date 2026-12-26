//! Google Fast Pair: an open protocol by which headphones of many brands tell their charge to a phone.
//! <https://developers.google.com/nearby/fast-pair/specifications/extensions/deviceinformation>
//!
//! A message: `group | code | length (u16 BE) | data`. We need one of them: "battery updated".
//! It arrives by itself on connection and on every change, nothing has to be sent.

use crate::status::{Placement, Status, Unit};
use windows::core::GUID;

pub const SERVICE: GUID = GUID::from_u128(0xdf21fe2c_2515_4fdb_8886_f12c4d67927c);

const DEVICE_INFORMATION: u8 = 0x03;
const BATTERY: u8 = 0x03;
/// Real messages are shorter than a hundred bytes. A longer one means that the stream has lost its place.
const LONGEST: usize = 1024;

#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
}

impl Reader {
    pub fn push(&mut self, bytes: &[u8]) -> Option<Status> {
        // Messages have neither a mark at the start nor a checksum. If the length of the last one was garbage, the rest
        // of it will never come. New bytes that make sense from the first to the last mean that it was.
        if let (Some(status), []) = parse(bytes) {
            self.buf.clear();
            return Some(status);
        }
        self.buf.extend_from_slice(bytes);
        let (latest, rest) = parse(&self.buf);
        let rest = if length(rest).is_some_and(|l| l > LONGEST) { 0 } else { rest.len() };
        self.buf.drain(..self.buf.len() - rest);
        latest
    }
}

fn length(message: &[u8]) -> Option<usize> {
    Some(u16::from_be_bytes([*message.get(2)?, *message.get(3)?]) as usize)
}

/// Returns the last charge and the bytes of a message that hasn't come to its end or is too long to be real.
fn parse(mut bytes: &[u8]) -> (Option<Status>, &[u8]) {
    let mut latest = None;
    while let Some(length) = length(bytes).filter(|l| *l <= LONGEST) {
        let Some((data, next)) = bytes[4..].split_at_checked(length) else { break };
        if (bytes[0], bytes[1]) == (DEVICE_INFORMATION, BATTERY) {
            latest = battery(data).or(latest);
        }
        bytes = next;
    }
    (latest, bytes)
}

/// The top bit means "charging", the other seven are the percentage, 127 means "unknown".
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
    use crate::sources::noise::{Noise, check};
    use crate::status::Charge;

    #[test]
    fn reads_the_example_from_the_spec() {
        let mut reader = Reader::default();
        // The model number comes before the charge, and the packet itself is cut in the middle.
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
        assert_eq!(reader.push(&[3, 3, 0, 1, 70]), Some(Status::whole(70)), "reads on after a failure");
    }

    #[test]
    fn reads_on_right_after_garbage() {
        let good = [3, 3, 0, 3, 0x57, 0x41, 0x7F];
        let mut noise = Noise::new(3);
        for _ in 0..20_000 {
            let mut reader = Reader::default();
            let mut spoiled = good.to_vec();
            noise.spoil(&mut spoiled);
            for part in [noise.bytes(40, &[0, 1, 2, 3, 0x7F]), spoiled] {
                reader.push(&part).iter().for_each(check);
            }
            let status = reader.push(&good);
            assert_eq!(status, Reader::default().push(&good), "still waiting: {:02x?}", reader.buf);
        }
    }
}
