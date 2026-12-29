//! What Windows itself knows about the headphones. Almost every model with a microphone tells it the charge:
//! that is a part of the regular headset profile. One number for both earbuds, but no protocol of its own.

use crate::bluetooth;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Known {
    pub battery: Option<u8>,
    /// The product id, if Apple is the vendor.
    pub apple: Option<u16>,
}

/// Collects data from all records of a device: every Bluetooth profile has its own.
pub fn look(address: u64) -> Known {
    let mut known = Known::default();
    for record in bluetooth::records(address) {
        known.apple = known.apple.or_else(|| apple_product(&record));
        known.battery = known.battery.or_else(|| bluetooth::battery(&record));
    }
    known
}

/// `VID&0001004C_PID&2014`: the first four digits tell who issued the number (1 Bluetooth SIG, 2 USB).
fn apple_product(id: &str) -> Option<u16> {
    let vendor = id.split_once("VID&")?.1.get(..8)?;
    let product = id.split_once("PID&")?.1.get(..4)?;
    matches!(vendor.to_uppercase().as_str(), "0001004C" | "000205AC").then(|| u16::from_str_radix(product, 16).ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_apple_product_number() {
        let id = |vendor| {
            format!(r"BTHENUM\{{0000111E-0000-1000-8000-00805F9B34FB}}_VID&{vendor}_PID&2014\7&1&0&AABBCCDDEEFF_C0")
        };
        assert_eq!(apple_product(&id("0001004C")), Some(0x2014));
        assert_eq!(apple_product(&id("000205AC")), Some(0x2014));
        assert_eq!(apple_product(&id("00010075")), None);
        assert_eq!(apple_product(r"BTHENUM\DEV_AABBCCDDEEFF\7&1"), None);
    }
}
