use crate::project::WordId;

/// A comment always belongs to one ID. The spelling and type are display metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentTarget {
    pub word_id: WordId,
    pub word: String,
    pub derived: bool,
}
