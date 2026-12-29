#![windows_subsystem = "windows"]

mod autostart;
mod countries;
mod http;
mod model;
mod render;
mod sources;
mod store;
mod webview;
mod window;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
use windows::core::{HSTRING, w};

fn main() {
    unsafe {
        // Single instance: if a widget is already open, do not open another one.
        let _mutex = CreateMutexW(None, true, w!("Local\\BslTop10Widget"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        if let Err(e) = window::run() {
            MessageBoxW(None, &HSTRING::from(format!("The widget could not start:\n{e}")), w!("BSL Top 10"), MB_ICONERROR);
        }
    }
}
