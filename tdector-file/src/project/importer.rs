use std::collections::HashMap;

use serde_json::Value;
use tdector_core::consts::domain::PROJECT_VERSION;
use tdector_eval::{AppError, AppResult, check_execution};

use super::models::{Project, SavedProjectV3, Segment, Token};
use super::update_v1::migrate_v1_to_v2;
use super::update_v2::migrate_v2_to_v3;

/// Migrate a JSON value from any supported version to the current project format.
pub fn migrate_to_latest(mut value: Value) -> AppResult<SavedProjectV3> {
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
    let saved = serde_json::from_value(value).map_err(|error| {
        AppError::InvalidProjectFormat(format!("Failed to parse project: {error}"))
    })?;
    check_execution()?;
    Ok(saved)
}

/// Load a project, reporting invalid references and rule failures before returning any state.
pub fn load_project_from_json(value: Value) -> AppResult<Project> {
    try_convert_from_saved_project_v3(migrate_to_latest(value)?)
}

/// For callers that only need success or failure. Use [`try_convert_from_saved_project_v3`] for diagnostics.
pub fn convert_from_saved_project_v3(saved: SavedProjectV3) -> Option<Project> {
    try_convert_from_saved_project_v3(saved).ok()
}

/// Validate and reconstruct a saved project without silently discarding invalid data.
pub fn try_convert_from_saved_project_v3(mut saved: SavedProjectV3) -> AppResult<Project> {
    check_execution()?;
    if saved.version != PROJECT_VERSION {
        return Err(AppError::InvalidProjectFormat(format!(
            "Expected project version {PROJECT_VERSION}, got {}",
            saved.version
        )));
    }
    for rule in &mut saved.formation {
        check_execution()?;
        rule.cached_ast = tdector_eval::default_cached_ast();
    }

    // Resolve each derived entry once, including entries not used by a sentence.
    let mut formatted_tokens = Vec::with_capacity(saved.vocabulary.formatted.len());
    let mut formatted_word_comments = HashMap::new();
    for (entry_idx, entry) in saved.vocabulary.formatted.iter().enumerate() {
        check_execution()?;
        let Some((vocab_idx, rule_indices)) = entry.word.split_first() else {
            return Err(AppError::InvalidProjectFormat(format!(
                "Formatted word {entry_idx} has an empty index chain"
            )));
        };
        if rule_indices.is_empty() {
            return Err(AppError::InvalidProjectFormat(format!(
                "Formatted word {entry_idx} has no formation rule"
            )));
        }
        let base_word = saved.vocabulary.original.get(*vocab_idx).ok_or_else(|| {
            AppError::InvalidProjectFormat(format!(
                "Formatted word {entry_idx} references missing vocabulary index {vocab_idx}"
            ))
        })?;
        let mut original = base_word.word.clone();
        for rule_idx in rule_indices {
            check_execution()?;
            let rule = saved.formation.get(*rule_idx).ok_or_else(|| {
                AppError::InvalidProjectFormat(format!(
                    "Formatted word {entry_idx} references missing formation rule {rule_idx}"
                ))
            })?;
            original = rule.apply(&original).map_err(|error| match error {
                AppError::ScriptExecutionError(message) => AppError::ScriptExecutionError(format!(
                    "Formatted word {entry_idx}, formation rule {rule_idx}: {message}"
                )),
                other => other,
            })?;
        }
        let token = Token {
            original,
            base_word: Some(base_word.word.clone()),
            formation_rule_indices: rule_indices.to_vec(),
        };
        if !entry.comment.is_empty() {
            formatted_word_comments.insert(token.original.clone(), entry.comment.clone());
        }
        formatted_tokens.push(token);
    }

    let dictionary_start = (!saved.dictionary.is_empty()).then_some(saved.sentences.len());
    for (index, entry) in saved.dictionary.into_iter().enumerate() {
        check_execution()?;
        if entry.items.is_empty() {
            return Err(AppError::InvalidProjectFormat(format!(
                "Dictionary entry {index} has no items"
            )));
        }
        for mut item in entry.items {
            check_execution()?;
            item.words.insert(0, entry.keyword);
            saved.sentences.push(item);
        }
    }
    let mut project = Project {
        project_name: saved.project_name,
        tokenizer: saved.tokenizer,
        vocabulary: HashMap::with_capacity(saved.vocabulary.original.len()),
        vocabulary_comments: HashMap::with_capacity(saved.vocabulary.original.len()),
        formatted_word_comments,
        segments: Vec::with_capacity(saved.sentences.len()),
        dictionary_start,
        formation_rules: saved.formation,
        ..Project::default()
    };
    // A comment belongs to the spelling, even when only one of several
    // chains carries it in the input. Rows below claim their exact chains.
    for token in &formatted_tokens {
        check_execution()?;
        if project
            .formatted_word_comments
            .contains_key(&token.original)
        {
            project
                .retained_formatted_words
                .entry(token.original.clone())
                .or_default()
                .insert(token.clone());
        }
    }
    for (sentence_idx, sentence) in saved.sentences.into_iter().enumerate() {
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
            let token = if word_ref >= 0 {
                let vocab_idx = usize::try_from(word_ref).map_err(|_| invalid_reference())?;
                let base_word = saved
                    .vocabulary
                    .original
                    .get(vocab_idx)
                    .ok_or_else(invalid_reference)?;
                Token {
                    original: base_word.word.clone(),
                    base_word: Some(base_word.word.clone()),
                    formation_rule_indices: Vec::new(),
                }
            } else {
                // Add before negating so i64::MIN cannot overflow.
                let formatted_idx =
                    usize::try_from(-(word_ref + 1)).map_err(|_| invalid_reference())?;
                let token = formatted_tokens
                    .get(formatted_idx)
                    .ok_or_else(invalid_reference)?;
                project.mark_formation_active(token);
                token.clone()
            };
            tokens.push(token);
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

    for entry in saved.vocabulary.original {
        check_execution()?;
        project.vocabulary.insert(entry.word.clone(), entry.meaning);
        project
            .vocabulary_comments
            .insert(entry.word, entry.comment);
    }

    check_execution()?;
    project.group_dictionary_items();
    Ok(project)
}
