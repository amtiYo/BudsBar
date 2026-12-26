//! AirPods and some Beats. They have no separate channel for other people's devices, but they broadcast
//! their charge in a short advertisement, so that an iPhone can show its card. Precise to 10%.
//!
//! We listen briefly and only when AirPods are connected to this PC: a constant scan would take up
//! the same radio that carries the sound.

use crate::models::Form;
use crate::status::{Placement, Status, Unit};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use windows::Devices::Bluetooth::Advertisement::*;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};
use windows::core::Result;

const APPLE: u16 = 0x004C;
/// The type of the "proximity pairing" message and its length.
const PREFIX: [u8; 2] = [0x07, 0x19];
const LENGTH: usize = 27;
/// Your own headphones are close. Weaker ones usually belong to a neighbor.
const NEAR_DBM: i16 = -75;
const LISTEN: Duration = Duration::from_secs(12);
/// After the first suitable advertisement wait a bit more: there may be a closer one.
const COMPARE: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub product: u16,
    pub status: Status,
}

pub fn decode(data: &[u8], form: Form) -> Option<Heard> {
    if data.len() != LENGTH || data[..2] != PREFIX {
        return None;
    }
    let product = u16::from_le_bytes([data[3], data[4]]);
    let (place, levels, case) = (data[5], data[6], data[7]);
    // One of the two earbuds sends the advertisement and puts its own charge first.
    let left_talks = place & 0x20 != 0;
    let both_in_case = place & 0x04 != 0;
    let unit = |level: u8, in_ear: bool, charging: bool| match level {
        0..=10 => Unit {
            percent: (level * 10).max(1),
            charging,
            placement: match () {
                _ if both_in_case || charging => Placement::InCase,
                _ if in_ear => Placement::Worn,
                _ => Placement::Out,
            },
        },
        _ => Unit::ABSENT,
    };
    let own = unit(levels & 0x0F, place & 0x02 != 0, case & 0x10 != 0);
    let other = unit(levels >> 4, place & 0x08 != 0, case & 0x20 != 0);
    let case = Some(case & 0x0F).filter(|c| *c <= 10).map(|c| c * 10);

    let status = if form == Form::OverEar {
        let whole = [own, other].into_iter().find(Unit::present)?;
        Status { step: 10, ..Status::whole(whole.percent) }
    } else {
        let (left, right) = if left_talks { (own, other) } else { (other, own) };
        if !left.present() && !right.present() {
            return None;
        }
        Status { step: 10, ..Status::pair(left, right, case) }
    };
    Some(Heard { product, status })
}

/// Listens and returns the state of the closest headphones of the right model.
pub fn listen(product: Option<u16>, form: Form) -> Option<Status> {
    let (watcher, heard) = start(form).ok()?;
    let mut deadline = Instant::now() + LISTEN;
    let mut best: Option<(i16, Status)> = None;
    while let Ok((signal, found)) = heard.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        let ours = product.is_none_or(|p| p == found.product);
        if !ours || signal < NEAR_DBM || best.is_some_and(|(b, _)| b >= signal) {
            continue;
        }
        if best.is_none() {
            deadline = Instant::now() + COMPARE;
        }
        best = Some((signal, found.status));
    }
    let _ = watcher.Stop();
    best.map(|(_, status)| status)
}

