use serde_json::Value;
use tdector_core::consts::domain::PROJECT_VERSION;
use tdector_core::project::WordTable;
use tdector_eval::{AppError, AppResult, FormationRule, check_execution, default_cached_ast};

use super::models::{
    Project, SavedDictionaryEntry, SavedProjectV3, SavedProjectV4, SavedSentenceV2, Segment, Token,
};
use super::update_v1::migrate_v1_to_v2;
use super::update_v2::migrate_v2_to_v3;
use super::update_v3::migrate_v3_to_v4;

/// Migrate a JSON value from any supported version to the current project format.
pub fn migrate_to_latest(mut value: Value) -> AppResult<SavedProjectV4> {
    check_execution()?;
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(0);
    if !(1..=PROJECT_VERSION).contains(&version) {
        return Err(AppError::InvalidProjectFormat(format!(
            "Unsupported project version: {version}"
        )));
    }
    if version == 1 {
        value = migrate_v1_to_v2(value)?;
    }
    if version <= 2 {
        value = migrate_v2_to_v3(value)?;
    }
    if version <= 3 {
        value = migrate_v3_to_v4(value)?;
    }
    let mut saved: SavedProjectV4 = serde_json::from_value(value).map_err(|error| {
        AppError::InvalidProjectFormat(format!("Failed to parse project: {error}"))
    })?;
    resolve_legacy_glosses(&mut saved)?;
    check_execution()?;
    Ok(saved)
}

/// Only legacy projects need formation scripts to reconstruct their words.
pub fn load_project_from_json(value: Value) -> AppResult<Project> {
    import_v4(migrate_to_latest(value)?)
}

// Callers can edit a decoded rule's public script or clone a rule with a shared
// cache. Only JSON deserialization guarantees a fresh cache for each script.
fn reset_rule_caches(rules: &mut [FormationRule]) -> AppResult<()> {
    for rule in rules {
        check_execution()?;
        rule.cached_ast = default_cached_ast();
    }
    Ok(())
}

/// Compatibility entry point for callers with an already decoded v3 project.
pub fn convert_from_saved_project_v3(saved: SavedProjectV3) -> Option<Project> {
    try_convert_from_saved_project_v3(saved).ok()
}

pub fn try_convert_from_saved_project_v3(mut saved: SavedProjectV3) -> AppResult<Project> {
    reset_rule_caches(&mut saved.formation)?;
    import_v4(super::update_v3::upgrade(saved)?)
}

/// For callers that only need success or failure. Use [`try_convert_from_saved_project_v4`] for diagnostics.
pub fn convert_from_saved_project_v4(saved: SavedProjectV4) -> Option<Project> {
    try_convert_from_saved_project_v4(saved).ok()
}

pub fn try_convert_from_saved_project_v4(mut saved: SavedProjectV4) -> AppResult<Project> {
    reset_rule_caches(&mut saved.formation)?;
    resolve_legacy_glosses(&mut saved)?;
    import_v4(saved)
}

/// Early v4 snapshots stored one gloss per spelling. Preserve it independently
/// on every matching ID, including a derived word that might later be detached.
fn resolve_legacy_glosses(saved: &mut SavedProjectV4) -> AppResult<()> {
    if saved.legacy_glosses.is_empty() {
        return Ok(());
    }
    let mut unbound = std::mem::take(&mut saved.legacy_glosses);
    let mut last_id = saved.last_word_id.max(0);
    for word in &mut saved.words {
        check_execution()?;
        last_id = last_id.max(word.id);
        if word.gloss.is_empty()
            && let Some(gloss) = unbound.get(&word.spelling)
        {
            word.gloss.clone_from(gloss);
        }
    }
    for word in &saved.words {
        unbound.remove(&word.spelling);
    }
    // Keep vocabulary entries with no word or occurrence as unused roots.
    // An invalid reference must never become valid by allocating such a root.
    if !unbound.is_empty() {
        let references = saved
            .words
            .iter()
            .filter_map(|w| w.formation.map(|edge| edge.parent_id))
            .chain(saved.sentences.iter().flat_map(|s| s.words.iter().copied()))
            .chain(saved.dictionary.iter().flat_map(|d| {
                std::iter::once(d.keyword)
                    .chain(d.items.iter().flat_map(|s| s.words.iter().copied()))
            }));
        for id in references {
            check_execution()?;
            if id > last_id {
                return Err(AppError::InvalidProjectFormat(format!(
                    "Invalid word reference {id}"
                )));
            }
        }
    }
    for (spelling, gloss) in unbound {
        check_execution()?;
        last_id = last_id
            .checked_add(1)
            .ok_or_else(|| AppError::InvalidProjectFormat("Word IDs exhausted".into()))?;
        saved.words.push(tdector_core::project::Word {
            id: last_id,
            spelling,
            gloss,
            comment: String::new(),
            formation: None,
        });
        saved.last_word_id = last_id;
    }
    Ok(())
}

