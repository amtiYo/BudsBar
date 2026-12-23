//! Разбор сообщений, которые Galaxy Buds шлют по своему RFCOMM-каналу.
//!
//! Кадр: `FD | размер и флаги (u16 LE) | id | данные | CRC16 (LE) | DD`.
//! Размер занимает младшие 10 бит и считает id, данные и CRC.
//! Мы только читаем: в наушники программа ничего не отправляет.

const START: u8 = 0xFD;
const END: u8 = 0xDD;
const SIZE_MASK: u16 = 0x03FF;
const FRAGMENT: u16 = 0x2000;

const MSG_STATUS: u8 = 0x60;
const MSG_EXTENDED_STATUS: u8 = 0x61;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Offline,
    Worn,
    Out,
    InCase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bud {
    pub percent: u8,
    pub placement: Placement,
    pub charging: bool,
}

impl Bud {
    pub fn worn(&self) -> bool {
        self.placement == Placement::Worn && !self.charging
    }

    /// Наушник на связи и показывает настоящий заряд.
    pub fn present(&self) -> bool {
        self.placement != Placement::Offline && self.percent > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub left: Bud,
    pub right: Bud,
    /// Последний заряд кейса, который знают сами наушники. Приходит не в каждом сообщении.
    pub case: Option<u8>,
}

impl Status {
    pub fn buds(&self) -> [Bud; 2] {
        [self.left, self.right]
    }
}

/// Собирает кадры из потока байтов: границы пакетов RFCOMM с кадрами не совпадают.
pub struct Reader {
    buf: Vec<u8>,
    /// Где в сообщении лежит зарядка, проверено только на Buds2 Pro.
    charging_known: bool,
}

impl Reader {
    pub fn new(name: &str) -> Self {
        Self { buf: Vec::new(), charging_known: name.contains("Buds2 Pro") }
    }

