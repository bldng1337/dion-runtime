use std::path::PathBuf;

use serde::{Deserialize, Serialize};
#[cfg(feature = "type")]
use specta::Type;

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "type", derive(Type))]
#[serde(tag = "type")]
pub enum Permission {
    Storage {
        path: String,
        #[serde(default)]
        write: bool,
    },
    Network {
        domains: Vec<String>,
    },
    ActionPopup,
    ArbitraryNetwork,
    /// Read the library entries the extension is bound or attached to, with
    /// their rating, note and status. `write` also allows setting their rating
    /// and status.
    Library {
        #[serde(default)]
        write: bool,
    },
    /// Add entries bound to the extension itself to the library, and remove
    /// them again.
    LibraryImport,
}

impl Permission {
    /// flutter_rust_bridge:ignore
    pub fn allows(&self, permission: &Permission) -> bool {
        match (self, permission) {
            (
                Permission::Storage {
                    path: self_path,
                    write: self_write,
                },
                Permission::Storage { path, write },
            ) => {
                // An empty base path would prefix-match everything, so a
                // malformed (host-supplied) grant must match nothing.
                if self_path.is_empty() {
                    return false;
                }
                let self_path = PathBuf::from(self_path);
                let path = PathBuf::from(path);
                path.starts_with(self_path) && (*self_write || self_write == write)
            }
            // A request naming no domain is malformed; it must not pass as covered.
            (
                Permission::Network {
                    domains: self_domain,
                },
                Permission::Network { domains },
            ) => !domains.is_empty() && domains.iter().all(|d| self_domain.contains(d)),
            (Permission::ActionPopup, Permission::ActionPopup) => true,
            (Permission::ArbitraryNetwork, Permission::Network { .. }) => true,
            (Permission::ArbitraryNetwork, Permission::ArbitraryNetwork) => true,
            (Permission::Library { write: self_write }, Permission::Library { write }) => {
                *self_write || !*write
            }
            (Permission::LibraryImport, Permission::LibraryImport) => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Permission;

    #[test]
    fn empty_storage_path_matches_nothing() {
        let granted = Permission::Storage {
            path: String::new(),
            write: false,
        };
        let asked = Permission::Storage {
            path: "/data/movie.mp4".into(),
            write: false,
        };
        assert!(!granted.allows(&asked));
    }

    #[test]
    fn storage_prefix_and_write_rules() {
        let granted = Permission::Storage {
            path: "/storage/emulated/0/Download".into(),
            write: false,
        };
        let inside = Permission::Storage {
            path: "/storage/emulated/0/Download/book.epub".into(),
            write: false,
        };
        let write_inside = Permission::Storage {
            path: "/storage/emulated/0/Download/book.epub".into(),
            write: true,
        };
        assert!(granted.allows(&inside));
        assert!(!granted.allows(&write_inside));
    }

    #[test]
    fn library_write_covers_read_but_not_the_reverse() {
        let read = Permission::Library { write: false };
        let write = Permission::Library { write: true };
        assert!(write.allows(&read));
        assert!(write.allows(&write));
        assert!(read.allows(&read));
        assert!(!read.allows(&write));
        assert!(!write.allows(&Permission::LibraryImport));
        assert!(!Permission::LibraryImport.allows(&read));
    }
}
