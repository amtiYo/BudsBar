//! The connection to the headphones. A thread of its own that sleeps almost all the time.
//!
//! We connect only when Windows already keeps a connection to the headphones. Otherwise `connect`
//! would pull them to the PC by itself and could take them away from a phone.

use crate::models::{self, Channel, Model};
use crate::sources::{apple, fast_pair, samsung, system};
use crate::status::Status;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Networking::WinSock::*;
use windows::core::GUID;

/// Samsung sends something every half a minute, so two minutes of silence are suspicious.
const SILENCE_MS: u32 = 120_000;
/// A safety net in case Windows doesn't tell about a connection.
const IDLE_CHECK: Duration = Duration::from_secs(60);
/// How often to look at the charge that Windows knows: it is just a property, almost free to read.
const POLL: Duration = Duration::from_secs(30);
/// A pause between listening to AirPods broadcasts.
const RESCAN: Duration = Duration::from_secs(60);
/// How long to wait for the first data before admitting that the model doesn't report its charge.
const PATIENCE: Duration = Duration::from_secs(25);

#[derive(Clone, Debug, PartialEq)]
pub struct Headset {
    pub address: u64,
    pub name: String,
    pub model: Model,
    apple: Option<u16>,
}

impl Headset {
    pub fn new(address: u64, name: String, model: Model) -> Self {
        Self { address, name, model, apple: None }
    }
}

/// Where the charge came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Samsung,
    FastPair,
    Apple,
    Windows,
}

/// A connected Bluetooth device as Windows sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub address: u64,
    pub name: String,
    pub class: u32,
}

impl Device {
    pub fn audio(&self) -> bool {
        self.class >> 8 & 0x1F == 4
    }
}

/// The last refusal when connecting to the headphones, for the problem report.
pub static REFUSAL: AtomicI32 = AtomicI32::new(0);

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows sees no connected headphones.
    Absent,
    /// The headphones are connected, no data yet.
    Connecting(Headset),
    /// Connected, but they tell their charge to nobody.
    Silent(Headset),
    Status(Headset, Status, Source),
}

/// Tells the interface that there is a new event in the channel.
pub type Notify = Box<dyn Fn() + Send>;

struct Outbox {
    events: Sender<Event>,
    notify: Notify,
}

impl Outbox {
    /// Returns false if the interface is already closed.
    fn send(&self, event: Event) -> bool {
        let sent = self.events.send(event).is_ok();
        (self.notify)();
        sent
    }
}

/// `wake` wakes the thread when the state of Bluetooth changes.
pub fn run(events: Sender<Event>, wake: Receiver<()>, notify: Notify) {
    let mut data = WSADATA::default();
    unsafe { WSAStartup(0x0202, &mut data) };
    let outbox = Outbox { events, notify };

    let mut session: Option<Session> = None;
    loop {
        let current = session.as_ref().map(|s| s.headset.address);
        let (alive, pause) = match connected(current) {
            None => {
                session = None;
                (outbox.send(Event::Absent), IDLE_CHECK)
            }
            Some(headset) => {
                if current != Some(headset.address) {
                    session = None;
                }
                session.get_or_insert_with(|| Session::new(headset)).step(&outbox)
            }
        };
        if !alive || wake.recv_timeout(pause) == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        while wake.try_recv().is_ok() {}
    }
}

/// One connection of particular headphones.
struct Session {
    headset: Headset,
    since: Instant,
    failures: u32,
    heard: bool,
}

impl Session {
    fn new(headset: Headset) -> Self {
        Self { headset, since: Instant::now(), failures: 0, heard: false }
    }

    /// Makes one attempt to learn the charge. Returns whether the interface is alive and the pause before the next one.
    fn step(&mut self, outbox: &Outbox) -> (bool, Duration) {
        let address = self.headset.address;
        match self.headset.model.channel {
            Channel::Samsung { service, legacy } => {
                if let Some(socket) = open(address, service) {
                    self.failures = 0;
                    let mut reader = samsung::Reader::new(&self.headset.name, legacy);
                    self.listen(&socket, outbox, Source::Samsung, &mut |bytes| reader.push(bytes));
                    // Give Windows a second to notice that they have disconnected.
                    return (true, Duration::from_secs(1));
                }
                // The channel is busy, for example with the Samsung app. Show what Windows knows for now.
                self.failures += 1;
                let pause = Duration::from_secs(1 << self.failures.min(6)).min(IDLE_CHECK);
                (self.fall_back(outbox, self.failures > 2), pause)
            }
            Channel::Open => {
                // Two refusals are enough: the model has no Fast Pair.
                if self.failures < 2 {
                    if let Some(socket) = open(address, fast_pair::SERVICE) {
                        let mut reader = fast_pair::Reader::default();
                        if self.listen(&socket, outbox, Source::FastPair, &mut |bytes| reader.push(bytes)) {
                            return (true, Duration::from_secs(1));
                        }
                    }
                    self.failures += 1;
                }
                (self.fall_back(outbox, true), if self.heard { POLL } else { Duration::from_secs(5) })
            }
            Channel::Apple => match apple::listen(self.headset.apple, self.headset.model.form) {
                Some(status) => (self.report(outbox, status, Source::Apple), RESCAN),
                None => (self.fall_back(outbox, true), RESCAN),
            },
        }
    }