    /// Возвращает последнее состояние из пришедших данных, если оно там было.
    pub fn push(&mut self, bytes: &[u8]) -> Option<Status> {
        self.buf.extend_from_slice(bytes);
        let mut latest = None;
        let mut at = 0;
        while let Some(skip) = self.buf[at..].iter().position(|&b| b == START) {
            at += skip;
            let rest = &self.buf[at..];
            if rest.len() < 3 {
                break;
            }
            let header = u16::from_le_bytes([rest[1], rest[2]]);
            let size = (header & SIZE_MASK) as usize;
            let total = size + 4;
            if size < 3 {
                at += 1;
                continue;
            }
            if rest.len() < total {
                break;
            }
            let body = &rest[3..3 + size];
            if rest[total - 1] != END || !crc_ok(body) {
                at += 1;
                continue;
            }
            if header & FRAGMENT == 0 {
                latest = decode(body[0], &body[1..size - 2], self.charging_known).or(latest);
            }
            at += total;
        }
        self.buf.drain(..at.min(self.buf.len()));
        if !self.buf.contains(&START) {
            self.buf.clear();
        }
        latest
    }
}

fn decode(id: u8, p: &[u8], charging_known: bool) -> Option<Status> {
    // В расширенном сообщении перед зарядом стоит ещё один байт, поэтому всё сдвинуто на 1.
    let (shift, charging) = match id {
        MSG_STATUS if p.len() >= 7 => (0, p.get(7).copied()),
        MSG_EXTENDED_STATUS if p.len() >= 8 => (1, p.get(43).copied().filter(|_| p[0] >= 11)),
        _ => return None,
    };
    let places = p[5 + shift];
    let bud = |percent: u8, place: u8, bit: u8| {
        let placement = match place {
            1 => Placement::Worn,
            2 => Placement::Out,
            3 | 4 => Placement::InCase,
            _ => Placement::Offline,
        };
        Bud {
            percent: percent.min(100),
            placement,
            charging: match charging_known {
                true => charging.unwrap_or(0) & bit != 0,
                // Про другие модели знаем только место, а в кейсе наушник заряжается.
                false => placement == Placement::InCase && percent < 100,
            },
        }
    };
    Some(Status {
        left: bud(p[1 + shift], places >> 4, 0x10),
        right: bud(p[2 + shift], places & 0x0F, 0x04),
        case: Some(p[6 + shift]).filter(|c| (1..=100).contains(c)),
    })
}

/// CRC-16/XMODEM по id и данным; в кадре контрольная сумма лежит младшим байтом вперёд.
fn crc_ok(body: &[u8]) -> bool {
    let (data, sum) = body.split_at(body.len() - 2);
    crc16(data) == u16::from_le_bytes([sum[0], sum[1]])
}

fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |crc, &byte| {
        (0..8).fold(crc ^ (byte as u16) << 8, |crc, _| {
            if crc & 0x8000 != 0 { crc << 1 ^ 0x1021 } else { crc << 1 }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Настоящий кадр с Buds2 Pro: левый 98%, правый 100%, оба в ушах.
    const REAL: &str = "fd3300610e046264010111000000b833000047014701030003560001001000010000110201000000000000000000000001000000a128dd";
    /// Служебная телеметрия, которая идёт вперемешку с состоянием.
    const NOISE: &str = "fd0650c2260101ba49dd";

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn frame(id: u8, payload: &[u8]) -> Vec<u8> {
        let mut body = vec![id];
        body.extend(payload);
        let crc = crc16(&body);
        body.extend(crc.to_le_bytes());
        let mut out = vec![START];
        out.extend((body.len() as u16).to_le_bytes());
        out.extend(body);
        out.push(END);
        out
    }

    #[test]
    fn reads_real_frame() {
        let status = Reader::new("Galaxy Buds2 Pro").push(&hex(REAL)).unwrap();
        assert_eq!((status.left.percent, status.right.percent), (98, 100));
        assert!(status.left.worn() && status.right.worn());
        assert_eq!(status.case, None);
    }

    #[test]
    fn survives_split_and_noise() {
        let mut stream = hex(NOISE);
        stream.extend([0x00, 0xFD, 0x05, 0x00]); // мусор с ложным началом кадра
        stream.extend(hex(REAL));
        stream.extend(hex(NOISE));
        let mut reader = Reader::new("Galaxy Buds2 Pro");
        let got: Vec<_> = stream.chunks(1).filter_map(|b| reader.push(b)).collect();
        assert_eq!(got.len(), 1);
        assert!(reader.buf.is_empty());
    }

    #[test]
    fn rejects_broken_checksum() {
        let mut bad = hex(REAL);
        bad[6] = 0x05;
        assert_eq!(Reader::new("Galaxy Buds2 Pro").push(&bad), None);
    }

    #[test]
    fn short_status_reports_case_and_charging() {
        // Левый в ухе, правый в кейсе и заряжается, кейс 64%.
        let status = Reader::new("Galaxy Buds2 Pro").push(&frame(0x60, &[14, 41, 77, 1, 1, 0x13, 64, 0x04])).unwrap();
        assert!(status.left.worn());
        assert_eq!(status.right, Bud { percent: 77, placement: Placement::InCase, charging: true });
        assert_eq!(status.case, Some(64));
    }

    #[test]
    fn reads_real_short_status() {
        // Пришло само, когда левый упал до 97%.
        let status = Reader::new("Galaxy Buds2 Pro").push(&hex("fd0b406001616301011164002d4add"));
        let status = status.unwrap();
        assert_eq!((status.left.percent, status.right.percent, status.case), (97, 99, Some(100)));
    }

    #[test]
    fn unknown_case_level_is_none() {
        let status = Reader::new("Galaxy Buds2 Pro").push(&frame(0x60, &[14, 41, 77, 1, 1, 0x11, 101, 0])).unwrap();
        assert_eq!(status.case, None);
    }

    #[test]
    fn other_models_charge_only_in_case() {
        let mut reader = Reader::new("Galaxy Buds3");
        let status = reader.push(&frame(0x60, &[14, 41, 77, 1, 1, 0x13, 64, 0x10])).unwrap();
        assert_eq!((status.left.charging, status.right.charging), (false, true));
    }
}
