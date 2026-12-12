#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod appearance;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod window;
#[cfg(windows)]
fn main() {
    window::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Plunk's window runs on Windows. Use the plunk-cli binary on this platform.")
}
