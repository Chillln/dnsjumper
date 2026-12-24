#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
mod dns;
mod platform;
#[cfg(windows)]
mod settings;
mod store;

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("DNS Jumper 仅支持 Windows。");
}
