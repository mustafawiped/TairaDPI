#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
mod service;

fn main() {
    #[cfg(windows)]
    if let Err(error) = service::dispatch() {
        eprintln!("TairaDPI: {error}");
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    {
        eprintln!("TairaDPI service requires Windows 10/11 x64.");
        std::process::exit(1);
    }
}
