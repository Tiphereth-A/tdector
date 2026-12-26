//! The workspace owns layout only. Hiding a pane never closes its tools.
use eframe::egui;

use super::coordinator::Tool;
use crate::enums::{PinnedPopup, PopupRequest};
use crate::ui::DecryptionApp;
use crate::ui::popup_utils::create_popup_title;

mod view;

#[cfg(test)]
#[path = "dock_tests.rs"]
mod tests;

const STRIP: f32 = 30.0;
const TAB_HEIGHT: f32 = STRIP - 6.0;
const CLOSE_SIZE: f32 = 20.0;
const PANE_ICON_SIZE: egui::Vec2 = egui::vec2(14.0, 14.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Bottom,
    Right,
}

impl Side {
    const ALL: [Self; 3] = [Self::Left, Self::Bottom, Self::Right];

    fn name(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Bottom => "Bottom",
            Self::Right => "Right",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Left => "Right-click a word to look up its definition or find similar tokens.",
            Self::Bottom => {
                "Right-click a word for references or a segment ID for similar segments."
            }
            Self::Right => {
                "Right-click a word or segment ID to edit comments. Word formation tools also open here."
            }
        }
    }

    fn panel(self, ui: &egui::Ui, expanded: bool) -> egui::Panel {
        let fill = ui
            .visuals()
            .panel_fill
            .lerp_to_gamma(ui.visuals().text_color(), 0.045);
        // A collapsed strip must not overwrite the user's saved divider position.
        let panel = match (self, expanded) {
            (Self::Left, true) => egui::Panel::left("tools_left").default_size(268.0),
            (Self::Bottom, true) => egui::Panel::bottom("tools_bottom").default_size(216.0),
            (Self::Right, true) => egui::Panel::right("tools_right").default_size(312.0),
            (Self::Left, false) => egui::Panel::left("tabs_left"),
            (Self::Bottom, false) => egui::Panel::bottom("tabs_bottom"),
            (Self::Right, false) => egui::Panel::right("tabs_right"),
        };
        panel
            .frame(egui::Frame::NONE.fill(fill))
            .resizable(expanded)
    }

    /// Return the outer tab strip and the remaining tool content.
    fn split(self, rect: egui::Rect) -> (egui::Rect, egui::Rect) {
        match self {
            Self::Left => rect.split_left_right_at_x((rect.left() + STRIP).min(rect.right())),
            Self::Right => {
                let (body, strip) =
                    rect.split_left_right_at_x((rect.right() - STRIP).max(rect.left()));
                (strip, body)
            }
            Self::Bottom => rect.split_top_bottom_at_y((rect.top() + STRIP).min(rect.bottom())),
        }
    }

    fn chevron(self, expanded: bool) -> egui::Atom<'static> {
        let outward = match self {
            Self::Left => -egui::Vec2::X,
            Self::Right => egui::Vec2::X,
            Self::Bottom => egui::Vec2::Y,
        };
        let direction = if expanded { outward } else { -outward };
        egui::Atom::paint(egui::Vec2::splat(14.0), move |ui, args| {
            let center = args.rect.center();
            let base = center - direction * 2.0;
            let offset = direction.rot90() * 4.0;
            ui.painter().add(egui::Shape::line(
                vec![base - offset, center + direction * 2.0, base + offset],
                (1.6, args.fallback_text_color),
            ));
        })
    }

    fn icon(self, expanded: bool) -> egui::Atom<'static> {
        egui::Atom::paint(PANE_ICON_SIZE, move |ui, args| {
            let stroke = egui::Stroke::new(1.35, args.fallback_text_color);
            ui.painter()
                .rect_stroke(args.rect, 2.5, stroke, egui::StrokeKind::Inside);
            let mut pane = args.rect.shrink(1.0);
            let divider = match self {
                Self::Left => {
                    pane.max.x = pane.min.x + 4.0;
                    [pane.right_top(), pane.right_bottom()]
                }
                Self::Bottom => {
                    pane.min.y = pane.max.y - 4.0;
                    [pane.left_top(), pane.right_top()]
                }
                Self::Right => {
                    pane.min.x = pane.max.x - 4.0;
                    [pane.left_top(), pane.left_bottom()]
                }
            };
            ui.painter().line_segment(divider, stroke);
            if expanded {
                ui.painter().rect_filled(pane, 1.0, stroke.color);
            }
        })
    }
}

