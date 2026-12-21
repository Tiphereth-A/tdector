//! GUI host adapter: translates user intents and platform I/O into application calls.
use std::future::Future;
use std::sync::{Arc, Mutex};

use eframe::egui;
use tdector_app::{Command, SaveToken};
#[cfg(test)]
use tdector_eval::TokenizationRule;
use tdector_eval::{AppError, AppResult};

use crate::enums::{AppAction, PinnedPopup};
use crate::platform::{self, FileIO, FileType};
use crate::ui::popups::coordinator::Tool;
use crate::ui::states::import::{ImportDialog, ImportFile, ImportTarget};
use crate::ui::states::state::DecryptionApp;

const STALE_IMPORT: &str =
    "The project changed. Close this dialog and choose New Project... again.";

fn decode_import_text(bytes: Vec<u8>, source: &str) -> AppResult<String> {
    let mut text = String::from_utf8(bytes)
        .map_err(|error| AppError::IoError(format!("Failed to decode {source}: {error}")))?;
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    Ok(text)
}

/// Deliver platform results and wake the UI, including when the browser is otherwise idle.
fn run_file_task<T: 'static>(
    ctx: &egui::Context,
    pending: Arc<Mutex<Option<AppResult<T>>>>,
    future: impl Future<Output = AppResult<T>> + 'static,
) {
    let ctx = ctx.clone();
    FileIO::spawn(async move {
        let result = future.await;
        if let Ok(mut guard) = pending.lock() {
            *guard = Some(result);
        }
        ctx.request_repaint();
    });
}

impl DecryptionApp {
    pub(crate) fn apply_command(&mut self, command: Command, ctx: &egui::Context) -> bool {
        self.execute_gui_command(command, ctx).is_ok()
    }

    pub(crate) fn execute_gui_command(
        &mut self,
        command: Command,
        ctx: &egui::Context,
    ) -> tdector_app::Result<tdector_app::CommandOutcome> {
        let text_revision = self.session.text_revision();
        match self.session.execute_with_row_moves(command) {
            Ok(outcome) => {
                if outcome.changed {
                    self.filter_dirty = true;
                    self.update_title(ctx);
                    if !outcome.moved_segments.is_empty() {
                        self.remap_segment_targets(&outcome.moved_segments, ctx);
                    }
                    if text_revision != self.session.text_revision() {
                        self.refresh_similarity_views();
                    }
                    ctx.request_repaint();
                }
                Ok(outcome)
            }
            Err(error) => {
                self.error_message = Some(error.to_string());
                ctx.request_repaint();
                Err(error)
            }
        }
    }

    /// Keep open drafts and searches attached to their original meaning.
    /// A control referring to the previous row number must no longer edit it.
    fn remap_segment_targets(
        &mut self,
        moved: &std::collections::BTreeMap<usize, usize>,
        ctx: &egui::Context,
    ) {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        self.control_windows.borrow_mut().invalidate_row_controls();
        ctx.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
        self.cached_filtered_indices.clear();
        self.word_menu_popup = None;
        self.sentence_menu_popup = None;
        for target in [
            self.similar_popup.as_mut().map(|(index, _)| index),
            self.formatting_chain_popup
                .as_mut()
                .map(|d| &mut d.sentence_idx),
            self.remove_formation_rule_popup
                .as_mut()
                .map(|d| &mut d.sentence_idx),
            self.update_sentence_comment_popup
                .as_mut()
                .map(|d| &mut d.segment_idx),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(&new) = moved.get(target) {
                *target = new;
            }
        }
        for popup in &mut self.pinned_popups {
            if let PinnedPopup::Similar(target, _, _, title) = popup
                && let Some(&new) = moved.get(target)
            {
                *target = new;
                *title = format!(
                    "📌 Similar to {}",
                    self.session.project().segment_label(new)
                );
            }
        }
    }

