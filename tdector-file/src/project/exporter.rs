use std::collections::{BTreeMap, HashMap};

use tdector_core::consts::domain::PROJECT_VERSION;
use tdector_eval::{AppError, AppResult, check_execution};

use super::models::{
    FormattedWordEntry, Project, SavedDictionaryEntry, SavedProjectV3, SavedSentenceV2,
    SavedVocabularyV2, Token, VocabEntry,
};

/// Convert a runtime project to the current saved format. This handles
/// 1. Deduplicating vocabulary across all segments
/// 2. Mapping token references to vocabulary indices
/// 3. Preserving word formation rules and their application chains
/// 4. Handling both base words and derived words with their rule histories
pub fn convert_to_saved_project(project: &Project) -> AppResult<SavedProjectV3> {
    check_execution()?;
    // Collect all unique vocabulary words from the project (for deduplication)
    let mut all_words: std::collections::BTreeSet<&String> = project.vocabulary.keys().collect();

    // Text replacement can remove the last occurrence of an unglossed word.
    for (word, comment) in &project.vocabulary_comments {
        check_execution()?;
        if !comment.is_empty() {
            all_words.insert(word);
        }
    }

    // Imported plain tokens may not have a vocabulary entry yet.
    for segment in &project.segments {
        check_execution()?;
        for token in &segment.tokens {
            check_execution()?;
            if token.formation_rule_indices.is_empty() {
                all_words.insert(&token.original);
            }
        }
    }

    // Build a mapping of word strings to vocabulary indices
    let mut word_to_idx: HashMap<&str, usize> = HashMap::with_capacity(all_words.len());
    let mut vocabulary: Vec<VocabEntry> = Vec::with_capacity(all_words.len());

    for word in all_words {
        check_execution()?;
        let idx = vocabulary.len();
        word_to_idx.insert(word.as_str(), idx);

        let meaning = project.vocabulary.get(word).cloned().unwrap_or_default();
        let comment = project
            .vocabulary_comments
            .get(word)
            .cloned()
            .unwrap_or_default();
        vocabulary.push(VocabEntry {
            word: word.clone(),
            meaning,
            comment,
        });
    }

    // Clone formation rules for sorting
    let mut sorted_formation_rules = project.formation_rules.clone();

    // Build a mapping of old rule indices to new indices after sorting for deterministic output
    let mut old_to_new_idx: HashMap<usize, usize> = HashMap::new();
    let mut indexed_rules: Vec<(usize, _)> = project.formation_rules.iter().enumerate().collect();
    indexed_rules.sort_by(|(_, a), (_, b)| match a.rule_type.cmp(&b.rule_type) {
        std::cmp::Ordering::Equal => a.description.cmp(&b.description),
        other => other,
    });

    for (new_idx, (old_idx, _)) in indexed_rules.iter().enumerate() {
        check_execution()?;
        old_to_new_idx.insert(*old_idx, new_idx);
    }

    sorted_formation_rules.sort_by(|a, b| match a.rule_type.cmp(&b.rule_type) {
        std::cmp::Ordering::Equal => a.description.cmp(&b.description),
        other => other,
    });

    let vocabulary_index = |token: &Token| {
        let word = token.base_word.as_deref().unwrap_or(&token.original);
        word_to_idx.get(word).copied().ok_or_else(|| {
            AppError::InvalidProjectFormat(format!(
                "Token '{word}' missing from vocabulary index during save"
            ))
        })
    };
    let formation_indices = |token: &Token| -> AppResult<Vec<usize>> {
        let mut indices = Vec::with_capacity(1 + token.formation_rule_indices.len());
        indices.push(vocabulary_index(token)?);
        for rule in &token.formation_rule_indices {
            check_execution()?;
            indices.push(*old_to_new_idx.get(rule).ok_or_else(|| {
                AppError::InvalidProjectFormat(format!(
                    "Formation rule index {rule} not found in mapping during save"
                ))
            })?);
        }
        Ok(indices)
    };

    // Include commented derivations retained across text replacement. They
    // use the same sorted vocabulary and rule indices as active derivations.
    let mut formatted = BTreeMap::new();
    for token in project.vocabulary_tokens() {
        check_execution()?;
        if !token.formation_rule_indices.is_empty() {
            formatted
                .entry(formation_indices(token)?)
                .or_insert_with(|| {
                    project
                        .formatted_word_comments
                        .get(&token.original)
                        .cloned()
                        .unwrap_or_default()
                });
        }
    }
    let formatted_word_entries: Vec<_> = formatted
        .into_iter()
        .map(|(word, comment)| FormattedWordEntry { word, comment })
        .collect();
    let mut formatted_word_map = HashMap::with_capacity(formatted_word_entries.len());
    for (index, entry) in formatted_word_entries.iter().enumerate() {
        check_execution()?;
        formatted_word_map.insert(entry.word.as_slice(), index);
    }

    // Convert segments to the serializable format, resolving token references
    let mut sentences: Vec<SavedSentenceV2> = project
        .segments
        .iter()
        .map(|segment| {
            check_execution()?;
            let words: Vec<i64> = segment
                .tokens
                .iter()
                .map(|token| {
                    check_execution()?;
                    if token.formation_rule_indices.is_empty() {
                        return Ok(vocabulary_index(token)? as i64);
                    }
                    let indices = formation_indices(token)?;
                    let index = formatted_word_map.get(indices.as_slice()).ok_or_else(|| {
                        AppError::InvalidProjectFormat(format!(
                            "Formatted word with indices {indices:?} not found during save"
                        ))
                    })?;
                    // Negative encoding for formatted words: -(index + 1)
                    Ok(-((*index as i64) + 1))
                })
                .collect::<AppResult<Vec<i64>>>()?;
            Ok(SavedSentenceV2 {
                words,
                leading_separator: segment.leading_separator.clone(),
                separators: segment.separators.clone(),
                meaning: segment.translation.clone(),
                comment: segment.comment.clone(),
            })
        })
        .collect::<AppResult<Vec<SavedSentenceV2>>>()?;

    let mut dictionary = Vec::new();
    if let Some(start) = project.dictionary_start {
        if start > sentences.len() {
            return Err(AppError::InvalidProjectFormat(
                "Invalid dictionary boundary".into(),
            ));
        }
        let mut groups = HashMap::new();
        for (offset, mut item) in sentences.drain(start..).enumerate() {
            check_execution()?;
            if project.segments[start + offset]
                .dictionary_keyword()
                .is_none()
            {
                return Err(AppError::InvalidProjectFormat(format!(
                    "Dictionary item [D{}], keyword must not be blank",
                    offset + 1
                )));
            }
            let keyword = item.words.remove(0);
            let index = *groups.entry(keyword).or_insert_with(|| {
                dictionary.push(SavedDictionaryEntry {
                    keyword,
                    items: Vec::new(),
                });
                dictionary.len() - 1
            });
            dictionary[index].items.push(item);
        }
    }

    check_execution()?;
    Ok(SavedProjectV3 {
        version: PROJECT_VERSION,
        project_name: project.project_name.clone(),
        tokenizer: project.tokenizer.clone(),
        formation: sorted_formation_rules,
        vocabulary: SavedVocabularyV2 {
            original: vocabulary,
            formatted: formatted_word_entries,
        },
        sentences,
        dictionary,
    })
}