impl Tool {
    fn default_side(self) -> Side {
        match self {
            Self::Definition | Self::SimilarTokens => Side::Left,
            Self::References | Self::SimilarSegments => Side::Bottom,
            Self::FormationChain
            | Self::WordFormation
            | Self::NewRule
            | Self::WordComment
            | Self::SegmentComment => Side::Right,
            Self::Pinned(_) => unreachable!("pins replace the active tab in place"),
        }
    }

    fn tab_label(self, app: &DecryptionApp) -> egui::WidgetText {
        match self {
            Self::Definition => "Definition",
            Self::References => "References",
            Self::SimilarSegments => "Similar segments",
            Self::SimilarTokens => "Similar tokens",
            Self::FormationChain => "Chain",
            Self::WordFormation => "Apply rule",
            Self::NewRule => "New rule",
            Self::WordComment => "Word comment",
            Self::SegmentComment => "Segment comment",
            Self::Pinned(id) => {
                return match app.pinned(id) {
                    Some(PinnedPopup::Definition(p, _)) => {
                        create_popup_title("📌 Def. ", &p.word, app.custom_font_name.is_some())
                    }
                    Some(PinnedPopup::Reference(p, _)) => {
                        create_popup_title("📌 Ref. ", &p.word, app.custom_font_name.is_some())
                    }
                    Some(PinnedPopup::Similar(index, ..)) => {
                        format!("📌 {}", app.session.project().segment_label(*index)).into()
                    }
                    None => "Pinned".into(),
                };
            }
        }
        .into()
    }
}

#[derive(Default)]
struct Pane {
    tabs: Vec<Tool>,
    active: Option<Tool>,
    visible: bool,
    reveal_tab: bool,
    conflict: Option<Tool>,
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    requested_size: Option<[f32; 2]>,
}

impl Pane {
    fn toggle(&mut self) {
        self.visible = !self.visible;
        self.reveal_tab = true;
    }

    fn select(&mut self, tool: Tool) {
        if !self.tabs.contains(&tool) {
            self.tabs.push(tool);
        }
        self.active = Some(tool);
        self.visible = true;
        self.reveal_tab = true;
    }

