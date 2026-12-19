use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result, anyhow, bail};
use dion_runtime::{
    client_data::AdapterClient,
    data::{
        auth::Account,
        extension::{ExtensionData, ExtensionType},
        extension_repo::{ExtensionKind, ExtensionRepo, RemoteExtension, RemoteExtensionResult},
        permission::Permission,
        settings::{Setting, SettingKind},
        source::{Link, MediaType},
    },
    extension::{Adapter, Extension},
};
use log::error;
use semver::{Version, VersionReq};

fn validate_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id == "."
        || id == ".."
        || id.contains("..")
        || id.contains('/')
        || id.contains('\\')
        || id.contains(':')
        || id
            .chars()
            .any(|c| c.is_control() || matches!(c, '?' | '#' | '*' | '|' | '<' | '>' | '"' | '%'))
        || id.starts_with('.')
        || id.ends_with('.')
        || id.trim() != id
    {
        bail!("Unsafe extension id: {id:?}");
    }
    Ok(())
}
use dion_runtime::file_url::path_from_file_url;
use http_cache::CacheMode;
use reqwest_middleware::RequestBuilder;
use tokio::{
    fs::{self, copy, read_dir, remove_file, rename, write},
    sync::RwLock,
};

use crate::{extension::container::DionExtension, network::DionNetworkManager, proxy::Proxy};

#[cfg(feature = "type")]
use specta::Type;

#[derive(serde::Serialize, serde::Deserialize, Debug, Default, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
pub struct ExtensionMetadata {
    pub id: String,
    pub name: String,
    pub url: String,
    pub icon: String,
    #[cfg_attr(feature = "type", specta(optional))]
    pub desc: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub lang: Vec<String>,
    pub nsfw: bool,

    pub media_type: HashSet<MediaType>,
    #[serde(deserialize_with = "dion_runtime::data::extension::merge_extension_types")]
    pub extension_type: HashSet<ExtensionType>,

    #[cfg_attr(feature = "type", specta(optional))]
    pub repo: Option<String>,
    pub version: String,
    pub license: String,

    pub api_version: String,

    #[serde(default)]
    pub settings: HashMap<SettingKind, HashMap<String, Setting>>,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub permissions: Vec<Permission>,
}

impl ExtensionMetadata {
    pub fn is_compatible(&self) -> bool {
        match Version::parse(env!("CARGO_PKG_VERSION")) {
            Ok(version) => match VersionReq::parse(&self.api_version) {
                Ok(req) => req.matches(&version),
                Err(_) => false,
            },
            Err(_) => false,
        }
    }

