use serde::{Deserialize, Serialize};
#[cfg(feature = "type")]
use specta::Type;

use crate::data::library::TrackStatus;

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
#[serde(tag = "type")]
pub enum EntryActivity {
    EpisodeActivity {
        progress: i32,
    },
    RatingActivity {
        #[cfg_attr(feature = "type", specta(optional))]
        rating: Option<f64>,
    },
    NoteActivity {
        #[cfg_attr(feature = "type", specta(optional))]
        note: Option<String>,
    },
    StatusActivity {
        #[cfg_attr(feature = "type", specta(optional))]
        status: Option<TrackStatus>,
    },
}