    fn report(&mut self, outbox: &Outbox, status: Status, source: Source) -> bool {
        self.heard = true;
        outbox.send(Event::Status(self.headset.clone(), status, source))
    }

    /// The model's own source is silent: take the single number from Windows, and if there is none, say so.
    fn fall_back(&mut self, outbox: &Outbox, allowed: bool) -> bool {
        // There was exact data already: one failed attempt is no reason to replace it with rough one.
        if self.heard && self.headset.model.channel == Channel::Apple {
            return true;
        }
        match system::look(self.headset.address).battery.filter(|_| allowed) {
            Some(percent) => self.report(outbox, Status::whole(percent), Source::Windows),
            None if self.since.elapsed() < PATIENCE => outbox.send(Event::Connecting(self.headset.clone())),
            None => outbox.send(Event::Silent(self.headset.clone())),
        }
    }

    /// Reads the channel while it is open. Returns whether at least one state has come through it.
    fn listen(
        &mut self,
        socket: &Socket,
        outbox: &Outbox,
        source: Source,
        parse: &mut dyn FnMut(&[u8]) -> Option<Status>,
    ) -> bool {
        let mut heard = false;
        let mut buf = [0u8; 2048];
        // The channel has opened, but the charge may never come: no point in waiting two minutes for it.
        socket.patience(PATIENCE.as_millis() as u32);
        loop {
            match unsafe { recv(socket.0, &mut buf, SEND_RECV_FLAGS(0)) } {
                n if n > 0 => {
                    if let Some(status) = parse(&buf[..n as usize]) {
                        if !heard {
                            heard = true;
                            socket.patience(SILENCE_MS);
                        }
                        if !self.report(outbox, status, source) {
                            return heard;
                        }
                    }
                }
                0 => return heard,
                _ => {
                    let silent = unsafe { WSAGetLastError() } == WSAETIMEDOUT;
                    let address = self.headset.address;
                    if !silent || !heard || connected(Some(address)).is_none_or(|d| d.address != address) {
                        return heard;
                    }
                }
            }
        }
    }
}

struct Socket(SOCKET);

impl Socket {
    fn patience(&self, ms: u32) {
        unsafe { setsockopt(self.0, SOL_SOCKET, SO_RCVTIMEO, Some(&ms.to_ne_bytes())) };
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        unsafe { closesocket(self.0) };
    }
}

fn open(address: u64, service: GUID) -> Option<Socket> {
    unsafe {
        let socket = Socket(socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32).ok()?);
        // Port 0: Windows finds the channel number by the service id.
        let target = SOCKADDR_BTH { addressFamily: AF_BTH, btAddr: address, serviceClassId: service, port: 0 };
        let size = size_of::<SOCKADDR_BTH>() as i32;
        let connected = connect(socket.0, &raw const target as *const SOCKADDR, size) == 0;
        REFUSAL.store(if connected { 0 } else { WSAGetLastError().0 }, Ordering::Relaxed);
        connected.then_some(socket)
    }
}

/// Everything connected over Bluetooth right now. The radio is not used: Windows answers from memory.
pub fn devices() -> Vec<Device> {
    let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnConnected: true.into(),
        ..Default::default()
    };
    let mut info = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    let mut found = Vec::new();
    unsafe {
        let Ok(find) = BluetoothFindFirstDevice(&search, &mut info) else { return found };
        loop {
            if info.fConnected.as_bool() {
                let len = info.szName.iter().position(|&c| c == 0).unwrap_or(info.szName.len());
                found.push(Device {
                    address: info.Address.Anonymous.ullLong,
                    name: String::from_utf16_lossy(&info.szName[..len]),
                    class: info.ulClassofDevice,
                });
            }
            if BluetoothFindNextDevice(find, &mut info).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(find);
    }
    found
}

/// The connected headphones. If there are several, stay with the previous ones.
fn connected(current: Option<u64>) -> Option<Headset> {
    let mut found = None;
    for device in devices() {
        if found.is_none() || Some(device.address) == current {
            found = identify(device).or(found);
        }
    }
    found
}

fn identify(device: Device) -> Option<Headset> {
    // Drop keyboards and gamepads at once, no need to look them up in the device list.
    let apple = if device.audio() { system::look(device.address).apple } else { None };
    let model = models::recognize(&device.name, device.class, apple)?;
    Some(Headset { address: device.address, name: device.name, model, apple })
}
