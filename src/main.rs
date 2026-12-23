#![windows_subsystem = "windows"]

use budsbar::settings::Store;
use budsbar::{app, link, report, shell};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, FindWindowW, PostMessageW,
};
use windows::core::w;

fn main() {
    let windows = shell::Windows::current();
    if !windows.suits() {
        let text = format!("BudsBar работает только в Windows 11, а здесь {windows}.");
        return shell::say("Нужна Windows 11", &text);
    }
    unsafe {
        let _instance = CreateMutexW(None, false, w!("Local\\BudsBar"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Уже работает: пусть покажет окно. Так до настроек можно добраться, даже если виджет спрятан.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if let Ok(hub) = FindWindowW(app::HUB_CLASS, None) {
                let _ = PostMessageW(Some(hub), app::WM_OPEN, WPARAM(0), LPARAM(0));
            }
            return;
        }
    }
    report::remember_crashes();
    if let Err(error) = app::run(link::run, Store::open()) {
        let text = format!("{error}\n\nWindows {windows}\n\nCtrl+C скопирует этот текст, пришли его автору.");
        shell::say("BudsBar не запустился", &text);
    }
}
