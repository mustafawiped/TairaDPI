#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod service;

fn main() {
    #[cfg(windows)]
    if let Err(error) = service::dispatch() {
        eprintln!("TairaDPI: {error}");
        std::process::exit(1);
    }
    #[cfg(target_os = "linux")]
    if let Err(error) = linux::run() {
        eprintln!("TairaDPI: {error}");
        std::process::exit(1);
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        eprintln!("TairaDPI service requires Windows 10/11 x64 or Linux.");
        std::process::exit(1);
    }
}