    fn replace_with_pin(&mut self, tool: Tool, pinned: Tool) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| **tab == tool) {
            *tab = pinned;
        }
    }

    fn remove(&mut self, tool: Tool) {
        let Some(index) = self.tabs.iter().position(|&t| t == tool) else {
            return;
        };
        self.tabs.remove(index);
        if self.conflict == Some(tool) {
            self.conflict = None;
        }
        if self.active == Some(tool) {
            self.active = self.tabs.get(index).or_else(|| self.tabs.last()).copied();
            self.reveal_tab = true;
        }
        if self.tabs.is_empty() {
            self.visible = false;
            #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
            {
                self.requested_size = None;
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Docks {
    panes: [Pane; 3],
    last_side: Option<Side>,
}

impl Docks {
    fn location(&self, tool: Tool) -> Option<Side> {
        Side::ALL
            .into_iter()
            .find(|&side| self.panes[side as usize].tabs.contains(&tool))
    }

    pub(crate) fn activate(&mut self, tool: Tool) {
        self.activate_tab(tool, None);
    }

    pub(crate) fn has_tab(&self, tool: Tool) -> bool {
        self.location(tool).is_some()
    }

    pub(crate) fn activate_tab(&mut self, tool: Tool, pin: Option<u64>) {
        let tab = pin.map_or(tool, Tool::Pinned);
        let side = self.location(tab).unwrap_or_else(|| tool.default_side());
        self.select(side, tab);
    }

    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    pub(crate) fn remove(&mut self, tool: Tool) {
        if let Some(side) = self.location(tool) {
            self.panes[side as usize].remove(tool);
        }
    }

    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    pub(crate) fn pin(&mut self, tool: Tool, pinned: Tool) {
        if let Some(side) = self.location(tool) {
            self.panes[side as usize].replace_with_pin(tool, pinned);
            self.select(side, pinned);
        }
    }

    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    pub(crate) fn request_resize(&mut self, tool: Tool, size: [f32; 2]) {
        if let Some(side) = self.location(tool) {
            self.panes[side as usize].requested_size = Some(size);
        }
    }

    /// Keep an edited form open when a menu targets a different word or row.
    pub(crate) fn open_editor(&mut self, tool: Tool, same_target: bool, edited: bool) -> bool {
        let side = self.location(tool).unwrap_or_else(|| tool.default_side());
        self.select(side, tool);
        self.panes[side as usize].conflict = (edited && !same_target).then_some(tool);
        same_target || edited
    }

    fn select(&mut self, side: Side, tool: Tool) {
        self.panes[side as usize].select(tool);
        if side != Side::Bottom {
            self.last_side = Some(side);
        }
    }

    fn move_tab(&mut self, tool: Tool, destination: Side) {
        if let Some(source) = self.location(tool) {
            if source != destination {
                self.panes[source as usize].remove(tool);
            }
            self.select(destination, tool);
        }
    }

    pub(crate) fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for side in Side::ALL.into_iter().rev() {
                let pane = &mut self.panes[side as usize];
                let button =
                    ui.add(egui::Button::new(side.icon(pane.visible)).frame_when_inactive(false));
                button.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        ui.is_enabled(),
                        pane.visible,
                        format!("{} pane", side.name()),
                    )
                });
                if button.clicked() {
                    pane.toggle();
                    if side != Side::Bottom && pane.visible {
                        self.last_side = Some(side);
                    }
                }
                if let Some(tool) = button.dnd_release_payload::<Tool>() {
                    self.move_tab(*tool, side);
                }
                if button.dnd_hover_payload::<Tool>().is_some() {
                    button.highlight();
                } else {
                    button.on_hover_text(format!(
                        "Toggle the {} pane or drop a tab here",
                        side.name().to_lowercase()
                    ));
                }
            }
        });
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut DecryptionApp,
        request: &mut Option<PopupRequest>,
    ) {
        let width = ui.available_width();
        // On narrow screens let the most recently opened side take priority.
        // The other side can still be restored with its toolbar button.
        if width < 720.0
            && self.panes[Side::Left as usize].visible
            && self.panes[Side::Right as usize].visible
        {
            let hide = if self.last_side == Some(Side::Right) {
                Side::Left
            } else {
                Side::Right
            };
            self.panes[hide as usize].visible = false;
        }
        let mut move_tab = None;
        let mut side_budget = (width - 340.0).max(width * 0.55);
        let right = &self.panes[Side::Right as usize];
        let reserve = if right.visible {
            216.0
        } else if !right.tabs.is_empty() {
            STRIP + 1.0
        } else {
            0.0
        };
        for side in [Side::Bottom, Side::Left, Side::Right] {
            let pane = &mut self.panes[side as usize];
            let expanded = pane.visible;
            if !expanded && pane.tabs.is_empty() {
                continue;
            }
            let panel = side.panel(ui, expanded);
            let panel = if expanded {
                let (min, max) = match side {
                    Side::Bottom => (128.0_f32, ui.available_height() * 0.55),
                    Side::Left => (192.0, side_budget - reserve),
                    Side::Right => (192.0, side_budget),
                };
                let max = max.max(1.0);
                let range = min.min(max)..=max;
                #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
                if let Some(size) = pane.requested_size.take() {
                    let requested = if side == Side::Bottom {
                        size[1]
                    } else {
                        size[0]
                    };
                    panel.exact_size(requested.clamp(*range.start(), max))
                } else {
                    panel.size_range(range)
                }
                #[cfg(not(all(feature = "gui-control", not(target_arch = "wasm32"))))]
                panel.size_range(range)
            } else {
                panel.exact_size(STRIP + 1.0)
            };
            let response = panel
                .show(ui, |ui| {
                    // The divider sets the size, even for an unbreakable word
                    // or an editor whose minimum width exceeds the pane.
                    ui.take_available_space();
                    pane.show(ui, side, app, request, &mut move_tab);
                })
                .response;
            if !expanded && pane.visible && side != Side::Bottom {
                self.last_side = Some(side);
            }
            if side == Side::Left {
                side_budget -= response.rect.width();
            }
            if let Some(tool) = response.dnd_release_payload::<Tool>() {
                move_tab = Some((*tool, side));
            }
            if response.dnd_hover_payload::<Tool>().is_some() {
                ui.painter().rect_stroke(
                    response.rect,
                    0.0,
                    (2.0, ui.visuals().selection.stroke.color),
                    egui::StrokeKind::Inside,
                );
            }
        }
        // Defer moving until all three panels have rendered. Editors must be
        // drawn at most once per pass, even when moving to a later panel.
        if let Some((tool, side)) = move_tab {
            self.move_tab(tool, side);
            ui.ctx().request_repaint();
        }
    }
}

