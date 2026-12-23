//! Мелкие вопросы к Windows: где панель задач, который час, занят ли экран игрой.

use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, HSTRING, PCWSTR, Result, w};

/// С версии 26H2 панель можно поставить к любому краю экрана.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taskbar {
    pub window: HWND,
    pub tray: HWND,
    pub rect: RECT,
    pub monitor: RECT,
    pub edge: Edge,
    /// Где вдоль панели начинается область с часами, от её начала.
    pub tray_at: i32,
    pub scale: f32,
}

impl Taskbar {
    pub fn find() -> Option<Self> {
        unsafe {
            let window = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
            let tray = FindWindowExW(Some(window), None, w!("TrayNotifyWnd"), None).ok()?;
            let (mut rect, mut tray_rect) = (RECT::default(), RECT::default());
            GetWindowRect(window, &mut rect).ok()?;
            GetWindowRect(tray, &mut tray_rect).ok()?;
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY), &mut info);
            let monitor = info.rcMonitor;
            let edge = edge(rect, monitor);
            let tray_at = match edge {
                Edge::Left | Edge::Right => tray_rect.top - rect.top,
                Edge::Top | Edge::Bottom => tray_rect.left - rect.left,
            };
            let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
            Some(Self { window, tray, rect, monitor, edge, tray_at, scale })
        }
    }

    pub fn vertical(&self) -> bool {
        matches!(self.edge, Edge::Left | Edge::Right)
    }

    /// Толщина и длина панели в пикселях.
    pub fn thickness(&self) -> i32 {
        let (w, h) = (self.rect.right - self.rect.left, self.rect.bottom - self.rect.top);
        if self.vertical() { w } else { h }
    }

    /// Где стоять всплывающему окну размером `w` на `h`, если на панели оно привязано к точке
    /// `center`. `hidden` от 0 до 1: насколько окно ещё спрятано за панелью.
    pub fn place(&self, (w, h): (i32, i32), center: i32, margin: i32, hidden: f32) -> (i32, i32) {
        let (r, m) = (self.rect, self.monitor);
        let along = |start: i32, size: i32, from: i32, to: i32| {
            (start + center - size / 2).min(to - size - margin).max(from + margin)
        };
        let slide = |size: i32| (hidden * (size + margin) as f32) as i32;
        match self.edge {
            Edge::Bottom => (along(r.left, w, m.left, m.right), r.top - margin - h + slide(h)),
            Edge::Top => (along(r.left, w, m.left, m.right), r.bottom + margin - slide(h)),
            Edge::Left => (r.right + margin - slide(w), along(r.top, h, m.top, m.bottom)),
            Edge::Right => (r.left - margin - w + slide(w), along(r.top, h, m.top, m.bottom)),
        }
    }
}

fn edge(bar: RECT, monitor: RECT) -> Edge {
    let vertical = bar.bottom - bar.top > bar.right - bar.left;
    if vertical {
        if bar.left + bar.right < monitor.left + monitor.right { Edge::Left } else { Edge::Right }
    } else if bar.top + bar.bottom < monitor.top + monitor.bottom {
        Edge::Top
    } else {
        Edge::Bottom
    }
}

/// Секунды с 1970 года.
pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Минуты с полуночи по местному времени, с долями.
pub fn clock() -> f32 {
    let time = unsafe { GetLocalTime() };
    time.wHour as f32 * 60.0 + time.wMinute as f32 + time.wSecond as f32 / 60.0
}

pub fn fullscreen_app() -> bool {
    let state = unsafe { SHQueryUserNotificationState() };
    matches!(state, Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE))
}

