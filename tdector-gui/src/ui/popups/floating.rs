//! Individually addressable windows for the native GUI control host.
use eframe::egui;
use tdector_app::LookupIndex;

use super::coordinator::Tool;
use crate::consts::ui::{
    POPUP_DEFINITION_HEIGHT, POPUP_REFERENCE_HEIGHT, POPUP_SIMILAR_HEIGHT, POPUP_WIDTH,
};
use crate::enums::{PinnedPopup, PopupRequest};
use crate::ui::DecryptionApp;

impl DecryptionApp {
    pub(crate) fn render_popups(
        &mut self,
        ctx: &egui::Context,
        definitions: &LookupIndex,
        usages: &LookupIndex,
        request: &mut Option<PopupRequest>,
    ) {
        for tool in [
            Tool::Definition,
            Tool::References,
            Tool::SimilarSegments,
            Tool::SimilarTokens,
        ] {
            self.render_tool_window(ctx, tool, definitions, usages, request);
        }
        self.render_transient_popups(ctx, request);
        for tool in [
            Tool::FormationChain,
            Tool::WordFormation,
            Tool::NewRule,
            Tool::WordComment,
            Tool::SegmentComment,
        ] {
            self.render_tool_window(ctx, tool, definitions, usages, request);
        }
    }

    pub(crate) fn render_pinned_popups(
        &mut self,
        ctx: &egui::Context,
        definitions: &LookupIndex,
        usages: &LookupIndex,
        request: &mut Option<PopupRequest>,
    ) {
        let ids: Vec<_> = self.pinned_popups.iter().map(PinnedPopup::id).collect();
        for id in ids {
            self.render_tool_window(ctx, Tool::Pinned(id), definitions, usages, request);
        }
    }

    fn render_tool_window(
        &mut self,
        ctx: &egui::Context,
        tool: Tool,
        definitions: &LookupIndex,
        usages: &LookupIndex,
        request: &mut Option<PopupRequest>,
    ) {
        let Some(title) = self.tool_title(tool) else {
            return;
        };
        let (kind, pinned) = match tool {
            Tool::Pinned(id) => {
                let kind = match self.pinned(id) {
                    Some(PinnedPopup::Definition(..)) => Tool::Definition,
                    Some(PinnedPopup::Reference(..)) => Tool::References,
                    Some(PinnedPopup::Similar(..)) => Tool::SimilarSegments,
                    None => return,
                };
                (kind, Some(id))
            }
            _ => (tool, None),
        };
        let (name, width, height) = match kind {
            Tool::Definition => ("definition", POPUP_WIDTH, Some(POPUP_DEFINITION_HEIGHT)),
            Tool::References => ("references", POPUP_WIDTH, Some(POPUP_REFERENCE_HEIGHT)),
            Tool::SimilarSegments => ("similar-segments", POPUP_WIDTH, Some(POPUP_SIMILAR_HEIGHT)),
            Tool::SimilarTokens => ("similar-tokens", POPUP_WIDTH, Some(POPUP_SIMILAR_HEIGHT)),
            Tool::FormationChain => ("formation-chain", 420.0, Some(260.0)),
            Tool::WordFormation => ("word-formation", 400.0, None),
            Tool::NewRule => ("new-formation-rule", 500.0, None),
            Tool::WordComment => ("word-comment", 350.0, None),
            Tool::SegmentComment => ("segment-comment", 400.0, None),
            Tool::Pinned(_) => unreachable!(),
        };
        self.sync_control_windows();
        let mut open = true;
        let mut pin = false;
        let mut window = self
            .popup_window(name, pinned, title)
            .open(&mut open)
            .default_width(width);
        if let Some(height) = height {
            window = window.default_height(height);
        }
        window.show(ctx, |ui| {
            if tool.pinnable() {
                pin = ui.button("📌 Pin").clicked();
                ui.separator();
            }
            self.render_tool(ui, tool, definitions, usages, request);
        });
        if !open {
            self.close_tool(tool);
        } else if pin {
            self.pin_tool(tool);
        }
    }
}
