use super::models::{Project, SavedDictionaryEntry, SavedProjectV4, SavedSentenceV2};
use std::collections::HashMap;
use tdector_core::consts::domain::PROJECT_VERSION;
use tdector_eval::{AppError, AppResult, check_execution};

/// Do not reorder rules or coalesce equal word records. IDs survive every save.
pub fn convert_to_saved_project(project: &Project) -> AppResult<SavedProjectV4> {
    check_execution()?;
    let mut words = Vec::new();
    for word in project.words.iter() {
        check_execution()?;
        word.validate_rule_reference(&project.formation_rules)?;
        words.push(word.clone());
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
                    if project
                        .words
                        .get(token.word_id)
                        .is_none_or(|word| word.spelling != token.original)
                    {
                        return Err(AppError::InvalidProjectFormat(format!(
                            "Invalid word ID {} for '{}'",
                            token.word_id, token.original
                        )));
                    }
                    Ok(token.word_id)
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
    Ok(SavedProjectV4 {
        version: PROJECT_VERSION,
        project_name: project.project_name.clone(),
        tokenizer: project.tokenizer.clone(),
        formation: project.formation_rules.clone(),
        last_word_id: project.words.last_id(),
        words,
        legacy_glosses: Default::default(),
        sentences,
        dictionary,
    })
}
