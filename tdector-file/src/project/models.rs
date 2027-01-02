use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use tdector_core::project::{Project, Segment, Token};
pub use tdector_eval::FormationRule;

/// Serialization format for a single vocabulary entry. Used when saving projects to JSON in the compressed `SavedVocabularyV2` format.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VocabEntry {
    /// The vocabulary word
    pub word: String,

    /// The definition or meaning of the word
    pub meaning: String,

    /// Optional comment/note about this vocabulary entry
    #[serde(default)]
    pub comment: String,
}

/// Serialization format for a word created by applying formation rules. Represents a derived form as an index chain: [`base_word_idx`, `rule_idx_1`, `rule_idx_2`, ...]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FormattedWordEntry {
    /// First element is base word vocabulary index; subsequent elements are formation rule indices. This chain allows reconstructing the derived word by applying rules sequentially.
    pub word: Vec<usize>,

    /// Optional comment/note about this derived word
    #[serde(default)]
    pub comment: String,
}

/// Indexed vocabulary shared by project versions 2 and 3.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedVocabularyV2 {
    /// Collection of base vocabulary words
    pub original: Vec<VocabEntry>,

    /// Collection of derived words created by applying formation rules
    #[serde(default)]
    pub formatted: Vec<FormattedWordEntry>,
}

/// Sentence or dictionary item shared by project versions 2 through 4.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSentenceV2 {
    /// Versions 2 and 3 use zero-based original indices and negative
    /// formatted indices. Version 4 uses persistent positive word IDs.
    pub words: Vec<i64>,

    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub leading_separator: String,

    /// Exact separator text after each zero-based word index. Dictionary keywords are at zero.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub separators: BTreeMap<usize, String>,

    /// The target language translation for this segment
    pub meaning: String,

    /// User annotation/notes for this segment
    #[serde(default)]
    pub comment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedDictionaryEntry {
    pub keyword: i64,
    pub items: Vec<SavedSentenceV2>,
}

/// Version 4 stores the gloss and comment on each persistent word ID.
/// The high-water mark prevents a merged ID from being reused after a reload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedProjectV4 {
    pub version: u64,
    #[serde(default)]
    pub project_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokenizer: Option<String>,
    #[serde(default)]
    pub formation: Vec<FormationRule>,
    #[serde(default)]
    pub last_word_id: i64,
    pub words: Vec<tdector_core::project::Word>,
    /// Read compatibility for development snapshots with spelling-wide glosses.
    #[serde(
        default,
        rename = "glosses",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub(crate) legacy_glosses: BTreeMap<String, String>,
    pub sentences: Vec<SavedSentenceV2>,
    #[serde(default)]
    pub dictionary: Vec<SavedDictionaryEntry>,
}

/// Version 3 marks projects that can contain dictionary items and tokenizer source.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedProjectV3 {
    /// Version number for format compatibility checking and migration
    pub version: u64,

    /// Project name/title
    #[serde(default)]
    pub project_name: String,

    /// Tokenizer source is metadata. Loading uses the saved word references.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokenizer: Option<String>,

    /// All word formation rules in the project
    #[serde(default)]
    pub formation: Vec<FormationRule>,

    /// Vocabulary (original and derived/formatted words)
    pub vocabulary: SavedVocabularyV2,

    /// Ordinary sentences, in display order.
    pub sentences: Vec<SavedSentenceV2>,

    /// Definitions grouped by vocabulary reference, in display order.
    pub dictionary: Vec<SavedDictionaryEntry>,
}
