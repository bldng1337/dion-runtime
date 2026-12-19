//! MihonAdapter - Implements the Adapter trait for Mihon/Tachiyomi extensions
//!
//! This adapter loads and executes Mihon/Tachiyomi Android extensions (APK files).
//!
//! # Platform Support
//!
//! - **Desktop**: Embeds a JVM with the compat JAR classpath, converts APK DEX to JAR
//!   via dex2jar, and loads extensions through URLClassLoader.
//!
//! - **Android**: Attaches to the existing ART/Dalvik VM, loads extensions directly
//!   from APK using native PathClassLoader. No compat JAR or dex2jar needed.

use anyhow::{bail, Context, Result};
use async_trait::async_trait;
use dion_runtime::{
    client_data::AdapterClient,
    data::{
        extension::ExtensionType,
        extension_repo::{ExtensionRepo, RemoteExtension, RemoteExtensionResult},
        source::MediaType,
    },
    extension::{Adapter, Extension},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::extension::MihonExtension;
use crate::jni::{JvmHandle, MihonBridge};
use crate::repo;

/// Embedded mihon-compat.jar - built by build.rs and embedded at compile time.
/// Only used on desktop platforms; on Android, native class loading is used.
#[cfg(not(target_os = "android"))]
const MIHON_COMPAT_JAR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mihon-compat.jar"));

/// Metadata stored alongside extension JARs
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExtensionMeta {
    class_name: String,
    package_name: String,
    version: String,
    nsfw: bool,
    /// Absolute path to the extracted extension icon file, if any.
    /// Persisted in the sidecar JSON so `get_extensions` can rebuild the
    /// `file://` icon URL without re-parsing the APK.
    #[serde(default)]
    icon_path: Option<String>,
}

/// Mihon/Tachiyomi extension adapter for dion-runtime
pub struct MihonAdapter {
    /// Client provided by host application
    client: Box<dyn AdapterClient>,

    /// JVM handle (kept for lifetime management)
    #[allow(dead_code)]
    jvm: Arc<JvmHandle>,

    /// JNI bridge for calling Kotlin code
    bridge: Arc<MihonBridge>,

    /// Map from extension ID to its JAR/APK path (for artifact cleanup on uninstall)
    extension_jar_paths: RwLock<HashMap<String, PathBuf>>,

    /// Map from extension ID to its Android package name (so uninstall can
    /// persist a hidden-packages entry even when the artifact it points at
    /// is a system-installed APK).
    extension_packages: RwLock<HashMap<String, String>>,

    /// Base path for extension storage
    base_path: PathBuf,

    /// In-memory cache for fetched repo indexes, keyed by index URL.
    /// Avoids re-downloading the (potentially large) `index.pb` / legacy
    /// `index.min.json` on every `browse_repo` / `get_remote_extension` call.
    /// With the fetch time: entries expire after `REPO_INDEX_TTL` so repo
    /// updates (new versions) are picked up without restarting the app.
    repo_index_cache: RwLock<HashMap<String, (std::time::Instant, Arc<repo::RepoIndex>)>>,
}

impl MihonAdapter {
    /// Create a new MihonAdapter
    ///
    /// # Arguments
    /// * `client` - AdapterClient implementation from host application
    ///
    /// # Errors
    /// Returns error if:
    /// - Cannot get storage path from client
    /// - JVM initialization fails (desktop: check JAVA_HOME; Android: check ndk_context)
    /// - mihon-compat.jar extraction fails (desktop only)
    pub async fn new(client: Box<dyn AdapterClient>) -> Result<Self> {
        // Get base path from client
        let base_path = PathBuf::from(
            client
                .get_path()
                .await
                .context("Failed to get adapter path")?,
        );

        // Ensure jars directory exists (used for extension storage on all platforms)
        let jars_dir = base_path.join("jars");
        tokio::fs::create_dir_all(&jars_dir)
            .await
            .context("Failed to create jars directory")?;

        // Initialize JVM (platform-specific)
        let jvm = Arc::new(Self::create_jvm(&base_path).await?);

        let bridge = Arc::new(MihonBridge::new(jvm.clone()));

        // Initialize the bridge with the extensions directory.
        // On Android, this also sets the Android Context via ndk_context.
        // Blocking JNI work; kept off the async worker threads.
        let jars_dir_str = jars_dir
            .to_str()
            .context("Invalid jars directory path")?
            .to_owned();
        let init_bridge = bridge.clone();
        tokio::task::spawn_blocking(move || init_bridge.initialize(&jars_dir_str))
            .await
            .context("MihonBridge initialization panicked")?
            .context("Failed to initialize MihonBridge")?;

        Ok(Self {
            client,
            jvm,
            bridge,
            extension_jar_paths: RwLock::new(HashMap::new()),
            extension_packages: RwLock::new(HashMap::new()),
            base_path,
            repo_index_cache: RwLock::new(HashMap::new()),
        })
    }

    /// Create the JVM handle, platform-specific.
    ///
    /// - **Desktop**: Creates an embedded JVM with the compat JAR on the classpath.
    ///   The compat JAR is extracted from the binary at runtime.
    ///
    /// - **Android**: Attaches to the existing ART/Dalvik VM via ndk_context.
    ///   No compat JAR is needed because native Android class loading is used.
    #[cfg(not(target_os = "android"))]
    async fn create_jvm(base_path: &Path) -> Result<JvmHandle> {
        let compat_jar = base_path.join("mihon-compat.jar");

        // Extract embedded compat JAR if not present or outdated
        Self::ensure_compat_jar(&compat_jar).await?;

        // Initialize JVM with the compat JAR on the classpath. Loading the
        // JVM blocks for a long time; keep it off the async workers.
        tokio::task::spawn_blocking(move || JvmHandle::new(&compat_jar))
            .await
            .context("JVM initialization panicked")?
            .context("Failed to initialize JVM")
    }

    #[cfg(target_os = "android")]
    async fn create_jvm(_base_path: &Path) -> Result<JvmHandle> {
        // On Android, attach to the existing ART/Dalvik VM.
        // The compat JAR is not needed — Android provides native class loading
        // via PathClassLoader and the compat-android AAR handles bridging.
        log::info!("Android platform: attaching to existing JVM (no compat JAR needed)");
        JvmHandle::new()
    }

    /// Find or extract the mihon-compat.jar (desktop only).
    ///
    /// The JAR is embedded in the binary at compile time and extracted at runtime.
    /// The MIHON_COMPAT_JAR environment variable can override this behavior.
    #[cfg(not(target_os = "android"))]
    async fn ensure_compat_jar(target_path: &Path) -> Result<()> {
        // Compile-time digest of the embedded JAR (length + FNV-1a checksum),
        // emitted by build.rs. Comparing this against a sidecar written next to
        // the extracted JAR lets us detect a stale on-disk copy and re-extract
        // the newly embedded JAR after a rebuild. The previous implementation
        // only checked that the file was larger than 1000 bytes, so an updated
        // binary would keep running the old Kotlin code forever.
        let embedded_len: usize = env!("MIHON_COMPAT_JAR_LEN")
            .parse()
            .expect("MIHON_COMPAT_JAR_LEN must be set by build script");
        let embedded_checksum = u64::from_str_radix(env!("MIHON_COMPAT_JAR_CHECKSUM"), 16)
            .expect("MIHON_COMPAT_JAR_CHECKSUM must be set by build script");
        let embedded_tag = format!("{}:{:016x}", embedded_len, embedded_checksum);

        let sidecar = target_path.with_extension("version");

        // --- MIHON_COMPAT_JAR environment override (development only) ---
        // When the override is set, always (re)copy the external JAR unless the
        // cached copy already came from the exact same path.
        if let Ok(env_path) = std::env::var("MIHON_COMPAT_JAR") {
            let env_tag = format!("env:{}", env_path);
            if Self::sidecar_matches(&sidecar, &env_tag).await && target_path.exists() {
                return Ok(());
            }
            let path = PathBuf::from(&env_path);
            if path.exists() {
                log::info!("Using mihon-compat.jar from MIHON_COMPAT_JAR: {:?}", path);
                tokio::fs::copy(&path, target_path)
                    .await
                    .context("Failed to copy mihon-compat.jar from MIHON_COMPAT_JAR")?;
                Self::write_sidecar(&sidecar, &env_tag).await?;
                return Ok(());
            }
            log::warn!("MIHON_COMPAT_JAR set but file not found: {:?}", path);
            // Fall through to embedded extraction below.
        }

        // --- Embedded JAR ---
        // Reuse the cached copy only if its recorded digest matches the
        // embedded one. A missing/old sidecar (e.g. after a rebuild, or when
        // upgrading from a version that didn't write one) forces re-extraction.
        if Self::sidecar_matches(&sidecar, &embedded_tag).await && target_path.exists() {
            return Ok(());
        }

        // Verify embedded JAR is valid (starts with ZIP magic bytes PK\x03\x04)
        if MIHON_COMPAT_JAR.len() < 4 || MIHON_COMPAT_JAR[0..4] != [0x50, 0x4B, 0x03, 0x04] {
            bail!(
                "Embedded mihon-compat.jar is not a valid JAR file. \
                 The JAR may not have been built during compilation. \
                 Please ensure Gradle is available and run: \
                 cd rust/mihon/compat && gradle shadowJar, \
                 then rebuild the Rust project."
            );
        }

        // Extract embedded JAR to target path, then write the sidecar *after*
        // the JAR so a crash never leaves a sidecar pointing at a partial file.
        log::info!(
            "Extracting embedded mihon-compat.jar ({} bytes) to {:?} \
             (cached copy was missing or stale)",
            MIHON_COMPAT_JAR.len(),
            target_path
        );
        tokio::fs::write(target_path, MIHON_COMPAT_JAR)
            .await
            .context("Failed to write embedded mihon-compat.jar")?;
        Self::write_sidecar(&sidecar, &embedded_tag).await?;

        Ok(())
    }

    /// Return true if the sidecar file's tag matches `expected`.
    #[cfg(not(target_os = "android"))]
    async fn sidecar_matches(sidecar: &Path, expected: &str) -> bool {
        match tokio::fs::read_to_string(sidecar).await {
            Ok(contents) => contents.trim() == expected,
            Err(_) => false,
        }
    }

    /// Write the digest tag to the sidecar file alongside the extracted JAR.
    #[cfg(not(target_os = "android"))]
    async fn write_sidecar(sidecar: &Path, tag: &str) -> Result<()> {
        tokio::fs::write(sidecar, tag.as_bytes())
            .await
            .with_context(|| format!("Failed to write sidecar {:?}", sidecar))?;
        Ok(())
    }

    /// Get metadata file path for a JAR
    fn get_meta_path(jar_path: &Path) -> PathBuf {
        jar_path.with_extension("json")
    }

    /// Load metadata for a JAR file
    async fn load_meta(jar_path: &Path) -> Result<Option<ExtensionMeta>> {
        let meta_path = Self::get_meta_path(jar_path);
        if !meta_path.exists() {
            return Ok(None);
        }

        let contents = tokio::fs::read_to_string(&meta_path)
            .await
            .context("Failed to read metadata file")?;
        let meta: ExtensionMeta =
            serde_json::from_str(&contents).context("Failed to parse metadata file")?;
        Ok(Some(meta))
    }

    /// Save metadata for a JAR file
    async fn save_meta(jar_path: &Path, meta: &ExtensionMeta) -> Result<()> {
        let meta_path = Self::get_meta_path(jar_path);
        let contents =
            serde_json::to_string_pretty(meta).context("Failed to serialize metadata")?;
        tokio::fs::write(&meta_path, contents)
            .await
            .context("Failed to write metadata file")?;
        Ok(())
    }

    /// Path of the persisted list of packages the user uninstalled even
    /// though they are (also) installed as system apps. Without this,
    /// every `get_extensions` re-discovers those APKs via the Android
    /// PackageManager and "uninstalled" extensions reappear after restart.
    fn hidden_packages_path(base_path: &Path) -> PathBuf {
        base_path.join("hidden_packages.json")
    }

    async fn load_hidden_packages(base_path: &Path) -> HashSet<String> {
        let Ok(contents) = tokio::fs::read_to_string(Self::hidden_packages_path(base_path)).await
        else {
            return HashSet::new();
        };
        serde_json::from_str(&contents).unwrap_or_default()
    }

    async fn persist_hidden_packages(base_path: &Path, hidden: &HashSet<String>) -> Result<()> {
        let contents =
            serde_json::to_string_pretty(hidden).context("Failed to serialize hidden packages")?;
        tokio::fs::write(Self::hidden_packages_path(base_path), contents)
            .await
            .context("Failed to write hidden packages file")?;
        Ok(())
    }

    /// Marks a package as hidden: PackageManager-discovered copies of it are
    /// skipped by `get_extensions` until it is installed through the runtime
    /// again.
    async fn hide_package(&self, package: &str) -> Result<()> {
        let mut hidden = Self::load_hidden_packages(&self.base_path).await;
        if hidden.insert(package.to_string()) {
            Self::persist_hidden_packages(&self.base_path, &hidden).await?;
        }
        Ok(())
    }

    /// Removes a package from the hidden list (called after a runtime
    /// install of the same package).
    async fn unhide_package(&self, package: &str) -> Result<()> {
        let mut hidden = Self::load_hidden_packages(&self.base_path).await;
        if hidden.remove(package) {
            Self::persist_hidden_packages(&self.base_path, &hidden).await?;
        }
        Ok(())
    }

    /// Fetch a Mihon extension repo index and resolve it to its store and
    /// extension list, caching the result in memory so repeated calls
    /// (pagination, lookups) don't re-download the potentially large file.
    ///
    /// Mirrors tsundoku's `ExtensionStoreService`: the payload format
    /// (protobuf store, JSON store, `repo.json`, or legacy `index.min.json`)
    /// is sniffed from the response, following redirects to `repo.json` /
    /// `index_v2` as needed.
    async fn fetch_repo_index(&self, index_url: &str) -> Result<Arc<repo::RepoIndex>> {
        // Fast path: already cached.
        if let Some((fetched, cached)) = self.repo_index_cache.read().await.get(index_url) {
            if fetched.elapsed() < REPO_INDEX_TTL {
                return Ok(cached.clone());
            }
        }

        // Slow path: download + parse.
        let index = Arc::new(
            repo::fetch_repo(index_url)
                .await
                .with_context(|| format!("Failed to fetch/parse repo index from {index_url}"))?,
        );
        self.repo_index_cache.write().await.insert(
            index_url.to_string(),
            (std::time::Instant::now(), index.clone()),
        );
        Ok(index)
    }

    async fn blocking_bridge<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&MihonBridge) -> Result<T> + Send + 'static,
    {
        let bridge = self.bridge.clone();
        tokio::task::spawn_blocking(move || f(&bridge))
            .await
            .context("Bridge call task panicked")?
    }

    /// Load extension from a JAR file (desktop) or APK file (Android).
    ///
    /// On desktop, `jar_path` points to a converted JAR from dex2jar.
    /// On Android, `jar_path` points directly to the APK file.
    async fn load_extension_from_jar(
        &self,
        jar_path: &Path,
        class_name: &str,
        meta: Option<&ExtensionMeta>,
    ) -> Result<Vec<Box<dyn Extension>>> {
        let jar_path_str = jar_path
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid JAR path"))?
            .to_string();

        // Load extension via JNI (platform-specific bridge handles the details)
        let class = class_name.to_string();
        let source_ids = self
            .blocking_bridge(move |bridge| bridge.load_extension(&jar_path_str, &class))
            .await?;

        if source_ids.is_empty() {
            log::warn!("No sources found in extension: {:?}", jar_path);
            return Ok(Vec::new());
        }

        let mut extensions = Vec::new();

        for source_id in source_ids {
            // Get source info
            let (source_info, source_type) = self
                .blocking_bridge(move |bridge| {
                    Ok((
                        bridge.get_source_info(source_id)?,
                        bridge.get_source_type(source_id)?,
                    ))
                })
                .await?;

            // Build ExtensionData
            let mut media_types = HashSet::new();
            media_types.insert(match source_type.as_str() {
                "manga" => MediaType::Comic,
                "anime" => MediaType::Video,
                "novel" => MediaType::Book,
                _ => MediaType::Unknown,
            });

            let mut extension_types = HashSet::new();
            extension_types.insert(ExtensionType::EntryProvider {
                has_search: true,
                has_sources: true,
            });

            // Resolve the icon URL. Prefer a `file://` URL pointing at the
            // icon extracted from the APK during install (the host image
            // loader can resolve it directly); fall back to the legacy
            // `mihon://icon/{id}` placeholder when no icon was extracted.
            let icon = meta
                .and_then(|m| m.icon_path.as_ref())
                .map(|p| format!("file://{}", p))
                .unwrap_or_else(|| format!("mihon://icon/{}", source_id));

            let ext_data = dion_runtime::data::extension::ExtensionData {
                id: format!("mihon:{}", source_id),
                name: source_info.name.clone(),
                url: source_info.base_url.clone().unwrap_or_default(),
                icon,
                desc: None,
                author: Vec::new(),
                tags: Vec::new(),
                lang: vec![source_info.lang.clone()],
                nsfw: meta.map(|m| m.nsfw).unwrap_or(false),
                media_type: media_types,
                extension_type: extension_types,
                repo: None,
                version: meta
                    .map(|m| m.version.clone())
                    .unwrap_or_else(|| "1.0.0".to_string()),
                license: String::new(),
                compatible: true,
                permissions: None,
            };

            // Get ExtensionClient from host
            let ext_client = self
                .client
                .get_extension_client(ext_data.clone())
                .await
                .context("Failed to get ExtensionClient")?;

            // Create MihonExtension
            let mut ext = MihonExtension::new(
                source_id,
                &source_type,
                ext_data,
                ext_client,
                self.bridge.clone(),
            )
            .await?;

            // Load the search filter definitions and populate the settings
            // store with the configurable preferences right away. Hosts read
            // preferences back via get_settings/get_setting_ids and get the
            // filters with each browse/search result — none of them call
            // Extension::reload themselves, so without this neither would be
            // visible in the UI. A failure here only means missing settings;
            // the extension stays usable.
            if let Err(e) = ext.reload().await {
                log::warn!(
                    "Failed to load filters/preferences for source {}: {e:#}",
                    source_id
                );
            }

            // Track extension -> jar_path mapping for cleanup during uninstall
            self.extension_jar_paths
                .write()
                .await
                .insert(format!("mihon:{}", source_id), jar_path.to_path_buf());
            // And the package name, so uninstall can hide system-installed
            // copies of the same package (see `hide_package`).
            if let Some(meta) = meta {
                self.extension_packages
                    .write()
                    .await
                    .insert(format!("mihon:{}", source_id), meta.package_name.clone());
            }

            extensions.push(Box::new(ext) as Box<dyn Extension>);
        }

        Ok(extensions)
    }
}

