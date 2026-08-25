use eframe::egui;
use crate::service::MonitorData;
use crate::ui::i18n::I18n;
use super::format_bytes;

pub fn render(
    ui: &mut egui::Ui,
    data: &MonitorData,
    i18n: &I18n,
) {
    ui.heading(i18n.t("processes"));
    ui.separator();

    ui.add_space(4.0);

    egui_extras::TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(egui_extras::Column::auto().at_least(60.0))
        .column(egui_extras::Column::remainder().at_least(100.0))
        .column(egui_extras::Column::auto().at_least(80.0))
        .column(egui_extras::Column::auto().at_least(80.0))
        .header(20.0, |mut header| {
            header.col(|ui| { ui.strong("PID"); });
            header.col(|ui| { ui.strong(i18n.t("processes")); });
            header.col(|ui| { ui.strong("CPU"); });
            header.col(|ui| { ui.strong(i18n.t("memory")); });
        })
        .body(|mut body| {
            for proc_info in &data.processes {
                body.row(18.0, |mut row| {
                    row.col(|ui| { ui.label(proc_info.pid.to_string()); });
                    row.col(|ui| { ui.label(proc_info.name.clone()); });
                    row.col(|ui| {
                        let cpu = proc_info.cpu_usage;
                        let color = if cpu >= 50.0 {
                            egui::Color32::from_rgb(243, 139, 168)
                        } else if cpu >= 20.0 {
                            egui::Color32::from_rgb(249, 226, 175)
                        } else {
                            egui::Color32::from_rgb(166, 227, 161)
                        };
                        ui.colored_label(color, format!("{:.1}%", cpu));
                    });
                    row.col(|ui| { ui.label(format_bytes(proc_info.memory)); });
                });
            }
        });

    if data.processes.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(i18n.t("no_data"));
        });
    }
}
