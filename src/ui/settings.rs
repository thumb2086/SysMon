use eframe::egui;

use crate::config::Config;
use crate::ui::i18n::I18n;

#[derive(Debug, Clone, PartialEq)]
pub enum SettingsAction {
    None,
    Saved,
    Reset,
}

#[derive(Debug, Clone, PartialEq)]
enum ServiceState {
    Running,
    Stopped,
    NotInstalled,
}

#[cfg(target_os = "windows")]
pub fn render(
    ui: &mut egui::Ui,
    config: &mut Config,
    i18n: &I18n,
    attached_to_service: bool,
) -> SettingsAction {
    let action = render_common(ui, config, i18n);

    ui.add_space(8.0);

    // Background service management
    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.label(i18n.t("service"));
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            if attached_to_service {
                ui.colored_label(egui::Color32::from_rgb(166, 227, 161), format!("● {}", i18n.t("mode_service")));
            } else {
                ui.colored_label(egui::Color32::from_rgb(249, 226, 175), format!("● {}", i18n.t("mode_local")));
            }
        });

        ui.add_space(4.0);

        let state = query_service_state();
        match state {
            ServiceState::Running => {
                ui.horizontal(|ui| {
                    ui.colored_label(egui::Color32::from_rgb(166, 227, 161), i18n.t("service_running"));
                    if ui.button(i18n.t("service_stop")).clicked() {
                        sc_control(&["stop", "SysMon"]);
                    }
                    if ui.button(i18n.t("service_uninstall")).clicked() {
                        sc_control(&["stop", "SysMon"]);
                        sc_control(&["delete", "SysMon"]);
                    }
                });
            }
            ServiceState::Stopped => {
                ui.horizontal(|ui| {
                    ui.colored_label(egui::Color32::from_rgb(243, 139, 168), i18n.t("service_stopped"));
                    if ui.button(i18n.t("service_start")).clicked() {
                        sc_control(&["start", "SysMon"]);
                    }
                    if ui.button(i18n.t("service_uninstall")).clicked() {
                        sc_control(&["delete", "SysMon"]);
                    }
                });
            }
            ServiceState::NotInstalled => {
                ui.horizontal(|ui| {
                    ui.label(i18n.t("service_not_installed"));
                    if ui.button(i18n.t("service_install")).clicked() {
                        install_service();
                    }
                });
            }
        }

        if ui.small_button(i18n.t("refresh")).clicked() {
            // State is re-queried every frame; this button exists for UX clarity.
        }
    });

    action
}

#[cfg(not(target_os = "windows"))]
pub fn render(
    ui: &mut egui::Ui,
    config: &mut Config,
    i18n: &I18n,
    _attached_to_service: bool,
) -> SettingsAction {
    render_common(ui, config, i18n)
}

