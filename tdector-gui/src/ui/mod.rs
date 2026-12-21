pub(crate) mod dialogs;
pub(crate) mod drafts;
pub(crate) mod highlight;
pub(crate) mod managed;
mod menu;
mod pagination;
pub(crate) mod panels;
pub mod popup_utils;
pub(crate) mod popups;
mod segment;
pub(crate) mod states;

pub use menu::render_menu_bar;
pub use pagination::render_pagination;
pub use popups::definition::DefinitionPopup;
pub use popups::reference::ReferencePopup;
pub use segment::{render_clickable_tokens, render_segment};
pub use states::DecryptionApp;