#[async_trait]
impl Adapter for MihonAdapter {
    /// Get all installed extensions
    async fn get_extensions(&self) -> Result<Vec<Box<dyn Extension>>> {
        let jars_dir = self.base_path.join("jars");
        let mut extensions = Vec::new();

        // Collect extension candidates: (jar_path, class_name, metadata)
        // Keyed by package_name for deduplication.
        // System-installed extensions are added first (lower priority),
        // then private extensions from jars/ overwrite them (higher priority).
        let mut candidates: HashMap<String, (PathBuf, String, Option<ExtensionMeta>)> =
            HashMap::new();

        // On Android, discover system-installed extensions first (lower priority).
        // These are APKs installed via the system package manager that declare
        // the "tachiyomi.extension" feature.
        #[cfg(target_os = "android")]
        {
            // Packages the user uninstalled stay uninstalled: without this
            // filter, PackageManager discovery would resurrect them on every
            // restart (their APK lives outside our storage and cannot be
            // deleted).
            let hidden = Self::load_hidden_packages(&self.base_path).await;
            match self
                .blocking_bridge(|bridge| bridge.get_installed_extensions())
                .await
            {
                Ok(installed) => {
                    log::info!("Found {} system-installed extension(s)", installed.len());
                    for ext in installed {
                        if hidden.contains(&ext.metadata.package_name) {
                            log::info!(
                                "Skipping hidden (uninstalled) system extension {}",
                                ext.metadata.package_name
                            );
                            continue;
                        }
                        // Carry the metadata returned by the bridge (version,
                        // nsfw flag, extracted icon path) so installed
                        // extensions show up with the correct details and icon
                        // instead of placeholder values.
                        let meta = ExtensionMeta {
                            class_name: ext.class_name.clone(),
                            package_name: ext.metadata.package_name.clone(),
                            version: ext.metadata.version_name.clone(),
                            nsfw: ext.metadata.nsfw,
                            icon_path: ext.icon_path.clone(),
                        };
                        candidates.insert(
                            meta.package_name.clone(),
                            (PathBuf::from(&ext.jar_path), ext.class_name, Some(meta)),
                        );
                    }
                }
                Err(e) => {
                    log::warn!("Failed to query system-installed extensions: {:?}", e);
                }
            }
        }

        // Scan jars directory for privately installed extensions (higher priority).
        // These overwrite any system-installed extension with the same package name.
        if jars_dir.exists() {
            let mut entries = tokio::fs::read_dir(&jars_dir)
                .await
                .context("Failed to read jars directory")?;

            while let Some(entry) = entries.next_entry().await? {
                let path = entry.path();
                // On desktop: look for .jar files; on Android: look for .apk files
                let expected_ext = if cfg!(target_os = "android") {
                    "apk"
                } else {
                    "jar"
                };
                let is_valid = path.extension().is_some_and(|e| e == expected_ext);

                if is_valid {
                    // Try to load metadata from sidecar file
                    match Self::load_meta(&path).await {
                        Ok(Some(meta)) => {
                            candidates.insert(
                                meta.package_name.clone(),
                                (path, meta.class_name.clone(), Some(meta)),
                            );
                        }
                        Ok(None) => {
                            // Attempt to recover metadata from the artifact directly
                            // rather than skipping and orphaning a valid extension.
                            #[cfg(target_os = "android")]
                            {
                                // On Android, the file is an APK — parse its
                                // AndroidManifest.xml to recover package, class, etc.
                                let apk = path.clone();
                                let parsed = tokio::task::spawn_blocking(move || {
                                    crate::apk::MihonExtensionMetadata::from_apk(&apk)
                                })
                                .await
                                .map_err(anyhow::Error::from)
                                .and_then(|result| result);
                                match parsed {
                                    Ok(native_meta) => {
                                        log::info!("Recovered metadata from APK for {:?}", path);
                                        // Auto-save sidecar so we don't have to re-parse next time
                                        let recovered = ExtensionMeta {
                                            class_name: native_meta.entry_class.clone(),
                                            package_name: native_meta.package.clone(),
                                            version: native_meta.version_name.clone(),
                                            nsfw: native_meta.nsfw,
                                            icon_path: None,
                                        };
                                        if let Err(e) = Self::save_meta(&path, &recovered).await {
                                            log::warn!(
                                                "Failed to save recovered metadata: {:?}",
                                                e
                                            );
                                        }
                                        candidates.insert(
                                            recovered.package_name.clone(),
                                            (path, recovered.class_name.clone(), Some(recovered)),
                                        );
                                    }
                                    Err(e) => {
                                        log::warn!(
                                            "No metadata file for {:?} and failed to extract from APK: {:?}",
                                            path, e
                                        );
                                    }
                                }
                            }
                            #[cfg(not(target_os = "android"))]
                            {
                                // On desktop the file is a converted JAR — we cannot
                                // recover the Android manifest metadata from it. This
                                // should only happen if the sidecar was manually deleted
                                // after a proper install.
                                log::warn!("No metadata file for {:?}, skipping (desktop JARs require sidecar metadata)", path);
                            }
                        }
                        Err(e) => {
                            log::error!("Failed to load metadata for {:?}: {:?}", path, e);
                        }
                    }
                }
            }
        }

        // Early return if no candidates found
        if candidates.is_empty() {
            return Ok(extensions);
        }

        // Load each unique extension
        for (_pkg_name, (path, class_name, meta)) in candidates {
            // Ensure the APK file is read-only before loading (Android 14+ W^X enforcement)
            #[cfg(target_os = "android")]
            {
                if let Ok(metadata) = std::fs::metadata(&path) {
                    let mut perms = metadata.permissions();
                    if !perms.readonly() {
                        perms.set_readonly(true);
                        tokio::fs::set_permissions(&path, perms).await.ok();
                    }
                }
            }

            match self
                .load_extension_from_jar(&path, &class_name, meta.as_ref())
                .await
            {
                Ok(exts) => extensions.extend(exts),
                Err(e) => log::error!("Failed to load {:?}: {:?}", path, e),
            }
        }

        Ok(extensions)
    }

