use std::sync::Arc;

use chrono::{DateTime, Utc};
use dion_runtime::data::action::Action;
use dion_runtime::data::extension::ExtensionData;
use dion_runtime::data::library::{EntryImport, ImportResult, LibraryEntry, TrackStatus};
use dion_runtime::data::permission::Permission;
use dion_runtime::data::settings::SettingValue;
use dion_runtime::data::source::EntryId;
use flutter_rust_bridge::frb;
use flutter_rust_bridge::DartFnFuture;

pub struct ManagerClient {
    pub(super) cget_path: Arc<dyn Fn() -> DartFnFuture<String> + Send + Sync>,
    pub(super) cget_client:
        Arc<dyn Fn(ExtensionData) -> DartFnFuture<ExtensionClient> + Send + Sync>,
}

impl ManagerClient {
    #[frb(serialize)]
    pub fn init(
        get_path: impl Fn() -> DartFnFuture<String> + Send + Sync + 'static,
        get_client: impl Fn(ExtensionData) -> DartFnFuture<ExtensionClient> + Send + Sync + 'static,
    ) -> Self {
        Self {
            cget_path: Arc::new(get_path),
            cget_client: Arc::new(get_client),
        }
    }
}

type SetEntryRatingFn =
    dyn Fn(EntryId, Option<f64>, Option<DateTime<Utc>>) -> DartFnFuture<Option<bool>> + Send + Sync;
type SetEntryStatusFn = dyn Fn(EntryId, Option<TrackStatus>, Option<DateTime<Utc>>) -> DartFnFuture<Option<bool>>
    + Send
    + Sync;
type ImportEntriesFn =
    dyn Fn(Vec<EntryImport>) -> DartFnFuture<Option<Vec<ImportResult>>> + Send + Sync;

/// The library callbacks return None when the host failed; Dart callbacks
/// must not throw, which flutter_rust_bridge turns into a panic.
pub struct ExtensionClient {
    pub(super) cload_data: Arc<dyn Fn(String) -> DartFnFuture<String> + Send + Sync>,
    pub(super) cstore_data: Arc<dyn Fn(String, String) -> DartFnFuture<()> + Send + Sync>,
    pub(super) cload_data_secure: Arc<dyn Fn(String) -> DartFnFuture<String> + Send + Sync>,
    pub(super) cstore_data_secure: Arc<dyn Fn(String, String) -> DartFnFuture<()> + Send + Sync>,
    pub(super) cdo_action: Arc<dyn Fn(Action) -> DartFnFuture<()> + Send + Sync>,
    pub(super) crequest_permission:
        Arc<dyn Fn(Permission, Option<String>) -> DartFnFuture<bool> + Send + Sync>,
    pub(super) cget_path: Arc<dyn Fn() -> DartFnFuture<String> + Send + Sync>,
    pub(super) cset_entry_setting:
        Arc<dyn Fn(EntryId, String, SettingValue) -> DartFnFuture<()> + Send + Sync>,
    pub(super) cstore_set: Arc<dyn Fn(String, String) -> DartFnFuture<()> + Send + Sync>,
    pub(super) cget_library_entries:
        Arc<dyn Fn() -> DartFnFuture<Option<Vec<LibraryEntry>>> + Send + Sync>,
    pub(super) cset_entry_rating: Arc<SetEntryRatingFn>,
    pub(super) cset_entry_status: Arc<SetEntryStatusFn>,
    pub(super) cimport_entries: Arc<ImportEntriesFn>,
    pub(super) cremove_entry: Arc<dyn Fn(EntryId) -> DartFnFuture<Option<bool>> + Send + Sync>,
}

impl ExtensionClient {
    #[allow(clippy::too_many_arguments)]
    #[frb(serialize)]
    pub fn init(
        load_data: impl Fn(String) -> DartFnFuture<String> + Send + Sync + 'static,
        store_data: impl Fn(String, String) -> DartFnFuture<()> + Send + Sync + 'static,
        load_data_secure: impl Fn(String) -> DartFnFuture<String> + Send + Sync + 'static,
        store_data_secure: impl Fn(String, String) -> DartFnFuture<()> + Send + Sync + 'static,
        do_action: impl Fn(Action) -> DartFnFuture<()> + Send + Sync + 'static,
        request_permission: impl Fn(Permission, Option<String>) -> DartFnFuture<bool>
            + Send
            + Sync
            + 'static,
        get_path: impl Fn() -> DartFnFuture<String> + Send + Sync + 'static,
        set_entry_setting: impl Fn(EntryId, String, SettingValue) -> DartFnFuture<()>
            + Send
            + Sync
            + 'static,
        store_set: impl Fn(String, String) -> DartFnFuture<()> + Send + Sync + 'static,
        get_library_entries: impl Fn() -> DartFnFuture<Option<Vec<LibraryEntry>>>
            + Send
            + Sync
            + 'static,
        set_entry_rating: impl Fn(EntryId, Option<f64>, Option<DateTime<Utc>>) -> DartFnFuture<Option<bool>>
            + Send
            + Sync
            + 'static,
        set_entry_status: impl Fn(EntryId, Option<TrackStatus>, Option<DateTime<Utc>>) -> DartFnFuture<Option<bool>>
            + Send
            + Sync
            + 'static,
        import_entries: impl Fn(Vec<EntryImport>) -> DartFnFuture<Option<Vec<ImportResult>>>
            + Send
            + Sync
            + 'static,
        remove_entry: impl Fn(EntryId) -> DartFnFuture<Option<bool>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            cload_data: Arc::new(load_data),
            cstore_data: Arc::new(store_data),
            cload_data_secure: Arc::new(load_data_secure),
            cstore_data_secure: Arc::new(store_data_secure),
            cdo_action: Arc::new(do_action),
            crequest_permission: Arc::new(request_permission),
            cget_path: Arc::new(get_path),
            cset_entry_setting: Arc::new(set_entry_setting),
            cstore_set: Arc::new(store_set),
            cget_library_entries: Arc::new(get_library_entries),
            cset_entry_rating: Arc::new(set_entry_rating),
            cset_entry_status: Arc::new(set_entry_status),
            cimport_entries: Arc::new(import_entries),
            cremove_entry: Arc::new(remove_entry),
        }
    }
}
