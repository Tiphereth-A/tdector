use eframe::egui;

#[allow(clippy::too_many_arguments)]
pub fn render_menu_bar(
    ui: &mut egui::Ui,
    project_loaded: bool,
    on_import: impl FnOnce(),
    on_open: impl FnOnce(),
    on_save: impl FnOnce(),
    on_export: impl FnOnce(),
    on_quit: impl FnOnce(),
    on_load_font: impl FnOnce(),
    on_add_word_formation_rule: impl FnOnce(),
) {
    render_menu_bar_with_layout(
        ui,
        project_loaded,
        on_import,
        on_open,
        on_save,
        on_export,
        on_quit,
        on_load_font,
        on_add_word_formation_rule,
        |_| {},
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_menu_bar_with_layout(
    ui: &mut egui::Ui,
    project_loaded: bool,
    on_import: impl FnOnce(),
    on_open: impl FnOnce(),
    on_save: impl FnOnce(),
    on_export: impl FnOnce(),
    on_quit: impl FnOnce(),
    on_load_font: impl FnOnce(),
    on_add_word_formation_rule: impl FnOnce(),
    layout_controls: impl FnOnce(&mut egui::Ui),
) {
    let cmd = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };

    egui::Panel::top("top_panel").show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui
                    .add(egui::Button::new("New Project...").shortcut_text(format!("{cmd}+I")))
                    .clicked()
                {
                    on_import();
                    ui.close();
                }
                if ui
                    .add(egui::Button::new("Open Project...").shortcut_text(format!("{cmd}+O")))
                    .clicked()
                {
                    on_open();
                    ui.close();
                }
                if ui
                    .add_enabled(project_loaded, egui::Button::new("Load Sentence Font..."))
                    .clicked()
                {
                    on_load_font();
                    ui.close();
                }
                if ui
                    .add(egui::Button::new("Save Project").shortcut_text(format!("{cmd}+S")))
                    .clicked()
                {
                    on_save();
                    ui.close();
                }
                ui.separator();
                if ui
                    .add(egui::Button::new("Export...").shortcut_text(format!("{cmd}+E")))
                    .clicked()
                {
                    on_export();
                    ui.close();
                }
                if ui
                    .add(egui::Button::new("Quit").shortcut_text(format!("{cmd}+Q")))
                    .clicked()
                {
                    on_quit();
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(
                        project_loaded,
                        egui::Button::new("Add New Word Formation Rule"),
                    )
                    .clicked()
                {
                    on_add_word_formation_rule();
                    ui.close();
                }
            });
            let theme_response = ui.menu_button("Theme", |ui| {
                if ui.button("Light").clicked() {
                    ui.ctx().set_visuals(egui::Visuals::light());
                    ui.close();
                }
                if ui.button("Dark").clicked() {
                    ui.ctx().set_visuals(egui::Visuals::dark());
                    ui.close();
                }
            });
            crate::ui::managed::focus_response(ui, "theme", &theme_response.response);
            layout_controls(ui);
        });
    });
}
