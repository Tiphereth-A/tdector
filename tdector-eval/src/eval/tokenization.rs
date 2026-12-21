use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use super::engine::{check_execution, compile_error, execution_error, with_engine};
use super::formation::default_cached_ast;
use crate::{AppError, AppResult};

/// Separators supply the full text following a zero-based word index, including
/// any spaces. A dictionary keyword is word zero.
#[derive(Debug, Clone, Default)]
pub struct TokenizedLine {
    pub tokens: Vec<String>,
    pub leading_separator: String,
    pub separators: BTreeMap<usize, String>,
}

impl TokenizedLine {
    fn from_pairs(items: rhai::Array) -> AppResult<Self> {
        let mut line = Self::default();
        for (index, item) in items.into_iter().enumerate() {
            check_execution()?;
            let invalid = || {
                AppError::ScriptExecutionError(format!(
                    "Invalid tokenizer item at index {index}. Expected [0, word] or [1, separator] with string content"
                ))
            };
            let pair = item.try_cast::<rhai::Array>().ok_or_else(invalid)?;
            let [category, content]: [_; 2] = pair.try_into().map_err(|_| invalid())?;
            let content = content.into_string().map_err(|_| invalid())?;
            match category.as_int() {
                Ok(0) => line.tokens.push(content),
                Ok(1) if line.tokens.is_empty() => line.leading_separator.push_str(&content),
                Ok(1) => line
                    .separators
                    .entry(line.tokens.len() - 1)
                    .or_default()
                    .push_str(&content),
                _ => return Err(invalid()),
            }
        }
        Ok(line)
    }
}

/// A Rhai tokenizer returns an array of `[category, content]` pairs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenizationRule {
    /// Human-readable description of what this tokenization strategy does
    pub description: String,

    /// Rhai source defining `tokenize(line)`. Category 0 is a word and 1 is a separator.
    pub command: String,

    /// Compiled once on validation or first use, then reused for every line.
    #[serde(skip, default = "default_cached_ast")]
    pub cached_ast: Rc<OnceCell<rhai::AST>>,
}

impl TokenizationRule {
    /// Compile and check the tokenizer without running it on a sample line.
    pub fn validate(&self) -> AppResult<()> {
        check_execution()?;
        if self.cached_ast.get().is_none() {
            let ast = with_engine(|engine| engine.compile(&self.command)).map_err(compile_error)?;
            check_execution()?;
            if !ast
                .iter_functions()
                .any(|function| function.name == "tokenize" && function.params.len() == 1)
            {
                return Err(AppError::ScriptExecutionError(
                    "A tokenizer must define tokenize(line)".into(),
                ));
            }
            let _ = self.cached_ast.set(ast);
        }
        Ok(())
    }

    /// Tokenize a line using the compiled script, caching it on first use.
    pub fn tokenize(&self, line: &str) -> AppResult<TokenizedLine> {
        self.validate()?;
        let ast = self.cached_ast.get().ok_or_else(|| {
            AppError::ScriptExecutionError("Failed to cache Rhai AST".to_string())
        })?;
        with_engine(|engine| {
            let result: rhai::Array = engine
                .call_fn(
                    &mut rhai::Scope::new(),
                    ast,
                    "tokenize",
                    (line.to_string(),),
                )
                .map_err(|e| execution_error("Tokenize function error", &e))?;

            let tokens = TokenizedLine::from_pairs(result)?;

            check_execution()?;
            Ok(tokens)
        })
    }

    pub fn default_whitespace() -> Self {
        Self {
            description: "Split by whitespace".to_string(),
            command: r#"
fn tokenize(line) {
    line.split().map(|word| [0, word])
}
"#
            .to_string(),
            cached_ast: default_cached_ast(),
        }
    }

    pub fn default_character() -> Self {
        Self {
            description: "Split by character".to_string(),
            command: r#"
fn tokenize(line) {
    let tokens = [];
    for ch in line {
        tokens.push([0, ch.to_string()]);
    }
    tokens
}
"#
            .to_string(),
            cached_ast: default_cached_ast(),
        }
    }
}
