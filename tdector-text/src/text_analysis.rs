use tdector_core::libs::{Project, Segment, Token};
use tdector_eval::{AppError, AppResult, TokenizationRule};

/// Text processing utility for tokenizing and analyzing text content.
pub struct TextProcessor;

impl TextProcessor {
    /// Split sentence input into segments, skipping blank lines and empty token lists.
    pub fn segment_text_with_rule(
        text: &str,
        tokenization_rule: Option<&TokenizationRule>,
    ) -> AppResult<Vec<Segment>> {
        let rule = tokenization_rule.ok_or_else(|| {
            AppError::InvalidProjectFormat("No tokenization rule provided".to_string())
        })?;
        rule.validate()?;

        text.lines()
            .enumerate()
            .filter_map(|(index, line)| {
                Self::segment_input_line(line, rule, "Sentence", index + 1).transpose()
            })
            .collect()
    }

    /// Add the physical input line to script errors while preserving the Rhai diagnostic.
    pub fn segment_input_line(
        line: &str,
        rule: &TokenizationRule,
        source: &str,
        line_number: usize,
    ) -> AppResult<Option<Segment>> {
        Self::segment_line_with_rule(line, rule).map_err(|error| match error {
            AppError::ScriptExecutionError(message) => {
                AppError::ScriptExecutionError(format!("{source} line {line_number}: {message}"))
            }
            other => other,
        })
    }

    /// Tokenize a single line, omitting blank lines and empty token lists.
    pub fn segment_line_with_rule(
        line: &str,
        rule: &TokenizationRule,
    ) -> AppResult<Option<Segment>> {
        if line.trim().is_empty() {
            return Ok(None);
        }
        let parts = rule.tokenize(line)?;
        let tokens: Vec<_> = parts
            .tokens
            .into_iter()
            .map(|original| Token {
                original,
                ..Token::default()
            })
            .collect();
        Ok((!tokens.is_empty()).then_some(Segment {
            tokens,
            leading_separator: parts.leading_separator,
            separators: parts.separators,
            ..Segment::default()
        }))
    }

    /// Calculate what percentage of a segment has been translated. Returns 1.0 if translation is present and non-empty, 0.0 otherwise.
    pub fn calculate_translation_ratio(segment: &Segment) -> f32 {
        if segment.tokens.is_empty() {
            return 0.0;
        }
        if !segment.translation.is_empty() {
            1.0
        } else {
            0.0
        }
    }

    /// Count how many tokens in a segment have vocabulary definitions. A token is considered translated if its original form exists in the project vocabulary and has a non-empty definition.
    pub fn count_segment_translated_tokens(segment: &Segment, project: &Project) -> usize {
        segment
            .tokens
            .iter()
            .filter(|token| {
                project
                    .vocabulary
                    .get(&token.original)
                    .map(|def| !def.trim().is_empty())
                    .unwrap_or(false)
            })
            .count()
    }
}
