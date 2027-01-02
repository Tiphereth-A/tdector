//! Upgrade signed vocabulary references and flattened chains to persistent word IDs.

use std::collections::HashMap;

use serde_json::Value;
use tdector_core::project::{Formation, WordId, WordTable};
use tdector_eval::{AppError, AppResult, check_execution};

use super::models::{SavedDictionaryEntry, SavedProjectV3, SavedProjectV4};

pub fn migrate_v3_to_v4(value: Value) -> AppResult<Value> {
    check_execution()?;
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            AppError::InvalidProjectFormat("Missing or invalid version field".to_string())
        })?;
    if version != 3 {
        return Err(AppError::InvalidProjectFormat(format!(
            "Expected version 3 for migration, got {version}"
        )));
    }
    let saved = serde_json::from_value(value).map_err(|error| {
        AppError::InvalidProjectFormat(format!("Failed to parse project: {error}"))
    })?;
    let upgraded = upgrade(saved)?;
    let value = serde_json::to_value(upgraded).map_err(|error| {
        AppError::InvalidProjectFormat(format!("Failed to migrate project: {error}"))
    })?;
    check_execution()?;
    Ok(value)
}

pub(super) fn upgrade(mut saved: SavedProjectV3) -> AppResult<SavedProjectV4> {
    check_execution()?;
    if saved.version != 3 {
        return Err(AppError::InvalidProjectFormat(format!(
            "Expected project version 3, got {}",
            saved.version
        )));
    }
    let mut words = WordTable::default();
    let mut refs = HashMap::new();
    for (index, entry) in saved.vocabulary.original.into_iter().enumerate() {
        check_execution()?;
        let id = words.insert(entry.word, entry.comment, None)?;
        words.set_gloss(id, entry.meaning);
        refs.insert(index as i64, id);
    }
    // Expand explicit prefixes first, irrespective of file order. A v3 chain
    // with an implicit intermediate gets a real parent, even without a token.
    let mut entries: Vec<_> = saved.vocabulary.formatted.into_iter().enumerate().collect();
    entries.sort_by_key(|(_, entry)| entry.word.len());
    let mut prefixes = HashMap::new();
    for (entry_idx, entry) in entries {
        check_execution()?;
        let Some((&vocab_idx, rule_indices)) = entry.word.split_first() else {
            return Err(AppError::InvalidProjectFormat(format!(
                "Formatted word {entry_idx} has an empty index chain"
            )));
        };
        if rule_indices.is_empty() {
            return Err(AppError::InvalidProjectFormat(format!(
                "Formatted word {entry_idx} has no formation rule"
            )));
        }
        let mut parent_id = i64::try_from(vocab_idx)
            .ok()
            .and_then(|index| refs.get(&index).copied())
            .ok_or_else(|| {
                AppError::InvalidProjectFormat(format!(
                    "Formatted word {entry_idx} references missing vocabulary index {vocab_idx}"
                ))
            })?;
        for (step, &rule_idx) in rule_indices.iter().enumerate() {
            check_execution()?;
            let key = (parent_id, rule_idx);
            let last = step + 1 == rule_indices.len();
            // Only intermediate steps reuse a prefix. Each explicit final
            // entry owns an ID and a comment even when its path is identical.
            if !last && let Some(id) = prefixes.get(&key) {
                parent_id = *id;
                continue;
            }
            let rule = saved.formation.get(rule_idx).ok_or_else(|| {
                AppError::InvalidProjectFormat(format!(
                    "Formatted word {entry_idx} references missing formation rule {rule_idx}"
                ))
            })?;
            let parent = words
                .get(parent_id)
                .ok_or_else(|| AppError::InvalidProjectFormat("Invalid word reference".into()))?;
            let spelling = rule.apply(&parent.spelling).map_err(|error| match error {
                AppError::ScriptExecutionError(message) => AppError::ScriptExecutionError(format!(
                    "Formatted word {entry_idx}, formation rule {rule_idx}: {message}"
                )),
                other => other,
            })?;
            let comment = if last {
                entry.comment.clone()
            } else {
                String::new()
            };
            let id = words.insert(
                spelling,
                comment,
                Some(Formation {
                    parent_id,
                    rule_id: rule_idx + 1,
                }),
            )?;
            prefixes.entry(key).or_insert(id);
            parent_id = id;
        }
        refs.insert(-(entry_idx as i64 + 1), parent_id);
    }

    for (sentence_idx, sentence) in saved.sentences.iter_mut().enumerate() {
        check_execution()?;
        for (token_idx, reference) in sentence.words.iter_mut().enumerate() {
            remap(reference, &refs, || {
                format!("Sentence {sentence_idx}, token {token_idx}")
            })?;
        }
    }
    let dictionary = upgrade_dictionary(saved.dictionary, &refs, &mut words)?;
    check_execution()?;
    Ok(SavedProjectV4 {
        version: 4,
        project_name: saved.project_name,
        tokenizer: saved.tokenizer,
        formation: saved.formation,
        last_word_id: words.last_id(),
        words: words.iter().cloned().collect(),
        legacy_glosses: Default::default(),
        sentences: saved.sentences,
        dictionary,
    })
}

/// Only legacy references need splitting. A shared keyword in v4 can be an explicit merge.
fn upgrade_dictionary(
    entries: Vec<SavedDictionaryEntry>,
    refs: &HashMap<i64, WordId>,
    words: &mut WordTable,
) -> AppResult<Vec<SavedDictionaryEntry>> {
    // The same reference can recur in nonadjacent entries. Preserve first-seen
    // group order while keeping distinct references with identical spellings apart.
    let mut group_indices = HashMap::new();
    let mut groups = Vec::new();
    let mut number = 1;
    for (index, mut entry) in entries.into_iter().enumerate() {
        remap(&mut entry.keyword, refs, || {
            format!("Dictionary item [D{number}], keyword")
        })?;
        if entry.items.is_empty() {
            return Err(AppError::InvalidProjectFormat(format!(
                "Dictionary entry {index} has no items"
            )));
        }
        let group = *group_indices.entry(entry.keyword).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        let definitions = &mut groups[group];
        for mut item in entry.items {
            check_execution()?;
            for (index, reference) in item.words.iter_mut().enumerate() {
                remap(reference, refs, || {
                    format!("Dictionary item [D{number}], token {}", index + 1)
                })?;
            }
            let keyword = if definitions.is_empty() {
                entry.keyword
            } else {
                words.copy_word(entry.keyword)?
            };
            definitions.push(SavedDictionaryEntry {
                keyword,
                items: vec![item],
            });
            number += 1;
        }
    }
    Ok(groups.into_iter().flatten().collect())
}

fn remap(
    reference: &mut i64,
    refs: &HashMap<i64, WordId>,
    location: impl FnOnce() -> String,
) -> AppResult<()> {
    check_execution()?;
    *reference = *refs.get(reference).ok_or_else(|| {
        AppError::InvalidProjectFormat(format!(
            "{}: invalid word reference {reference}",
            location()
        ))
    })?;
    Ok(())
}