pub fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION, 0, Some(&raw mut on as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

/// Подписка на события Bluetooth-адаптера: подключение и отключение устройств приходят сообщением.
pub struct RadioWatch {
    radio: HANDLE,
    notify: HDEVNOTIFY,
}

impl RadioWatch {
    pub fn new(window: HWND) -> Option<Self> {
        unsafe {
            let params = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
            let mut radio = HANDLE::default();
            let find = BluetoothFindFirstRadio(&params, &mut radio).ok()?;
            let _ = BluetoothFindRadioClose(find);
            let filter = DEV_BROADCAST_HANDLE {
                dbch_size: size_of::<DEV_BROADCAST_HANDLE>() as u32,
                dbch_devicetype: DBT_DEVTYP_HANDLE.0,
                dbch_handle: radio,
                ..Default::default()
            };
            let notify = RegisterDeviceNotificationW(
                HANDLE(window.0), &raw const filter as _, DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            match notify {
                Ok(notify) => Some(Self { radio, notify }),
                Err(_) => {
                    let _ = CloseHandle(radio);
                    None
                }
            }
        }
    }
}

impl Drop for RadioWatch {
    fn drop(&mut self) {
        // Открытый дескриптор не дал бы безопасно вытащить USB-адаптер.
        unsafe {
            let _ = UnregisterDeviceNotification(self.notify);
            let _ = CloseHandle(self.radio);
        }
    }
}

/// Сообщает, когда в систему добавляется Bluetooth-адаптер, например USB.
pub fn watch_adapters(window: HWND) {
    let filter = DEV_BROADCAST_DEVICEINTERFACE_W {
        dbcc_size: size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
        dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE.0,
        dbcc_classguid: GUID_BTHPORT_DEVICE_INTERFACE,
        ..Default::default()
    };
    let _ = unsafe {
        RegisterDeviceNotificationW(HANDLE(window.0), &raw const filter as _, DEVICE_NOTIFY_WINDOW_HANDLE)
    };
}

pub enum RadioEvent {
    /// Кто-то подключился или отключился.
    Link,
    AdapterAdded,
    AdapterGone,
}

pub fn radio_event(wparam: WPARAM, lparam: LPARAM) -> Option<RadioEvent> {
    let header = lparam.0 as *const DEV_BROADCAST_HDR;
    if header.is_null() {
        return None;
    }
    // Система гарантирует, что структура соответствует своему типу, пока идёт обработка сообщения.
    unsafe {
        match (wparam.0 as u32, (*header).dbch_devicetype) {
            (DBT_CUSTOMEVENT, DBT_DEVTYP_HANDLE) => {
                let event = lparam.0 as *const DEV_BROADCAST_HANDLE;
                ((*event).dbch_eventguid == GUID_BLUETOOTH_HCI_EVENT).then_some(RadioEvent::Link)
            }
            (DBT_DEVICEARRIVAL, DBT_DEVTYP_DEVICEINTERFACE) => Some(RadioEvent::AdapterAdded),
            (DBT_DEVICEQUERYREMOVE | DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_HANDLE) => Some(RadioEvent::AdapterGone),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------- система

pub fn registry_text(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = size_of_val(&buf) as u32;
    let read = unsafe {
        RegGetValueW(root, key, value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size))
    };
    let len = (size as usize / 2).saturating_sub(1).min(buf.len());
    (read == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..len]))
}

pub fn registry_number(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let (mut data, mut size) = (0u32, 4u32);
    let read = unsafe {
        RegGetValueW(root, key, value, RRF_RT_REG_DWORD, None, Some(&raw mut data as _), Some(&mut size))
    };
    (read == ERROR_SUCCESS).then_some(data)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Windows {
    /// 0, если узнать не вышло.
    pub build: u32,
    pub revision: u32,
    pub release: String,
}

impl Windows {
    pub fn current() -> Self {
        let key = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let text = |value| registry_text(HKEY_LOCAL_MACHINE, key, value);
        Self {
            build: text(w!("CurrentBuildNumber")).and_then(|b| b.parse().ok()).unwrap_or(0),
            revision: registry_number(HKEY_LOCAL_MACHINE, key, w!("UBR")).unwrap_or(0),
            release: text(w!("DisplayVersion")).unwrap_or_default(),
        }
    }

    /// Панель задач, шрифты и иконки, на которые рассчитана программа, появились в первой Windows 11.
    pub fn suits(&self) -> bool {
        self.build == 0 || self.build >= 22_000
    }
}

impl std::fmt::Display for Windows {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}, сборка {}.{}", self.release, self.build, self.revision)
    }
}

/// Кладёт текст в буфер обмена.
pub fn copy(window: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        // Буфер один на всех, и другая программа могла занять его на мгновение.
        let opened = (0..5).any(|attempt| {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            OpenClipboard(Some(window)).is_ok()
        });
        if !opened {
            return false;
        }
        let put = || -> Result<()> {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let to = GlobalLock(memory) as *mut u16;
            if to.is_null() {
                return Err(Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), to, wide.len());
            let _ = GlobalUnlock(memory);
            // После успеха памятью владеет система.
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0)))?;
            Ok(())
        };
        let done = put().is_ok();
        let _ = CloseClipboard();
        done
    }
}