    /// Install extension from URL (APK file).
    ///
    /// On desktop, this converts the APK DEX to JAR via dex2jar.
    /// On Android, the APK is used directly — only metadata is extracted.
    async fn install(&self, url: &str) -> Result<Box<dyn Extension>> {
        const MAX_APK_BYTES: usize = 128 * 1024 * 1024;
        // Download APK
        let apk_bytes = if let Some(path) = dion_runtime::file_url::path_from_file_url(url) {
            // Local file
            tokio::fs::read(path)
                .await
                .context("Failed to read local APK")?
        } else {
            // Remote URL
            let response = crate::repo::http_client()
                .get(url)
                .send()
                .await
                .context("Failed to download APK")?;
            let status = response.status();
            if !status.is_success() {
                bail!("Failed to download APK: HTTP {}", status);
            }
            crate::repo::read_body(response, MAX_APK_BYTES)
                .await
                .context("Failed to read APK bytes")?
        };

        // Write to temp file
        // The counter keeps installs started within the same millisecond
        // from writing one file.
        static TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let temp_apk = self.base_path.join(format!(
            "temp_{}_{}.apk",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
            TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let temp_apk_path = temp_apk
            .to_str()
            .context("Temp APK path is not valid UTF-8")?
            .to_string();
        tokio::fs::write(&temp_apk, &apk_bytes)
            .await
            .context("Failed to write temp APK")?;

        // The package name comes from the APK manifest and names files under
        // `jars/`; a crafted one (`../../x`) would escape that directory. The
        // desktop bridge writes and deletes files by that name, so it is
        // checked on the manifest before the bridge sees the APK.
        let native_package = {
            let temp_apk = temp_apk.clone();
            tokio::task::spawn_blocking(move || {
                let meta = crate::apk::MihonExtensionMetadata::from_apk(&temp_apk)?;
                validate_package_name(&meta.package)?;
                if !meta.is_compatible() {
                    bail!("Unsupported extension lib version {:?}", meta.lib_version);
                }
                Ok::<_, anyhow::Error>(meta.package)
            })
            .await
            .map_err(anyhow::Error::from)
            .and_then(|result| result)
        };
        let native_package = match native_package {
            Ok(package) => package,
            Err(err) => {
                tokio::fs::remove_file(&temp_apk).await.ok();
                return Err(err.context("Failed to read the APK manifest"));
            }
        };

        // Install extension via JNI bridge.
        // On desktop: APK -> JAR conversion (dex2jar).
        // On Android: metadata extraction only (APK path returned as-is).
        let install_result = match self
            .blocking_bridge(move |bridge| bridge.install_extension(&temp_apk_path))
            .await
        {
            Ok(result) => result,
            Err(err) => {
                tokio::fs::remove_file(&temp_apk).await.ok();
                return Err(err);
            }
        };
        if install_result.metadata.package_name != native_package {
            tokio::fs::remove_file(&temp_apk).await.ok();
            bail!(
                "Bridge reported package {:?}, but the manifest declares {:?}",
                install_result.metadata.package_name,
                native_package
            );
        }

        // On desktop, the temp APK is converted to a JAR. On Android, the APK is kept.
        // Clean up temp APK only on desktop (on Android, the bridge returns the APK path).
        #[cfg(not(target_os = "android"))]
        {
            tokio::fs::remove_file(&temp_apk).await.ok();
        }

        // The jarPath from install result:
        // - Desktop: path to the converted JAR file
        // - Android: path to the APK file itself
        let jar_path = PathBuf::from(&install_result.jar_path);

        // On Android, copy APK to jars dir for persistence using package name as filename
        // to avoid collisions (temp.apk would be overwritten by each install)
        #[cfg(target_os = "android")]
        {
            let jars_dir = self.base_path.join("jars");
            let apk_name = format!("{}.apk", install_result.metadata.package_name);
            let dest = jars_dir.join(&apk_name);
            if dest != jar_path {
                // The bridge caches class loaders by path, so an update copied
                // over the same path would keep running the old code.
                let dest_str = dest.to_string_lossy().into_owned();
                if let Err(e) = self
                    .blocking_bridge(move |bridge| bridge.unload_extension(&dest_str))
                    .await
                {
                    log::warn!("Failed to unload the previous version: {e:?}");
                }
                // Remove any stale APK from a previous install. It is created
                // read-only (0o444) below to satisfy Android 14+ W^X DEX
                // loading, so `fs::copy` would otherwise fail with EACCES when
                // re-installing the same package (e.g. on a filter re-run or
                // after a crash left the previous copy behind).
                tokio::fs::remove_file(&dest).await.ok();
                if let Err(err) = tokio::fs::copy(&jar_path, &dest).await {
                    tokio::fs::remove_file(&temp_apk).await.ok();
                    return Err(err).context("Failed to copy APK to jars directory");
                }
                // Set file read-only to satisfy Android 14+ W^X enforcement
                // for DEX loading. Writable DEX files are rejected by the runtime.
                {
                    use std::os::unix::fs::PermissionsExt;
                    let perms = std::fs::Permissions::from_mode(0o444);
                    tokio::fs::set_permissions(&dest, perms).await.ok();
                }
                tokio::fs::remove_file(&temp_apk).await.ok();
            }
        }

        // Save metadata alongside the JAR/APK using the same package-based naming
        let final_jar_path = {
            #[cfg(not(target_os = "android"))]
            {
                jar_path.clone()
            }
            #[cfg(target_os = "android")]
            {
                let jars_dir = self.base_path.join("jars");
                let apk_name = format!("{}.apk", install_result.metadata.package_name);
                jars_dir.join(apk_name)
            }
        };

        let meta = ExtensionMeta {
            class_name: install_result.class_name.clone(),
            package_name: install_result.metadata.package_name.clone(),
            version: install_result.metadata.version_name.clone(),
            nsfw: install_result.metadata.nsfw,
            icon_path: install_result.icon_path.clone(),
        };
        Self::save_meta(&final_jar_path, &meta).await?;
        // Installing through the runtime undoes a previous uninstall of the
        // same package (including the system-app variant).
        self.unhide_package(&meta.package_name).await?;

        // Load the installed extension
        let exts = self
            .load_extension_from_jar(&final_jar_path, &install_result.class_name, Some(&meta))
            .await?;

        exts.into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("No sources found in extension"))
    }

    /// Uninstall extension
    async fn uninstall(&self, ext: &Box<dyn Extension>) -> Result<()> {
        // Cloned so the store lock is not held across the awaits and the
        // blocking JNI calls below.
        let ext_id = ext.get_data().read().await.data.id.clone();
        let ext_id = &ext_id;

        // Extract source ID from extension ID (format: "mihon:{source_id}")
        if let Some(source_id_str) = ext_id.strip_prefix("mihon:") {
            if let Ok(source_id) = source_id_str.parse::<i64>() {
                // Unload the specific source from JVM
                if let Err(e) = self
                    .blocking_bridge(move |bridge| bridge.unload_source(source_id))
                    .await
                {
                    log::warn!("Failed to unload source from JVM: {:?}", e);
                }
            }
        }

        // Determine the JAR/APK path from the extension jar paths cache
        let jar_path = {
            let jar_paths = self.extension_jar_paths.read().await;
            jar_paths.get(ext_id).cloned()
        };

        // Remove from caches, together with the sibling sources of a
        // multi-source package: they live in the same JAR/APK, which is
        // unloaded and deleted below.
        let package_name = {
            let mut jar_paths = self.extension_jar_paths.write().await;
            let mut packages = self.extension_packages.write().await;
            let siblings: Vec<String> = match &jar_path {
                Some(path) => jar_paths
                    .iter()
                    .filter(|(_, p)| *p == path)
                    .map(|(id, _)| id.clone())
                    .collect(),
                None => vec![ext_id.clone()],
            };
            let mut package_name = packages.remove(ext_id);
            for id in siblings.iter().chain(std::iter::once(ext_id)) {
                jar_paths.remove(id);
                if let Some(package) = packages.remove(id) {
                    package_name.get_or_insert(package);
                }
            }
            package_name
        };

        // Delete the JAR/APK and its metadata sidecar
        if let Some(jar_path) = jar_path {
            // Unload the entire extension (all sources from the same JAR/APK)
            let jar_str = jar_path.to_str().unwrap_or_default().to_string();
            if let Err(e) = self
                .blocking_bridge(move |bridge| bridge.unload_extension(&jar_str))
                .await
            {
                log::warn!("Failed to unload extension from JVM: {:?}", e);
            }

            // Delete the JAR/APK file
            if jar_path.exists() {
                if let Err(e) = tokio::fs::remove_file(&jar_path).await {
                    // System-installed APKs (/data/app/...) cannot be deleted
                    // by us; hiding the package below is what actually
                    // uninstalls those.
                    log::warn!("Failed to delete extension file {:?}: {:?}", jar_path, e);
                }
            }

            // Delete the metadata sidecar (.json)
            let meta_path = Self::get_meta_path(&jar_path);
            if meta_path.exists() {
                if let Err(e) = tokio::fs::remove_file(&meta_path).await {
                    log::warn!("Failed to delete metadata file {:?}: {:?}", meta_path, e);
                }
            }
        }

        // Remember the uninstall across restarts: the package may also be
        // installed as a system app, which PackageManager discovery would
        // otherwise resurrect on the next `get_extensions`.
        if let Some(package) = package_name {
            if let Err(e) = self.hide_package(&package).await {
                log::warn!("Failed to persist hidden package {package}: {e:?}");
            }
        } else {
            log::warn!(
                "Uninstalled {:?} without a known package name; a system-installed copy could reappear",
                ext_id
            );
        }

        Ok(())
    }

    /// Get extension repository metadata.
    ///
    /// The repo name comes from the store payload (`index.pb` store name or
    /// legacy `repo.json` meta). The index is still fetched to validate the
    /// URL and warm the cache for subsequent `browse_repo` /
    /// `get_remote_extension` calls.
    ///
    /// Accepts either a bare repo URL (`…/repo`) or a full index URL
    /// (`…/repo/index.min.json`, `…/repo/repo.json`, `…/repo/index.pb`).
    async fn get_repo(&self, url: &str) -> Result<ExtensionRepo> {
        let index_url = repo::normalize_index_url(url);
        // Fetch to validate the URL and prime the cache.
        let index = self.fetch_repo_index(&index_url).await?;
        Ok(repo::build_extension_repo(&index_url, &index.store))
    }

    /// Get a specific remote extension by id.
    ///
    /// `extension_id` is matched against the canonical id produced by
    /// [`repo::RepoExtension::to_remote`] (`mihon:{source_id}`), with a
    /// fallback to the package name for callers that still pass the bare
    /// package.
    async fn get_remote_extension(
        &self,
        repo: &ExtensionRepo,
        extension_id: String,
    ) -> Result<Option<RemoteExtension>> {
        let index = self.fetch_repo_index(&repo.remote_id).await?;
        Ok(index
            .extensions
            .iter()
            .find(|e| {
                e.sources
                    .first()
                    .is_some_and(|s| format!("mihon:{}", s.id) == extension_id)
                    || e.pkg == extension_id
            })
            .map(|e| e.to_remote()))
    }

    /// Browse all extensions in a repository.
    ///
    /// The Mihon index returns every extension in a single file, so the
    /// `page` parameter is ignored — all entries are returned at once with
    /// `hasnext: false` and `length` set to the total count. Filtering /
    /// client-side pagination is left to the host application.
    async fn browse_repo(&self, repo: &ExtensionRepo, _page: i32) -> Result<RemoteExtensionResult> {
        let index = self.fetch_repo_index(&repo.remote_id).await?;
        Ok(repo::index_to_result(&index.extensions))
    }
}

const REPO_INDEX_TTL: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Java package names (`a.b_c.D1`): the only shape that is safe to use as a
/// file name below the jars directory.
fn validate_package_name(name: &str) -> Result<()> {
    let valid = !name.is_empty()
        && name.len() <= 255
        && name.split('.').all(|segment| {
            let mut chars = segment.chars();
            chars
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
    if !valid {
        anyhow::bail!("Invalid APK package name {name:?}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn package_names() {
        assert!(super::validate_package_name("eu.kanade.tachiyomi.extension.en.foo").is_ok());
        assert!(super::validate_package_name("a_b.C1").is_ok());
        assert!(super::validate_package_name("../../target").is_err());
        assert!(super::validate_package_name("a/b").is_err());
        assert!(super::validate_package_name("a..b").is_err());
        assert!(super::validate_package_name("").is_err());
        assert!(super::validate_package_name("1a.b").is_err());
    }

    use super::*;

    #[tokio::test]
    async fn hidden_packages_roundtrip() {
        let dir = std::env::temp_dir().join(format!("mihon-hidden-{}", std::process::id()));
        tokio::fs::create_dir_all(&dir).await.unwrap();

        // Empty by default.
        assert!(MihonAdapter::load_hidden_packages(&dir).await.is_empty());

        // Persist + reload.
        let mut hidden = HashSet::new();
        hidden.insert("eu.kanade.tachiyomi.extension.en.test".to_string());
        MihonAdapter::persist_hidden_packages(&dir, &hidden)
            .await
            .unwrap();
        assert_eq!(MihonAdapter::load_hidden_packages(&dir).await, hidden);

        // Corrupt file degrades to empty instead of breaking discovery.
        tokio::fs::write(MihonAdapter::hidden_packages_path(&dir), "not json")
            .await
            .unwrap();
        assert!(MihonAdapter::load_hidden_packages(&dir).await.is_empty());

        tokio::fs::remove_dir_all(&dir).await.ok();
    }

    /// Regression guard: a desktop build must never embed the build.rs
    /// placeholder (or any non-ZIP bytes) as the compat JAR, or adapter
    /// startup bails with "Embedded mihon-compat.jar is not a valid JAR".
    /// build.rs fails the build instead of embedding placeholders, so this
    /// only trips if the embed pipeline regresses.
    #[test]
    #[cfg(not(target_os = "android"))]
    fn embedded_compat_jar_is_a_real_jar() {
        assert!(
            MIHON_COMPAT_JAR.len() > 1_000_000,
            "embedded mihon-compat.jar is only {} bytes; build.rs embedded the placeholder",
            MIHON_COMPAT_JAR.len()
        );
        assert_eq!(
            &MIHON_COMPAT_JAR[..4],
            &[0x50, 0x4B, 0x03, 0x04],
            "embedded mihon-compat.jar lacks the ZIP magic bytes"
        );
    }
}
