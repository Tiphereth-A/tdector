use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::num::NonZeroUsize;
use std::str::FromStr;

pub use tdector_eval::FormationRule;

/// Represents a single token (word or character) within a segment. Tokens track their original form and can reference word formation rules for derived words.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Token {
    /// The actual text representation of the token as it appears in the source
    pub original: String,

    /// If this token is a derived form, `base_word` stores the root word. Skipped during serialization since it can be reconstructed from formation rules.
    #[serde(skip)]
    pub base_word: Option<String>,

    /// Indices into the Project's `formation_rules` that were applied to `base_word` to create original. Empty if this is an original vocabulary token (not derived).
    #[serde(skip)]
    pub formation_rule_indices: Vec<usize>,
}

/// Represents a logical unit of text containing tokens and its translation. Typically corresponds to a sentence or line from the original source.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Segment {
    /// Collection of tokens (words or characters) that make up this segment
    pub tokens: Vec<Token>,

    /// The target language translation or interpretation of this segment
    pub translation: String,

    /// User-provided notes or annotations for this entire segment
    #[serde(skip)]
    pub comment: String,
}

/// Root container for a translation/decryption project. Manages all segments, vocabulary, word formation rules, and metadata.
#[derive(Debug, Clone, Default)]
pub struct Project {
    /// User-assigned name for this project
    pub project_name: String,

    /// Exact Rhai source used to import the rows, if recorded by the importing app.
    pub tokenizer: Option<String>,

    /// Map of word -> definition for the project vocabulary. Deduplicates words across all segments to minimize file size.
    pub vocabulary: HashMap<String, String>,

    /// Comments/notes for vocabulary words, separate from definitions
    pub vocabulary_comments: HashMap<String, String>,

    /// Comments for derived/formatted words created by applying formation rules
    pub formatted_word_comments: HashMap<String, String>,

    /// All text segments in the project
    pub segments: Vec<Segment>,

    /// Dictionary rows follow sentences, with the editable headword at token zero.
    pub dictionary_start: Option<usize>,

    /// Word formation rules (Rhai scripts) for generating derived forms from base words
    pub formation_rules: Vec<FormationRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentId {
    Sentence(NonZeroUsize),
    Dictionary(NonZeroUsize),
}

impl FromStr for SegmentId {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        const INVALID: &str = "Use a positive sentence number (1) or dictionary item ID (D1)";
        let dictionary = value.strip_prefix('D');
        let digits = dictionary.unwrap_or(value);
        if !digits.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(INVALID);
        }
        let number = digits.parse().map_err(|_| INVALID)?;
        Ok(if dictionary.is_some() {
            Self::Dictionary(number)
        } else {
            Self::Sentence(number)
        })
    }
}

impl fmt::Display for SegmentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sentence(number) => write!(formatter, "{number}"),
            Self::Dictionary(number) => write!(formatter, "D{number}"),
        }
    }
}

impl Project {
    pub fn sentence_count(&self) -> usize {
        self.dictionary_start.unwrap_or(self.segments.len())
    }

    pub fn dictionary_item_count(&self) -> usize {
        self.segments.len().saturating_sub(self.sentence_count())
    }

    pub fn dictionary_index(&self, segment_index: usize) -> Option<usize> {
        segment_index.checked_sub(self.dictionary_start?)
    }

    pub fn segment_id(&self, segment_index: usize) -> SegmentId {
        match self.dictionary_index(segment_index) {
            Some(index) => SegmentId::Dictionary(NonZeroUsize::MIN.saturating_add(index)),
            None => SegmentId::Sentence(NonZeroUsize::MIN.saturating_add(segment_index)),
        }
    }

    pub fn segment_label(&self, segment_index: usize) -> String {
        format!("[{}]", self.segment_id(segment_index))
    }
}
