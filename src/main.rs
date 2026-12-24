#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod dns;
mod platform;

fn main() -> iced::Result {
    iced::application(app::App::new, app::App::update, app::App::view)
        .title("DNS Jumper")
        .theme(app::App::theme)
        .window_size((1120.0, 760.0))
        .run()
}
