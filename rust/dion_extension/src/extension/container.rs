use std::collections::HashMap;
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context as ErrorContext, Result, anyhow, bail};
use arc_swap::ArcSwapOption;
use dion_runtime::client_data::ExtensionClient;
use dion_runtime::data::action::EventData;
use dion_runtime::data::action::EventResult;
use dion_runtime::data::activity::EntryActivity;
use dion_runtime::data::auth::Account;
use dion_runtime::data::permission::Permission;
use dion_runtime::data::settings::Setting;
use dion_runtime::data::source::EntryDetailed;
use dion_runtime::data::source::EntryDetailedResult;
use dion_runtime::data::source::EntryId;
use dion_runtime::data::source::EntryListResult;
use dion_runtime::data::source::EpisodeId;
use dion_runtime::data::source::Source;
use dion_runtime::data::source::SourceResult;
use dion_runtime::data::storage::StorageUsage;
use dion_runtime::extension::Extension;
use dion_runtime::store::ExtensionStore;
use dion_runtime::store::auth::AuthStore;
use dion_runtime::store::permission::PermissionStore;
use dion_runtime::store::settings::SettingStore;
use tokio::fs;
use tokio::sync::RwLock;
use tokio::sync::oneshot;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::extension::executor::{ExtensionExecutor, Task};
use crate::extension_executor::ThreadedJSContext;
use crate::extension_manager::{DionExtensionAdapter, ExtensionMetadata, HostModule};
use crate::network::DionNetworkManager;
use crate::proxy::Proxy;
use crate::proxy::ProxyExtensionRef;

#[derive(Debug)]
pub struct InnerExtension {
    pub(crate) store: RwLock<ExtensionStore>,
    pub(crate) client: Box<dyn ExtensionClient>,
    pub(crate) network: DionNetworkManager,
    /// The extension's private data directory (host-chosen via
    /// `ExtensionClient::get_path`), lexically normalized and canonicalized
    /// when possible. The `filesystem` module grants unrestricted access
    /// below this directory; everything else needs a Storage permission.
    pub(crate) data_dir: PathBuf,
    /// Backs the JS `cache` module; caches live in `<data_dir>/cache`.
    pub(crate) cache: crate::cache::CacheManager,
    pub(crate) context: ArcSwapOption<ThreadedJSContext<Task>>,
    pub(crate) proxy: Arc<RwLock<Proxy>>,
    pub(crate) permission_prompts: tokio::sync::Mutex<PermissionPromptCache>,
    pub(crate) oauth_refresh: tokio::sync::Mutex<()>,
}

/// Keyed by what a prompt asks for, so concurrent requests share one prompt
/// and a denial holds for the session instead of prompting again.
#[derive(Debug, Default)]
pub(crate) struct PermissionPromptCache {
    inflight: HashMap<String, watch::Receiver<()>>,
    denied: HashSet<String>,
}

/// Whether `host` names this device or the local network, judged from the
/// name alone. Private and shared (CGNAT, as used by Tailscale) ranges count:
/// a prompt about them is as warranted as one about loopback.
fn is_local_host(host: &str) -> bool {
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.');
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") {
        return true;
    }
    host.parse::<IpAddr>().is_ok_and(is_local_ip)
}

fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_local_ipv4(ip),
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_local_ipv4(mapped);
            }
            let first = ip.segments()[0];
            ip.is_loopback()
                || ip.is_unspecified()
                || (first & 0xffc0) == 0xfe80
                || (first & 0xfe00) == 0xfc00
        }
    }
}

fn is_local_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_private()
        || (a == 100 && (b & 0xc0) == 64)
}

/// Whether any address `host` resolves to is local. Names like
/// `127.0.0.1.nip.io` look remote but are not. The connection later
/// resolves the name again, so a name that switches answers in between is
/// not caught; this closes the static cases.
async fn resolves_to_local(host: &str, port: u16) -> bool {
    if host.parse::<IpAddr>().is_ok() || host.starts_with('[') {
        return false;
    }
    match tokio::net::lookup_host((host, port)).await {
        Ok(mut addrs) => addrs.any(|addr| is_local_ip(addr.ip())),
        Err(_) => false,
    }
}