    fn refresh_similarity_views(&mut self) {
        use crate::consts::domain::DEFAULT_SIMILARITY_RESULTS;
        if let Some((target, _)) = self.similar_popup.as_ref() {
            self.compute_similar_segments(*target);
        }
        if let Some((word, _)) = self.similar_tokens_popup.as_ref() {
            let word = word.clone();
            self.similar_tokens_popup = Some((word.clone(), self.session.similar_tokens(&word)));
        }
        for popup in &mut self.pinned_popups {
            if let PinnedPopup::Similar(target, scores, _, _) = popup {
                match self
                    .session
                    .similar_segments(*target, DEFAULT_SIMILARITY_RESULTS)
                {
                    Ok(updated) => *scores = updated,
                    Err(error) => {
                        scores.clear();
                        self.error_message = Some(error.to_string());
                    }
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn import_text(
        &mut self,
        content: &str,
        name: &str,
        rule: &TokenizationRule,
        ctx: &egui::Context,
    ) -> bool {
        if self.session.import_text(content, name, rule).is_err() {
            return false;
        }
        self.project_filename = None;
        self.reset_project_view(ctx);
        true
    }

    pub(crate) fn apply_import(&mut self, ctx: &egui::Context) -> tdector_app::Result<()> {
        let dialog = self.pending_import.take().ok_or_else(|| {
            tdector_app::Error::InvalidInput("The New Project dialog is closed.".into())
        })?;
        let result = self.create_project(&dialog, ctx);
        if result.is_err() {
            self.pending_import = Some(dialog);
        }
        result
    }

    pub(crate) fn create_project(
        &mut self,
        dialog: &ImportDialog,
        ctx: &egui::Context,
    ) -> tdector_app::Result<()> {
        if !dialog.can_import() {
            return Err(tdector_app::Error::InvalidInput(
                "Choose a nonempty text file first.".into(),
            ));
        }
        if dialog.revision != self.session.revision() {
            return Err(tdector_app::Error::InvalidInput(STALE_IMPORT.into()));
        }
        self.session.create_project(
            &dialog.sentences.text,
            &dialog.dictionary.text,
            dialog.name(),
            &dialog.rule(),
            dialog.replace_text,
        )?;
        self.project_filename = None;
        self.reset_project_view(ctx);
        Ok(())
    }

    pub(crate) fn reset_project_view(&mut self, ctx: &egui::Context) {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        {
            self.control_windows.borrow_mut().invalidate_project();
            self.control_data.source = None;
            self.control_data.pending = None;
        }
        self.custom_font_name = None;
        self.pending_import = None;
        self.confirmation = None;
        self.current_page = 0;
        self.filter_text.clear();
        self.cached_filtered_indices.clear();
        self.filter_dirty = true;
        self.clear_popups();
        self.update_title(ctx);
    }

    pub(crate) fn pick_import_file(&mut self, target: ImportTarget, ctx: &egui::Context) {
        let Some(dialog) = &mut self.pending_import else {
            return;
        };
        let pending = Arc::new(Mutex::new(None));
        dialog.pending_read = Some(pending.clone());
        run_file_task(ctx, pending, async move {
            let (label, kind) = match target {
                ImportTarget::Text(source) => (source.label(), FileType::Text),
                ImportTarget::Script => (FileType::Rhai.filter_name(), FileType::Rhai),
            };
            let (bytes, name, _) = FileIO::pick_file(label, kind.extensions()).await?;
            Ok((target, name, decode_import_text(bytes, label)?))
        });
    }

    pub(crate) fn load_project(&mut self, ctx: &egui::Context) {
        let revision = self.session.revision();
        run_file_task(ctx, self.pending_project_file.clone(), async move {
            let kind = FileType::Json;
            let (bytes, name, path) =
                FileIO::pick_file(kind.filter_name(), kind.extensions()).await?;
            let text = String::from_utf8(bytes)
                .map_err(|error| AppError::IoError(format!("Failed to decode file: {error}")))?;
            Ok((revision, text, name, path))
        });
    }

    pub(crate) fn save_project(&mut self, ctx: &egui::Context) {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        if self.control_data.source.is_some() {
            if let Err(error) = self.control_save(ctx, &serde_json::json!({})) {
                self.error_message = Some(error.message);
            }
            return;
        }
        let snapshot = match self.session.save_snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.error_message = Some(error.to_string());
                return;
            }
        };
        let name = if self.session.project().project_name.is_empty() {
            "project.json".to_owned()
        } else {
            format!("{}.json", self.session.project().project_name)
        };
        let destination = self.project_filename.clone();
        run_file_task(ctx, self.pending_save_result.clone(), async move {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(ref filename) = destination {
                FileIO::save_file_to_path(&snapshot.bytes, std::path::Path::new(filename)).await?;
                return Ok((snapshot.token, Some(filename.clone())));
            }
            let filename = destination.as_deref().unwrap_or(&name);
            let path =
                FileIO::save_file_with_path(&snapshot.bytes, filename, "JSON", &["json"]).await?;
            Ok((snapshot.token, path))
        });
    }

    pub(crate) fn load_font_file(&mut self, ctx: &egui::Context) {
        run_file_task(ctx, self.pending_font_file.clone(), async {
            let kind = FileType::Font;
            let (data, name, _) = FileIO::pick_file(kind.filter_name(), kind.extensions()).await?;
            Ok((data, name))
        });
    }

    pub(crate) fn load_custom_font_from_bytes(
        &mut self,
        ctx: &egui::Context,
        data: Vec<u8>,
        font_name: &str,
    ) {
        platform::register_custom_font(ctx, data);
        self.custom_font_name = Some(font_name.to_owned());
    }

    pub fn initialize_fonts(ctx: &egui::Context) {
        platform::initialize_fonts(ctx);
    }

    pub(crate) fn export_typst(&mut self, ctx: &egui::Context) {
        let content = self.session.export_typst();
        let name = &self.session.project().project_name;
        let filename = format!("{}.typ", if name.is_empty() { "export" } else { name });
        run_file_task(ctx, self.pending_export_result.clone(), async move {
            let kind = FileType::Typst;
            FileIO::save_file(
                content.as_bytes(),
                &filename,
                kind.filter_name(),
                kind.extensions(),
            )
            .await
        });
    }

    pub(crate) fn update_title(&self, ctx: &egui::Context) {
        let dirty = self.session.is_dirty();
        self.unsaved_changes.set(dirty);
        let dirty_mark = if dirty { "*" } else { "" };
        let name = &self.session.project().project_name;
        let title = if name.is_empty() {
            format!("Text Decryption Helper{dirty_mark}")
        } else {
            format!("Text Decryption Helper - {name}{dirty_mark}")
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    pub(crate) fn trigger_action(&mut self, action: AppAction, ctx: &egui::Context) {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        if !matches!(action, AppAction::Export) {
            // A new menu/keyboard operation supersedes the earlier confirmation and its pending file.
            self.control_data.pending = None;
            self.confirmation = None;
            self.control_windows
                .borrow_mut()
                .windows
                .retain(|window| window.kind != "confirmation");
        }
        if self.session.is_dirty() && !matches!(action, AppAction::Export) {
            let message = if action == AppAction::Quit {
                "You have unsaved changes. Are you sure you want to quit?"
            } else {
                "You have unsaved changes. Continue anyway?"
            };
            self.confirmation = Some((message.to_owned(), action));
        } else {
            self.execute_action(action, ctx);
        }
    }

    pub(crate) fn execute_action(&mut self, action: AppAction, ctx: &egui::Context) {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        if self.execute_control_pending(action, ctx) {
            return;
        }
        match action {
            AppAction::Import => {
                self.pending_import
                    .get_or_insert_with(|| ImportDialog::new(self.session.revision()));
            }
            AppAction::Open => self.load_project(ctx),
            AppAction::Export => self.export_typst(ctx),
            AppAction::Quit => {
                self.closing = true;
                self.unsaved_changes.set(false);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(crate) fn find_related_words(&self, prefix: &str) -> Vec<String> {
        self.session
            .related_words(prefix, crate::consts::domain::DEFAULT_RELATED_WORDS_COUNT)
    }

    pub(crate) fn process_pending_file_operations(&mut self, ctx: &egui::Context) {
        if let Some(dialog) = &mut self.pending_import {
            let result = dialog
                .pending_read
                .as_ref()
                .and_then(|pending| pending.lock().ok()?.take());
            if let Some(result) = result {
                dialog.pending_read = None;
                match result {
                    Ok(_) if dialog.revision != self.session.revision() => {
                        self.error_message = Some(STALE_IMPORT.into());
                    }
                    Ok((ImportTarget::Text(source), name, text)) => {
                        dialog.set_file(source, ImportFile::new(name, text));
                    }
                    Ok((ImportTarget::Script, _, script)) => dialog.set_script(script),
                    Err(AppError::OperationCancelled) => {}
                    Err(error) => self.error_message = Some(error.to_string()),
                }
            }
        }

        let result = self
            .pending_project_file
            .lock()
            .ok()
            .and_then(|mut pending| pending.take());
        if let Some(result) = result {
            match result {
                Ok((revision, _, _, _)) if revision != self.session.revision() => {
                    self.error_message = Some(
                        "The project changed while the project file was loading. Please try Open again."
                            .into(),
                    );
                }
                Ok((_, content, name, path)) => match self.session.load_json(&content) {
                    Ok(()) => {
                        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
                        let source_path = path.clone();
                        self.project_filename = path.or(Some(name));
                        self.reset_project_view(ctx);
                        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
                        if let Some(path) = source_path {
                            self.control_data.source = Some((path.into(), content.into_bytes()));
                        }
                    }
                    Err(error) => self.error_message = Some(error.to_string()),
                },
                Err(AppError::OperationCancelled) => {}
                Err(error) => self.error_message = Some(error.to_string()),
            }
        }

        let result = self
            .pending_save_result
            .lock()
            .ok()
            .and_then(|mut pending| pending.take());
        if let Some(result) = result {
            match result {
                Ok((token, path)) => self.complete_save(token, path, ctx),
                Err(AppError::OperationCancelled) => {}
                Err(error) => self.error_message = Some(error.to_string()),
            }
        }

        let result = self
            .pending_export_result
            .lock()
            .ok()
            .and_then(|mut pending| pending.take());
        if let Some(Err(error)) = result
            && !matches!(error, AppError::OperationCancelled)
        {
            self.error_message = Some(error.to_string());
        }

        let result = self
            .pending_font_file
            .lock()
            .ok()
            .and_then(|mut pending| pending.take());
        if let Some(result) = result {
            match result {
                Ok((data, name)) => self.load_custom_font_from_bytes(ctx, data, &name),
                Err(AppError::OperationCancelled) => {}
                Err(error) => self.error_message = Some(error.to_string()),
            }
        }
    }

    fn complete_save(&mut self, token: SaveToken, path: Option<String>, ctx: &egui::Context) {
        if self.session.acknowledge_saved(token) {
            if let Some(path) = path {
                self.project_filename = Some(path);
            }
            #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
            if let (Some(path), Ok(snapshot)) =
                (&self.project_filename, self.session.save_snapshot())
            {
                // Acknowledgement proved this is the exact revision serialized by the completed save.
                self.control_data.source = Some((path.into(), snapshot.bytes));
            }
            self.update_title(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::states::import::{Source, Tokenizer};
    use tdector_eval::FormationType;

    fn imported_app(content: &str, ctx: &egui::Context) -> DecryptionApp {
        let mut app = DecryptionApp::default();
        assert!(app.import_text(
            content,
            "Example",
            &TokenizationRule::default_whitespace(),
            ctx,
        ));
        app
    }

    #[test]
    fn picked_text_files_ignore_one_utf8_bom_before_tokenization() {
        let mut app = DecryptionApp::default();
        let ctx = egui::Context::default();
        app.trigger_action(AppAction::Import, &ctx);
        let draft = app.pending_import.as_mut().expect("empty dialog");
        assert!(!draft.can_import());
        for (source, text) in [
            (Source::Dictionary, "\u{feff}cat animal\ncat pet"),
            (Source::Sentences, "\u{feff}cat runs"),
        ] {
            let content = decode_import_text(text.into(), source.label()).expect("text");
            let result = (ImportTarget::Text(source), source.label().into(), content);
            let draft = app.pending_import.as_mut().expect("draft");
            draft.pending_read = Some(Arc::new(Mutex::new(Some(Ok(result)))));
            app.process_pending_file_operations(&ctx);
        }
        assert!(!app.session.is_dirty());
        app.apply_import(&ctx).expect("commit both files");
        assert!(app.pending_import.is_none());
        assert_eq!(app.session.project().project_name, "sentences");
        let (definitions, usages) = app.session.lookup_maps();
        assert_eq!(definitions.expect("definitions")["cat"], [1, 2]);
        assert_eq!(usages.expect("usages")["cat"], [0, 1, 2]);
    }

    #[test]
    fn picked_tokenizer_script_updates_the_selected_preview_and_project() {
        let mut app = DecryptionApp::default();
        let ctx = egui::Context::default();
        app.trigger_action(AppAction::Import, &ctx);
        let draft = app.pending_import.as_mut().expect("draft");
        draft.set_file(
            Source::Sentences,
            ImportFile::new("example.txt".into(), "first\ncat|runs".into()),
        );
        draft.select_line(Source::Sentences, 1);
        let script = "fn tokenize(line) { line.split(\"|\").map(|w| [0, w]) }\n";
        let result = (ImportTarget::Script, "split.rhai".into(), script.into());
        draft.pending_read = Some(Arc::new(Mutex::new(Some(Ok(result)))));
        assert!(!draft.can_import());
        app.process_pending_file_operations(&ctx);

        let draft = app.pending_import.as_ref().expect("draft");
        assert_eq!(draft.tokenizer, Tokenizer::Custom);
        assert_eq!(draft.selected, Some((Source::Sentences, 1)));
        assert_eq!(draft.test_text, "cat|runs");
        assert_eq!(
            draft.preview.as_ref().expect("preview").tokens,
            ["cat", "runs"]
        );
        assert!(!app.session.is_dirty());
        app.apply_import(&ctx).expect("create project");
        let project = app.session.project();
        assert_eq!(project.project_name, "example.txt");
        assert_eq!(project.tokenizer.as_deref(), Some(script));
        assert_eq!(project.segments[1].tokens[1].original, "runs");
    }

    #[test]
    fn cancelling_a_script_pick_preserves_the_draft() {
        let mut app = DecryptionApp::default();
        let ctx = egui::Context::default();
        app.trigger_action(AppAction::Import, &ctx);
        let draft = app.pending_import.as_mut().expect("draft");
        draft.test_text = "two words".into();
        let script = "fn tokenize(line) { [[0, line]] }";
        draft.set_script(script.into());
        draft.pending_read = Some(Arc::new(Mutex::new(Some(Err(
            AppError::OperationCancelled,
        )))));
        app.process_pending_file_operations(&ctx);

        let draft = app.pending_import.as_ref().expect("draft");
        assert!(draft.pending_read.is_none());
        assert_eq!(draft.tokenizer, Tokenizer::Custom);
        assert_eq!(draft.custom_script, script);
        assert_eq!(
            draft.preview.as_ref().expect("preview").tokens,
            ["two words"]
        );
        assert!(!draft.can_import());
        assert!(app.error_message.is_none());
    }

    #[test]
    fn dirty_mirror_tracks_commands_and_only_current_save_completions() {
        let ctx = egui::Context::default();
        let mut app = imported_app("cat", &ctx);
        let original = app.session.save_snapshot().expect("snapshot");
        app.complete_save(original.token, Some("original.json".into()), &ctx);
        assert!(!app.session.is_dirty());
        assert!(!app.unsaved_changes.get());

        assert!(app.apply_command(
            Command::SetTranslation {
                segment: 0,
                translation: "a cat".into()
            },
            &ctx,
        ));
        assert!(app.session.is_dirty());
        assert!(app.unsaved_changes.get());
        app.complete_save(original.token, Some("stale.json".into()), &ctx);
        assert!(app.session.is_dirty());
        assert!(app.unsaved_changes.get());
        assert_eq!(app.project_filename.as_deref(), Some("original.json"));

        let current = app.session.save_snapshot().expect("current snapshot");
        app.complete_save(current.token, Some("current.json".into()), &ctx);
        assert!(!app.session.is_dirty());
        assert!(!app.unsaved_changes.get());
        assert_eq!(app.project_filename.as_deref(), Some("current.json"));

        let revision = app.session.revision();
        assert!(app.apply_command(
            Command::SetTranslation {
                segment: 0,
                translation: "a cat".into()
            },
            &ctx,
        ));
        assert!(!app.apply_command(
            Command::SetTranslation {
                segment: 99,
                translation: "invalid".into()
            },
            &ctx,
        ));
        assert_eq!(app.session.revision(), revision);
        assert!(!app.session.is_dirty());
        assert!(!app.unsaved_changes.get());
        assert!(app.error_message.is_some());
    }

    #[test]
    fn stale_save_cannot_change_an_imported_or_loaded_projects_path() {
        let ctx = egui::Context::default();
        let mut app = imported_app("cat", &ctx);
        let old = app.session.save_snapshot().expect("old snapshot");
        assert!(app.import_text(
            "dog",
            "Replacement",
            &TokenizationRule::default_whitespace(),
            &ctx,
        ));
        app.complete_save(old.token, Some("old.json".into()), &ctx);
        assert!(app.project_filename.is_none());
        assert!(app.unsaved_changes.get());
        assert_eq!(app.session.project().project_name, "Replacement");

        let imported = app.session.save_snapshot().expect("replacement snapshot");
        let json = String::from_utf8(old.bytes).expect("JSON");
        app.execute_action(AppAction::Import, &ctx);
        *app.pending_project_file.lock().expect("project result") = Some(Ok((
            app.session.revision(),
            json,
            "loaded.json".into(),
            Some("loaded.json".into()),
        )));
        *app.pending_save_result.lock().expect("save result") =
            Some(Ok((imported.token, Some("replacement.json".into()))));
        app.process_pending_file_operations(&ctx);
        assert_eq!(app.project_filename.as_deref(), Some("loaded.json"));
        assert!(app.pending_import.is_none());
        assert_eq!(app.session.project().project_name, "Example");
        assert!(!app.session.is_dirty());
        assert!(!app.unsaved_changes.get());
    }

    #[test]
    fn independent_gui_instances_keep_separate_dirty_mirrors() {
        let ctx = egui::Context::default();
        let mut first = imported_app("cat", &ctx);
        let mut second = DecryptionApp::default();
        assert!(!std::rc::Rc::ptr_eq(
            &first.unsaved_changes,
            &second.unsaved_changes
        ));
        assert!(first.unsaved_changes.get());
        assert!(!second.unsaved_changes.get());
        assert!(second.import_text(
            "dog",
            "Second",
            &TokenizationRule::default_whitespace(),
            &ctx,
        ));
        let snapshot = first.session.save_snapshot().expect("first snapshot");
        first.complete_save(snapshot.token, None, &ctx);
        assert!(!first.unsaved_changes.get());
        assert!(second.unsaved_changes.get());
        assert!(second.session.is_dirty());
    }

    #[test]
    fn only_surface_changes_refresh_pinned_and_unpinned_similarity_results() {
        let ctx = egui::Context::default();
        let mut app = imported_app("cats fish\ncats bird\ncat fish", &ctx);
        for command in [
            Command::SetGloss {
                word: "cat".into(),
                meaning: "animal".into(),
            },
            Command::CreateFormationRule {
                description: "Plural".into(),
                rule_type: FormationType::Inflection,
                command: r#"fn transform(word) { word + "s" }"#.into(),
            },
            Command::ApplyFormationRule {
                word: "cats".into(),
                base_word: "cat".into(),
                rule: 0,
            },
        ] {
            assert!(app.apply_command(command, &ctx));
        }
        // A recognizable snapshot lets this test observe whether a query was rerun.
        let displayed_scores = vec![(2, -1.0)];
        app.similar_popup = Some((0, displayed_scores.clone()));
        app.pinned_popups.push(PinnedPopup::Similar(
            1,
            displayed_scores.clone(),
            7,
            "Pinned similarity".into(),
        ));
        let text_revision = app.session.text_revision();
        assert!(app.apply_command(
            Command::SetTranslation {
                segment: 0,
                translation: "cats and fish".into()
            },
            &ctx,
        ));
        assert_eq!(app.session.text_revision(), text_revision);
        assert_eq!(
            app.similar_popup.as_ref().expect("open popup").1,
            displayed_scores
        );
        let PinnedPopup::Similar(_, pinned_scores, _, _) = &app.pinned_popups[0] else {
            panic!("expected pinned similarity");
        };
        assert_eq!(pinned_scores, &displayed_scores);

        assert!(app.apply_command(
            Command::RemoveFormationRule {
                segment: 0,
                token: 0
            },
            &ctx
        ));
        assert!(app.session.text_revision() > text_revision);
        assert_eq!(app.session.project().segments[0].tokens[0].original, "cat");
        let unpinned_expected = app
            .session
            .similar_segments(0, crate::consts::domain::DEFAULT_SIMILARITY_RESULTS)
            .expect("unpinned query");
        let pinned_expected = app
            .session
            .similar_segments(1, crate::consts::domain::DEFAULT_SIMILARITY_RESULTS)
            .expect("pinned query");
        assert!(
            unpinned_expected
                .iter()
                .any(|(index, score)| *index == 2 && *score > 0.99)
        );
        assert_eq!(
            app.similar_popup.as_ref().expect("open popup").1,
            unpinned_expected
        );
        let PinnedPopup::Similar(target, scores, id, title) = &app.pinned_popups[0] else {
            panic!("expected pinned similarity");
        };
        assert_eq!(*target, 1);
        assert_eq!(scores, &pinned_expected);
        assert_eq!(*id, 7);
        assert_eq!(title, "Pinned similarity");
        assert!(app.error_message.is_none());
    }

    #[test]
    fn delayed_project_load_preserves_newer_edits_and_replacements_until_retried() {
        let ctx = egui::Context::default();
        for replace_project in [false, true] {
            let mut app = imported_app("cat", &ctx);
            let requested_revision = app.session.revision();
            let incoming = String::from_utf8(app.session.save_snapshot().expect("snapshot").bytes)
                .expect("JSON");
            if replace_project {
                assert!(app.import_text(
                    "dog",
                    "Replacement",
                    &TokenizationRule::default_whitespace(),
                    &ctx,
                ));
            } else {
                assert!(app.apply_command(
                    Command::SetTranslation {
                        segment: 0,
                        translation: "newer edit".into(),
                    },
                    &ctx
                ));
            }
            app.project_filename = Some("current.json".into());
            let before = app.session.save_snapshot().expect("current state").bytes;
            let current_revision = app.session.revision();
            *app.pending_project_file.lock().expect("project result") = Some(Ok((
                requested_revision,
                incoming.clone(),
                "incoming.json".into(),
                Some("incoming.json".into()),
            )));
            app.process_pending_file_operations(&ctx);
            assert_eq!(
                app.session.save_snapshot().expect("preserved state").bytes,
                before
            );
            assert_eq!(app.session.revision(), current_revision);
            assert_eq!(app.project_filename.as_deref(), Some("current.json"));
            assert!(app.session.is_dirty());
            assert!(app.unsaved_changes.get());
            assert!(
                app.error_message
                    .as_deref()
                    .is_some_and(|error| error.contains("try Open again"))
            );

            // A new request against the current revision is allowed to finish normally.
            app.error_message = None;
            *app.pending_project_file
                .lock()
                .expect("retried project result") = Some(Ok((
                current_revision,
                incoming,
                "incoming.json".into(),
                Some("incoming.json".into()),
            )));
            app.process_pending_file_operations(&ctx);
            assert_eq!(app.session.project().segments[0].tokens[0].original, "cat");
            assert_eq!(app.project_filename.as_deref(), Some("incoming.json"));
            assert!(!app.session.is_dirty());
            assert!(!app.unsaved_changes.get());
            assert!(app.error_message.is_none());
        }
    }

    #[test]
    fn delayed_text_read_preserves_newer_edits_replacements_and_pending_import() {
        let ctx = egui::Context::default();
        for replace_project in [false, true] {
            let mut app = imported_app("cat", &ctx);
            app.execute_action(AppAction::Import, &ctx);
            let pending = Arc::new(Mutex::new(None));
            app.pending_import
                .as_mut()
                .expect("import dialog")
                .pending_read = Some(pending.clone());
            if replace_project {
                assert!(app.import_text(
                    "dog",
                    "Replacement",
                    &TokenizationRule::default_whitespace(),
                    &ctx,
                ));
                app.execute_action(AppAction::Import, &ctx);
            } else {
                assert!(app.apply_command(
                    Command::SetTranslation {
                        segment: 0,
                        translation: "newer edit".into(),
                    },
                    &ctx
                ));
            }
            app.pending_import
                .as_mut()
                .expect("import dialog")
                .set_file(
                    Source::Sentences,
                    ImportFile::new("current.txt".into(), "current text".into()),
                );
            let before = app.session.save_snapshot().expect("current state").bytes;
            let current_revision = app.session.revision();
            *pending.lock().expect("picker result") = Some(Ok((
                ImportTarget::Text(Source::Sentences),
                "stale.txt".into(),
                "stale text".into(),
            )));
            app.process_pending_file_operations(&ctx);
            assert_eq!(
                app.pending_import.as_ref().expect("import dialog").name(),
                "current.txt"
            );
            if replace_project {
                assert!(app.error_message.is_none());
            } else {
                assert!(
                    app.error_message
                        .as_deref()
                        .expect("stale revision")
                        .contains(STALE_IMPORT)
                );
                assert!(app.apply_import(&ctx).is_err());
            }
            assert_eq!(
                app.session.save_snapshot().expect("preserved state").bytes,
                before
            );
            assert_eq!(app.session.revision(), current_revision);
            assert!(app.session.is_dirty());
            assert!(app.unsaved_changes.get());
        }
    }
}

impl DecryptionApp {
    /// Mouse interactions share the control lifecycle; transient menus can retarget on a new click.
    pub(crate) fn open_from_mouse(
        &mut self,
        ctx: &egui::Context,
        kind: &str,
        word: Option<&str>,
        segment: Option<usize>,
        token: Option<usize>,
    ) -> bool {
        if let Some(docks) = &mut self.docks {
            // Returning to an existing editor must not recreate its draft.
            let project = self.session.project();
            let (tool, reuse, edited) = match kind {
                "word-comment" => {
                    use crate::enums::CommentTarget;
                    let (same, changed) = self.update_comment_popup.as_ref().map_or((false, false), |d| {
                        let requested = segment.zip(token)
                            .and_then(|(s, t)| self.session.token_comment(s, t).ok());
                        let (same, saved) = match &d.target {
                            CommentTarget::BaseWord(key) => (
                                matches!(requested, Some((CommentTarget::BaseWord(ref w), _)) if w == key),
                                project.vocabulary_comments.get(key),
                            ),
                            CommentTarget::FormattedWord(key) => (
                                matches!(requested, Some((CommentTarget::FormattedWord(ref w), _)) if w == key),
                                project.formatted_word_comments.get(key),
                            ),
                        };
                        (same, d.comment != saved.map_or("", String::as_str))
                    });
                    (Tool::WordComment, same, changed)
                }
                "segment-comment" => {
                    let draft = self.update_sentence_comment_popup.as_ref();
                    (
                        Tool::SegmentComment,
                        draft.is_some_and(|d| Some(d.segment_idx) == segment),
                        draft.is_some_and(|d| {
                            project
                                .segments
                                .get(d.segment_idx)
                                .is_some_and(|s| s.comment != d.comment)
                        }),
                    )
                }
                "word-formation" => {
                    // Identical spellings can have different formation chains.
                    // Seed a clean form from the clicked token every time.
                    let draft = self.word_formation_popup.as_ref();
                    (
                        Tool::WordFormation,
                        draft.is_some_and(|d| d.edited && Some(d.selected_word.as_str()) == word),
                        draft.is_some_and(|d| d.edited),
                    )
                }
                "new-formation-rule" => (
                    Tool::NewRule,
                    self.new_formation_rule_popup.is_some(),
                    false,
                ),
                _ => return false,
            };
            ctx.request_repaint();
            return docks.open_editor(tool, reuse, edited);
        }
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        {
            // Right-click menus replace their prior target. Draft dialogs retain singleton behavior.
            match kind {
                "word-menu"
                    if self
                        .word_menu_popup
                        .as_ref()
                        .is_some_and(|(_, s, t, _)| Some(*s) != segment || Some(*t) != token) =>
                {
                    self.word_menu_popup = None
                }
                "segment-menu"
                    if self
                        .sentence_menu_popup
                        .as_ref()
                        .is_some_and(|(s, _)| Some(*s) != segment) =>
                {
                    self.sentence_menu_popup = None
                }
                _ => {}
            }
            // Reconcile the closed menu before opening its replacement so its handle becomes stale.
            self.sync_control_windows();
            let args = serde_json::json!({"kind":kind,"word":word,"segment":segment,"token":token});
            if let Err(error) = self.control_open(ctx, &args) {
                self.error_message = Some(error.message);
            }
            true
        }
        #[cfg(not(all(feature = "gui-control", not(target_arch = "wasm32"))))]
        {
            let _ = (ctx, kind, word, segment, token);
            false
        }
    }

    pub(crate) fn handle_popup_request(
        &mut self,
        req: crate::enums::PopupRequest,
        ctx: &egui::Context,
    ) {
        use crate::enums::PopupRequest;
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        if self.docks.is_none() {
            match &req {
                PopupRequest::Filter(_) => {}
                PopupRequest::Definition(word) => {
                    self.open_from_mouse(ctx, "definition", Some(word), None, None);
                    return;
                }
                PopupRequest::Reference(word) => {
                    self.open_from_mouse(ctx, "references", Some(word), None, None);
                    return;
                }
                PopupRequest::Similar(segment) => {
                    self.open_from_mouse(ctx, "similar-segments", None, Some(*segment), None);
                    return;
                }
                PopupRequest::SimilarTokens(word) => {
                    self.open_from_mouse(ctx, "similar-tokens", Some(word), None, None);
                    return;
                }
                PopupRequest::WordMenu(word, segment, token, pos) => {
                    self.open_from_mouse(
                        ctx,
                        "word-menu",
                        Some(word),
                        Some(*segment),
                        Some(*token),
                    );
                    if let Some((_, s, t, cursor)) = &mut self.word_menu_popup
                        && s == segment
                        && t == token
                    {
                        *cursor = *pos;
                        if let Some(window) = self
                            .control_windows
                            .borrow_mut()
                            .find_mut("word-menu", None)
                        {
                            window.requested_position = Some([pos.x, pos.y]);
                        }
                    }
                    return;
                }
                PopupRequest::SentenceMenu(segment, pos) => {
                    self.open_from_mouse(ctx, "segment-menu", None, Some(*segment), None);
                    if let Some((s, cursor)) = &mut self.sentence_menu_popup
                        && s == segment
                    {
                        *cursor = *pos;
                        if let Some(window) = self
                            .control_windows
                            .borrow_mut()
                            .find_mut("segment-menu", None)
                        {
                            window.requested_position = Some([pos.x, pos.y]);
                        }
                    }
                    return;
                }
                PopupRequest::FormattingChain(segment, token) => {
                    self.open_from_mouse(
                        ctx,
                        "formation-chain",
                        None,
                        Some(*segment),
                        Some(*token),
                    );
                    return;
                }
            }
        }
        let tool = match &req {
            PopupRequest::Definition(_) => Some(Tool::Definition),
            PopupRequest::Reference(_) => Some(Tool::References),
            PopupRequest::Similar(_) => Some(Tool::SimilarSegments),
            PopupRequest::SimilarTokens(_) => Some(Tool::SimilarTokens),
            PopupRequest::FormattingChain(..) => Some(Tool::FormationChain),
            _ => None,
        };
        if let (Some(docks), Some(tool)) = (&mut self.docks, tool) {
            docks.activate(tool);
            ctx.request_repaint();
        }
        match req {
            PopupRequest::Definition(word) => {
                self.definition_popup = Some(crate::ui::DefinitionPopup { word });
            }
            PopupRequest::Reference(word) => {
                self.reference_popup = Some(crate::ui::ReferencePopup { word });
            }
            PopupRequest::Similar(idx) => {
                self.compute_similar_segments(idx);
            }
            PopupRequest::SimilarTokens(word) => {
                let similar_indices = self.session.similar_tokens(&word);
                self.similar_tokens_popup = Some((word, similar_indices));
            }
            PopupRequest::WordMenu(word, sentence_idx, word_idx, cursor_pos) => {
                self.sentence_menu_popup = None;
                self.word_menu_popup = Some((word, sentence_idx, word_idx, cursor_pos));
            }
            PopupRequest::SentenceMenu(sentence_idx, cursor_pos) => {
                self.word_menu_popup = None;
                self.sentence_menu_popup = Some((sentence_idx, cursor_pos));
            }
            PopupRequest::FormattingChain(sentence_idx, word_idx) => {
                self.formatting_chain_popup =
                    Some(crate::ui::states::state::FormattingChainDialog {
                        sentence_idx,
                        word_idx,
                    });
            }
            PopupRequest::Filter(text) => {
                self.filter_text = text;
                self.current_page = 0;
                self.filter_dirty = true;
            }
        }
    }
}
