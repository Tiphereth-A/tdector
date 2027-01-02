use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use tdector_eval::{AppError, AppResult, FormationRule, check_execution};

/// Positive project-local ID. Zero is reserved for text before import.
pub type WordId = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Formation {
    pub parent_id: WordId,
    /// One-based position in the append-only formation rule list.
    pub rule_id: usize,
}

impl Formation {
    pub fn rule_index(self) -> usize {
        self.rule_id - 1
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    pub id: WordId,
    pub spelling: String,
    /// This word's own meaning, retained while a formation displays the root's gloss.
    #[serde(default)]
    pub gloss: String,
    #[serde(default)]
    pub comment: String,
    pub formation: Option<Formation>,
}

impl Word {
    /// Check the one-based rule reference against the project's current rule list.
    pub fn validate_rule_reference(&self, rules: &[FormationRule]) -> AppResult<()> {
        if let Some(link) = self.formation
            && !(1..=rules.len()).contains(&link.rule_id)
        {
            return Err(AppError::InvalidProjectFormat(format!(
                "Invalid rule {} for word {}",
                link.rule_id, self.id
            )));
        }
        Ok(())
    }
}

/// The spelling index groups words for lookups and display. Equal spellings and even equal
/// (parent, rule) pairs may identify independent words.
#[derive(Debug, Clone, Default)]
pub struct WordTable {
    rows: BTreeMap<WordId, Word>,
    // IDs in ascending order give each spelling its own dense copy numbers.
    spellings: HashMap<String, Vec<WordId>>,
    last_id: WordId,
}

impl WordTable {
    pub fn get(&self, id: WordId) -> Option<&Word> {
        self.rows.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Word> {
        self.rows.values()
    }

    pub fn last_id(&self) -> WordId {
        self.last_id
    }

    pub fn matching(&self, spelling: &str) -> impl Iterator<Item = &Word> {
        self.spellings
            .get(spelling)
            .into_iter()
            .flatten()
            .map(|id| &self.rows[id])
    }

    pub fn has_duplicates(&self, spelling: &str) -> bool {
        self.spellings
            .get(spelling)
            .is_some_and(|ids| ids.len() > 1)
    }

    /// One-based position among the surviving words with this spelling, ordered by ID.
    /// A unique spelling has no visible number. Never use this as a saved ID.
    pub fn copy_number(&self, spelling: &str, id: WordId) -> Option<usize> {
        let ids = self.spellings.get(spelling).filter(|ids| ids.len() > 1)?;
        ids.binary_search(&id).ok().map(|index| index + 1)
    }

    pub fn insert(
        &mut self,
        spelling: String,
        comment: String,
        formation: Option<Formation>,
    ) -> AppResult<WordId> {
        if let Some(link) = formation
            && (link.rule_id == 0 || self.get(link.parent_id).is_none())
        {
            return Err(AppError::InvalidProjectFormat(
                "A new word needs an existing parent and valid rule ID".into(),
            ));
        }
        let id = self.next_id()?;
        self.insert_record(Word {
            id,
            spelling,
            gloss: String::new(),
            comment,
            formation,
        })?;
        Ok(id)
    }

    /// Copy the annotations and parent link, but leave all children on the original.
    pub fn copy_word(&mut self, id: WordId) -> AppResult<WordId> {
        let mut word = self
            .get(id)
            .ok_or_else(|| AppError::InvalidProjectFormat(format!("Unknown word ID {id}")))?
            .clone();
        let copy = self.next_id()?;
        word.id = copy;
        self.insert_record(word)?;
        Ok(copy)
    }

    fn next_id(&self) -> AppResult<WordId> {
        self.last_id
            .checked_add(1)
            .ok_or_else(|| AppError::InvalidProjectFormat("Word IDs exhausted".into()))
    }

    fn insert_record(&mut self, word: Word) -> AppResult<()> {
        if word.id <= 0 || self.rows.contains_key(&word.id) {
            return Err(AppError::InvalidProjectFormat(format!(
                "Invalid or duplicate word ID {}",
                word.id
            )));
        }
        self.last_id = self.last_id.max(word.id);
        self.spellings
            .entry(word.spelling.clone())
            .or_default()
            .push(word.id);
        self.rows.insert(word.id, word);
        Ok(())
    }

    /// Validate the saved forest without executing formation scripts.
    /// A stored spelling records the result at the time the edge was created.
    pub fn from_records(
        words: Vec<Word>,
        last_id: WordId,
        rules: &[FormationRule],
    ) -> AppResult<Self> {
        let mut table = Self {
            last_id: last_id.max(0),
            ..Self::default()
        };
        for word in words {
            check_execution()?;
            word.validate_rule_reference(rules)?;
            table.insert_record(word)?;
        }
        // JSON may list words in any order. New IDs always append after these.
        for ids in table.spellings.values_mut().filter(|ids| ids.len() > 1) {
            check_execution()?;
            ids.sort_unstable();
        }
        let mut complete = HashSet::new();
        for word in table.iter() {
            check_execution()?;
            if complete.contains(&word.id) {
                continue;
            }
            let mut current = word;
            let mut visited = HashSet::new();
            while !complete.contains(&current.id) {
                check_execution()?;
                if !visited.insert(current.id) {
                    return Err(AppError::InvalidProjectFormat(format!(
                        "Formation cycle at word {}",
                        current.id
                    )));
                }
                let Some(link) = current.formation else { break };
                let parent = table.get(link.parent_id).ok_or_else(|| {
                    AppError::InvalidProjectFormat(format!(
                        "Missing parent {} for word {}",
                        link.parent_id, current.id
                    ))
                })?;
                current = parent;
            }
            complete.extend(visited);
        }
        Ok(table)
    }

    /// Traverse only the selected path. No descendant needs updating on detachment.
    pub fn ancestors(&self, id: WordId) -> impl Iterator<Item = &Word> {
        std::iter::successors(self.get(id), |w| self.get(w.formation?.parent_id))
    }

    pub fn set_gloss(&mut self, id: WordId, gloss: String) -> bool {
        let Some(word) = self.rows.get_mut(&id) else {
            return false;
        };
        if word.gloss == gloss {
            return false;
        }
        word.gloss = gloss;
        true
    }

    pub fn set_comment(&mut self, id: WordId, comment: String) -> bool {
        let Some(word) = self.rows.get_mut(&id) else {
            return false;
        };
        if word.comment == comment {
            return false;
        }
        word.comment = comment;
        true
    }

    /// Attaching a word to itself or one of its descendants would close a cycle.
    pub fn can_set_parent(&self, id: WordId, parent_id: WordId) -> bool {
        self.get(id).is_some()
            && self.get(parent_id).is_some()
            && !self.ancestors(parent_id).any(|word| word.id == id)
    }

    pub fn set_formation(&mut self, id: WordId, formation: Option<Formation>) -> AppResult<bool> {
        if let Some(link) = formation
            && (link.rule_id == 0 || !self.can_set_parent(id, link.parent_id))
        {
            return Err(AppError::InvalidProjectFormat(
                "Invalid parent or formation cycle".into(),
            ));
        }
        let word = self
            .rows
            .get_mut(&id)
            .ok_or_else(|| AppError::InvalidProjectFormat(format!("Unknown word ID {id}")))?;
        let changed = word.formation != formation;
        word.formation = formation;
        Ok(changed)
    }

    /// Retire the source and its annotations. The destination record stays intact.
    pub fn merge(&mut self, source: WordId, destination: WordId) -> AppResult<()> {
        if !matches!((self.get(source),self.get(destination)),(Some(a),Some(b)) if a.spelling == b.spelling)
            || self.ancestors(destination).any(|w| w.id == source)
        {
            return Err(AppError::InvalidProjectFormat(
                "Choose a different word with the same spelling outside this subtree".into(),
            ));
        }
        if let Some(word) = self.rows.remove(&source)
            && let Some(ids) = self.spellings.get_mut(&word.spelling)
        {
            ids.retain(|&id| id != source);
        }
        for word in self.rows.values_mut() {
            if let Some(link) = &mut word.formation
                && link.parent_id == source
            {
                link.parent_id = destination;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_numbers_follow_id_order_within_each_spelling_and_close_gaps() -> AppResult<()> {
        let rows = [(200, "cat"), (42, "dog"), (100, "cat"), (7, "cat")]
            .into_iter()
            .map(|(id, spelling)| Word {
                id,
                spelling: spelling.into(),
                gloss: String::new(),
                comment: String::new(),
                formation: None,
            })
            .collect();
        let mut words = WordTable::from_records(rows, 1209, &[])?;
        assert_eq!(words.copy_number("cat", 7), Some(1));
        assert_eq!(words.copy_number("cat", 100), Some(2));
        assert_eq!(words.copy_number("cat", 200), Some(3));
        assert_eq!(words.copy_number("cat", 42), None);
        assert_eq!(words.copy_number("dog", 42), None);

        let copy = words.insert("dog".into(), String::new(), None)?;
        assert_eq!(copy, 1210);
        assert_eq!(words.copy_number("dog", 42), Some(1));
        assert_eq!(words.copy_number("dog", copy), Some(2));
        words.merge(100, 200)?;
        assert_eq!(words.copy_number("cat", 100), None);
        assert_eq!(words.copy_number("cat", 200), Some(2));
        words.merge(7, 200)?;
        assert_eq!(words.copy_number("cat", 200), None);
        assert_eq!(words.copy_number("dog", copy), Some(2));
        Ok(())
    }
}
