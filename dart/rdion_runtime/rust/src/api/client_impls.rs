use core::fmt;
use std::fmt::Debug;

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use dion_runtime::{
    client_data::{AdapterClient, ExtensionClient},
    data::{
        action::Action,
        extension::ExtensionData,
        library::{EntryImport, ImportResult, LibraryEntry, TrackStatus},
        permission::Permission,
        settings::SettingValue,
        source::EntryId,
    },
};

use crate::api::client::{ExtensionClient as ProxyExtensionClient, ManagerClient};

// #[frb(ignore)]
impl Clone for ProxyExtensionClient {
    fn clone(&self) -> Self {
        Self {
            cload_data: self.cload_data.clone(),
            cstore_data_secure: self.cstore_data_secure.clone(),
            cload_data_secure: self.cload_data_secure.clone(),
            cstore_data: self.cstore_data.clone(),
            cdo_action: self.cdo_action.clone(),
            crequest_permission: self.crequest_permission.clone(),
            cget_path: self.cget_path.clone(),
            cset_entry_setting: self.cset_entry_setting.clone(),
            cstore_set: self.cstore_set.clone(),
            cget_library_entries: self.cget_library_entries.clone(),
            cset_entry_rating: self.cset_entry_rating.clone(),
            cset_entry_status: self.cset_entry_status.clone(),
            cimport_entries: self.cimport_entries.clone(),
            cremove_entry: self.cremove_entry.clone(),
        }
    }
}

#[async_trait::async_trait]
impl ExtensionClient for ProxyExtensionClient {
    async fn store_set(&self, key: &str, value: serde_json::Value) -> Result<()> {
        (self.cstore_set.as_ref())(key.to_string(), serde_json::to_string(&value)?).await;
        Ok(())
    }

    async fn set_entry_setting(
        &self,
        entry: EntryId,
        key: String,
        value: SettingValue,
    ) -> Result<()> {
        (self.cset_entry_setting.as_ref())(entry, key, value).await;
        Ok(())
    }

    // #[frb(ignore)]
    async fn load_data(&self, key: &str) -> Result<String> {
        let res = (self.cload_data.as_ref())(key.to_string()).await;
        Ok(res)
    }

    // #[frb(ignore)]
    async fn store_data(&self, key: &str, data: String) -> Result<()> {
        (self.cstore_data.as_ref())(key.to_string(), data).await;
        Ok(())
    }

    // #[frb(ignore)]
    async fn load_data_secure(&self, key: &str) -> Result<String> {
        let res = (self.cload_data_secure.as_ref())(key.to_string()).await;
        Ok(res)
    }

    // #[frb(ignore)]
    async fn store_data_secure(&self, key: &str, data: String) -> Result<()> {
        (self.cstore_data_secure.as_ref())(key.to_string(), data).await;
        Ok(())
    }
    // #[frb(ignore)]
    async fn do_action(&self, action: &Action) -> Result<()> {
        (self.cdo_action.as_ref())(action.clone()).await;
        Ok(())
    }
    // #[frb(ignore)]
    async fn request_permission(
        &self,
        permission: &Permission,
        msg: Option<String>,
    ) -> Result<bool> {
        let res = (self.crequest_permission.as_ref())(permission.clone(), msg).await;
        Ok(res)
    }
    // #[frb(ignore)]
    async fn get_path(&self) -> Result<String> {
        let res = (self.cget_path.as_ref())().await;
        Ok(res)
    }

    async fn get_library_entries(&self) -> Result<Vec<LibraryEntry>> {
        (self.cget_library_entries.as_ref())()
            .await
            .ok_or_else(|| anyhow!("the host failed to read the library"))
    }

    async fn set_entry_rating(
        &self,
        entry: EntryId,
        rating: Option<f64>,
        changed_at: Option<DateTime<Utc>>,
    ) -> Result<bool> {
        (self.cset_entry_rating.as_ref())(entry, rating, changed_at)
            .await
            .ok_or_else(|| anyhow!("the host failed to set the rating"))
    }

    async fn set_entry_status(
        &self,
        entry: EntryId,
        status: Option<TrackStatus>,
        changed_at: Option<DateTime<Utc>>,
    ) -> Result<bool> {
        (self.cset_entry_status.as_ref())(entry, status, changed_at)
            .await
            .ok_or_else(|| anyhow!("the host failed to set the status"))
    }

    async fn import_entries(&self, entries: Vec<EntryImport>) -> Result<Vec<ImportResult>> {
        (self.cimport_entries.as_ref())(entries)
            .await
            .ok_or_else(|| anyhow!("the host failed to import the entries"))
    }

    async fn remove_entry(&self, entry: EntryId) -> Result<bool> {
        (self.cremove_entry.as_ref())(entry)
            .await
            .ok_or_else(|| anyhow!("the host failed to remove the entry"))
    }
}

// #[frb(ignore)]
impl Debug for ProxyExtensionClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtensionClient").finish()
    }
}

// #[frb(ignore)]
impl Clone for ManagerClient {
    fn clone(&self) -> Self {
        Self {
            cget_path: self.cget_path.clone(),
            cget_client: self.cget_client.clone(),
        }
    }
}

#[async_trait::async_trait]
// #[frb(ignore)]
impl AdapterClient for ManagerClient {
    // #[frb(ignore)]
    async fn get_extension_client(
        &self,
        extension: ExtensionData,
    ) -> Result<Box<dyn ExtensionClient>> {
        let res = self.cget_client.as_ref()(extension).await;
        Ok(Box::new(res))
    }

    // #[frb(ignore)]
    async fn get_path(&self) -> Result<String> {
        let res = self.cget_path.as_ref()().await;
        Ok(res)
    }
}
