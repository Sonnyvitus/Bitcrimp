#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::{Size, window};
use tracing_subscriber::EnvFilter;

use bitcrimp_lib::ui::BitcrimpApp;
use bitcrimp_lib::ui::theme::UI_FONT;

fn main() -> iced::Result {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let icon = window::icon::from_file_data(
        include_bytes!("../assets/icons/128x128.png"),
        None,
    )
    .ok();

    iced::application(BitcrimpApp::boot, BitcrimpApp::update, BitcrimpApp::view)
        .title(BitcrimpApp::title)
        .theme(BitcrimpApp::theme)
        .subscription(BitcrimpApp::subscription)
        .window(window::Settings {
            size: Size::new(1260.0, 820.0),
            min_size: Some(Size::new(980.0, 660.0)),
            icon,
            exit_on_close_request: false,
            ..Default::default()
        })
        .default_font(UI_FONT)
        .run()
}