/// Простое окно с текстом: для случаев, когда своё показать нельзя.
pub fn say(title: &str, text: &str) {
    let flags = MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), flags) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_windows_11_suits() {
        let build = |build| Windows { build, ..Default::default() }.suits();
        assert_eq!([19_045, 20_348, 22_000, 26_100, 0].map(build), [false, false, true, true, true]);
        assert!(Windows::current().build > 10_000, "{:?}", Windows::current());
    }

    /// В отдельной оконной станции, чтобы не тронуть настоящий буфер обмена.
    ///   cargo test --lib -- --ignored clipboard
    #[test]
    #[ignore = "переключает весь процесс на другую оконную станцию"]
    fn clipboard_gets_the_text() {
        use ::windows::Win32::System::StationsAndDesktops::*;
        unsafe {
            let station = CreateWindowStationW(None, 0, 0x37F, None).unwrap();
            SetProcessWindowStation(station).unwrap();
            assert!(copy(HWND::default(), "Заряд: 78%\r\n"));
            OpenClipboard(None).unwrap();
            let data = GetClipboardData(CF_UNICODETEXT.0 as u32).unwrap();
            let text = PCWSTR(GlobalLock(HGLOBAL(data.0)) as _).to_string().unwrap();
            assert_eq!(text, "Заряд: 78%\r\n");
            let _ = GlobalUnlock(HGLOBAL(data.0));
            CloseClipboard().unwrap();
        }
    }

    fn bar(left: i32, top: i32, right: i32, bottom: i32) -> Taskbar {
        let rect = RECT { left, top, right, bottom };
        let monitor = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        Taskbar {
            window: HWND::default(), tray: HWND::default(), rect, monitor, edge: edge(rect, monitor), tray_at: 0, scale: 1.0,
        }
    }

    /// Окно целиком на экране, рядом с панелью и не поверх неё, а спрятанное лежит за ней.
    #[test]
    fn popup_fits_on_every_edge() {
        let size = (340, 296);
        for (bar, edge, center) in [
            (bar(0, 1032, 1920, 1080), Edge::Bottom, 1530),
            (bar(0, 0, 1920, 48), Edge::Top, 1900),
            (bar(0, 0, 64, 1080), Edge::Left, 900),
            (bar(1856, 0, 1920, 1080), Edge::Right, 1060),
        ] {
            assert_eq!(bar.edge, edge);
            let (x, y) = bar.place(size, center, 12, 0.0);
            assert!(x >= 12 && y >= 12 && x + 340 <= 1908 && y + 296 <= 1068, "{edge:?}: {x},{y}");
            let r = bar.rect;
            let apart = x + 340 <= r.left || x >= r.right || y + 296 <= r.top || y >= r.bottom;
            assert!(apart, "{edge:?} перекрывает панель: {x},{y}");
            let (hx, hy) = bar.place(size, center, 12, 1.0);
            let moved = (hx - x).abs() + (hy - y).abs();
            assert!(moved == 352 || moved == 308, "{edge:?}: сдвиг {moved}");
        }
    }
}
