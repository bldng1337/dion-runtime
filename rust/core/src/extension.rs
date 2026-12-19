use anyhow::Result;
use std::collections::HashMap;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

use crate::{
    client_data::ExtensionClient,
    data::{
        action::{EventData, EventResult},
        activity::EntryActivity,
        auth::Account,
        extension_repo::{ExtensionRepo, RemoteExtension, RemoteExtensionResult},
        settings::Setting,
        source::{
            EntryDetailed, EntryDetailedResult, EntryId, EntryListResult, EpisodeId, Source,
            SourceResult,
        },
        storage::StorageUsage,
    },
    store::ExtensionStore,
};

#[async_trait::async_trait()]
pub trait Adapter: Send + Sync {
    async fn get_extensions(&self) -> Result<Vec<Box<dyn Extension>>>;

    async fn install(&self, url: &str) -> Result<Box<dyn Extension>>;
    #[allow(clippy::borrowed_box)]
    async fn uninstall(&self, ext: &Box<dyn Extension>) -> Result<()>;

    async fn get_repo(&self, url: &str) -> Result<ExtensionRepo>;
    async fn get_remote_extension(
        &self,
        url: &ExtensionRepo,
        extension_id: String,
    ) -> Result<Option<RemoteExtension>>;
    async fn browse_repo(&self, repo: &ExtensionRepo, page: i32) -> Result<RemoteExtensionResult>;
}

#[async_trait::async_trait()]
pub trait Extension: Send + Sync {
    fn is_enabled(&self) -> bool;
    fn get_data(&self) -> &RwLock<ExtensionStore>;
    fn get_client(&self) -> &dyn ExtensionClient;
    async fn set_enabled(&mut self, enabled: bool) -> Result<()>;
    async fn reload(&mut self) -> Result<()>;

    async fn event(
        &self,
        event: EventData,
        token: Option<CancellationToken>,
    ) -> Result<Option<EventResult>>;

    /// Checks `account` with the extension. On success the returned account
    /// replaces the stored one, in memory only: the host decides when to
    /// persist it (Dion calls `save_auth_state` after a successful login). On
    /// any failure the previous account is restored.
    async fn validate(
        &self,
        account: Account,
        token: Option<CancellationToken>,
    ) -> Result<Option<Account>>;

    /// `settings` are the host-owned browse settings; the extension returns
    /// them, with its current definitions merged in, for the host to store.
    async fn browse(
        &self,
        page: i32,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryListResult>;

    /// Shares the browse settings of [`Extension::browse`].
    async fn search(
        &self,
        page: i32,
        filter: String,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryListResult>;

    async fn handle_url(&self, url: String, token: Option<CancellationToken>) -> Result<bool>;

    async fn detail(
        &self,
        entryid: EntryId,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryDetailedResult>;

    async fn refresh(
        &self,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryDetailedResult> {
        self.detail(entry.id, settings, token).await
    }

    async fn source(
        &self,
        epid: EpisodeId,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<SourceResult>;

    async fn map_entry(
        &self,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryDetailedResult>;

    async fn on_entry_activity(
        &self,
        activity: EntryActivity,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<()>;

    async fn map_source(
        &self,
        source: Source,
        epid: EpisodeId,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<SourceResult>;

    async fn storage_usage(&self) -> Result<StorageUsage> {
        Ok(StorageUsage::default())
    }

    async fn clear_cache(&self) -> Result<()> {
        Ok(())
    }
}