fn import_v4(saved: SavedProjectV4) -> AppResult<Project> {
    check_execution()?;
    if saved.version != PROJECT_VERSION {
        return Err(AppError::InvalidProjectFormat(format!(
            "Expected project version {PROJECT_VERSION}, got {}",
            saved.version
        )));
    }
    let project = Project {
        project_name: saved.project_name,
        tokenizer: saved.tokenizer,
        words: WordTable::from_records(saved.words, saved.last_word_id, &saved.formation)?,
        formation_rules: saved.formation,
        ..Project::default()
    };
    load_rows(project, saved.sentences, saved.dictionary)
}

fn load_rows(
    mut project: Project,
    mut sentences: Vec<SavedSentenceV2>,
    dictionary: Vec<SavedDictionaryEntry>,
) -> AppResult<Project> {
    let dictionary_start = (!dictionary.is_empty()).then_some(sentences.len());
    for (index, entry) in dictionary.into_iter().enumerate() {
        check_execution()?;
        if entry.items.is_empty() {
            return Err(AppError::InvalidProjectFormat(format!(
                "Dictionary entry {index} has no items"
            )));
        }
        for mut item in entry.items {
            check_execution()?;
            item.words.insert(0, entry.keyword);
            sentences.push(item);
        }
    }
    project.dictionary_start = dictionary_start;
    project.segments.reserve(sentences.len());
    for (sentence_idx, sentence) in sentences.into_iter().enumerate() {
        check_execution()?;
        let mut tokens = Vec::with_capacity(sentence.words.len());
        for (token_idx, word_ref) in sentence.words.into_iter().enumerate() {
            check_execution()?;
            let invalid_reference = || {
                let location = match dictionary_start {
                    Some(start) if sentence_idx >= start => {
                        let number = sentence_idx - start + 1;
                        if token_idx == 0 {
                            format!("Dictionary item [D{number}], keyword")
                        } else {
                            format!("Dictionary item [D{number}], token {token_idx}")
                        }
                    }
                    _ => format!("Sentence {sentence_idx}, token {token_idx}"),
                };
                AppError::InvalidProjectFormat(format!(
                    "{location}: invalid word reference {word_ref}"
                ))
            };
            let word = project.words.get(word_ref).ok_or_else(invalid_reference)?;
            tokens.push(Token {
                word_id: word.id,
                original: word.spelling.clone(),
            });
        }
        if let Some((&position, _)) = sentence.separators.last_key_value()
            && position >= tokens.len()
        {
            return Err(AppError::InvalidProjectFormat(format!(
                "Separator index {position} is out of range for a row with {} words",
                tokens.len()
            )));
        }
        let segment = Segment {
            tokens,
            leading_separator: sentence.leading_separator,
            separators: sentence.separators,
            translation: sentence.meaning,
            comment: sentence.comment,
        };
        if let Some(start) = dictionary_start
            && sentence_idx >= start
            && segment.dictionary_keyword().is_none()
        {
            let number = sentence_idx - start + 1;
            return Err(AppError::InvalidProjectFormat(format!(
                "Dictionary item [D{number}], keyword must not be blank"
            )));
        }
        project.segments.push(segment);
    }

    check_execution()?;
    project.group_dictionary_items();
    Ok(project)
}