impl Pane {
    /// Keep the title and its close button as separate hit targets. In
    /// particular, closing a background tab must not select or drag it.
    fn tab(
        ui: &mut egui::Ui,
        side: Side,
        tool: Tool,
        label: egui::WidgetText,
        selected: bool,
    ) -> (egui::Response, egui::Response) {
        let galley = label.into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            172.0,
            egui::TextStyle::Button,
        );
        let length = galley.size().x.ceil() + 12.0 + CLOSE_SIZE;
        let size = if side == Side::Bottom {
            egui::vec2(length, TAB_HEIGHT)
        } else {
            egui::vec2(TAB_HEIGHT, length)
        };
        let (_, rect) = ui.allocate_space(size);
        let (title, close) = if side == Side::Bottom {
            rect.split_left_right_at_x(rect.right() - CLOSE_SIZE)
        } else {
            rect.split_top_bottom_at_y(rect.bottom() - CLOSE_SIZE)
        };
        let id = ui.make_persistent_id(tool);
        let tab = ui.interact(title, id, egui::Sense::click_and_drag());
        let close = ui.interact(close, id.with("close"), egui::Sense::click());
        tab.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), selected, galley.text())
        });
        close.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                ui.is_enabled(),
                format!("Close {}", galley.text()),
            )
        });
        let visuals = ui.style().interact_selectable(&tab, selected);
        if selected || tab.hovered() || tab.has_focus() || tab.dragged() {
            ui.painter().rect_filled(rect, 4.0, visuals.weak_bg_fill);
        }
        let angle = match side {
            Side::Left => -std::f32::consts::FRAC_PI_2,
            Side::Right => std::f32::consts::FRAC_PI_2,
            Side::Bottom => 0.0,
        };
        let pos = title.center() - galley.rect.center().to_vec2();
        ui.painter().add(
            egui::epaint::TextShape::new(pos, galley, visuals.text_color())
                .with_angle_and_anchor(angle, egui::Align2::CENTER_CENTER),
        );
        let color = if close.hovered() || close.has_focus() {
            let hovered = ui.style().interact(&close);
            ui.painter()
                .rect_filled(close.rect.shrink(1.0), 3.0, hovered.bg_fill);
            hovered.text_color()
        } else {
            visuals.text_color()
        };
        ui.painter().text(
            close.rect.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            egui::FontId::proportional(15.0),
            color,
        );
        (tab, close.on_hover_text("Close tab"))
    }

    fn strip(
        &mut self,
        ui: &mut egui::Ui,
        side: Side,
        app: &DecryptionApp,
        move_tab: &mut Option<(Tool, Side)>,
    ) -> Option<Tool> {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, ui.visuals().panel_fill);
        let (tabs, arrow) = if side == Side::Bottom {
            rect.split_left_right_at_x((rect.right() - STRIP).max(rect.left()))
        } else {
            let (arrow, tabs) = rect.split_top_bottom_at_y((rect.top() + STRIP).min(rect.bottom()));
            (tabs, arrow)
        };
        let hint = format!(
            "{} {} pane",
            if self.visible { "Hide" } else { "Show" },
            side.name().to_lowercase()
        );
        let button = ui.put(
            arrow.shrink(3.0),
            egui::Button::new(side.chevron(self.visible)).frame_when_inactive(false),
        );
        button
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &hint));
        if button.on_hover_text(hint).clicked() {
            self.toggle();
            ui.ctx().request_repaint();
        }
        if self.tabs.is_empty() || tabs.width() < 6.0 || tabs.height() < 6.0 {
            return None;
        }

        let mut tab_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("tabs")
                .max_rect(tabs.shrink(3.0)),
        );
        tab_ui.shrink_clip_rect(tabs);
        let (scroll, layout) = if side == Side::Bottom {
            (
                egui::ScrollArea::horizontal(),
                egui::Layout::left_to_right(egui::Align::Center),
            )
        } else {
            (
                egui::ScrollArea::vertical(),
                egui::Layout::top_down(egui::Align::Center),
            )
        };
        let mut close = None;
        let mut select = None;
        scroll
            .min_scrolled_width(0.0)
            .min_scrolled_height(0.0)
            .auto_shrink([false, false])
            .show(&mut tab_ui, |ui| {
                ui.with_layout(layout, |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::splat(3.0);
                    for &tool in &self.tabs {
                        let active = self.active == Some(tool);
                        let (tab, x) =
                            Self::tab(ui, side, tool, tool.tab_label(app), active && self.visible);
                        tab.dnd_set_drag_payload(tool);
                        if tab.clicked() {
                            select = Some(tool);
                        }
                        if active && self.reveal_tab {
                            ui.scroll_to_rect(tab.rect.union(x.rect), None);
                            self.reveal_tab = false;
                        }
                        if x.clicked() || x.middle_clicked() || tab.middle_clicked() {
                            close = Some(tool);
                        }
                        tab.context_menu(|ui| {
                            for destination in Side::ALL {
                                if side != destination
                                    && ui
                                        .button(format!("Move to {}", destination.name()))
                                        .clicked()
                                {
                                    *move_tab = Some((tool, destination));
                                    ui.close();
                                }
                            }
                            ui.separator();
                            if ui.button("Close tab").clicked() {
                                close = Some(tool);
                                ui.close();
                            }
                        });
                        if let Some(title) = app.tool_title(tool) {
                            tab.on_hover_text(title);
                        }
                    }
                });
            });
        if let Some(tool) = select {
            self.select(tool);
            ui.ctx().request_repaint();
        }
        close
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        side: Side,
        app: &mut DecryptionApp,
        request: &mut Option<PopupRequest>,
        move_tab: &mut Option<(Tool, Side)>,
    ) {
        let expanded = self.visible;
        let (strip, body) = side.split(ui.max_rect());
        let mut strip_ui = ui.new_child(egui::UiBuilder::new().id_salt("strip").max_rect(strip));
        strip_ui.shrink_clip_rect(strip);
        if let Some(tool) = self.strip(&mut strip_ui, side, app, move_tab) {
            app.close_tool(tool);
            self.remove(tool);
            ui.ctx().request_repaint();
        }
        // A collapsed panel has no body space until the next layout pass.
        if !expanded || !self.visible || body.width() <= 16.0 || body.height() <= 16.0 {
            return;
        }
        let ui = &mut ui.new_child(
            egui::UiBuilder::new()
                .id_salt("content")
                .max_rect(body.shrink(8.0)),
        );
        ui.shrink_clip_rect(body);
        let Some(tool) = self.active else {
            ui.weak(side.hint());
            return;
        };
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        let _scope = app.tool_control_scope(tool, strip.union(body), ui.max_rect());
        let Some(title) = app.tool_title(tool) else {
            if let Some(hint) = tool.target_hint() {
                ui.weak(hint);
            } else {
                self.remove(tool);
            }
            return;
        };
        let mut pin = false;
        ui.horizontal(|ui| {
            if tool.pinnable() {
                pin = ui
                    .small_button("📌 Pin")
                    .on_hover_text("Keep this result in its own tab")
                    .clicked();
            }
            ui.add(egui::Label::new(title).truncate());
        });
        ui.add_space(4.0);
        if pin && let Some(pinned) = app.pin_tool(tool) {
            self.replace_with_pin(tool, pinned);
            self.select(pinned);
            ui.ctx().request_repaint();
            return;
        }
        let revision = app.session.text_revision();
        let (definitions, usages) = match tool {
            Tool::Definition | Tool::References | Tool::Pinned(_) => app.session.lookup_maps(),
            _ => (None, None),
        };
        ui.push_id(tool, |ui| {
            let mut content =
                |ui: &mut egui::Ui| app.render_tool(ui, tool, &definitions, &usages, request);
            if tool.editor() {
                crate::ui::managed::scroll_area(ui, "content", egui::ScrollArea::vertical())
                    .min_scrolled_height(0.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.conflict == Some(tool) {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                "Finish or cancel this draft before editing another target.",
                            );
                        }
                        content(ui);
                    });
            } else {
                content(ui);
            }
        });
        if app.session.text_revision() != revision {
            // A request from a previously rendered pane may refer to a moved row.
            *request = None;
        }
        if tool.editor() && app.tool_title(tool).is_none() {
            self.remove(tool);
            ui.ctx().request_repaint();
        }
    }
}
