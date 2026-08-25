use eframe::egui;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use crate::config::Config;
use crate::service::{MonitorData, MonitorService};
use crate::tray::{TrayAction, TrayManager};
use crate::ui::i18n::I18n;

pub struct SysMonApp {
    config: Config,
    data: Arc<RwLock<MonitorData>>,
    monitor: Option<MonitorService>,
    attached_to_service: bool,
    tray: Option<TrayManager>,
    i18n: I18n,
    current_tab: Tab,
    quit_requested: bool,
    applied_theme: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Tab {
    Dashboard,
    Network,
    Processes,
    Settings,
}

impl SysMonApp {
    pub fn new(config: Config) -> Self {
        // Prefer attaching to the background service if it is running.
        let (data, monitor, attached_to_service) = if crate::ipc::is_service_available() {
            tracing::info!("Attaching to running SysMon service via IPC");
            let data = Arc::new(RwLock::new(MonitorData::default()));
            let poller_data = data.clone();
            std::thread::Builder::new()
                .name("sysmon-ipc-poll".to_string())
                .spawn(move || loop {
                    if let Some(snapshot) = crate::ipc::try_get_snapshot() {
                        *poller_data.write().unwrap() = snapshot.to_monitor_data();
                    }
                    std::thread::sleep(Duration::from_secs(1));
                })
                .ok();
            (data, None, true)
        } else {
            tracing::info!("No service detected; starting local monitoring");
            let svc = MonitorService::new(config.clone());
            let data = svc.data.clone();
            (data, Some(svc), false)
        };

        SysMonApp {
            i18n: I18n::new(&config.interface.language),
            applied_theme: config.interface.theme.clone(),
            tray: Some(TrayManager::new(
                "顯示視窗 / Show",
                "隱藏視窗 / Hide",
                "離開 / Quit",
                "SysMon",
            )),
            config,
            data,
            monitor,
            attached_to_service,
            current_tab: Tab::Dashboard,
            quit_requested: false,
        }
    }

    fn apply_theme(ctx: &egui::Context, theme: &str) {
        match theme {
            "light" => ctx.set_visuals(egui::Visuals::light()),
            _ => ctx.set_visuals(egui::Visuals::dark()),
        }
    }

    fn handle_tray_and_window_events(&mut self, ctx: &egui::Context) {
        if let Some(tray) = &self.tray {
            match tray.poll_events() {
                TrayAction::Show => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayAction::Hide => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                TrayAction::Quit => {
                    self.quit_requested = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                TrayAction::None => {}
            }
        }

        // Intercept window close: hide to tray instead of quitting.
        let close_requested =
            ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.quit_requested && self.config.general.minimize_to_tray {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            tracing::debug!("Window closed to tray");
        }
    }
}

impl eframe::App for SysMonApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));

        self.handle_tray_and_window_events(ctx);

        if self.applied_theme != self.config.interface.theme {
            Self::apply_theme(ctx, &self.config.interface.theme);
            self.applied_theme = self.config.interface.theme.clone();
        }

        // Zero-blocking read of the latest monitor snapshot.
        let snapshot = self.data.read().unwrap().clone();

        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("SysMon");
                ui.separator();

                if ui.selectable_label(self.current_tab == Tab::Dashboard, self.i18n.t("dashboard")).clicked() {
                    self.current_tab = Tab::Dashboard;
                }
                if ui.selectable_label(self.current_tab == Tab::Network, self.i18n.t("network")).clicked() {
                    self.current_tab = Tab::Network;
                }
                if ui.selectable_label(self.current_tab == Tab::Processes, self.i18n.t("processes")).clicked() {
                    self.current_tab = Tab::Processes;
                }
                if ui.selectable_label(self.current_tab == Tab::Settings, self.i18n.t("settings")).clicked() {
                    self.current_tab = Tab::Settings;
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.current_tab {
                Tab::Dashboard => crate::ui::dashboard::render(
                    ui,
                    &snapshot,
                    &self.config,
                    &self.i18n,
                ),
                Tab::Network => crate::ui::network::render(
                    ui,
                    &snapshot,
                    &self.config,
                    &self.i18n,
                ),
                Tab::Processes => crate::ui::processes::render(
                    ui,
                    &snapshot,
                    &self.i18n,
                ),
                Tab::Settings => {
                    match crate::ui::settings::render(ui, &mut self.config, &self.i18n, self.attached_to_service) {
                        crate::ui::settings::SettingsAction::Saved => {
                            self.i18n = I18n::new(&self.config.interface.language);
                        }
                        crate::ui::settings::SettingsAction::Reset => {
                            self.i18n = I18n::new(&self.config.interface.language);
                        }
                        crate::ui::settings::SettingsAction::None => {}
                    }
                }
            }
        });
    }

}

impl Drop for SysMonApp {
    fn drop(&mut self) {
        if let Some(monitor) = &mut self.monitor {
            monitor.shutdown();
        }
    }
}
