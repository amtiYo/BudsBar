//! Starting together with Windows. A plain exe registers itself in the Run key; a package from the
//! Microsoft Store has its own private registry, so there Windows has to be asked for a startup task.

use crate::shell;
use std::path::Path;
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, h, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Task Manager notes here that the user has turned the autostart off.
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE: PCWSTR = w!("BudsBar");

pub fn enabled() -> bool {
    match task() {
        Some(task) => matches!(task.State(), Ok(StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy)),
        None => registered(),
    }
}

pub fn set(on: bool) {
    match task() {
        Some(task) if on => {
            let state = task.RequestEnableAsync().and_then(|request| request.join());
            // Whoever turned it off in the Windows settings can only turn it on there.
            if state == Ok(StartupTaskState::DisabledByUser) {
                shell::open(w!("ms-settings:startupapps"));
            }
        }
        Some(task) => drop(task.Disable()),
        None => register(on),
    }
}

/// The program was moved to another folder while the autostart still points to the old one.
pub fn repair() {
    if !packaged() && entry().is_some_and(|entry| !Path::new(entry.trim_matches('"')).exists()) {
        register(true);
    }
}

/// Installed from the Microsoft Store.
pub fn packaged() -> bool {
    unsafe { GetCurrentPackageFullName(&mut 0, None) != APPMODEL_ERROR_NO_PACKAGE }
}

/// The task is declared under this name in `store/AppxManifest.xml`.
fn task() -> Option<StartupTask> {
    packaged().then(|| StartupTask::GetAsync(h!("BudsBar")).and_then(|task| task.join()).ok()).flatten()
}

fn command() -> HSTRING {
    HSTRING::from(format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()))
}

/// The command registered under our name.
fn entry() -> Option<String> {
    shell::registry_text(HKEY_CURRENT_USER, RUN, VALUE)
}

fn registered() -> bool {
    if entry().is_none_or(|entry| entry != command().to_string_lossy()) {
        return false;
    }
    let mut flags = [0u8; 12];
    let mut size = flags.len() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            VALUE,
            RRF_RT_REG_BINARY,
            None,
            Some(flags.as_mut_ptr() as _),
            Some(&mut size),
        )
    };
    read != ERROR_SUCCESS || flags[0] & 1 == 0
}

fn register(on: bool) {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, VALUE);
        if on {
            let command = command();
            let bytes = (command.len() + 1) * 2;
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, VALUE, REG_SZ.0, Some(command.as_ptr() as _), bytes as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, VALUE);
        }
    }
}