fn render_common(ui: &mut egui::Ui, config: &mut Config, i18n: &I18n) -> SettingsAction {
    let mut action = SettingsAction::None;

    ui.heading(i18n.t("settings"));
    ui.separator();

    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.label(i18n.t("traffic_limits"));

        ui.horizontal(|ui| {
            ui.label(format!("{} (GB):", i18n.t("daily_limit")));
            ui.add(egui::DragValue::new(&mut config.network.daily_limit_gb)
                .speed(0.1)
                .range(0.1..=1000.0)
                .suffix(" GB"));
        });

        ui.horizontal(|ui| {
            ui.label(format!("{} (GB):", i18n.t("monthly_limit")));
            ui.add(egui::DragValue::new(&mut config.network.monthly_limit_gb)
                .speed(1.0)
                .range(1.0..=10000.0)
                .suffix(" GB"));
        });

        ui.horizontal(|ui| {
            ui.label(format!("{}:", i18n.t("alerts")));
            let mut warning_pct = config.network.warning_threshold * 100.0;
            ui.add(egui::DragValue::new(&mut warning_pct)
                .speed(1.0)
                .range(50.0..=99.0)
                .suffix("%"));
            config.network.warning_threshold = warning_pct / 100.0;
        });
    });

    ui.add_space(8.0);

    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.label(i18n.t("alerts"));

        ui.checkbox(&mut config.alerts.enabled, i18n.t("enable_alerts"));
        ui.checkbox(&mut config.alerts.notification_sound, i18n.t("notification_sound"));
        ui.checkbox(&mut config.alerts.auto_disconnect_on_limit, i18n.t("auto_disconnect"));
        if config.alerts.auto_disconnect_on_limit
            && ui.small_button(i18n.t("reconnect")).clicked()
        {
            reconnect_all();
        }
    });

    ui.add_space(8.0);

    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.label(i18n.t("general"));

        ui.checkbox(&mut config.general.start_with_windows, i18n.t("start_with_windows"));
        ui.checkbox(&mut config.general.minimize_to_tray, i18n.t("minimize_to_tray"));
        ui.checkbox(&mut config.interface.show_gpu, i18n.t("show_gpu"));
    });

    ui.add_space(8.0);

    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.label(i18n.t("interface"));

        ui.horizontal(|ui| {
            ui.label(format!("{}:", i18n.t("theme")));
            ui.selectable_value(&mut config.interface.theme, "dark".to_string(), i18n.t("dark"));
            ui.selectable_value(&mut config.interface.theme, "light".to_string(), i18n.t("light"));
        });

        ui.horizontal(|ui| {
            ui.label(format!("{}:", i18n.t("language")));
            ui.selectable_value(&mut config.interface.language, "zh-TW".to_string(), "中文");
            ui.selectable_value(&mut config.interface.language, "en".to_string(), "English");
        });
    });

    ui.add_space(8.0);

    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.label(i18n.t("data"));

        if ui.button(i18n.t("reset_db")).clicked() {
            match crate::storage::Database::new() {
                Ok(db) => {
                    db.reset_all();
                    tracing::info!("Traffic database reset from settings");
                }
                Err(e) => tracing::error!("Cannot open database for reset: {}", e),
            }
        }
    });

    ui.add_space(16.0);

    ui.horizontal(|ui| {
        if ui.button(i18n.t("save")).clicked() {
            config.save();
            set_autostart(config.general.start_with_windows);
            action = SettingsAction::Saved;
        }

        if ui.button(i18n.t("reset")).clicked() {
            *config = Config::default();
            config.save();
            action = SettingsAction::Reset;
        }
    });

    action
}

#[cfg(windows)]
fn run_sc(args: &[&str]) -> Option<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    std::process::Command::new("sc")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
}

#[cfg(windows)]
fn query_service_state() -> ServiceState {
    match run_sc(&["query", "SysMon"]) {
        Some(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if stdout.contains("RUNNING") {
                ServiceState::Running
            } else if stdout.contains("STOPPED") || stdout.contains("PAUSED") {
                ServiceState::Stopped
            } else {
                ServiceState::NotInstalled
            }
        }
        None => ServiceState::NotInstalled,
    }
}

#[cfg(windows)]
fn sc_control(args: &[&str]) {
    if let Some(output) = run_sc(args) {
        if !output.status.success() {
            tracing::warn!("sc {} failed: {}", args.join(" "), String::from_utf8_lossy(&output.stderr));
        }
    }
}

#[cfg(windows)]
fn install_service() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(path) = exe.to_str() {
            let bin_path = format!("\"{}\" --service", path);
            if let Some(output) = run_sc(&["create", "SysMon", &format!("binPath={}", bin_path), "start=", "auto", "DisplayName=", "SysMon"]) {
                if output.status.success() {
                    tracing::info!("Service installed");
                    run_sc(&["description", "SysMon,", "SysMon System Monitor Service"]);
                    run_sc(&["start", "SysMon"]);
                } else {
                    tracing::error!("Service install failed: {}", String::from_utf8_lossy(&output.stderr));
                }
            }
        }
    }
}

#[cfg(windows)]
fn reconnect_all() {
    let networks = sysinfo::Networks::new_with_refreshed_list();
    for name in networks.keys() {
        let lower = name.to_lowercase();
        if lower.contains("loopback") || lower == "lo" || lower.contains("bluetooth") {
            continue;
        }
        let _ = crate::monitor::network::reconnect_network(name);
    }
}

#[cfg(not(windows))]
fn reconnect_all() {}

#[cfg(target_os = "windows")]
fn set_autostart(enable: bool) {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = r"Software\Microsoft\Windows\CurrentVersion\Run";

    if let Ok(key) = hkcu.open_subkey_with_flags(path, KEY_WRITE) {
        if enable {
            if let Ok(exe_path) = std::env::current_exe() {
                if let Some(path_str) = exe_path.to_str() {
                    key.set_value("SysMon", &path_str).ok();
                }
            }
        } else {
            key.delete_value("SysMon").ok();
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn set_autostart(_enable: bool) {}
