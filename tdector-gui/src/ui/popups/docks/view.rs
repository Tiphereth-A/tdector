use super::{DecryptionApp, PinnedPopup, PopupRequest, Tool, egui};
use crate::ui::segment::EditorClick;

const TOOL_GROUPS: &[&[Tool]] = &[
    &[Tool::Definition, Tool::SimilarTokens],
    &[Tool::References, Tool::SimilarSegments],
    &[Tool::FormationChain, Tool::WordFormation, Tool::NewRule],
    &[Tool::WordComment, Tool::SegmentComment],
];

impl Tool {
    pub(super) fn target_hint(self) -> Option<&'static str> {
        match self {
            Self::SimilarSegments | Self::SegmentComment => {
                Some("Click a segment ID in the editor.")
            }
            Self::Definition
            | Self::References
            | Self::SimilarTokens
            | Self::FormationChain
            | Self::WordFormation
            | Self::WordComment => Some("Click a word in the editor."),
            Self::NewRule | Self::Pinned(_) => None,
        }
    }
}

fn checkmark(checked: bool) -> egui::Atom<'static> {
    egui::Atom::paint(egui::Vec2::splat(14.0), move |ui, args| {
        if checked {
            let center = args.rect.center();
            ui.painter().add(egui::Shape::line(
                vec![
                    center + egui::vec2(-5.0, 0.0),
                    center + egui::vec2(-1.5, 3.5),
                    center + egui::vec2(5.0, -4.0),
                ],
                (1.7, args.fallback_text_color),
            ));
        }
    })
}

impl DecryptionApp {
    /// A pin replaces its original tab and still counts towards the same View entry.
    fn has_tool_tab(&self, tool: Tool) -> bool {
        self.docks.location(tool).is_some()
            || self.pinned_popups.iter().any(|pin| {
                let kind = match pin {
                    PinnedPopup::Definition(..) => Tool::Definition,
                    PinnedPopup::Reference(..) => Tool::References,
                    PinnedPopup::Similar(..) => Tool::SimilarSegments,
                };
                kind == tool && self.docks.location(Tool::Pinned(pin.id())).is_some()
            })
    }

    pub(crate) fn render_view_menu(&mut self, ui: &mut egui::Ui) {
        let loaded = !self.session.project().segments.is_empty();
        ui.set_min_width(180.0);
        for (i, group) in TOOL_GROUPS.iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            for &tool in *group {
                let checked = self.has_tool_tab(tool);
                let label = match tool {
                    Tool::FormationChain => "Formatting chain".into(),
                    Tool::WordFormation => "Apply formation rule".into(),
                    Tool::NewRule => "New formation rule".into(),
                    _ => tool.tab_label(self),
                };
                let button = egui::Button::new((checkmark(checked), label));
                let response = ui
                    .add_enabled(loaded, button)
                    .on_disabled_hover_text("Open a project to use this tool.");
                if checked {
                    continue;
                }
                if response.clicked() {
                    if tool == Tool::NewRule {
                        self.open_new_rule(ui.ctx());
                    } else {
                        self.docks.activate(tool);
                    }
                    ui.close();
                    ui.ctx().request_repaint();
                    return;
                }
                if let Some(hint) = tool.target_hint() {
                    response.on_hover_text(hint);
                }
            }
        }
    }

    /// Only visible tabs waiting for a target consume the editor click.
    pub(in crate::ui) fn pick_view_target(
        &mut self,
        ctx: &egui::Context,
        segment: usize,
        click: EditorClick,
    ) -> bool {
        if matches!(
            click,
            EditorClick::WordMenu(_) | EditorClick::SegmentMenu(_)
        ) {
            return false;
        }
        let active = self
            .docks
            .panes
            .each_ref()
            .map(|pane| pane.active.filter(|_| pane.visible));
        let mut handled = false;
        for tool in active.into_iter().flatten() {
            if self.tool_title(tool).is_some() {
                continue;
            }
            match (tool, click) {
                (Tool::SimilarSegments, EditorClick::Segment) => {
                    self.handle_popup_request(PopupRequest::Similar(segment), ctx);
                }
                (Tool::SegmentComment, EditorClick::Segment) => {
                    self.open_segment_comment(ctx, segment)
                }
                (tool, EditorClick::Word(index)) => {
                    let word = self.session.project().segments[segment].tokens[index]
                        .original
                        .clone();
                    match tool {
                        Tool::Definition => {
                            self.handle_popup_request(PopupRequest::Definition(word), ctx)
                        }
                        Tool::References => {
                            self.handle_popup_request(PopupRequest::Reference(word), ctx)
                        }
                        Tool::SimilarTokens => {
                            self.handle_popup_request(PopupRequest::SimilarTokens(word), ctx)
                        }
                        Tool::FormationChain => self.handle_popup_request(
                            PopupRequest::FormattingChain(segment, index),
                            ctx,
                        ),
                        Tool::WordFormation => self.open_word_formation(ctx, &word, segment, index),
                        Tool::WordComment => self.open_word_comment(ctx, &word, segment, index),
                        _ => continue,
                    }
                }
                _ => continue,
            }
            handled = true;
        }
        handled
    }
}
