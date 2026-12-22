#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::{Size, window};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use bitcrimp_lib::ui::{BitcrimpApp, START_WINDOW_WIDTH};
use bitcrimp_lib::ui::theme::UI_FONT;

/// Ab dieser Größe wird `bitcrimp.log` beim Start nach `bitcrimp.log.old` verschoben.
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

/// Öffnet `bitcrimp.log` neben `bitcrimp.db`. Ein Fenster-Programm hat keine Konsole: ohne
/// Logdatei wären Warnungen (z. B. „weiche auf SSD aus“) unsichtbar.
fn open_log_file() -> Option<std::fs::File> {
    let path = bitcrimp_lib::service::resolve_db_path().with_file_name("bitcrimp.log");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()
}

fn main() -> iced::Result {
    let console_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let console_layer = tracing_subscriber::fmt::layer().with_filter(console_filter);
    // In die Datei nur Bitcrimps eigene Meldungen (keine Grafik-Bibliotheken), SSD-schonend.
    let file_layer = open_log_file().map(|file| {
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_target(false)
            .with_writer(std::sync::Mutex::new(file))
            .with_filter(EnvFilter::new("bitcrimp_lib=info"))
    });
    let _ = tracing_subscriber::registry()
        .with(console_layer)
        .with(file_layer)
        .try_init();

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
            size: Size::new(START_WINDOW_WIDTH, 900.0),
            min_size: Some(Size::new(980.0, 660.0)),
            icon,
            exit_on_close_request: false,
            ..Default::default()
        })
        .default_font(UI_FONT)
        .run()
}
