#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use single_instance::SingleInstance;
use std::fs;

use sysmon::app;
use sysmon::config;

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
            if let Err(e) = sysmon::windows_service::start() {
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

    let instance_name = std::env::var("SYSMON_INSTANCE_NAME")
        .unwrap_or_else(|_| "SysMon_SingleInstance".to_string());
    let instance = SingleInstance::new(&instance_name).unwrap();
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
            // Load CJK font for Chinese text support
            let mut fonts = egui::FontDefinitions::default();
            let font_paths = [
                "C:\\Windows\\Fonts\\msyh.ttc",   // Microsoft YaHei
                "C:\\Windows\\Fonts\\msjh.ttc",   // Microsoft JhengHei
                "C:\\Windows\\Fonts\\mingliu.ttc", // MingLiU
            ];
            for path in &font_paths {
                if let Ok(data) = std::fs::read(path) {
                    let name = std::path::Path::new(path)
                        .file_stem()
                        .unwrap()
                        .to_string_lossy()
                        .to_string();
                    fonts.font_data.insert(
                        name.clone(),
                        egui::FontData::from_owned(data),
                    );
                    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                        family.insert(0, name.clone());
                    }
                    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                        family.insert(0, name);
                    }
                    tracing::info!("Loaded CJK font: {}", path);
                    break;
                }
            }
            cc.egui_ctx.set_fonts(fonts);

            Ok(Box::new(app::SysMonApp::new(config)))
        }),
    ).unwrap();
}
