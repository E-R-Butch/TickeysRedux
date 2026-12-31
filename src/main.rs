//! OS-specific event loops share the same tickeys_lib audio engine.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(target_os = "macos")]
mod app_state;
#[cfg(target_os = "macos")]
mod cocoa_util;
#[cfg(target_os = "macos")]
mod core_foundation;
#[cfg(target_os = "macos")]
mod core_graphics;
#[cfg(target_os = "macos")]
mod event_tap;
#[cfg(target_os = "macos")]
mod input_recovery;
#[cfg(target_os = "macos")]
mod iokit;
#[cfg(target_os = "macos")]
mod launcher;
#[cfg(target_os = "macos")]
mod pref;
#[cfg(target_os = "macos")]
mod settings_ui;
#[cfg(target_os = "macos")]
mod settings_window;
#[cfg(target_os = "macos")]
use tickeys_lib as tickeys;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::{input_monitoring_active, open_input_monitoring_settings, recheck_input_monitoring};

#[cfg(target_os = "macos")]
fn main() {
    macos::run();
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!("Tickeys Redux currently supports macOS and Windows.");
    std::process::exit(1);
}
