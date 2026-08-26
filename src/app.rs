use eframe::egui;
use std::sync::{Arc, RwLock, mpsc};
use std::time::Duration;

use crate::config::Config;
use crate::service::{MonitorData, MonitorService};
use crate::tray::{TrayAction, TrayManager};
use crate::ui::i18n::I18n;

#[derive(Debug, Clone, PartialEq)]
enum AttachState {
    /// Background probe in flight — UI shows last-known data (zeros at boot).
    Probing,
    /// Connected to the background service via IPC.
    Attached,
    /// No service found — running our own local monitor.
    Local,
}

pub struct SysMonApp {
    config: Config,
    data: Arc<RwLock<MonitorData>>,
    monitor: Option<MonitorService>,
    attach: AttachState,
    probe_rx: Option<mpsc::Receiver<bool>>,
    /// Signalled by the IPC poller on every successful snapshot.
    snapshot_rx: Option<mpsc::Receiver<()>>,
    /// Tells the IPC poller to stop (used when falling back to local mode).
    poller_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Last time a snapshot arrived (Attached mode health check).
    last_snapshot: Option<std::time::Instant>,
    tray: Option<TrayManager>,
    i18n: I18n,
    current_tab: Tab,
    applied_theme: String,
    /// We issue every Visible() command ourselves, so this stays accurate.
    window_visible: bool,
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
        // NEVER probe the service on the UI thread — a hung service would
        // freeze the whole app. Probe in the background instead.
        let (probe_tx, probe_rx) = mpsc::channel::<bool>();
        std::thread::Builder::new()
            .name("sysmon-probe".to_string())
            .spawn(move || {
                tracing::info!("Probing service at {}", crate::ipc::pipe_name());
                let available = crate::ipc::is_service_available();
                let _ = probe_tx.send(available);
            })
            .ok();

        let window_visible = !config.general.start_minimized;

        SysMonApp {
            i18n: I18n::new(&config.interface.language),
            tray: Some(TrayManager::new()),
            config,
            data: Arc::new(RwLock::new(MonitorData::default())),
            monitor: None,
            attach: AttachState::Probing,
            probe_rx: Some(probe_rx),
            snapshot_rx: None,
            poller_stop: None,
            last_snapshot: None,
            current_tab: Tab::Dashboard,
            applied_theme: String::new(),
            window_visible,
        }
    }

    fn start_local_monitor(&mut self) {
        if self.attach != AttachState::Local {
            tracing::info!("Starting local monitoring");
        }
        // Stop the IPC poller if one is running.
        if let Some(flag) = &self.poller_stop {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.poller_stop = None;
        self.snapshot_rx = None;

        let svc = MonitorService::new(self.config.clone());
        self.data = svc.data.clone();
        self.monitor = Some(svc);
        self.attach = AttachState::Local;
    }

    fn attach_to_service(&mut self) {
        tracing::info!("Attaching to running SysMon service via IPC");
        let poller_data = self.data.clone();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_flag = stop.clone();
        let (tx, rx) = mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("sysmon-ipc-poll".to_string())
            .spawn(move || {
                let mut first = true;
                loop {
                    if stop_flag.load(std::sync::atomic::Ordering::Relaxed) {
                        tracing::info!("IPC poller stopped");
                        break;
                    }
                    if let Some(snapshot) = crate::ipc::try_get_snapshot() {
                        if first {
                            tracing::info!("IPC poller: first snapshot received");
                            first = false;
                        }
                        if let Ok(mut d) = poller_data.write() {
                            *d = snapshot.to_monitor_data();
                        }
                        let _ = tx.send(());
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            })
            .ok();
        self.poller_stop = Some(stop);
        self.snapshot_rx = Some(rx);
        self.last_snapshot = Some(std::time::Instant::now());
        self.attach = AttachState::Attached;
    }

    /// If the service stops delivering snapshots, fall back to local
    /// monitoring so the UI keeps working no matter how broken the
    /// service is (old version, deadlock, crashed monitor thread...).
    fn check_service_health(&mut self) {
        if self.attach != AttachState::Attached {
            return;
        }
        if let Some(rx) = &self.snapshot_rx {
            while rx.try_recv().is_ok() {
                self.last_snapshot = Some(std::time::Instant::now());
            }
        }
        if let Some(last) = self.last_snapshot {
            if last.elapsed() > Duration::from_secs(10) {
                tracing::warn!("Service stale for >10s; falling back to local monitoring");
                self.start_local_monitor();
            }
        }
    }

    fn apply_theme(ctx: &egui::Context, theme: &str) {
        match theme {
            "light" => ctx.set_visuals(egui::Visuals::light()),
            _ => ctx.set_visuals(egui::Visuals::dark()),
        }
    }
}

impl eframe::App for SysMonApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));

        if self.applied_theme.is_empty() || self.applied_theme != self.config.interface.theme {
            Self::apply_theme(ctx, &self.config.interface.theme);
            self.applied_theme = self.config.interface.theme.clone();
        }

        // ---- Resolve background probe (non-blocking) ----
        if self.attach == AttachState::Probing {
            if let Some(rx) = &self.probe_rx {
                match rx.try_recv() {
                    Ok(true) => {
                        self.probe_rx = None;
                        self.attach_to_service();
                    }
                    Ok(false) => {
                        self.probe_rx = None;
                        self.start_local_monitor();
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.probe_rx = None;
                        self.start_local_monitor();
                    }
                }
            } else {
                self.start_local_monitor();
            }
        }

        // ---- Service health: fall back to local mode if service is stale ----
        self.check_service_health();

        // ---- Tray events ----
        if let Some(tray) = &mut self.tray {            match tray.poll_events() {
                TrayAction::Toggle => {
                    self.window_visible = !self.window_visible;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(self.window_visible));
                    if self.window_visible {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                TrayAction::Quit => {
                    tracing::info!("Quit requested from tray");
                    // Trigger the natural close flow — never exit(0) from here,
                    // it deadlocks in atexit while tearing down GPU/tokio resources.
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                TrayAction::None => {}
            }
        }

        // ---- Window close button: quit via the natural eframe flow ----
        // Do NOT cancel, do NOT exit(0): returning from update() with
        // close_requested=true lets eframe shut down cleanly (Drop runs).
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested {
            tracing::info!("Quit requested from window close");
        }

        // Zero-blocking read of the latest snapshot.
        let snapshot = self.data.read().unwrap_or_else(|e| e.into_inner()).clone();

        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(format!("SysMon v{}", env!("CARGO_PKG_VERSION")));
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

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mode = match self.attach {
                        AttachState::Probing => self.i18n.t("mode_local"),
                        AttachState::Attached => self.i18n.t("mode_service"),
                        AttachState::Local => self.i18n.t("mode_local"),
                    };
                    ui.small(mode);
                });
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.current_tab {
                Tab::Dashboard => crate::ui::dashboard::render(ui, &snapshot, &self.config, &self.i18n),
                Tab::Network => crate::ui::network::render(ui, &snapshot, &self.config, &self.i18n),
                Tab::Processes => crate::ui::processes::render(ui, &snapshot, &self.i18n),
                Tab::Settings => {
                    let attached = self.attach == AttachState::Attached;
                    match crate::ui::settings::render(ui, &mut self.config, &self.i18n, attached) {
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