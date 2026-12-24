//! What Windows itself knows about the headphones. Almost every model with a microphone tells it the charge:
//! that is a part of the regular headset profile. One number for both earbuds, but no protocol of its own.

use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::{DEVPROP_TYPE_BYTE, DEVPROPTYPE};
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::{GUID, HSTRING, w};

/// The property that Windows Settings take the percentage from.
const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Known {
    pub battery: Option<u8>,
    /// The product id, if Apple is the vendor.
    pub apple: Option<u16>,
}

/// Collects data from all records of a device: every Bluetooth profile has its own.
pub fn look(address: u64) -> Known {
    let address = format!("{address:012X}");
    let mut known = Known::default();
    for enumerator in [w!("BTHENUM"), w!("BTHLE")] {
        for id in device_ids(enumerator).into_iter().filter(|id| id.to_uppercase().contains(&address)) {
            known.apple = known.apple.or_else(|| apple_product(&id));
            known.battery = known.battery.or_else(|| battery(&id));
        }
    }
    known
}

fn device_ids(enumerator: windows::core::PCWSTR) -> Vec<String> {
    unsafe {
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut size = 0;
        if CM_Get_Device_ID_List_SizeW(&mut size, enumerator, flags) != CR_SUCCESS {
            return Vec::new();
        }
        let mut buf = vec![0u16; size as usize];
        if CM_Get_Device_ID_ListW(enumerator, &mut buf, flags) != CR_SUCCESS {
            return Vec::new();
        }
        buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

fn battery(id: &str) -> Option<u8> {
    unsafe {
        let mut node = 0;
        if CM_Locate_DevNodeW(&mut node, &HSTRING::from(id), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return None;
        }
        let (mut kind, mut value, mut size) = (DEVPROPTYPE::default(), 0u8, 1u32);
        let read = CM_Get_DevNode_PropertyW(node, &BATTERY, &mut kind, Some(&mut value), &mut size, 0);
        (read == CR_SUCCESS && kind == DEVPROP_TYPE_BYTE && (1..=100).contains(&value)).then_some(value)
    }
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
