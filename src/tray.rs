use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, PartialEq)]
pub enum TrayAction {
    None,
    Show,
    Hide,
    Quit,
}

pub struct TrayManager {
    _tray: Option<TrayIcon>,
    id_show: MenuId,
    id_hide: MenuId,
    id_quit: MenuId,
}

impl TrayManager {
    pub fn new(show_text: &str, hide_text: &str, quit_text: &str, tooltip: &str) -> Self {
        let menu = Menu::new();
        let id_show = MenuId::new("sysmon_show");
        let id_hide = MenuId::new("sysmon_hide");
        let id_quit = MenuId::new("sysmon_quit");

        let _ = menu.append(&MenuItem::with_id(id_show.clone(), show_text, true, None));
        let _ = menu.append(&MenuItem::with_id(id_hide.clone(), hide_text, true, None));
        let _ = menu.append(&tray_icon::menu::PredefinedMenuItem::separator());        let _ = menu.append(&MenuItem::with_id(id_quit.clone(), quit_text, true, None));

        let tray = match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(tooltip)
            .with_icon(generate_tray_icon())
            .build()
        {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!("Failed to create tray icon: {}", e);
                None
            }
        };

        TrayManager {
            _tray: tray,
            id_show,
            id_hide,
            id_quit,
        }
    }

    /// Poll pending tray + menu events. Non-blocking.
    pub fn poll_events(&self) -> TrayAction {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.id_quit {
                return TrayAction::Quit;
            } else if event.id == self.id_show {
                return TrayAction::Show;
            } else if event.id == self.id_hide {
                return TrayAction::Hide;
            }
        }

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            match event {
                TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. } => {
                    return TrayAction::Show;
                }
                TrayIconEvent::DoubleClick { .. } => {
                    return TrayAction::Show;
                }
                _ => {}
            }
        }

        TrayAction::None
    }
}

/// Generate the tray icon at runtime (32x32 RGBA): dark rounded square
/// with three traffic bars (green / yellow / blue).
fn generate_tray_icon() -> Icon {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    let bg = [30u8, 30, 46];
    let bar_colors: [[u8; 3]; 3] = [
        [166, 227, 161], // green
        [249, 226, 175], // yellow
        [137, 180, 250], // blue
    ];
    // Bars: (x_start, width, height)
    let bars: [(usize, usize, usize); 3] = [(7, 5, 10), (14, 5, 17), (21, 5, 24)];
    const BASELINE: usize = 26;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;

            // Rounded-square background mask
            let m = 2.0f32; // margin
            let r = 7.0f32; // corner radius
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

            // Draw bars on top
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