impl InnerExtension {
    pub(crate) async fn authorize_url(&self, url: &reqwest::Url) -> Result<()> {
        if !matches!(url.scheme(), "http" | "https") {
            bail!("Unsupported URL scheme: {url}");
        }
        let host = url
            .host_str()
            .ok_or_else(|| anyhow!("URL has no host: {url}"))?;
        let port = url.port_or_known_default().unwrap_or(80);
        if is_local_host(host) || resolves_to_local(host, port).await {
            if !self.ensure_local_network_permission(host).await? {
                bail!("Network permission for {host} was denied");
            }
            return Ok(());
        }
        if !self.ensure_network_permission(host).await? {
            bail!("Network permission for {host} was denied");
        }
        Ok(())
    }

    async fn ensure_local_network_permission(&self, host: &str) -> Result<bool> {
        let permission = Permission::Network {
            domains: vec![host.to_string()],
        };
        let ext_name = self.store.read().await.data.name.clone();
        self.prompt_permission(
            format!("local:{host}"),
            permission,
            format!(
                "Extension \"{ext_name}\" wants to access {host} on this device or your local network"
            ),
            PermissionStore::has_exact,
            PermissionStore::grant_exact,
        )
        .await
    }

    pub(crate) async fn ensure_network_permission(&self, host: &str) -> Result<bool> {
        let permission = Permission::Network {
            domains: vec![host.to_string()],
        };
        let ext_name = self.store.read().await.data.name.clone();
        self.prompt_permission(
            format!("network:{host}"),
            permission,
            format!("Extension \"{ext_name}\" wants to access {host}"),
            PermissionStore::has_permission,
            PermissionStore::grant,
        )
        .await
    }

    pub(crate) async fn ensure_library_permission(&self, permission: Permission) -> Result<()> {
        let ext_name = self.store.read().await.data.name.clone();
        let (key, message) = match &permission {
            Permission::Library { write: false } => (
                "library",
                format!(
                    "Extension \"{ext_name}\" wants to read the library entries it is attached to, with their rating, note and status"
                ),
            ),
            Permission::Library { write: true } => (
                "library:write",
                format!(
                    "Extension \"{ext_name}\" wants to change the rating and status of the library entries it is attached to"
                ),
            ),
            Permission::LibraryImport => (
                "library:import",
                format!("Extension \"{ext_name}\" wants to add its own entries to your library"),
            ),
            _ => bail!("{permission:?} is not a library permission"),
        };
        let granted = self
            .prompt_permission(
                key.to_string(),
                permission.clone(),
                message,
                PermissionStore::has_permission,
                PermissionStore::grant,
            )
            .await?;
        if !granted {
            bail!("{permission:?} permission was denied");
        }
        Ok(())
    }

    /// Asks the host for `permission` unless `is_granted` already holds, at
    /// most once per `key` at a time and not again after a denial.
    pub(crate) async fn prompt_permission(
        &self,
        key: String,
        permission: Permission,
        message: String,
        is_granted: impl Fn(&PermissionStore, &Permission) -> bool,
        grant: impl FnOnce(&mut PermissionStore, Permission),
    ) -> Result<bool> {
        if is_granted(&self.store.read().await.permission, &permission) {
            return Ok(true);
        }
        let mut cache = self.permission_prompts.lock().await;
        // Re-check: a prompt may have completed while we waited for the cache.
        if is_granted(&self.store.read().await.permission, &permission) {
            return Ok(true);
        }
        if cache.denied.contains(&key) {
            return Ok(false);
        }
        let open_prompt = cache
            .inflight
            .get(&key)
            .filter(|prompt| prompt.has_changed().is_ok())
            .cloned();
        if let Some(mut prompt) = open_prompt {
            drop(cache);
            let _ = prompt.changed().await;
            return Ok(is_granted(&self.store.read().await.permission, &permission));
        }
        let (prompt_open, prompt) = watch::channel(());
        cache.inflight.insert(key.clone(), prompt);
        drop(cache);
        // Timeout so we dont block the extension forever if the user never responds to the prompt.
        let answered = tokio::time::timeout(
            crate::utils::PROMPT_TIMEOUT,
            self.client.request_permission(&permission, Some(message)),
        )
        .await;
        let granted = match answered {
            Ok(Ok(granted)) => granted,
            Ok(Err(err)) => {
                // Clean up so waiters and later requests are not stuck on a
                // dead prompt.
                self.permission_prompts.lock().await.inflight.remove(&key);
                drop(prompt_open);
                return Err(err);
            }
            Err(_) => {
                self.permission_prompts.lock().await.inflight.remove(&key);
                drop(prompt_open);
                bail!(
                    "the permission prompt for {key:?} got no answer within {:?}",
                    crate::utils::PROMPT_TIMEOUT
                );
            }
        };
        if granted {
            grant(&mut self.store.write().await.permission, permission);
            if let Err(err) =
                PermissionStore::persist_current(&self.store, self.client.as_ref()).await
            {
                log::warn!("Failed to persist granted permissions: {err:?}");
            }
        }
        let mut cache = self.permission_prompts.lock().await;
        cache.inflight.remove(&key);
        if granted {
            cache.denied.remove(&key);
        } else {
            cache.denied.insert(key);
        }
        drop(cache);
        drop(prompt_open);
        Ok(granted)
    }
}