fn start(form: Form) -> Result<(BluetoothLEAdvertisementWatcher, Receiver<(i16, Heard)>)> {
    // The system filters by vendor, other people's advertisements don't wake us.
    let writer = DataWriter::new()?;
    writer.WriteBytes(&PREFIX)?;
    let maker = BluetoothLEManufacturerData::new()?;
    maker.SetCompanyId(APPLE)?;
    maker.SetData(&writer.DetachBuffer()?)?;
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    watcher.AdvertisementFilter()?.Advertisement()?.ManufacturerData()?.Append(&maker)?;
    watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;

    let (send, heard) = channel();
    watcher.Received(&TypedEventHandler::<_, BluetoothLEAdvertisementReceivedEventArgs>::new(move |_, args| {
        let Some(args) = args.as_ref() else { return Ok(()) };
        let signal = args.RawSignalStrengthInDBm()?;
        for part in args.Advertisement()?.ManufacturerData()? {
            let buffer = part.Data()?;
            let mut bytes = vec![0u8; buffer.Length()? as usize];
            DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
            if let Some(found) = decode(&bytes, form).filter(|_| part.CompanyId() == Ok(APPLE)) {
                let _ = send.send((signal, found));
            }
        }
        Ok(())
    }))?;
    watcher.Start()?;
    Ok((watcher, heard))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::noise::{Noise, check};
    use crate::status::Charge;

    fn packet(product: u16, place: u8, levels: u8, case: u8) -> Vec<u8> {
        let mut p = vec![0u8; LENGTH];
        p[..3].copy_from_slice(&[0x07, 0x19, 0x01]);
        p[3..5].copy_from_slice(&product.to_le_bytes());
        (p[5], p[6], p[7]) = (place, levels, case);
        p
    }

    fn pair(data: &[u8]) -> ([Unit; 2], Option<u8>) {
        let status = decode(data, Form::Stem).unwrap().status;
        let Charge::Pair(units) = status.charge else { panic!() };
        (units, status.case)
    }

    #[test]
    fn sides_follow_the_one_who_talks() {
        // The left one is talking: it has 80%, the right one 70%, both are in, the case has 50%.
        let ([left, right], case) = pair(&packet(0x2014, 0x20 | 0x02 | 0x08, 0x78, 0x05));
        assert_eq!((left.percent, right.percent, case), (80, 70, Some(50)));
        assert!(left.worn() && right.worn());
        // The same charge, but the right one is talking.
        let ([left, right], _) = pair(&packet(0x2014, 0x02 | 0x08, 0x87, 0x05));
        assert_eq!((left.percent, right.percent), (80, 70));
    }

    #[test]
    fn one_bud_charges_in_the_case() {
        // The right one talks from the ear, the left one is charging in the case, the charge of the case is unknown.
        let ([left, right], case) = pair(&packet(0x200E, 0x02, 0x36, 0x20 | 0x0F));
        assert_eq!((left.percent, left.charging, left.placement), (30, true, Placement::InCase));
        assert!(right.worn() && right.percent == 60);
        assert_eq!(case, None);
    }

    #[test]
    fn airpods_max_have_one_battery() {
        let heard = decode(&packet(0x200A, 0x20, 0xF9, 0x0F), Form::OverEar).unwrap();
        assert_eq!((heard.product, heard.status), (0x200A, Status { step: 10, ..Status::whole(90) }));
    }

    #[test]
    fn rejects_other_apple_messages() {
        assert_eq!(decode(&[0x10, 0x05, 1, 2, 3], Form::Stem), None);
        assert_eq!(decode(&packet(0x2014, 0x20, 0xFF, 0x0F), Form::Stem), None);
    }

    /// Checks that Windows lets us listen at all: `cargo test live -- --ignored`.
    #[test]
    #[ignore = "needs Bluetooth"]
    fn live() {
        let (watcher, _heard) = start(Form::Stem).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(watcher.Status().unwrap(), BluetoothLEAdvertisementWatcherStatus::Started);
        watcher.Stop().unwrap();
    }

    #[test]
    fn random_advertisements_do_not_break_it() {
        let mut noise = Noise::new(4);
        for _ in 0..20_000 {
            let mut data = noise.bytes(LENGTH + 3, &[0x07, 0x19, 0x0F, 0xFF]);
            for form in [Form::Stem, Form::OverEar] {
                decode(&data, form).iter().for_each(|heard| check(&heard.status));
            }
            // With the right start and length the contents get to the decoder.
            data.resize(LENGTH, 0);
            data[..2].copy_from_slice(&PREFIX);
            for form in [Form::Stem, Form::OverEar] {
                decode(&data, form).iter().for_each(|heard| check(&heard.status));
            }
        }
    }
}
