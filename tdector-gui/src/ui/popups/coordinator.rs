use tdector_app::LookupIndex;

use eframe::egui;

use crate::enums::{PinnedPopup, PopupRequest};
use crate::ui::managed::scroll_area;
use crate::ui::popup_utils::create_popup_title;
use crate::ui::states::state::DecryptionApp;

/// A tab identifies an existing query or editor. Its data stays on the app so
/// row remapping, project replacement and the control host share one model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Tool {
    Definition,
    References,
    SimilarSegments,
    SimilarTokens,
    FormationChain,
    WordFormation,
    NewRule,
    WordComment,
    SegmentComment,
    Pinned(u64),
}

impl Tool {
    pub(super) fn pinnable(self) -> bool {
        matches!(
            self,
            Self::Definition | Self::References | Self::SimilarSegments
        )
    }

    pub(super) fn editor(self) -> bool {
        matches!(
            self,
            Self::WordFormation | Self::NewRule | Self::WordComment | Self::SegmentComment
        )
    }
}

impl DecryptionApp {
    pub(crate) fn clear_popups(&mut self) {
        if let Some(docks) = &mut self.docks {
            *docks = Default::default();
        }
        self.definition_popup = None;
        self.reference_popup = None;
        self.similar_popup = None;
        self.similar_tokens_popup = None;
        self.word_menu_popup = None;
        self.sentence_menu_popup = None;
        self.word_formation_popup = None;
        self.formatting_chain_popup = None;
        self.remove_formation_rule_popup = None;
        self.new_formation_rule_popup = None;
        self.update_comment_popup = None;
        self.update_sentence_comment_popup = None;
        self.pinned_popups.clear();
    }

    pub(crate) fn render_transient_popups(
        &mut self,
        ctx: &egui::Context,
        popup_request: &mut Option<PopupRequest>,
    ) {
        self.sync_control_windows();
        self.render_word_menu_popup(ctx, popup_request);
        self.sync_control_windows();
        self.render_sentence_menu_popup(ctx, popup_request);
        self.sync_control_windows();
        self.render_remove_formation_rule_popup(ctx);
    }

    pub(super) fn pinned(&self, id: u64) -> Option<&PinnedPopup> {
        self.pinned_popups.iter().find(|popup| popup.id() == id)
    }

    pub(super) fn tool_title(&self, tool: Tool) -> Option<egui::WidgetText> {
        let project = self.session.project();
        let title = |prefix: &str, word: &str| {
            create_popup_title(prefix, word, self.custom_font_name.is_some())
        };
        Some(match tool {
            Tool::Definition => title("Definition: ", &self.definition_popup.as_ref()?.word),
            Tool::References => title("References: ", &self.reference_popup.as_ref()?.word),
            Tool::SimilarSegments => format!(
                "Similar to {}",
                project.segment_label(self.similar_popup.as_ref()?.0)
            )
            .into(),
            Tool::SimilarTokens => {
                title("Similar tokens: ", &self.similar_tokens_popup.as_ref()?.0)
            }
            Tool::FormationChain => {
                let dialog = self.formatting_chain_popup.as_ref()?;
                let word = project
                    .segments
                    .get(dialog.sentence_idx)
                    .and_then(|s| s.tokens.get(dialog.word_idx))
                    .map_or("", |t| t.original.as_str());
                title("Formatting Chain: ", word)
            }
            Tool::WordFormation => title(
                "Set Formation Rule: ",
                &self.word_formation_popup.as_ref()?.selected_word,
            ),
            Tool::NewRule => {
                self.new_formation_rule_popup.as_ref()?;
                "Create New Word Formation Rule".into()
            }
            Tool::WordComment => title(
                "Update Comment: ",
                &self.update_comment_popup.as_ref()?.word,
            ),
            Tool::SegmentComment => {
                let index = self.update_sentence_comment_popup.as_ref()?.segment_idx;
                format!("Edit Comment for {}", project.segment_label(index)).into()
            }
            Tool::Pinned(id) => match self.pinned(id)? {
                PinnedPopup::Definition(popup, _) => title("📌 Definition: ", &popup.word),
                PinnedPopup::Reference(popup, _) => title("📌 References: ", &popup.word),
                PinnedPopup::Similar(_, _, _, name) => name.clone().into(),
            },
        })
    }