#[derive(Debug)]
pub struct DionExtension {
    pub(crate) data: Arc<InnerExtension>,
    pub(crate) code: String,
    pub(crate) path: PathBuf,
    pub(crate) host_modules: Arc<[HostModule]>,
    pub(crate) _proxy_ref: Arc<ProxyExtensionRef>,
}

impl DionExtension {
    pub(crate) async fn create(path: PathBuf, manager: &DionExtensionAdapter) -> Result<Self> {
        let (extdata, code) = Self::read_extension(&path).await?;
        let client: Box<dyn ExtensionClient> = manager
            .client
            .get_extension_client(extdata.clone().into_extension_data())
            .await
            .context("Failed to get Extension Client Data")?;
        // Each extension gets its own network manager so cookie jars (and the
        // http cache) live in the per-extension data location the host picked:
        // the extension's client reports it via get_path. A shared jar would
        // let one extension's site credentials leak into another extension's
        // requests, so hosts should return a per-extension path here.
        let data_dir = client
            .get_path()
            .await
            .context("Failed to get extension data path")?;
        let data_dir = crate::filesystem::normalize_path(&data_dir);
        let network = DionNetworkManager::for_extension(data_dir.clone())?;
        // The network manager just created the directory; canonicalize so a
        // symlinked data dir (e.g. /tmp on macOS) still matches the resolved
        // paths checked by the filesystem module.
        let data_dir = tokio::fs::canonicalize(&data_dir)
            .await
            .map_or(data_dir, crate::filesystem::strip_verbatim);
        let ext = ExtensionStore {
            data: extdata.clone().into_extension_data(),
            permission: PermissionStore::new(client.as_ref()).await,
            settings: SettingStore::new(client.as_ref()).await,
            auth: AuthStore::new(client.as_ref()).await,
        };
        let data = Arc::new(InnerExtension {
            client,
            proxy: manager.proxy.clone(),
            network,
            data_dir: data_dir.clone(),
            cache: crate::cache::CacheManager::new(data_dir),
            store: RwLock::new(ext),
            context: ArcSwapOption::from(None),
            permission_prompts: Default::default(),
            oauth_refresh: Default::default(),
        });
        let proxy = manager.proxy.clone();
        let proxy_ref = ProxyExtensionRef::new(&proxy, &data).await;
        let extension = Self {
            _proxy_ref: proxy_ref,
            data,
            path,
            code,
            host_modules: manager.host_modules.clone(),
        };
        extension.merge_manifest(&extdata).await?;

        Ok(extension)
    }

    async fn merge_manifest(&self, manifest: &ExtensionMetadata) -> Result<()> {
        // We should use into_iter to avoid clones but then we would need to remove the settings from the extension data, ideally we want to have another type of extension data for runtime that doesnt have the settings in it but then we would have the core extension data, the serialized extension data and the runtime extension data
        let mut store = self.data.store.write().await;
        manifest
            .settings
            .iter()
            .try_for_each(|(setting_kind, settings)| {
                settings.iter().try_for_each(|(name, def)| {
                    store
                        .settings
                        .merge_setting_definition(name.clone(), setting_kind, def.clone())
                })
            })?;

        for account in &manifest.accounts {
            store.auth.merge_auth(account);
        }
        Ok(())
    }

