//! The Samsung channel: messages that Galaxy Buds send over RFCOMM by themselves.
//!
//! A frame: `FD | size and flags (u16 LE) | id | data | CRC16 (LE) | DD`.
//! The size takes the lower 10 bits and counts the id, the data and the CRC.
//! The very first Galaxy Buds (2019) use another frame: `FE | type | size | ... | EE`.
//! We only read: the program never sends anything to the headphones.

use crate::status::{Placement, Status, Unit};

const SIZE_MASK: u16 = 0x03FF;
const FRAGMENT: u16 = 0x2000;

const MSG_STATUS: u8 = 0x60;
const MSG_EXTENDED_STATUS: u8 = 0x61;

/// What is known about the "charging" field of different models.
#[derive(Clone, Copy, PartialEq)]
enum Charging {
    /// Buds2 Pro: present in both messages, checked on a real pair.
    Everywhere,
    /// Buds2 and newer: the place is common in the short message and differs by model in the extended one.
    ShortOnly,
    /// Old models don't report charging.
    Never,
}

/// Puts frames together from a stream of bytes: RFCOMM packets don't match the frames.
pub struct Reader {
    buf: Vec<u8>,
    legacy: bool,
    charging: Charging,
}

impl Reader {
    pub fn new(name: &str, legacy: bool) -> Self {
        let old = ["Buds Live", "Buds Pro", "Buds+"].iter().any(|m| name.contains(m));
        let charging = match () {
            _ if legacy || old => Charging::Never,
            _ if name.contains("Buds2 Pro") => Charging::Everywhere,
            _ => Charging::ShortOnly,
        };
        Self { buf: Vec::new(), legacy, charging }
    }

    /// Returns the last state from the received data, if there was one.
    pub fn push(&mut self, bytes: &[u8]) -> Option<Status> {
        let (start, end) = if self.legacy { (0xFE, 0xEE) } else { (0xFD, 0xDD) };
        self.buf.extend_from_slice(bytes);
        let mut latest = None;
        let mut at = 0;
        // The first frame that hasn't come to its end yet. Its start may be false and its size may be garbage,
        // so the search goes on: a whole frame with the right checksum after it means that it was.
        let mut unfinished = None;
        while let Some(skip) = self.buf[at..].iter().position(|&b| b == start) {
            at += skip;
            let rest = &self.buf[at..];
            if rest.len() < 3 {
                unfinished.get_or_insert(at);
                break;
            }
            let header = u16::from_le_bytes([rest[1], rest[2]]);
            let (size, fragment) = match self.legacy {
                true => (rest[2] as usize, false),
                false => ((header & SIZE_MASK) as usize, header & FRAGMENT != 0),
            };
            let total = size + 4;
            if size < 3 {
                at += 1;
                continue;
            }
            if rest.len() < total {
                unfinished.get_or_insert(at);
                at += 1;
                continue;
            }
            let body = &rest[3..3 + size];
            if rest[total - 1] != end || !crc_ok(body) {
                at += 1;
                continue;
            }
            unfinished = None;
            if !fragment {
                latest = self.decode(body[0], &body[1..size - 2]).or(latest);
            }
            at += total;
        }
        self.buf.drain(..unfinished.unwrap_or(self.buf.len()));
        latest
    }

    fn decode(&self, id: u8, p: &[u8]) -> Option<Status> {
        // The extended message has one more byte before the charge, so everything is shifted by 1.
        let (shift, charging) = match id {
            MSG_STATUS => (0, p.get(7).copied().filter(|_| self.charging != Charging::Never)),
            MSG_EXTENDED_STATUS => {
                (1, p.get(43).copied().filter(|_| self.charging == Charging::Everywhere && p[0] >= 11))
            }
            _ => return None,
        };
        let places = *p.get(5 + shift)?;
        let unit = |percent: u8, place: u8, bit: u8| {
            let placement = match place {
                1 => Placement::Worn,
                2 => Placement::Out,
                3 | 4 => Placement::InCase,
                // The first Galaxy Buds only know "in the ear" and "not in the ear".
                _ if self.legacy => Placement::Out,
                _ => Placement::Offline,
            };
            // Without the "charging" field the place is what is left: in the case an earbud charges.
            let charging = charging.map_or(placement == Placement::InCase && percent < 100, |c| c & bit != 0);
            Unit { percent: percent.min(100), placement, charging }
        };
        let left = unit(p[1 + shift], places >> 4, 0x10);
        let right = unit(p[2 + shift], places & 0x0F, 0x04);
        let case = p.get(6 + shift).copied().filter(|c| !self.legacy && (1..=100).contains(c));
        Some(Status::pair(left, right, case))
    }
}

/// CRC-16/XMODEM over the id and the data; in the frame its low byte goes first.
fn crc_ok(body: &[u8]) -> bool {
    let (data, sum) = body.split_at(body.len() - 2);
    crc16(data) == u16::from_le_bytes([sum[0], sum[1]])
}

fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |crc, &byte| {
        (0..8).fold(crc ^ (byte as u16) << 8, |crc, _| if crc & 0x8000 != 0 { crc << 1 ^ 0x1021 } else { crc << 1 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::noise::{Noise, check};

    /// A real frame from Buds2 Pro: left 98%, right 100%, both are in.
    const REAL: &str = "fd3300610e046264010111000000b833000047014701030003560001001000010000110201000000000000000000000001000000a128dd";
    /// Service telemetry that comes mixed with the state.
    const NOISE: &str = "fd0650c2260101ba49dd";

    fn buds(status: &Status) -> [Unit; 2] {
        match status.charge {
            crate::status::Charge::Pair(pair) => pair,
            other => panic!("{other:?}"),
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn frame(id: u8, payload: &[u8]) -> Vec<u8> {
        let mut body = vec![id];
        body.extend(payload);
        let crc = crc16(&body);
        body.extend(crc.to_le_bytes());
        let mut out = vec![0xFD];
        out.extend((body.len() as u16).to_le_bytes());
        out.extend(body);
        out.push(0xDD);
        out
    }

    #[test]
    fn reads_real_frame() {
        let status = Reader::new("Galaxy Buds2 Pro", false).push(&hex(REAL)).unwrap();
        let [left, right] = buds(&status);
        assert_eq!((left.percent, right.percent), (98, 100));
        assert!(left.worn() && right.worn());
        assert_eq!(status.case, None);
    }

    #[test]
    fn survives_split_and_noise() {
        let mut stream = hex(NOISE);
        stream.extend([0x00, 0xFD, 0x05, 0x00]); // garbage with a false start of a frame
        stream.extend(hex(REAL));
        stream.extend(hex(NOISE));
        let mut reader = Reader::new("Galaxy Buds2 Pro", false);
        let got: Vec<_> = stream.chunks(1).filter_map(|b| reader.push(b)).collect();
        assert_eq!(got.len(), 1);
        assert!(reader.buf.is_empty());
    }

    #[test]
    fn rejects_broken_checksum() {
        let mut bad = hex(REAL);
        bad[6] = 0x05;
        assert_eq!(Reader::new("Galaxy Buds2 Pro", false).push(&bad), None);
    }

    #[test]
    fn short_status_reports_case_and_charging() {
        // The left one is in, the right one is charging in the case, the case has 64%.
        let status =
            Reader::new("Galaxy Buds2 Pro", false).push(&frame(0x60, &[14, 41, 77, 1, 1, 0x13, 64, 0x04])).unwrap();
        let [left, right] = buds(&status);
        assert!(left.worn());
        assert_eq!(right, Unit { percent: 77, placement: Placement::InCase, charging: true });
        assert_eq!(status.case, Some(64));
    }

    #[test]
    fn reads_real_short_status() {
        // Came by itself when the left one dropped to 97%.
        let status = Reader::new("Galaxy Buds2 Pro", false).push(&hex("fd0b406001616301011164002d4add"));
        let status = status.unwrap();
        let [left, right] = buds(&status);
        assert_eq!((left.percent, right.percent, status.case), (97, 99, Some(100)));
    }

    #[test]
    fn unknown_case_level_is_none() {
        let status =
            Reader::new("Galaxy Buds2 Pro", false).push(&frame(0x60, &[14, 41, 77, 1, 1, 0x11, 101, 0])).unwrap();
        assert_eq!(status.case, None);
    }

    #[test]
    fn charging_field_depends_on_the_model() {
        let push = |name, id, payload: &[u8]| buds(&Reader::new(name, false).push(&frame(id, payload)).unwrap());
        // Buds3: trust the field in the short message, only the place in the extended one.
        let [left, right] = push("Galaxy Buds3 (12AB)", 0x60, &[4, 41, 77, 1, 1, 0x33, 64, 0x10]);
        assert_eq!((left.charging, right.charging), (true, false));
        let [left, right] = push("Galaxy Buds3 (12AB)", 0x61, &[4, 0, 41, 77, 1, 1, 0x13, 64]);
        assert_eq!((left.charging, right.charging), (false, true));
        // Buds Live: the eighth byte means something else.
        let [left, _] = push("Galaxy Buds Live (12AB)", 0x60, &[9, 41, 77, 1, 1, 0x11, 64, 0x10]);
        assert!(!left.charging);
    }

    /// From the very first Galaxy Buds: left 70% is in, right 95% is not.
    fn old_frame() -> Vec<u8> {
        let mut body = vec![0x61, 3, 0, 70, 95, 1, 0, 0x10, 0, 0];
        body.extend(crc16(&body).to_le_bytes());
        let mut bytes = vec![0xFE, 1, body.len() as u8];
        bytes.extend(body);
        bytes.push(0xEE);
        bytes
    }

    #[test]
    fn first_galaxy_buds_have_another_frame() {
        let status = Reader::new("Galaxy Buds (59FE)", true).push(&old_frame()).unwrap();
        let [left, right] = buds(&status);
        assert_eq!((left.percent, left.placement), (70, Placement::Worn));
        assert_eq!((right.percent, right.placement, status.case), (95, Placement::Out, None));
    }

    #[test]
    fn random_messages_do_not_break_it() {
        let mut noise = Noise::new(1);
        for _ in 0..20_000 {
            // The checksum is right and the contents are not, so they get to the decoder.
            let id = [MSG_STATUS, MSG_EXTENDED_STATUS][noise.below(2)];
            let message = frame(id, &noise.bytes(60, &[0x11, 0x33, 100, 0xFF]));
            for name in ["Galaxy Buds2 Pro", "Galaxy Buds3", "Galaxy Buds Live"] {
                Reader::new(name, false).push(&message).iter().for_each(check);
            }
        }
    }

    #[test]
    fn reads_on_right_after_garbage() {
        for legacy in [false, true] {
            let good = if legacy { old_frame() } else { hex(REAL) };
            let mut noise = Noise::new(2);
            for _ in 0..5_000 {
                let mut reader = Reader::new("Galaxy Buds2 Pro", legacy);
                let mut spoiled = good.clone();
                noise.spoil(&mut spoiled);
                for part in [noise.bytes(40, &[0xFD, 0xFE, 0xDD, 0xEE, 0, 1, 3]), spoiled] {
                    reader.push(&part).iter().for_each(check);
                }
                assert!(reader.push(&good).is_some(), "still waiting: {:02x?}", reader.buf);
            }
        }
    }
}
