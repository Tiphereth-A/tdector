use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::num::NonZeroUsize;
use std::str::FromStr;

pub use tdector_eval::FormationRule;

/// Represents a single token (word or character) within a segment. Tokens track their original form and can reference word formation rules for derived words.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

    /// Punctuation before the first word.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub leading_separator: String,

    /// Complete boundaries following zero-based word indices. An absent
    /// boundary defaults to one space between words, an empty one joins them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub separators: BTreeMap<usize, String>,

    /// The target language translation or interpretation of this segment
    pub translation: String,

    /// User-provided notes or annotations for this entire segment
    #[serde(skip)]
    pub comment: String,
}

impl Segment {
    /// Keep words connected by explicit separators in the same display group.
    /// Only the boundaries between groups receive the renderer's default gap.
    pub fn word_groups(&self) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
        let mut start = 0;
        (0..self.tokens.len()).filter_map(move |i| {
            if i + 1 < self.tokens.len() && self.separators.contains_key(&i) {
                return None;
            }
            let group = start..i + 1;
            start = group.end;
            Some(group)
        })
    }

    /// Return the prefix, lexical word and suffix for one display column.
    pub fn word_parts(&self, index: usize) -> (&str, &str, &str) {
        let prefix = if index == 0 {
            self.leading_separator.as_str()
        } else {
            ""
        };
        let suffix = self.separators.get(&index).map_or("", String::as_str);
        (prefix, &self.tokens[index].original, suffix)
    }

    pub fn display_text(&self) -> String {
        let mut text = self.leading_separator.clone();
        for (index, token) in self.tokens.iter().enumerate() {
            text.push_str(&token.original);
            if let Some(separator) = self.separators.get(&index) {
                text.push_str(separator);
            } else if index + 1 < self.tokens.len() {
                text.push(' ');
            }
        }
        text
    }

    /// Dictionary rows need a nonblank first token. The definition may be empty.
    pub fn dictionary_keyword(&self) -> Option<&str> {
        self.tokens
            .first()
            .map(|token| token.original.as_str())
            .filter(|word| !word.trim().is_empty())
    }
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

    /// Distinct unreferenced derivations for each commented spelling. The
    /// spelling is shared, but different roots or rule chains stay distinct.
    pub retained_formatted_words: BTreeMap<String, BTreeSet<Token>>,

    /// All text segments in the project
    pub segments: Vec<Segment>,

    /// Dictionary rows follow sentences, with the editable headword at token zero.
    pub dictionary_start: Option<usize>,

    /// Word formation rules (Rhai scripts) for generating derived forms from base words
    pub formation_rules: Vec<FormationRule>,
}

/// The same row ID is used in the editor and on every external interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentId {
    Sentence(NonZeroUsize),
    Dictionary(NonZeroUsize),
}

impl FromStr for SegmentId {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        const INVALID: &str = "Use a sentence ID such as S1 or a dictionary item ID such as D1";
        let (prefix, digits) = value.split_at_checked(1).ok_or(INVALID)?;
        if digits.starts_with('0') || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(INVALID);
        }
        let number = digits.parse().map_err(|_| INVALID)?;
        match prefix {
            "S" => Ok(Self::Sentence(number)),
            "D" => Ok(Self::Dictionary(number)),
            _ => Err(INVALID),
        }
    }
}

impl fmt::Display for SegmentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sentence(number) => write!(formatter, "S{number}"),
            Self::Dictionary(number) => write!(formatter, "D{number}"),
        }
    }
}

impl Serialize for SegmentId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for SegmentId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for SegmentId {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "SegmentId".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^[SD][1-9][0-9]*$",
            "description": "One-based sentence ID (S1) or dictionary item ID (D1)."
        })
    }
}

impl Project {
    /// Include unreferenced derivations only for vocabulary maintenance.
    /// Lookups, similarity and row operations use the actual segments.
    pub fn vocabulary_tokens(&self) -> impl Iterator<Item = &Token> {
        self.segments
            .iter()
            .flat_map(|segment| &segment.tokens)
            .chain(self.retained_formatted_words.values().flatten())
    }

    pub fn retained_formations(&self, word: &str) -> impl Iterator<Item = &Token> {
        self.retained_formatted_words
            .get(word)
            .into_iter()
            .flatten()
    }

    /// An active occurrence supersedes only its own retained chain.
    pub fn mark_formation_active(&mut self, token: &Token) {
        if let Some(candidates) = self.retained_formatted_words.get_mut(&token.original) {
            candidates.remove(token);
            if candidates.is_empty() {
                self.retained_formatted_words.remove(&token.original);
            }
        }
    }

    pub fn sentence_count(&self) -> usize {
        self.dictionary_start.unwrap_or(self.segments.len())
    }

    pub fn dictionary_item_count(&self) -> usize {
        self.segments.len().saturating_sub(self.sentence_count())
    }

    /// Keep meanings of a vocabulary reference together in first-seen order.
    /// Return the old and new combined indices of rows that actually moved.
    pub fn group_dictionary_items(&mut self) -> BTreeMap<usize, usize> {
        let start = self.sentence_count();
        let mut groups = HashMap::new();
        let mut order = Vec::with_capacity(self.dictionary_item_count());
        for (offset, item) in self.segments[start..].iter().enumerate() {
            // A saved keyword identifies a root and rule chain, even when
            // different derivations happen to produce the same spelling.
            let keyword = item.tokens.first().map(|token| {
                (
                    token.base_word.as_deref().unwrap_or(&token.original),
                    token.formation_rule_indices.as_slice(),
                )
            });
            let next = groups.len();
            let group = *groups.entry(keyword).or_insert(next);
            order.push((group, offset));
        }
        let mut moved = BTreeMap::new();
        if !order.is_sorted() {
            order.sort_unstable();
            let mut rows = self.segments.split_off(start);
            for (_, offset) in order {
                let index = self.segments.len();
                if index != start + offset {
                    moved.insert(start + offset, index);
                }
                self.segments.push(std::mem::take(&mut rows[offset]));
            }
        }
        moved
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