    async fn read_extension(extpath: &PathBuf) -> Result<(ExtensionMetadata, String)> {
        let contents: String = String::from_utf8(fs::read(extpath).await?)?;
        let first_line = contents
            .lines()
            .next()
            .ok_or_else(|| anyhow!("Extension file is empty"))?;
        let metadata_str = first_line.strip_prefix("//").ok_or_else(|| {
            anyhow!("Single File Extensions must start with '//' on the first line")
        })?;
        let data: ExtensionMetadata = serde_json::from_str(metadata_str)
            .context("Failed to parse ExtensionData from metadata comment")?;

        Ok((data, contents))
    }
}

struct RestoreAccountOnDrop {
    data: Arc<InnerExtension>,
    old: Option<Account>,
}

impl Drop for RestoreAccountOnDrop {
    fn drop(&mut self) {
        let Some(old) = self.old.take() else {
            return;
        };
        fn restore(store: &mut ExtensionStore, old: Account) {
            if let Some(account) = store.auth.get_mut(&old.domain) {
                *account = old;
            }
        }
        // Drop cannot await the lock; it is normally free, otherwise the restore is handed to the runtime.
        match self.data.store.try_write() {
            Ok(mut store) => restore(&mut store, old),
            Err(_) => {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    let data = self.data.clone();
                    handle.spawn(async move {
                        restore(&mut *data.store.write().await, old);
                    });
                }
            }
        }
    }
}

impl Drop for DionExtension {
    fn drop(&mut self) {
        self.data.network.save_cookies_logged();
    }
}

#[async_trait::async_trait()]
impl Extension for DionExtension {
    fn is_enabled(&self) -> bool {
        self.data.context.load().is_some()
    }

    fn get_data(&self) -> &RwLock<ExtensionStore> {
        &self.data.store
    }

    fn get_client(&self) -> &dyn ExtensionClient {
        self.data.client.as_ref()
    }

    async fn set_enabled(&mut self, enabled: bool) -> Result<()> {
        match (enabled, self.is_enabled()) {
            (true, false) => {
                let executor = ExtensionExecutor::create(self);
                let context = ThreadedJSContext::create(executor).await?;
                self.data.context.store(Some(Arc::new(context)));
            }
            (false, true) => {
                self.data.context.store(None);
                self.data.network.save_cookies_logged();
            }
            (false, false) | (true, true) => (),
        }
        Ok(())
    }

    async fn reload(&mut self) -> Result<()> {
        // Read and merge first, so a missing or broken file leaves the running version untouched.
        let (ext, code) = Self::read_extension(&self.path).await?;
        self.merge_manifest(&ext).await?;
        let enabled = self.is_enabled();
        self.set_enabled(false).await?;
        let old_data = {
            let mut store = self.data.store.write().await;
            std::mem::replace(&mut store.data, ext.clone().into_extension_data())
        };
        let old_code = std::mem::replace(&mut self.code, code);
        if let Err(err) = self.set_enabled(enabled).await {
            // New code that fails to evaluate would otherwise leave the
            // extension disabled; fall back to the version that was running.
            self.code = old_code;
            self.data.store.write().await.data = old_data;
            if let Err(restore_err) = self.set_enabled(enabled).await {
                log::warn!("Failed to restore the previous extension code: {restore_err:#}");
            }
            return Err(err);
        }
        Ok(())
    }

