use crate::{Error, Result, Session, WordId, invalid_index, nonempty_word};
use tdector_core::project::{Formation, Word};

#[derive(Debug, PartialEq, Eq)]
pub struct MergePreview {
    pub occurrences: usize,
    pub children: usize,
    /// The destination's own comment, including an empty string.
    pub comment: String,
    pub discards_comment: bool,
    pub gloss: String,
    pub discards_gloss: bool,
}

impl Session {
    pub fn word(&self, id: WordId) -> Result<&Word> {
        self.project
            .words
            .get(id)
            .ok_or_else(|| Error::InvalidInput(format!("Unknown word ID {id}")))
    }

    /// Spelling-only clients must never silently pick a homograph.
    pub fn resolve_word(&self, spelling: &str) -> Result<WordId> {
        nonempty_word(spelling)?;
        let mut matching = self.project.words.matching(spelling);
        let word = matching.next().ok_or_else(|| {
            Error::InvalidInput(format!(
                "Word '{spelling}' is not in the vocabulary or derived words"
            ))
        })?;
        if matching.next().is_some() {
            return Err(Error::InvalidInput(format!(
                "Word '{spelling}' has multiple IDs. Choose a specific word."
            )));
        }
        Ok(word.id)
    }

    /// A spelling can identify a vocabulary root only if exactly one root matches.
    pub(crate) fn vocabulary_root(
        &self,
        spelling: &str,
        id: Option<WordId>,
    ) -> Result<Option<&Word>> {
        if let Some(id) = id {
            let word = self.word(id)?;
            if word.spelling != spelling || word.formation.is_some() {
                return Err(Error::InvalidInput(format!(
                    "Word ID {id} is not a vocabulary root for '{spelling}'"
                )));
            }
            return Ok(Some(word));
        }
        let mut roots = self
            .project
            .words
            .matching(spelling)
            .filter(|w| w.formation.is_none());
        let root = roots.next();
        if roots.next().is_some() {
            return Err(Error::InvalidInput(format!(
                "Multiple word IDs for '{spelling}'. Choose a word ID from the vocabulary list."
            )));
        }
        Ok(root)
    }

    pub(super) fn apply_formation(
        &mut self,
        id: WordId,
        parent_id: WordId,
        rule: usize,
    ) -> Result<bool> {
        let word = self.word(id)?;
        let parent = self.word(parent_id)?;
        let transform = self
            .project
            .formation_rules
            .get(rule)
            .ok_or_else(|| invalid_index("rule", rule))?;
        if transform.apply(&parent.spelling)? != word.spelling {
            return Err(Error::InvalidInput(
                "The formation result must match the selected word".into(),
            ));
        }
        Ok(self.project.words.set_formation(
            id,
            Some(Formation {
                parent_id,
                rule_id: rule + 1,
            }),
        )?)
    }

    fn merge_pair(&self, source: WordId, destination: WordId) -> Result<(&Word, &Word)> {
        let from = self.word(source)?;
        let into = self.word(destination)?;
        if from.spelling != into.spelling || source == destination {
            return Err(Error::InvalidInput(
                "Choose two different IDs with the same spelling".into(),
            ));
        }
        if self
            .project
            .words
            .ancestors(destination)
            .any(|w| w.id == source)
        {
            return Err(Error::InvalidInput(
                "Keeping a descendant would create a cycle. Reverse the merge or detach it first."
                    .into(),
            ));
        }
        Ok((from, into))
    }

    pub fn preview_merge(&self, source: WordId, destination: WordId) -> Result<MergePreview> {
        let (from, into) = self.merge_pair(source, destination)?;
        Ok(MergePreview {
            occurrences: self
                .project
                .segments
                .iter()
                .flat_map(|row| &row.tokens)
                .filter(|t| t.word_id == source)
                .count(),
            children: self
                .project
                .words
                .iter()
                .filter(|w| w.formation.is_some_and(|edge| edge.parent_id == source))
                .count(),
            comment: into.comment.clone(),
            discards_comment: !from.comment.is_empty(),
            gloss: into.gloss.clone(),
            discards_gloss: !from.gloss.is_empty() && from.gloss != into.gloss,
        })
    }

    pub(super) fn merge_words(&mut self, source: WordId, destination: WordId) -> Result<()> {
        self.merge_pair(source, destination)?;
        self.project.words.merge(source, destination)?;
        self.redirect_occurrences(source, destination);
        Ok(())
    }

    fn redirect_occurrences(&mut self, source: WordId, destination: WordId) {
        let Some(word) = self.project.words.get(destination) else {
            return;
        };
        for token in self.project.segments.iter_mut().flat_map(|s| &mut s.tokens) {
            if token.word_id == source {
                token.word_id = destination;
                token.original.clone_from(&word.spelling);
            }
        }
    }

    /// CLI pop is a text edit. Redirect matching occurrences to the immediate parent.
    pub(super) fn pop_formation(&mut self, id: WordId, parent_id: WordId) -> Result<bool> {
        let parent = self.word(parent_id)?;
        if parent.spelling.trim().is_empty()
            && self.project.segments[self.project.sentence_count()..]
                .iter()
                .any(|row| row.tokens.first().is_some_and(|t| t.word_id == id))
        {
            return Err(Error::InvalidInput(
                "Removing this formation would leave a blank dictionary keyword".into(),
            ));
        }
        let changed = parent.spelling != self.word(id)?.spelling;
        self.redirect_occurrences(id, parent_id);
        Ok(changed)
    }
}
