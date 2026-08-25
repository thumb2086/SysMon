#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod monitor;
mod storage;
mod alerts;
mod tray;
mod ui;
mod service;

#[cfg(windows)]
mod windows_service;

mod ipc;

use eframe::egui;
use single_instance::SingleInstance;
use std::fs;

const DEFAULT_CONFIG: &str = include_str!("config_default.toml");

fn main() {
    tracing_subscriber::fmt()
        .with_max_level(if cfg!(debug_assertions) {
            tracing::Level::DEBUG
        } else {
            tracing::Level::INFO
        })
        .init();

    if std::env::args().any(|a| a == "--service") {
        #[cfg(windows)]
        {
            tracing::info!("Starting in service mode");
            if let Err(e) = windows_service::start() {
                tracing::error!("Service failed: {}", e);
                eprintln!("Service failed: {}", e);
            }
        }
        #[cfg(not(windows))]
        {
            eprintln!("--service is only supported on Windows");
            std::process::exit(1);
        }
        return;
    }

    let instance = SingleInstance::new("SysMon_SingleInstance").unwrap();
    if !instance.is_single() {
        eprintln!("SysMon is already running!");
        return;
    }

    let data_dir = config::app_dir().join("data");
    fs::create_dir_all(&data_dir).ok();

    let config_path = config::Config::config_path();
    if !config_path.exists() {
        fs::write(&config_path, DEFAULT_CONFIG).ok();
    }

    let config = config::Config::load();

    let start_minimized = config.general.start_minimized;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([500.0, 650.0])
            .with_min_inner_size([400.0, 500.0])
            .with_decorations(true)
            .with_resizable(true)
            .with_visible(!start_minimized),
        ..Default::default()
    };

    eframe::run_native(
        "SysMon",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(egui::FontDefinitions::default());
            Ok(Box::new(app::SysMonApp::new(config)))
        }),
    ).unwrap();
}
