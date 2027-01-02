//! Draft refresh operations shared by mouse editing and the control API.
use crate::ui::states::state::{
    NewFormationRuleDialog, RemoveFormationRuleDialog, WordFormationDialog,
};
use tdector_app::Session;

pub(crate) fn refresh_related_words(session: &Session, dialog: &mut WordFormationDialog) {
    dialog.related_words = session.related_words(
        &dialog.base_word,
        crate::consts::domain::DEFAULT_RELATED_WORDS_COUNT,
    );
}

pub(crate) fn refresh_word_formation(session: &Session, dialog: &mut WordFormationDialog) {
    dialog.preview = None;
    refresh_formation_parents(session, dialog);
}

/// Changes to word IDs and ancestry can affect eligibility. Only changing
/// the base spelling or rule requires rerunning an existing script preview.
pub(crate) fn refresh_formation_parents(session: &Session, dialog: &mut WordFormationDialog) {
    refresh_related_words(session, dialog);
    if let Some(rule) = dialog
        .selected_rule
        .and_then(|i| session.project().formation_rules.get(i))
        && dialog.resolve_parent(session).is_ok()
    {
        dialog
            .preview
            .get_or_insert_with(|| Session::preview_rule(rule, &dialog.base_word));
    } else {
        dialog.preview = None;
    }
}

pub(crate) fn refresh_new_formation(dialog: &mut NewFormationRuleDialog) {
    dialog.preview = if dialog.command.is_empty() || dialog.test_word.is_empty() {
        String::new()
    } else {
        let rule = tdector_eval::FormationRule {
            description: dialog.description.clone(),
            rule_type: dialog.rule_type,
            command: dialog.command.clone(),
            cached_ast: tdector_eval::default_cached_ast(),
        };
        Session::preview_rule(&rule, &dialog.test_word)
            .unwrap_or_else(|error| format!("Error: {error}"))
    };
}

impl RemoveFormationRuleDialog {
    pub(crate) fn target<'a>(
        &self,
        session: &'a Session,
    ) -> Option<&'a tdector_core::project::Token> {
        session
            .project()
            .segments
            .get(self.sentence_idx)?
            .tokens
            .get(self.word_idx)
            .filter(|token| token.word_id == self.word_id)
    }
}

/// Show the current rule only while the occurrence still belongs to this word.
pub(crate) fn refresh_remove_formation(
    session: &Session,
    dialog: &mut RemoveFormationRuleDialog,
) -> bool {
    let Some(token) = dialog.target(session) else {
        dialog.formatted_word.clear();
        dialog.base_word.clear();
        dialog.rule_description.clear();
        return false;
    };
    dialog.formatted_word.clone_from(&token.original);
    let project = session.project();
    let link = project.formation(token);
    dialog.base_word = link
        .and_then(|edge| project.words.get(edge.parent_id))
        .map_or_else(|| token.original.clone(), |w| w.spelling.clone());
    let rule = link.and_then(|edge| project.formation_rules.get(edge.rule_index()));
    dialog.rule_description = rule
        .map(|rule| rule.description.clone())
        .unwrap_or_default();
    rule.is_some()
}

impl WordFormationDialog {
    pub(crate) fn spelling_preview(&self) -> Option<&str> {
        self.preview.as_ref()?.as_deref().ok()
    }

    fn resolve_parent(&self, session: &Session) -> tdector_app::Result<tdector_app::WordId> {
        session.word(self.word_id)?;
        let parent_id = match self.parent_id {
            Some(id) if session.word(id)?.spelling == self.base_word => id,
            _ => session.resolve_word(&self.base_word)?,
        };
        if parent_id == self.word_id {
            return Err(tdector_app::Error::InvalidInput(
                "A word cannot be its own parent. Use Copy Word to create another copy with the same spelling.".into(),
            ));
        }
        if !session
            .project()
            .words
            .can_set_parent(self.word_id, parent_id)
        {
            return Err(tdector_app::Error::InvalidInput(
                "Choose a parent outside this word's subtree.".into(),
            ));
        }
        Ok(parent_id)
    }

    pub(crate) fn command(&self, session: &Session) -> tdector_app::Result<tdector_app::Command> {
        let rule = self
            .selected_rule
            .ok_or_else(|| tdector_app::Error::InvalidInput("Choose a rule".into()))?;
        let parent_id = self.resolve_parent(session)?;
        let preview = self.preview.as_ref().ok_or_else(|| {
            tdector_app::Error::InvalidInput("Choose a rule and a valid parent.".into())
        })?;
        if preview.as_ref().map_err(Clone::clone)? != &self.selected_word {
            return Err(tdector_app::Error::InvalidInput(
                "Preview does not match the selected word.".into(),
            ));
        }
        Ok(tdector_app::Command::ApplyFormationById {
            word_id: self.word_id,
            parent_id,
            rule,
        })
    }
}
