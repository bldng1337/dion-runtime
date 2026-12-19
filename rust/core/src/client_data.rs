use std::fmt::Debug;

use anyhow::{bail, Result};
use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::data::{
    action::Action,
    extension::ExtensionData,
    library::{EntryImport, ImportResult, LibraryEntry, TrackStatus},
    permission::Permission,
    settings::SettingValue,
    source::EntryId,
};

#[async_trait::async_trait]
pub trait AdapterClient: Send + Sync {
    async fn get_extension_client(
        &self,
        extension: ExtensionData,
    ) -> Result<Box<dyn ExtensionClient>>;

    async fn get_path(&self) -> Result<String>;

    /// Entries the extension is bound to or attached to as entry extension.
    async fn get_library_entries(&self) -> Result<Vec<LibraryEntry>> {
        bail!("this host has no library")
    }

    /// Sets the user's rating (0 to 1). Returns false when the host dropped the
    /// write because its own value changed after `changed_at`, or the entry is
    /// not one the extension may touch.
    async fn set_entry_rating(
        &self,
        _entry: EntryId,
        _rating: Option<f64>,
        _changed_at: Option<DateTime<Utc>>,
    ) -> Result<bool> {
        bail!("this host has no library")
    }

    /// Sets where the entry stands on the user's list; see
    /// [`ExtensionClient::set_entry_rating`] for the result.
    async fn set_entry_status(
        &self,
        _entry: EntryId,
        _status: Option<TrackStatus>,
        _changed_at: Option<DateTime<Utc>>,
    ) -> Result<bool> {
        bail!("this host has no library")
    }

    async fn import_entries(&self, _entries: Vec<EntryImport>) -> Result<Vec<ImportResult>> {
        bail!("this host has no library")
    }

    /// Removes an entry bound to the extension. Returns false when no such
    /// entry is in the library.
    async fn remove_entry(&self, _entry: EntryId) -> Result<bool> {
        bail!("this host has no library")
    }
}

#[async_trait::async_trait]
pub trait ExtensionClient: Send + Sync + Debug {
    async fn load_data(&self, key: &str) -> Result<String>;
    async fn store_data(&self, key: &str, data: String) -> Result<()>;

    async fn load_data_secure(&self, key: &str) -> Result<String>;
    async fn store_data_secure(&self, key: &str, data: String) -> Result<()>;

    async fn do_action(&self, action: &Action) -> Result<()>;

    async fn store_set(&self, key: &str, value: Value) -> Result<()>;

    async fn set_entry_setting(
        &self,
        entry: EntryId,
        key: String,
        value: SettingValue,
    ) -> Result<()>;
    async fn request_permission(
        &self,
        permission: &Permission,
        msg: Option<String>,
    ) -> Result<bool>;

    async fn get_path(&self) -> Result<String>;

    /// Entries the extension is bound to or attached to as entry extension.
    async fn get_library_entries(&self) -> Result<Vec<LibraryEntry>> {
        bail!("this host has no library")
    }

    /// Sets the user's rating (0 to 1). Returns false when the host dropped the
    /// write because its own value changed after `changed_at`, or the entry is
    /// not one the extension may touch.
    async fn set_entry_rating(
        &self,
        _entry: EntryId,
        _rating: Option<f64>,
        _changed_at: Option<DateTime<Utc>>,
    ) -> Result<bool> {
        bail!("this host has no library")
    }

    /// Sets where the entry stands on the user's list; see
    /// [`ExtensionClient::set_entry_rating`] for the result.
    async fn set_entry_status(
        &self,
        _entry: EntryId,
        _status: Option<TrackStatus>,
        _changed_at: Option<DateTime<Utc>>,
    ) -> Result<bool> {
        bail!("this host has no library")
    }

    async fn import_entries(&self, _entries: Vec<EntryImport>) -> Result<Vec<ImportResult>> {
        bail!("this host has no library")
    }

    /// Removes an entry bound to the extension. Returns false when no such
    /// entry is in the library.
    async fn remove_entry(&self, _entry: EntryId) -> Result<bool> {
        bail!("this host has no library")
    }
}
