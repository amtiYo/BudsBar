#![windows_subsystem = "windows"]

use budsbar::lang::{Lang, fill};
use budsbar::settings::Store;
use budsbar::{app, link, report, shell, update};
use std::io::Write;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, FindWindowW, PostMessageW};
use windows::core::w;

fn main() {
    // An update starts the new exe this way to make sure that it works here at all.
    if std::env::args().any(|a| a == "--version") {
        let _ = writeln!(std::io::stdout(), "{}", update::VERSION);
        return;
    }
    if std::env::args().any(|a| a == update::CHECK) {
        std::process::exit(update::glance(&(Box::new(update::download) as update::Fetch)));
    }
    let windows = shell::Windows::current();
    if !windows.suits() {
        let lang = Lang::system();
        let text = fill(lang.needs_windows_11_text, [("windows", &format!("Windows {windows}"))]);
        return shell::say(lang.needs_windows_11, &text);
    }
    let instance = unsafe {
        let instance = CreateMutexW(None, false, w!("Local\\BudsBar"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Already running: let it show its window. This way the settings can be reached even if the widget is hidden.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if let Ok(hub) = FindWindowW(app::HUB_CLASS, None) {
                let _ = PostMessageW(Some(hub), app::WM_OPEN, WPARAM(0), LPARAM(0));
            }
            return;
        }
        instance
    };
    report::remember_crashes();
    let store = Store::open();
    let lang = store.settings.lang();
    let updates = update::possible().then(|| Box::new(update::download) as update::Fetch);
    match app::run(link::run, store, updates) {
        Ok(app::Exit::Quit) => {}
        Ok(app::Exit::Restart) => {
            // Otherwise the new version would take us for a program that is already running.
            if let Ok(instance) = instance {
                let _ = unsafe { CloseHandle(instance) };
            }
            update::restart();
        }
        Err(error) => shell::say(lang.failed, &format!("{error}\n\nWindows {windows}\n\n{}", lang.failed_text)),
    }
}
