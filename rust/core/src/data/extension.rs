use std::{collections::HashSet, hash::Hash};

use serde::{Deserialize, Deserializer, Serialize};
#[cfg(feature = "type")]
use specta::Type;

use crate::data::permission::Permission;
use crate::data::source::{MediaType, SourceType};

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
pub struct ExtensionData {
    pub id: String,
    pub name: String,
    pub url: String,
    pub icon: String,
    #[cfg_attr(feature = "type", specta(optional))]
    pub desc: Option<String>,
    #[cfg_attr(feature = "type", specta(optional))]
    #[serde(default)]
    pub author: Vec<String>,
    #[cfg_attr(feature = "type", specta(optional))]
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub lang: Vec<String>,
    pub nsfw: bool,

    pub media_type: HashSet<MediaType>,
    #[serde(deserialize_with = "merge_extension_types")]
    pub extension_type: HashSet<ExtensionType>,

    #[cfg_attr(feature = "type", specta(optional))]
    pub repo: Option<String>,
    pub version: String,
    pub license: String,
    /// Whether the extension's `api_version` accepts this runtime. Advisory:
    /// the runtime still loads and enables incompatible extensions, and hosts
    /// decide what to do about it (Dion shows a badge).
    pub compatible: bool,
    #[cfg_attr(feature = "type", specta(optional))]
    #[serde(default)]
    pub permissions: Option<Vec<Permission>>,
}

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Default, Clone, Hash, PartialEq, Eq)]
#[cfg_attr(feature = "type", derive(Type))]
pub enum SourceOpenType {
    Download,
    #[default]
    Stream,
}

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
#[serde(tag = "type")]
pub enum ExtensionType {
    EntryProvider {
        has_search: bool,
        /// False for providers that only describe entries (trackers): their
        /// episodes have no sources, and they are no target for migrating an
        /// entry to.
        #[serde(default = "default_true")]
        #[cfg_attr(feature = "type", specta(optional))]
        has_sources: bool,
    },
    SourceProcessor {
        sourcetypes: HashSet<SourceType>,
        opentype: HashSet<SourceOpenType>,
    },
    EntryProcessor {
        trigger_map_entry: bool,
        trigger_on_entry_activity: bool,
    },
    URLHandler {
        url_patterns: Vec<String>,
    },
}

fn default_true() -> bool {
    true
}

/// Types compare by variant, so a set keeps only the first of repeated
/// entries; the url patterns of repeated `URLHandler` entries are merged
/// instead of dropped.
/// flutter_rust_bridge:ignore
pub fn merge_extension_types<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<HashSet<ExtensionType>, D::Error> {
    let types = Vec::<ExtensionType>::deserialize(deserializer)?;
    let mut merged = HashSet::with_capacity(types.len());
    for ty in types {
        let ty = match (merged.take(&ty), ty) {
            (
                Some(ExtensionType::URLHandler {
                    url_patterns: mut existing,
                }),
                ExtensionType::URLHandler { url_patterns },
            ) => {
                for pattern in url_patterns {
                    if !existing.contains(&pattern) {
                        existing.push(pattern);
                    }
                }
                ExtensionType::URLHandler {
                    url_patterns: existing,
                }
            }
            (Some(existing), _) => existing,
            (None, ty) => ty,
        };
        merged.insert(ty);
    }
    Ok(merged)
}

impl PartialEq for ExtensionType {
    fn eq(&self, other: &Self) -> bool {
        core::mem::discriminant(self) == core::mem::discriminant(other)
    }
}

impl Eq for ExtensionType {}

impl Hash for ExtensionType {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        core::mem::discriminant(self).hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Types {
        #[serde(deserialize_with = "merge_extension_types")]
        types: HashSet<ExtensionType>,
    }

    #[test]
    fn repeated_url_handlers_keep_every_pattern() {
        let parsed: Types = serde_json::from_value(serde_json::json!({
            "types": [
                { "type": "URLHandler", "url_patterns": ["a"] },
                { "type": "URLHandler", "url_patterns": ["b", "a"] },
            ]
        }))
        .unwrap();
        let handler = parsed.types.iter().next().unwrap();
        assert_eq!(parsed.types.len(), 1);
        assert!(matches!(
            handler,
            ExtensionType::URLHandler { url_patterns } if url_patterns == &["a", "b"]
        ));
    }
}
