//! Project loading, conversion, and saving.
//!
//! Version 4 stores persistent word IDs. Versions 1–3 are upgraded on load.

pub mod exporter;
pub mod importer;
pub mod models;
pub mod update_v1;
pub mod update_v2;
pub mod update_v3;

pub use exporter::convert_to_saved_project;
pub use importer::{
    load_project_from_json, try_convert_from_saved_project_v3, try_convert_from_saved_project_v4,
};
pub use models::{Project, Segment, Token};
