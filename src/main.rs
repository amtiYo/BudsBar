#![windows_subsystem = "windows"]

use budsbar::settings::Store;
use budsbar::{app, link};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, FindWindowW, PostMessageW,
};
use windows::core::{Result, w};

fn main() -> Result<()> {
    unsafe {
        let _instance = CreateMutexW(None, false, w!("Local\\BudsBar"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Уже работает: пусть покажет окно. Так до настроек можно добраться, даже если виджет спрятан.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let hub = FindWindowW(app::HUB_CLASS, None)?;
            return PostMessageW(Some(hub), app::WM_OPEN, WPARAM(0), LPARAM(0));
        }
        app::run(link::run, Store::open())
    }
}
