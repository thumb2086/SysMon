use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, PartialEq)]
pub enum TrayAction {
    None,
    Show,
    Hide,
    Quit,
}

pub struct TrayManager {
    _tray: Option<TrayIcon>,
    show_id: MenuId,
    hide_id: MenuId,
    quit_id: MenuId,
    visible: bool,
}

impl TrayManager {
    pub fn new() -> Self {
        let show_id = MenuId::new("sysmon_show");
        let hide_id = MenuId::new("sysmon_hide");
        let quit_id = MenuId::new("sysmon_quit");

        let menu = Menu::new();
        let _ = menu.append(&MenuItem::with_id(show_id.clone(), "顯示視窗", true, None));
        let _ = menu.append(&MenuItem::with_id(hide_id.clone(), "隱藏視窗", true, None));
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&MenuItem::with_id(quit_id.clone(), "離開", true, None));

let tray = match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("SysMon")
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
            show_id,
            hide_id,
            quit_id,
            visible: true,
        }
    }

    pub fn poll_events(&self) -> TrayAction {
        // Handle menu events
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.quit_id {
                return TrayAction::Quit;
            } else if event.id == self.show_id {
                return TrayAction::Show;
            } else if event.id == self.hide_id {
                return TrayAction::Hide;
            }
        }

        // Handle tray icon click events
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            match event {
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } => {
                    return if self.visible {
                        TrayAction::Hide
                    } else {
                        TrayAction::Show
                    };
                }
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Right,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } => {
                    // Right-click shows menu (handled by MenuEvent above)
                    // But also handle as quit for direct right-click
                    return TrayAction::Quit;
                }
                _ => {}
            }
        }
        TrayAction::None
    }
}

fn generate_tray_icon() -> tray_icon::Icon {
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

    tray_icon::Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).expect("valid tray icon")
}