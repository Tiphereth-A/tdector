/// Requests to open different types of popup windows
pub enum PopupRequest {
    Definition(String),
    Reference(String),
    /// Show segments similar to a given segment (by index)
    Similar(usize),
    /// Show tokens similar to a given word (morphologically related)
    SimilarTokens(String),
    /// Show context menu for a specific word in a segment
    WordMenu(String, usize, usize, egui::Pos2),
    /// Show context menu for a segment
    SentenceMenu(usize, egui::Pos2),
    /// Show word formation (formatting) chain for a word in a segment
    FormattingChain(usize, usize),
    /// Apply a filter query to the segment list
    Filter(String),
}

/// A result kept open independently of subsequent searches.
#[derive(Debug, Clone)]
pub enum PinnedPopup {
    /// Pinned similarity search results: (`segment_index`, `similar_segments`, `popup_id`, `display_text`)
    Similar(usize, Vec<(usize, f64)>, u64, String),
    Definition(crate::ui::DefinitionPopup, u64),
    Reference(crate::ui::ReferencePopup, u64),
}

impl PinnedPopup {
    pub(crate) fn id(&self) -> u64 {
        match self {
            Self::Definition(_, id) | Self::Reference(_, id) | Self::Similar(_, _, id, _) => *id,
        }
    }
}
