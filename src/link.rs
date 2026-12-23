//! Связь с наушниками. Свой поток, который почти всё время спит в `recv`.
//!
//! Подключаемся, только если Windows уже держит связь с наушниками. Иначе `connect`
//! сам потянул бы их к компу и мог бы перехватить у телефона.

use crate::protocol::{Reader, Status};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Networking::WinSock::*;
use windows::core::GUID;

/// Канал Samsung, по которому идёт состояние (Buds2 Pro и другие модели с этим же протоколом).
const SAMSUNG_SERVICE: GUID = GUID::from_u128(0x2e73a4ad_332d_41fc_90e2_16bef06523f2);
/// Наушники что-то шлют раз в полминуты, так что две минуты тишины уже подозрительны.
const SILENCE_MS: u32 = 120_000;
/// Подстраховка на случай, если Windows не сообщит о подключении.
const IDLE_CHECK: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows не видит подключённых наушников.
    Absent,
    /// Наушники подключены, но канал ещё не открылся.
    Connecting { name: String },
    Status { name: String, status: Status },
}

/// Говорит интерфейсу, что в канале есть новое событие.
pub type Notify = Box<dyn Fn() + Send>;

struct Device {
    address: u64,
    name: String,
}

/// `wake` будит поток, когда меняется состояние Bluetooth.
pub fn run(events: Sender<Event>, wake: Receiver<()>, notify: Notify) {
    let mut data = WSADATA::default();
    unsafe { WSAStartup(0x0202, &mut data) };
    let send = |event| {
        let sent = events.send(event).is_ok();
        notify();
        sent
    };

    let mut failures = 0u32;
    loop {
        let (alive, pause) = match connected_buds() {
            None => {
                failures = 0;
                (send(Event::Absent), IDLE_CHECK)
            }
            Some(device) => match open(device.address) {
                Some(socket) => {
                    failures = 0;
                    listen(&socket, &device, &send);
                    // Даём Windows секунду, чтобы заметить отключение.
                    (true, Duration::from_secs(1))
                }
                None => {
                    failures += 1;
                    let pause = Duration::from_secs(1 << failures.min(6)).min(IDLE_CHECK);
                    (send(Event::Connecting { name: device.name }), pause)
                }
            },
        };
        if !alive || wake.recv_timeout(pause) == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        while wake.try_recv().is_ok() {}
    }
}

fn listen(socket: &Socket, device: &Device, send: &impl Fn(Event) -> bool) {
    let mut reader = Reader::new(&device.name);
    let mut buf = [0u8; 2048];
    loop {
        match unsafe { recv(socket.0, &mut buf, SEND_RECV_FLAGS(0)) } {
            n if n > 0 => {
                if let Some(status) = reader.push(&buf[..n as usize]) {
                    if !send(Event::Status { name: device.name.clone(), status }) {
                        return;
                    }
                }
            }
            0 => return,
            _ => {
                let silent = unsafe { WSAGetLastError() } == WSAETIMEDOUT;
                if !silent || connected_buds().is_none_or(|d| d.address != device.address) {
                    return;
                }
            }
        }
    }
}

struct Socket(SOCKET);

impl Drop for Socket {
    fn drop(&mut self) {
        unsafe { closesocket(self.0) };
    }
}

fn open(address: u64) -> Option<Socket> {
    unsafe {
        let socket = Socket(socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32).ok()?);
        // Порт 0: номер канала Windows сама узнаёт по идентификатору сервиса.
        let target = SOCKADDR_BTH {
            addressFamily: AF_BTH,
            btAddr: address,
            serviceClassId: SAMSUNG_SERVICE,
            port: 0,
        };
        let size = size_of::<SOCKADDR_BTH>() as i32;
        if connect(socket.0, &raw const target as *const SOCKADDR, size) != 0 {
            return None;
        }
        setsockopt(socket.0, SOL_SOCKET, SO_RCVTIMEO, Some(&SILENCE_MS.to_ne_bytes()));
        Some(socket)
    }
}

fn connected_buds() -> Option<Device> {
    let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnConnected: true.into(),
        ..Default::default()
    };
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let find = BluetoothFindFirstDevice(&search, &mut info).ok()?;
        let mut found = None;
        loop {
            let len = info.szName.iter().position(|&c| c == 0).unwrap_or(info.szName.len());
            let name = String::from_utf16_lossy(&info.szName[..len]);
            if info.fConnected.as_bool() && name.contains("Buds") {
                found = Some(Device { address: info.Address.Anonymous.ullLong, name });
                break;
            }
            if BluetoothFindNextDevice(find, &mut info).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(find);
        found
    }
}
