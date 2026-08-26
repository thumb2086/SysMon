use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct TrayManager {
    _tray: Option<TrayIcon>,
}

impl TrayManager {
    /// Creates the tray icon and two dedicated event threads.
    ///
    /// CRITICAL: tray events are handled on background threads with BLOCKING
    /// recv, NOT in egui's update() — when the window is hidden, egui stops
    /// calling update(), so any polling there would deadlock the tray
    /// (hidden window can never be restored or closed).
    /// `egui::Context::send_viewport_cmd` is thread-safe.
    pub fn new(
        ctx: egui::Context,
        visible: Arc<AtomicBool>,
        show_text: &str,
        hide_text: &str,
        quit_text: &str,
    ) -> Self {
        let show_id = MenuId::new("sysmon_show");
        let hide_id = MenuId::new("sysmon_hide");
        let quit_id = MenuId::new("sysmon_quit");

        let menu = Menu::new();
        let _ = menu.append(&MenuItem::with_id(show_id.clone(), show_text, true, None));
        let _ = menu.append(&MenuItem::with_id(hide_id.clone(), hide_text, true, None));
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&MenuItem::with_id(quit_id.clone(), quit_text, true, None));

        let tray = match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("SysMon")
            .with_icon(generate_tray_icon())
            .build()
        {
            Ok(t) => {
                tracing::info!("Tray icon created");
                promote_tray_icon();
                Some(t)
            }
            Err(e) => {
                tracing::warn!("Failed to create tray icon: {}", e);
                None
            }
        };

        // Thread 1: native menu item clicks
        {
            let ctx = ctx.clone();
            let visible = visible.clone();
            let (sid, hid, qid) = (show_id.clone(), hide_id.clone(), quit_id.clone());
            std::thread::Builder::new()
                .name("sysmon-tray-menu".to_string())
                .spawn(move || loop {
                    match MenuEvent::receiver().recv() {
                        Ok(event) => {
                            if event.id == sid {
                                show_window(&ctx, &visible);
                            } else if event.id == hid {
                                hide_window(&ctx, &visible);
                            } else if event.id == qid {
                                quit_app(&ctx);
                            }
                        }
                        Err(e) => {
                            tracing::error!("MenuEvent channel closed: {}", e);
                            break;
                        }
                    }
                })
                .ok();
        }

        // Thread 2: tray icon clicks (left = toggle; right opens the native menu)
        {
            let ctx = ctx.clone();
            let visible = visible.clone();
            std::thread::Builder::new()
                .name("sysmon-tray-click".to_string())
                .spawn(move || loop {
                    match TrayIconEvent::receiver().recv() {
                        Ok(TrayIconEvent::Click {
                            button: tray_icon::MouseButton::Left,
                            button_state: tray_icon::MouseButtonState::Up,
                            ..
                        }) => {
                            if visible.load(Ordering::Relaxed) {
                                hide_window(&ctx, &visible);
                            } else {
                                show_window(&ctx, &visible);
                            }
                        }
                        Ok(_) => {}
                        Err(e) => {
                            tracing::error!("TrayIconEvent channel closed: {}", e);
                            break;
                        }
                    }
                })
                .ok();
        }

        TrayManager { _tray: tray }
    }
}

fn show_window(ctx: &egui::Context, visible: &AtomicBool) {
    visible.store(true, Ordering::Relaxed);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

fn hide_window(ctx: &egui::Context, visible: &AtomicBool) {
    visible.store(false, Ordering::Relaxed);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
}

fn quit_app(ctx: &egui::Context) {
    tracing::info!("Quit requested from tray menu");
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    ctx.request_repaint();
}

/// Windows 11 hides new tray icons in the overflow flyout by default.
/// Promote ours via HKCU\Control Panel\NotifyIconSettings\<hash>\IsPromoted=1
/// so it always shows on the taskbar. Harmless no-op on other versions.
fn promote_tray_icon() {
    use winreg::enums::*;
    use winreg::RegKey;

    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return,
    };
    let exe_str = exe.to_string_lossy().to_lowercase();

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let root = match hkcu.open_subkey_with_flags(r"Control Panel\NotifyIconSettings", KEY_READ | KEY_WRITE) {
        Ok(k) => k,
        Err(e) => {
            tracing::debug!("NotifyIconSettings not available: {}", e);
            return;
        }
    };

    for key_name in root.enum_keys().flatten() {
        let sub = match root.open_subkey_with_flags(&key_name, KEY_READ | KEY_WRITE) {
            Ok(k) => k,
            Err(_) => continue,
        };
        let path: String = sub.get_value("ExecutablePath").unwrap_or_default();
        if path.to_lowercase() == exe_str {
            if let Err(e) = sub.set_value("IsPromoted", &1u32) {
                tracing::debug!("IsPromoted write failed: {}", e);
            } else {
                tracing::info!("Tray icon promoted to taskbar");
            }
            return;
        }
    }
    tracing::debug!("Tray icon entry not yet in NotifyIconSettings; will promote next launch");
}

fn generate_tray_icon() -> Icon {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    let bg = [30u8, 30, 46];
    let bar_colors: [[u8; 3]; 3] = [
        [166, 227, 161],
        [249, 226, 175],
        [137, 180, 250],
    ];
    let bars: [(usize, usize, usize); 3] = [(7, 5, 10), (14, 5, 17), (21, 5, 24)];
    const BASELINE: usize = 26;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;

            let m = 2.0f32;
            let r = 7.0f32;
            let fx = x as f32;
            let fy = y as f32;
            let size = SIZE as f32 - 1.0 - m;
            let inside = fx >= m && fy >= m && fx <= size && fy <= size;
            let corner = |cx: f32, cy: f32| -> bool {
                let dx = fx - cx;
                let dy = fy - cy;
                dx * dx + dy * dy <= r * r
            };
            let in_rounded = inside
                && !(fx < m + r && fy < m + r && !corner(m + r, m + r))
                && !(fx > size - r && fy < m + r && !corner(size - r, m + r))
                && !(fx < m + r && fy > size - r && !corner(m + r, size - r))
                && !(fx > size - r && fy > size - r && !corner(size - r, size - r));

            if !in_rounded {
                continue;
            }

            rgba[idx] = bg[0];
            rgba[idx + 1] = bg[1];
            rgba[idx + 2] = bg[2];
            rgba[idx + 3] = 255;

            for (i, &(bx, bw, bh)) in bars.iter().enumerate() {
                if x >= bx && x < bx + bw && y >= BASELINE - bh && y < BASELINE {
                    let c = bar_colors[i];
                    rgba[idx] = c[0];
                    rgba[idx + 1] = c[1];
                    rgba[idx + 2] = c[2];
                    rgba[idx + 3] = 255;
                }
            }
        }
    }

    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).expect("valid tray icon")
}
