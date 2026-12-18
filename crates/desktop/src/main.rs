#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")] // no console window behind the release .exe
//! Riftbound practice simulator: the desktop app. Everything is in the library (`lib.rs`).

fn main() -> eframe::Result<()> {
    rbapp::run_desktop()
}
