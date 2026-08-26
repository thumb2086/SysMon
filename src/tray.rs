use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent, Icon};

#[derive(Debug, Clone, PartialEq)]
pub enum TrayAction {
    None,
    Toggle,
    Quit,
}

pub struct TrayManager {
    _tray: Option<TrayIcon>,
}

impl TrayManager {
    pub fn new() -> Self {
        let tray = match TrayIconBuilder::new()
            .with_tooltip("SysMon - Click: Toggle, Right-click: Quit")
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

        TrayManager { _tray: tray }
    }

    pub fn poll_events(&mut self) -> TrayAction {
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            match event {
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } => return TrayAction::Toggle,
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Right,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } => return TrayAction::Quit,
                _ => {}
            }
        }
        TrayAction::None
    }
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
    let root_path = r"Control Panel\NotifyIconSettings";
    let root = match hkcu.open_subkey_with_flags(root_path, KEY_READ | KEY_WRITE) {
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

impl Default for TrayManager {
    fn default() -> Self {
        Self::new()
    }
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