    async fn validate(
        &self,
        account: Account,
        token: Option<CancellationToken>,
    ) -> Result<Option<Account>> {
        let old = {
            let mut store = self.data.store.write().await;
            let store_account = store
                .auth
                .get_mut(&account.domain)
                .ok_or(anyhow!("Couldnt find the account"))?;
            // TODO: Potentially we could use less clones here but this is simpler for now
            let old = store_account.clone();
            // Extensions typically read the new credentials from the store
            // during validation (getAuthSecret), so the candidate account must
            // be visible in the store for the JS round-trip below. `old` is
            // restored on EVERY failure path so failed validations never
            // leave unvalidated credentials persisted.
            *store_account = account.clone();
            old
        };
        let mut restore = RestoreAccountOnDrop {
            data: self.data.clone(),
            old: Some(old),
        };
        let res: Result<Option<Account>> = match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::Validate {
                    account,
                    token,
                    send,
                };
                match context
                    .send(task)
                    .context("Failed to send message to Extension Thread")
                {
                    Ok(()) => match response.await {
                        Ok(inner) => inner,
                        Err(e) => Err(anyhow!("Extension validate task was dropped: {e}")),
                    },
                    Err(e) => Err(e),
                }
            }
            None => Err(anyhow!("Extension is not enabled")),
        };
        let mut store = self.data.store.write().await;
        let old = restore.old.take().expect("restored only here or on drop");
        let store_account = store
            .auth
            .get_mut(&old.domain)
            .ok_or(anyhow!("Couldnt find the account"))?;
        match res {
            Ok(Some(acc)) => {
                let acc = Account {
                    creds: acc.creds.or_else(|| store_account.creds.clone()),
                    ..acc
                };
                *store_account = acc.clone();
                Ok(Some(acc))
            }
            res => {
                *store_account = old;
                res
            }
        }
    }

    async fn browse(
        &self,
        page: i32,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryListResult> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::Browse {
                    page,
                    settings,
                    token,
                    send,
                };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn event(
        &self,
        event: EventData,
        token: Option<CancellationToken>,
    ) -> Result<Option<EventResult>> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::Event { event, token, send };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn search(
        &self,
        page: i32,
        filter: String,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryListResult> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::Search {
                    page,
                    filter,
                    settings,
                    token,
                    send,
                };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn handle_url(&self, url: String, token: Option<CancellationToken>) -> Result<bool> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::HandleUrl { url, token, send };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn on_entry_activity(
        &self,
        activity: EntryActivity,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<()> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::OnEntryActivity {
                    activity,
                    entry,
                    settings,
                    token,
                    send,
                };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn detail(
        &self,
        entryid: EntryId,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryDetailedResult> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::Detail {
                    entryid,
                    settings,
                    token,
                    send,
                };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn refresh(
        &self,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryDetailedResult> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::Refresh {
                    entry,
                    settings,
                    token,
                    send,
                };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn source(
        &self,
        epid: EpisodeId,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<SourceResult> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::Source {
                    epid,
                    settings,
                    token,
                    send,
                };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn map_entry(
        &self,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<EntryDetailedResult> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::MapEntry {
                    entry,
                    settings,
                    token,
                    send,
                };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn map_source(
        &self,
        source: Source,
        epid: EpisodeId,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
    ) -> Result<SourceResult> {
        match &*self.data.context.load() {
            Some(context) => {
                let (send, response) = oneshot::channel();
                let task = Task::ProcessSource {
                    source,
                    settings,
                    epid,
                    entry,
                    token,
                    send,
                };
                context
                    .send(task)
                    .context("Failed to send message to Extension Thread")?;
                response.await?
            }
            None => bail!("Extension is not enabled"),
        }
    }

    async fn storage_usage(&self) -> Result<StorageUsage> {
        let data_dir = &self.data.data_dir;
        let cache = self.data.cache.disk_usage().await
            + crate::filesystem::dir_size(&data_dir.join(".httpcache")).await;
        let total = crate::filesystem::dir_size(data_dir).await;
        let extension = tokio::fs::metadata(&self.path)
            .await
            .map(|meta| meta.len())
            .unwrap_or(0);
        Ok(StorageUsage {
            cache: cache as f64,
            extension_bytes: extension as f64,
            // The cache lives inside the data dir; don't count it twice.
            data: total.saturating_sub(cache) as f64,
        })
    }

    async fn clear_cache(&self) -> Result<()> {
        self.data.cache.clear_all().await?;
        // The HTTP cache (cacache) creates its directories again on the next
        // request; in-flight requests may fail while it is being removed.
        tokio::fs::remove_dir_all(self.data.data_dir.join(".httpcache"))
            .await
            .ok();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_hosts() {
        for host in [
            "localhost",
            "localhost.",
            "a.localhost",
            "127.0.0.1",
            "[::1]",
            "[::ffff:127.0.0.1]",
            "10.0.0.5",
            "172.16.3.4",
            "192.168.1.1",
            "100.100.1.1",
            "169.254.1.1",
            "[fd00::1]",
            "[fe80::1]",
            "0.0.0.0",
        ] {
            assert!(is_local_host(host), "{host}");
        }
    }

    #[test]
    fn remote_hosts() {
        for host in [
            "example.com",
            "8.8.8.8",
            "172.32.0.1",
            "100.128.0.1",
            "[2001:db8::1]",
        ] {
            assert!(!is_local_host(host), "{host}");
        }
    }

    #[tokio::test]
    async fn names_resolving_to_loopback_are_local() {
        assert!(resolves_to_local("localhost", 80).await);
        assert!(!resolves_to_local("127.0.0.1", 80).await);
    }
}
