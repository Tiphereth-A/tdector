use tdector_app::LookupIndex;

use eframe::egui;

use crate::enums::PopupRequest;
use crate::ui::states::state::DecryptionApp;

impl DecryptionApp {
    pub(crate) fn clear_popups(&mut self) {
        self.definition_popup = None;
        self.reference_popup = None;
        self.similar_popup = None;
        self.similar_tokens_popup = None;
        self.word_menu_popup = None;
        self.sentence_menu_popup = None;
        self.word_formation_popup = None;
        self.word_edit = None;
        self.formatting_chain_popup = None;
        self.remove_formation_rule_popup = None;
        self.new_formation_rule_popup = None;
        self.update_comment_popup = None;
        self.update_sentence_comment_popup = None;
        self.pinned_popups.clear();
    }

    pub(crate) fn render_popups(
        &mut self,
        ctx: &egui::Context,
        headword_lookup: &LookupIndex,
        usage_lookup: &LookupIndex,
        popup_request: &mut Option<PopupRequest>,
    ) {
        self.sync_control_windows();
        self.render_definition_popup(ctx, headword_lookup, popup_request);
        self.sync_control_windows();
        self.render_reference_popup(ctx, usage_lookup, popup_request);
        self.sync_control_windows();
        self.render_similar_popup(ctx, popup_request);
        self.sync_control_windows();
        self.render_similar_tokens_popup(ctx, popup_request);
        self.sync_control_windows();
        self.render_word_menu_popup(ctx, popup_request);
        self.sync_control_windows();
        self.render_sentence_menu_popup(ctx, popup_request);
        self.sync_control_windows();
        self.render_formatting_chain_popup(ctx);
        self.sync_control_windows();
        self.render_remove_formation_rule_popup(ctx);
        self.sync_control_windows();
        self.render_word_formation_popup(ctx);
        self.sync_control_windows();
        self.render_new_formation_rule_popup(ctx);
        self.sync_control_windows();
        self.render_update_comment_popup(ctx);
        self.sync_control_windows();
        self.render_update_sentence_comment_popup(ctx);
        self.sync_control_windows();
        self.render_word_edit(ctx);
    }
}
