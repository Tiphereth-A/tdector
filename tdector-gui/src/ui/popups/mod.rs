pub(crate) mod comments;
pub(crate) mod coordinator;
pub(crate) mod definition;
pub(crate) mod docks;
#[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
mod floating;
pub(crate) mod formatting_chain;
pub(crate) mod import;
mod lookup;
pub(crate) mod menu_sentence;
pub(crate) mod menu_word;
pub(crate) mod reference;
pub(crate) mod remove_formation_rule;
pub(crate) mod similar_sentence;
pub(crate) mod similar_token;
pub(crate) mod word_formation;
