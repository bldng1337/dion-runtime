use std::collections::HashMap;

use serde::{Deserialize, Serialize};
#[cfg(feature = "type")]
use specta::Type;

use crate::data::settings::Setting;
use crate::data::source::{EntryDetailed, EntryId};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "type", derive(Type))]
pub enum TrackStatus {
    Current,
    Completed,
    Planning,
    Paused,
    Dropped,
}

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
pub struct LibraryEntry {
    pub entry: EntryDetailed,
    pub settings: HashMap<String, Setting>,
    pub bound: bool,
    #[cfg_attr(feature = "type", specta(optional))]
    pub rating: Option<f64>,
    #[cfg_attr(feature = "type", specta(optional))]
    pub note: Option<String>,
    #[cfg_attr(feature = "type", specta(optional))]
    pub status: Option<TrackStatus>,
    pub progress: i32,
}

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
pub struct EntryImport {
    pub entry: EntryDetailed,
    #[serde(default)]
    pub settings: HashMap<String, Setting>,
    #[serde(default)]
    pub entry_settings: HashMap<String, Setting>,
    #[cfg_attr(feature = "type", specta(optional))]
    pub status: Option<TrackStatus>,
    #[cfg_attr(feature = "type", specta(optional))]
    pub progress: Option<i32>,
    #[cfg_attr(feature = "type", specta(optional))]
    pub rating: Option<f64>,
}

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
#[serde(tag = "type")]
pub enum ImportResult {
    Added {
        id: EntryId,
    },
    /// The library already holds this entry
    Exists {
        id: EntryId,
    },
    Failed {
        id: EntryId,
        error: String,
    },
}