    pub(super) fn close_tool(&mut self, tool: Tool) {
        match tool {
            Tool::Definition => self.definition_popup = None,
            Tool::References => self.reference_popup = None,
            Tool::SimilarSegments => self.similar_popup = None,
            Tool::SimilarTokens => self.similar_tokens_popup = None,
            Tool::FormationChain => self.formatting_chain_popup = None,
            Tool::WordFormation => self.word_formation_popup = None,
            Tool::NewRule => self.new_formation_rule_popup = None,
            Tool::WordComment => self.update_comment_popup = None,
            Tool::SegmentComment => self.update_sentence_comment_popup = None,
            Tool::Pinned(id) => self.pinned_popups.retain(|p| p.id() != id),
        }
    }

    pub(super) fn pin_tool(&mut self, tool: Tool) -> Option<Tool> {
        let id = self.next_popup_id;
        let pinned = match tool {
            Tool::Definition => PinnedPopup::Definition(self.definition_popup.take()?, id),
            Tool::References => PinnedPopup::Reference(self.reference_popup.take()?, id),
            Tool::SimilarSegments => {
                let (target, scores) = self.similar_popup.take()?;
                let title = format!(
                    "📌 Similar to {}",
                    self.session.project().segment_label(target)
                );
                PinnedPopup::Similar(target, scores, id, title)
            }
            _ => return None,
        };
        self.next_popup_id += 1;
        self.pinned_popups.push(pinned);
        Some(Tool::Pinned(id))
    }

    pub(super) fn render_tool(
        &mut self,
        ui: &mut egui::Ui,
        tool: Tool,
        definitions: &LookupIndex,
        usages: &LookupIndex,
        request: &mut Option<PopupRequest>,
    ) {
        let lookup = |ui: &mut egui::Ui| {
            scroll_area(ui, "content", egui::ScrollArea::vertical()).auto_shrink([false, false])
        };
        match tool {
            Tool::Definition => {
                if let Some(popup) = &self.definition_popup {
                    lookup(ui).show(ui, |ui| popup.render(self, ui, definitions, request));
                }
            }
            Tool::References => {
                if let Some(popup) = &self.reference_popup {
                    lookup(ui).show(ui, |ui| popup.render(self, ui, usages, request));
                }
            }
            Tool::SimilarSegments => {
                if let Some((_, scores)) = &self.similar_popup {
                    self.render_similar_content(ui, scores, request);
                }
            }
            Tool::SimilarTokens => {
                if let Some((_, tokens)) = &self.similar_tokens_popup {
                    self.render_similar_tokens_content(ui, tokens);
                }
            }
            Tool::FormationChain => self.render_formation_chain(ui),
            Tool::WordFormation => self.render_word_formation(ui),
            Tool::NewRule => self.render_new_formation_rule(ui),
            Tool::WordComment => self.render_word_comment(ui),
            Tool::SegmentComment => self.render_segment_comment(ui),
            Tool::Pinned(id) => match self.pinned(id) {
                Some(PinnedPopup::Definition(popup, _)) => {
                    lookup(ui).show(ui, |ui| popup.render(self, ui, definitions, request));
                }
                Some(PinnedPopup::Reference(popup, _)) => {
                    lookup(ui).show(ui, |ui| popup.render(self, ui, usages, request));
                }
                Some(PinnedPopup::Similar(_, scores, _, _)) => {
                    self.render_similar_content(ui, scores, request);
                }
                None => {}
            },
        }
    }
}
