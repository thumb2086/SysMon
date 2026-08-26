use eframe::egui;
use crate::config::Config;
use crate::service::MonitorData;
use crate::ui::i18n::I18n;
use super::{progress_bar, format_bytes, format_speed};

pub fn render(
    ui: &mut egui::Ui,
    data: &MonitorData,
    config: &Config,
    i18n: &I18n,
) {
    ui.heading(i18n.t("dashboard"));
    ui.separator();

    let cpu_usage = &data.cpu_usage;
    let avg_cpu = if cpu_usage.is_empty() {
        0.0
    } else {
        cpu_usage.iter().sum::<f32>() / cpu_usage.len() as f32
    };

    ui.columns(2, |cols| {
        cols[0].group(|ui| {
            ui.set_min_width(ui.available_width());
            ui.label(i18n.t("cpu"));
            let cpu_color = if avg_cpu >= 80.0 {
                egui::Color32::from_rgb(243, 139, 168)
            } else if avg_cpu >= 50.0 {
                egui::Color32::from_rgb(249, 226, 175)
            } else {
                egui::Color32::from_rgb(166, 227, 161)
            };
            progress_bar(ui, avg_cpu as f64 / 100.0, cpu_color);
            ui.label(format!("{:.1}%", avg_cpu));
        });

        cols[1].group(|ui| {
            ui.set_min_width(ui.available_width());
            ui.label(i18n.t("memory"));
            let mem_pct = if data.memory_total > 0 {
                data.memory_used as f64 / data.memory_total as f64
            } else {
                0.0
            };
            let mem_color = if mem_pct >= 0.8 {
                egui::Color32::from_rgb(243, 139, 168)
            } else if mem_pct >= 0.5 {
                egui::Color32::from_rgb(249, 226, 175)
            } else {
                egui::Color32::from_rgb(166, 227, 161)
            };
            progress_bar(ui, mem_pct, mem_color);
            ui.label(format!("{} / {}",
                format_bytes(data.memory_used),
                format_bytes(data.memory_total)
            ));
        });
    });

    ui.add_space(8.0);

    if config.interface.show_gpu {
        if let Some(gpu_usage) = data.gpu_usage {
            ui.group(|ui| {
                ui.set_min_width(ui.available_width());
                ui.label(i18n.t("gpu"));
                let gpu_color = if gpu_usage >= 80.0 {
                    egui::Color32::from_rgb(243, 139, 168)
                } else if gpu_usage >= 50.0 {
                    egui::Color32::from_rgb(249, 226, 175)
                } else {
                    egui::Color32::from_rgb(166, 227, 161)
                };
                progress_bar(ui, gpu_usage as f64 / 100.0, gpu_color);
                if let (Some(used), Some(total)) = (data.gpu_memory_used, data.gpu_memory_total) {
                    ui.label(format!("{} / {}", format_bytes(used), format_bytes(total)));
                } else {
                    ui.label(format!("{:.1}%", gpu_usage));
                }
            });
            ui.add_space(8.0);
        }
    }

    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.heading(format!("{} ({})", i18n.t("network"), i18n.t("today")));

        let daily_limit = config.daily_limit_bytes();
        // Correct live usage from the monitor (baselined, no double counting)
        let daily_total = data.daily_usage;

        let daily_pct = if daily_limit > 0 {
            daily_total as f64 / daily_limit as f64
        } else {
            0.0
        };

        ui.horizontal(|ui| {
            ui.label(format!("{}:", i18n.t("download")));
            ui.colored_label(egui::Color32::from_rgb(166, 227, 161), format_speed(data.network_recv_rate));
        });

        ui.horizontal(|ui| {
            ui.label(format!("{}:", i18n.t("upload")));
            ui.colored_label(egui::Color32::from_rgb(249, 226, 175), format_speed(data.network_sent_rate));
        });

        ui.add_space(4.0);

        let color = if daily_pct >= 0.95 {
            egui::Color32::from_rgb(243, 139, 168)
        } else if daily_pct >= 0.8 {
            egui::Color32::from_rgb(249, 226, 175)
        } else {
            egui::Color32::from_rgb(166, 227, 161)
        };
        progress_bar(ui, daily_pct.min(1.0), color);

        ui.horizontal(|ui| {
            ui.label(format!("{} / {}",
                format_bytes(daily_total),
                format_bytes(daily_limit)
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("{:.1}%", daily_pct * 100.0));
            });
        });
    });

    ui.add_space(8.0);

    // Real-time network chart (60s history from cache — no DB access)
    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.heading(format!("{} - {}", i18n.t("speed"), i18n.t("network")));

        let available_width = ui.available_width();
        let chart_height = 100.0;

        let (response, painter) = ui.allocate_painter(
            egui::vec2(available_width, chart_height),
            egui::Sense::hover()
        );

        let rect = response.rect;

        painter.rect_filled(rect, egui::Rounding::same(4.0), egui::Color32::from_rgb(245, 245, 245));

        for i in 1..4 {
            let y = rect.min.y + (rect.height() * i as f32 / 4.0);
            painter.line_segment(
                [egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)],
                egui::Stroke::new(1.0_f32, egui::Color32::from_gray(200)),
            );
        }

        let max_download = data.download_history.iter().copied().max().unwrap_or(1);
        let max_upload = data.upload_history.iter().copied().max().unwrap_or(1);
        let max_val = max_download.max(max_upload).max(1000) as f32;

        draw_history_line(ui, &painter, &rect, &data.download_history, max_val,
            egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(166, 227, 161)));
        draw_history_line(ui, &painter, &rect, &data.upload_history, max_val,
            egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(249, 226, 175)));

        ui.horizontal(|ui| {
            ui.colored_label(egui::Color32::from_rgb(166, 227, 161), "● Download");
            ui.colored_label(egui::Color32::from_rgb(249, 226, 175), "● Upload");
        });
    });

    ui.add_space(8.0);

    // Traffic History (7 days, from cache — no DB access)
    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.heading(format!("{} (7 days)", i18n.t("traffic_history")));

        let history = &data.traffic_history_7d;

        if history.is_empty() || history.iter().all(|d| d.total_bytes == 0) {
            ui.label(i18n.t("no_data"));
        } else {
            let max_bytes = history.iter()
                .map(|d| d.total_bytes)
                .max()
                .unwrap_or(1) as f32;

            ui.vertical(|ui| {
                for day in history {
                    let pct = if max_bytes > 0.0 {
                        day.total_bytes as f32 / max_bytes
                    } else {
                        0.0
                    };

                    let color = if day.total_bytes as f64 > config.daily_limit_bytes() as f64 * 0.8 {
                        egui::Color32::from_rgb(243, 139, 168)
                    } else {
                        egui::Color32::from_rgb(137, 180, 250)
                    };

                    ui.horizontal(|ui| {
                        ui.label(day.date.format("%m/%d").to_string());

                        let (response, painter) = ui.allocate_painter(
                            egui::vec2(100.0, 20.0),
                            egui::Sense::hover()
                        );

                        let rect = response.rect;
                        let bg_rect = egui::Rect::from_min_size(
                            rect.min,
                            egui::vec2(100.0, 16.0)
                        );
                        painter.rect_filled(bg_rect, egui::Rounding::same(4.0), egui::Color32::from_gray(200));

                        let bar_rect = egui::Rect::from_min_size(
                            rect.min,
                            egui::vec2(100.0_f32 * pct.min(1.0), 16.0_f32)
                        );
                        painter.rect_filled(bar_rect, egui::Rounding::same(4.0), color);

                        ui.label(format_bytes(day.total_bytes).to_string());
                    });
                }
            });
        }
    });

    ui.add_space(8.0);

    // CPU cores
    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.label(i18n.t("cpu_cores"));

        let num_cores = cpu_usage.len();
        if num_cores > 0 {
            let cols = (num_cores as f32).sqrt().ceil() as usize;
            let cols = cols.max(1);
            ui.columns(cols, |columns| {
                for (i, usage) in cpu_usage.iter().enumerate() {
                    let col_idx = i % cols;
                    columns[col_idx].horizontal(|ui| {
                        ui.label(format!("C{}", i));
                        let color = if *usage >= 80.0 {
                            egui::Color32::from_rgb(243, 139, 168)
                        } else if *usage >= 50.0 {
                            egui::Color32::from_rgb(249, 226, 175)
                        } else {
                            egui::Color32::from_rgb(166, 227, 161)
                        };
                        progress_bar(ui, *usage as f64 / 100.0, color);
                        ui.label(format!("{:.0}%", usage));
                    });
                }
            });
        }
    });
}

fn draw_history_line(
    _ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: &egui::Rect,
    history: &std::collections::VecDeque<u64>,
    max_val: f32,
    stroke: egui::Stroke,
) {
    if history.len() <= 1 {
        return;
    }
    let points: Vec<egui::Pos2> = history.iter().enumerate().map(|(i, &val)| {
        let x = rect.min.x + (rect.width() * i as f32 / (history.len() - 1) as f32);
        let y = rect.max.y - (rect.height() * val as f32 / max_val).clamp(0.0, rect.height());
        egui::pos2(x, y)
    }).collect();

    for window in points.windows(2) {
        painter.line_segment([window[0], window[1]], stroke);
    }
}