    pub fn into_extension_data(self) -> ExtensionData {
        let compatible: bool = self.is_compatible();
        ExtensionData {
            id: self.id,
            name: self.name,
            url: self.url,
            icon: self.icon,
            desc: self.desc,
            author: self.authors,
            tags: self.tags,
            lang: self.lang,
            nsfw: self.nsfw,
            media_type: self.media_type,
            extension_type: self.extension_type,
            repo: self.repo,
            version: self.version,
            license: self.license,
            compatible,
            permissions: if self.permissions.is_empty() {
                None
            } else {
                Some(self.permissions.clone())
            },
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Default, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
struct RemoteExtensionMeta {
    path: String,
    extdata: ExtensionMetadata,
    /// Hex SHA-256 of the bundle at [Self::path]. Carried to the install
    /// location as a `#sha256=` fragment so the download can be verified.
    #[cfg_attr(feature = "type", specta(optional))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Default, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
struct DionRepoIndex {
    repo_index_version: u32,
    name: String,
    url: String,
    description: String,
    icon: String,
    #[cfg_attr(feature = "type", specta(optional))]
    content: Option<Vec<RemoteExtensionMeta>>,
}

impl DionRepoIndex {
    fn into_repo(self, url: String) -> ExtensionRepo {
        ExtensionRepo {
            remote_id: url,
            name: self.name,
            description: self.description,
            url: self.url,
        }
    }
    fn into_result(self, url: String) -> RemoteExtensionResult {
        let mut content: Vec<dion_runtime::data::extension_repo::RemoteExtension> = Vec::new();
        if let Some(exts) = self.content {
            for ext in exts {
                let extension_kinds: Vec<ExtensionKind> =
                    ext.extdata.extension_type.iter().map(Into::into).collect();
                // Only providers and source processors deal in media; other
                // kinds get an empty set (see RemoteExtension::media_type).
                let media_type = if extension_kinds.iter().any(|kind| {
                    matches!(
                        kind,
                        ExtensionKind::EntryProvider | ExtensionKind::SourceProcessor
                    )
                }) {
                    ext.extdata.media_type.clone()
                } else {
                    HashSet::new()
                };
                content.push(dion_runtime::data::extension_repo::RemoteExtension {
                    id: ext.extdata.id.clone(),
                    remote_id: format!(
                        "{}/{}{}",
                        url.rsplit_once("/").unwrap_or((&url, "")).0,
                        ext.path,
                        ext.sha256
                            .as_ref()
                            .map(|hash| format!("#{SHA256_FRAGMENT}{hash}"))
                            .unwrap_or_default()
                    ),
                    url: self.url.clone(),
                    name: ext.extdata.name.clone(),
                    cover: Some(Link {
                        url: ext.extdata.icon.clone(),
                        ..Default::default()
                    }),
                    version: ext.extdata.version.clone(),
                    compatible: ext.extdata.is_compatible(),
                    permissions: if ext.extdata.permissions.is_empty() {
                        None
                    } else {
                        Some(ext.extdata.permissions.clone())
                    },
                    authors: ext.extdata.authors.clone(),
                    lang: ext.extdata.lang.clone(),
                    tags: ext.extdata.tags.clone(),
                    nsfw: ext.extdata.nsfw,
                    media_type,
                    extension_kinds,
                });
            }
        }
        RemoteExtensionResult {
            content,
            hasnext: Some(false),
            length: None,
        }
    }
}

/// Module specifiers taken by the runtime itself: the extension's own module and the built-in modules.
const RESERVED_MODULE_NAMES: &[&str] = &[
    "extension",
    "network",
    "parse",
    "convert",
    "permission",
    "auth",
    "setting",
    "action",
    "store",
    "cache",
    "filesystem",
    "metadata",
    "library",
];

/// An ES module the embedding adapter makes importable (by `name`) from every
/// extension it loads, next to the built-in modules (`network`, `parse`, ...).
/// Adapters for foreign extension formats use this to ship their runtime
/// shim once instead of bundling it into each generated extension.
#[derive(Debug, Clone)]
pub struct HostModule {
    pub name: String,
    pub source: Arc<str>,
}

impl HostModule {
    pub fn new(name: impl Into<String>, source: impl Into<Arc<str>>) -> Self {
        Self {
            name: name.into(),
            source: source.into(),
        }
    }
}

pub struct DionExtensionAdapter {
    pub(crate) network: DionNetworkManager,
    pub(crate) client: Box<dyn AdapterClient>,
    pub(crate) proxy: Arc<RwLock<Proxy>>,
    pub(crate) host_modules: Arc<[HostModule]>,
}

impl DionExtensionAdapter {
    pub async fn new(client: Box<dyn AdapterClient>) -> Result<Self> {
        Self::with_host_modules(client, Vec::new()).await
    }

    pub async fn with_host_modules(
        client: Box<dyn AdapterClient>,
        host_modules: Vec<HostModule>,
    ) -> Result<Self> {
        let path = client
            .get_path()
            .await
            .context("Failed to get Extension Path")?;
        for module in &host_modules {
            if RESERVED_MODULE_NAMES.contains(&module.name.as_str()) {
                bail!("Host module name {:?} is reserved", module.name);
            }
        }
        Ok(DionExtensionAdapter {
            network: DionNetworkManager::new(path.into())?,
            proxy: Proxy::new().await,
            client,
            host_modules: host_modules.into(),
        })
    }

    pub async fn install_source(&self, source: String) -> Result<Box<dyn Extension>> {
        let path = PathBuf::from(
            self.client
                .get_path()
                .await
                .context("Failed to get Extension Path")?,
        );
        let manifest = peek_manifest_string(&source)?;
        validate_id(&manifest.id)?;
        let staged = staged_install_path(&path, &manifest.id);
        write(&staged, source).await?;
        self.commit_install(staged, path.join(format!("{}.dion.js", manifest.id)))
            .await
    }

    /// The manifest of the extension stored under `id`, if any. Lookups
    /// follow the file system, so on Windows an id differing only in case
    /// finds the same file an install would overwrite.
    pub async fn installed_manifest(&self, id: &str) -> Result<Option<ExtensionData>> {
        validate_id(id)?;
        let path = PathBuf::from(
            self.client
                .get_path()
                .await
                .context("Failed to get Extension Path")?,
        )
        .join(format!("{id}.dion.js"));
        if !fs::try_exists(&path).await.unwrap_or(false) {
            return Ok(None);
        }
        peek_manifest(path).await.map(Some)
    }
}

const SHA256_FRAGMENT: &str = "sha256=";

fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Plain http is allowed only for local development servers.
fn is_loopback_host(url: &reqwest::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn peek_manifest_string(contents: &str) -> Result<ExtensionData> {
    let first_line = contents
        .lines()
        .next()
        .ok_or_else(|| anyhow!("Extension file is empty"))?;
    let metadata_str = first_line
        .strip_prefix("//")
        .ok_or_else(|| anyhow!("Single File Extensions must start with '//' on the first line"))?;
    let data: ExtensionMetadata = serde_json::from_str(metadata_str)
        .context("Failed to parse ExtensionData from metadata comment")?;

    Ok(data.into_extension_data())
}

async fn peek_manifest(path: impl AsRef<Path>) -> Result<ExtensionData> {
    let contents: String = String::from_utf8(fs::read(path).await?)?;
    peek_manifest_string(&contents)
}

async fn create_extension(
    path: PathBuf,
    manager: &DionExtensionAdapter,
) -> Result<Box<DionExtension>> {
    let res = DionExtension::create(path, manager).await?;
    Ok(Box::new(res))
}

fn staged_install_path(extension_dir: &Path, id: &str) -> PathBuf {
    extension_dir.join(format!("{id}.dion.js.installing"))
}

impl DionExtensionAdapter {
    fn get_uncached(&self, url: &str) -> RequestBuilder {
        self.network
            .nclient
            .get(url)
            .with_extension(CacheMode::NoStore)
    }

    async fn commit_install(&self, staged: PathBuf, target: PathBuf) -> Result<Box<dyn Extension>> {
        let installed: Result<DionExtension> = async {
            let mut extension = DionExtension::create(staged.clone(), self)
                .await
                .context("Failed to load Extension")?;
            rename(&staged, &target)
                .await
                .context("Failed to replace the installed Extension")?;
            extension.path = target;
            Ok(extension)
        }
        .await;
        if installed.is_err() {
            remove_file(&staged).await.ok();
        }
        Ok(Box::new(installed?))
    }
}

#[async_trait::async_trait()]
impl Adapter for DionExtensionAdapter {
    async fn get_extensions(&self) -> Result<Vec<Box<dyn Extension>>> {
        let path = self
            .client
            .get_path()
            .await
            .context("Failed to get Extension Path")?;
        let path = PathBuf::from(path);
        let mut dir = read_dir(path).await.context("Failed to read directory")?;
        let mut ret: Vec<Box<dyn Extension>> = Vec::new();
        while let Some(file) = dir
            .next_entry()
            .await
            .context("Failed to get next Entry in Directory")?
        {
            if !file
                .file_name()
                .into_string()
                .is_ok_and(|str| str.ends_with(".dion.js"))
            {
                continue;
            }
            let res = create_extension(file.path(), self).await;
            match res {
                Ok(val) => ret.push(val),
                Err(err) => error!("Failed to load extension at {:?}: {:?}", file.path(), err),
            }
        }
        Ok(ret)
    }

    async fn install(&self, url: &str) -> Result<Box<dyn Extension>> {
        match url {
            location if location.starts_with("http://") || location.starts_with("https://") => {
                let mut parsed = reqwest::Url::parse(location)?;
                if parsed.scheme() == "http" && !is_loopback_host(&parsed) {
                    bail!("Refusing to install an extension over plain http: {location}");
                }
                let expected = parsed
                    .fragment()
                    .and_then(|fragment| fragment.strip_prefix(SHA256_FRAGMENT))
                    .map(str::to_ascii_lowercase);
                parsed.set_fragment(None);
                let res = self.get_uncached(parsed.as_str()).send().await?;
                let res = res.error_for_status()?;
                let body = crate::http::read_body(res, crate::http::MAX_DOWNLOAD_BYTES).await?;
                if let Some(expected) = expected {
                    let actual = sha256_hex(&body);
                    if actual != expected {
                        bail!(
                            "Extension download from {parsed} does not match the repository \
                             (sha256 {actual}, expected {expected})"
                        );
                    }
                }
                let body = String::from_utf8(body).context("Extension is not valid UTF-8")?;
                self.install_source(body).await
            }
            location if location.starts_with("file://") => {
                let path = path_from_file_url(location)
                    .ok_or(anyhow!("Malformed file location: {location}"))?;
                if !path.is_absolute() {
                    bail!(
                        "Malformed file location: {location}, Please only provide absolute file locations"
                    )
                }
                let manifest = peek_manifest(&path).await?;
                validate_id(&manifest.id)?;
                let extpath = PathBuf::from(
                    self.client
                        .get_path()
                        .await
                        .context("Failed to get Extension Path")?,
                );
                let staged = staged_install_path(&extpath, &manifest.id);
                copy(&path, &staged).await.with_context(|| {
                    format!("Failed to copy Extension from {path:?} to {staged:?}")
                })?;
                self.commit_install(staged, extpath.join(format!("{}.dion.js", manifest.id)))
                    .await
            }
            _ => {
                bail!("Unknown protocol: {url}")
            }
        }
    }

    async fn uninstall(&self, ext: &Box<dyn Extension>) -> Result<()> {
        let data = ext.get_data().read().await;
        let id = &data.data.id;
        validate_id(id)?;
        let path = self
            .client
            .get_path()
            .await
            .context("Failed to get Extension Path")?;
        let path = PathBuf::from(path);
        let extpath = path.join(format!("{}.dion.js", id));
        if let Ok(peek) = peek_manifest(&extpath).await
            && peek.id == *id
        {
            remove_file(extpath).await?;
            return Ok(());
        }
        let mut dir = read_dir(path).await.context("Failed to read directory")?;
        while let Some(file) = dir
            .next_entry()
            .await
            .context("Failed to get next Entry in Directory")?
        {
            if !file
                .file_name()
                .into_string()
                .is_ok_and(|str| str.ends_with(".dion.js"))
            {
                continue;
            }
            let path = file.path();
            let peek = peek_manifest(&path).await;
            if let Ok(peek) = peek
                && peek.id == *id
            {
                remove_file(path).await?;
                return Ok(());
            }
        }
        Err(anyhow!("Couldnt find Extension with id {id}"))
    }

    async fn get_remote_extension(
        &self,
        repo: &ExtensionRepo,
        extension_id: String,
    ) -> Result<Option<RemoteExtension>> {
        let remote = self.browse_repo(repo, 0).await?;
        Ok(remote
            .content
            .into_iter()
            .find(|ext| ext.id == extension_id))
    }

    async fn get_repo(&self, url: &str) -> Result<ExtensionRepo> {
        let res = self.get_uncached(url).send().await?;
        let body = crate::http::read_body(res, crate::http::MAX_DOWNLOAD_BYTES).await?;
        let res: DionRepoIndex = serde_json::from_slice(&body)?;
        Ok(res.into_repo(url.to_string()))
    }

    async fn browse_repo(&self, repo: &ExtensionRepo, _page: i32) -> Result<RemoteExtensionResult> {
        let res = self.get_uncached(&repo.remote_id).send().await?;
        let body = crate::http::read_body(res, crate::http::MAX_DOWNLOAD_BYTES).await?;
        let res: DionRepoIndex = serde_json::from_slice(&body)?;
        Ok(res.into_result(repo.remote_id.clone()))
    }
}
