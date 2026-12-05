//! JNI bridge for calling Kotlin MihonBridge methods
//!
//! This module provides a unified interface for calling the Kotlin bridge
//! on both desktop and Android:
//!
//! - **Desktop**: Calls `dion.mihon.MihonBridge` (from the compat JAR)
//! - **Android**: Calls `dion.mihon.AndroidMihonBridge` (from compat-android aar)
//!
//! The JSON API is identical on both platforms.
//!
//! ## Android classloader handling
//!
//! On Android, `FindClass` from native-attached threads uses the system
//! classloader, which cannot find application classes. To work around this,
//! the bridge class is cached as a `GlobalRef` during `JNI_OnLoad` (which
//! runs on a Java thread with the app classloader). All bridge methods use
//! this cached reference via `get_bridge_class()`.

use crate::jni::JvmHandle;
use crate::mapping::dto::*;
use anyhow::{bail, Context, Result};
use jni::objects::{JObject, JString, JValue};
use std::sync::Arc;

/// The bridge class name differs between platforms
#[cfg(not(target_os = "android"))]
const BRIDGE_CLASS: &str = "dion/mihon/MihonBridge";

/// Wrapper for calling MihonBridge methods via JNI
pub struct MihonBridge {
    jvm: Arc<JvmHandle>,
}

impl MihonBridge {
    pub fn new(jvm: Arc<JvmHandle>) -> Self {
        Self { jvm }
    }

    /// Get the bridge class reference.
    ///
    /// On Android, uses the cached `GlobalRef` from `JNI_OnLoad` to bypass
    /// the `FindClass` classloader restriction on native-attached threads.
    /// On desktop, uses `FindClass` directly (the embedded JVM has the JAR
    /// on its classpath).
    fn get_bridge_class<'local>(
        env: &mut jni::JNIEnv<'local>,
    ) -> Result<jni::objects::JClass<'local>> {
        #[cfg(target_os = "android")]
        {
            crate::jni::android::get_bridge_class(env)
        }
        #[cfg(not(target_os = "android"))]
        {
            env.find_class(BRIDGE_CLASS)
                .context("Failed to find bridge class")
        }
    }

    /// Call a static bridge method that returns a `String`, and extract it.
    ///
    /// This centralizes two things every call site previously got wrong:
    ///
    /// 1. **Pending-exception checks.** When a Java exception escapes the
    ///    Kotlin `try/catch`, `call_static_method` returns
    ///    `Err(JavaException)` but leaves the exception *pending* on the env.
    ///    The next JNI call on this thread would then abort the process on
    ///    ART. The check therefore runs on the error path too: describe it
    ///    (to stderr for diagnostics), clear it so the JVM stays usable, and
    ///    return the error.
    /// 2. **Local-reference leaks.** `JObject`/`JString` do not auto-release.
    ///    Building argument strings and reading the result accumulates local
    ///    refs; across many extensions this can overflow the JVM local-ref
    ///    table and abort the process. Running the call inside a fresh local
    ///    frame reclaims every local ref it created on return.
    fn call_static_string<F>(&self, method: &str, f: F) -> Result<String>
    where
        F: for<'new_local> FnOnce(
            &mut jni::JNIEnv<'new_local>,
            &jni::objects::JClass<'new_local>,
        ) -> anyhow::Result<jni::objects::JObject<'new_local>>,
    {
        let mut env = self.jvm.attach_current_thread()?;

        // Run the call in a fresh local frame. The closure resolves the bridge
        // class *inside* the frame (so its local ref is reclaimed too) and
        // returns the result object, which is promoted out of the frame. All
        // other local refs created in the frame (argument strings, etc.) are
        // freed automatically on return.
        let result = env.with_local_frame_returning_local::<_, anyhow::Error>(8, |env| {
            let class = Self::get_bridge_class(env)
                .context(format!("Failed to get bridge class for method {method}"))?;
            f(env, &class)
        });

        // Before `?`: an Err may well be the pending exception itself.
        clear_pending_exception(&mut env, method)?;
        let result_obj = result?;

        let jstring = JString::from(result_obj);
        let rust_string: String = env.get_string(&jstring)?.into();
        env.delete_local_ref(jstring)?;
        Ok(rust_string)
    }

    /// On Android, set the Android Context before calling initialize.
    /// This calls `AndroidMihonBridge.setContext(context)` with the Context
    /// obtained from the `GlobalRef` cache populated during `JNI_OnLoad`.
    ///
    /// On desktop, this is a no-op.
    #[cfg(target_os = "android")]
    pub fn set_android_context(&self) -> Result<()> {
        let mut env = self.jvm.attach_current_thread()?;

        // Get the Application context from the GlobalRef cache rather than
        // from ndk_context. The cache holds the actual GlobalRef alive, so
        // the reference is guaranteed to remain valid. Using ndk_context's
        // raw pointer can lead to a stale reference because ndk_context
        // stores a detached raw pointer with no lifetime tracking.
        let context = crate::jni::android::get_app_context()
            .context("Application context cache not initialized")?;

        let class = Self::get_bridge_class(&mut env)?;

        let result = env.call_static_method(
            &class,
            "setContext",
            "(Landroid/content/Context;)V",
            &[JValue::Object(context.as_obj())],
        );
        // A throwing setContext returns Err with the exception still pending;
        // clear it first so the env stays usable.
        clear_pending_exception(&mut env, "setContext")?;
        result.context("Failed to call AndroidMihonBridge.setContext()")?;
        env.delete_local_ref(class)?;

        log::info!("Android context set successfully");
        Ok(())
    }

    /// Initialize the MihonBridge with extensions directory
    pub fn initialize(&self, extensions_dir: &str) -> Result<()> {
        // On Android, set the context first
        #[cfg(target_os = "android")]
        {
            self.set_android_context()?;
        }

        let result = self.call_bridge_method_one_string(
            "initialize",
            "(Ljava/lang/String;)Ljava/lang/String;",
            extensions_dir,
        )?;
        self.check_success(&result)
    }

    /// Install extension: APK -> JAR conversion (desktop) or metadata extraction (Android)
    pub fn install_extension(&self, apk_path: &str) -> Result<InstallResult> {
        let result = self.call_bridge_method_one_string(
            "installExtension",
            "(Ljava/lang/String;)Ljava/lang/String;",
            apk_path,
        )?;
        self.parse_result(&result)
    }

    /// Discover extensions already installed on the device (Android only).
    /// Returns a list of InstallResult with jarPath pointing to installed APKs.
    pub fn get_installed_extensions(&self) -> Result<Vec<InstallResult>> {
        let result =
            self.call_bridge_method_no_args("getInstalledExtensions", "()Ljava/lang/String;")?;
        self.parse_result(&result)
    }

    /// Load extension from JAR/APK, returns source IDs
    pub fn load_extension(&self, jar_path: &str, class_name: &str) -> Result<Vec<i64>> {
        let result = self.call_bridge_method_two_strings(
            "loadExtension",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            jar_path,
            class_name,
        )?;
        let response: SourceIdsResult = self.parse_result(&result)?;
        Ok(response.source_ids)
    }

    /// Unload extension JAR/APK
    pub fn unload_extension(&self, jar_path: &str) -> Result<()> {
        let result = self.call_bridge_method_one_string(
            "unloadExtension",
            "(Ljava/lang/String;)Ljava/lang/String;",
            jar_path,
        )?;
        self.check_success(&result)
    }

    /// Unload a specific source
    pub fn unload_source(&self, source_id: i64) -> Result<()> {
        let result =
            self.call_bridge_method_long("unloadSource", "(J)Ljava/lang/String;", source_id)?;
        self.check_success(&result)
    }

    /// Get source info
    pub fn get_source_info(&self, source_id: i64) -> Result<SourceInfo> {
        let result =
            self.call_bridge_method_long("getSourceInfo", "(J)Ljava/lang/String;", source_id)?;
        self.parse_result(&result)
    }

    /// Get source type ("manga" or "anime")
    pub fn get_source_type(&self, source_id: i64) -> Result<String> {
        let result =
            self.call_bridge_method_long("getSourceType", "(J)Ljava/lang/String;", source_id)?;
        let response: SourceTypeResponse = self.parse_result(&result)?;
        Ok(response.r#type)
    }

    /// Get popular manga/anime
    pub fn get_popular(&self, source_id: i64, page: i32) -> Result<MangasPageDto> {
        let result = self.call_bridge_method_long_int(
            "getPopular",
            "(JI)Ljava/lang/String;",
            source_id,
            page,
        )?;
        self.parse_result(&result)
    }

    /// Get latest updates
    #[allow(dead_code)]
    pub fn get_latest(&self, source_id: i64, page: i32) -> Result<MangasPageDto> {
        let result = self.call_bridge_method_long_int(
            "getLatest",
            "(JI)Ljava/lang/String;",
            source_id,
            page,
        )?;
        self.parse_result(&result)
    }

    /// Search manga/anime
    pub fn search(
        &self,
        source_id: i64,
        page: i32,
        query: &str,
        filters_json: &str,
    ) -> Result<MangasPageDto> {
        let rust_string = self.call_static_string("search", |env, class| {
            let query_str = env.new_string(query)?;
            let filters_str = env.new_string(filters_json)?;
            let query_obj: JObject = query_str.into();
            let filters_obj: JObject = filters_str.into();
            env.call_static_method(
                class,
                "search",
                "(JILjava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Long(source_id),
                    JValue::Int(page),
                    JValue::Object(&query_obj),
                    JValue::Object(&filters_obj),
                ],
            )
            .and_then(|r| r.l())
            .map_err(|e| anyhow::Error::from(e).context("Failed to call search"))
        })?;

        self.parse_result(&rust_string)
    }

    /// Get manga/anime details
    pub fn get_details(&self, source_id: i64, entry_json: &str) -> Result<MangaDto> {
        let result = self.call_bridge_method_long_string(
            "getDetails",
            "(JLjava/lang/String;)Ljava/lang/String;",
            source_id,
            entry_json,
        )?;
        self.parse_result(&result)
    }

    /// Get chapter list
    pub fn get_chapter_list(&self, source_id: i64, manga_json: &str) -> Result<Vec<ChapterDto>> {
        let result = self.call_bridge_method_long_string(
            "getChapterList",
            "(JLjava/lang/String;)Ljava/lang/String;",
            source_id,
            manga_json,
        )?;
        let response: ChapterListResult = self.parse_result(&result)?;
        Ok(response.chapters)
    }

    /// Get page list for chapter
    pub fn get_page_list(&self, source_id: i64, chapter_json: &str) -> Result<Vec<PageDto>> {
        let result = self.call_bridge_method_long_string(
            "getPageList",
            "(JLjava/lang/String;)Ljava/lang/String;",
            source_id,
            chapter_json,
        )?;
        let response: PageListResult = self.parse_result(&result)?;
        Ok(response.pages)
    }

    /// Get the text content for a novel chapter.
    ///
    /// Novel (tsundoku) sources return a single text page per chapter; this
    /// fetches it via the source's `fetchPageText`. The returned string may be
    /// HTML, Markdown, or plain text.
    pub fn get_page_text(&self, source_id: i64, chapter_json: &str) -> Result<PageTextResult> {
        let result = self.call_bridge_method_long_string(
            "getPageText",
            "(JLjava/lang/String;)Ljava/lang/String;",
            source_id,
            chapter_json,
        )?;
        self.parse_result(&result)
    }

    /// Get filter list for source
    pub fn get_filter_list(&self, source_id: i64) -> Result<Vec<FilterDto>> {
        let result =
            self.call_bridge_method_long("getFilterList", "(J)Ljava/lang/String;", source_id)?;
        self.parse_result(&result)
    }

    /// Get configurable preferences for a source.
    ///
    /// Invokes the source's `setupPreferenceScreen` reflectively (via the
    /// bridge) and returns the registered preferences. Returns an empty list
    /// for non-configurable sources.
    pub fn get_preference_list(&self, source_id: i64) -> Result<Vec<PreferenceDto>> {
        let result =
            self.call_bridge_method_long("getPreferenceList", "(J)Ljava/lang/String;", source_id)?;
        let response: PreferenceListResult = self.parse_result(&result)?;
        Ok(response.preferences)
    }

    /// Apply preference values to the source's backing SharedPreferences.
    ///
    /// Only the `key` and `value` fields of each [PreferenceDto] are read by
    /// the bridge. This writes to the conventional `source_<id>` SharedPreferences
    /// (and the package-name fallback) so the source observes the values.
    pub fn apply_preferences(&self, source_id: i64, prefs_json: &str) -> Result<()> {
        let result = self.call_bridge_method_long_string(
            "applyPreferences",
            "(JLjava/lang/String;)Ljava/lang/String;",
            source_id,
            prefs_json,
        )?;
        self.check_success(&result)
    }

    // ========== Anime Source Methods ==========

    /// Get popular anime list
    pub fn get_popular_anime(&self, source_id: i64, page: i32) -> Result<MangasPageDto> {
        let result = self.call_bridge_method_long_int(
            "getPopularAnime",
            "(JI)Ljava/lang/String;",
            source_id,
            page,
        )?;
        self.parse_result(&result)
    }

    /// Get latest anime updates
    #[allow(dead_code)]
    pub fn get_latest_anime(&self, source_id: i64, page: i32) -> Result<MangasPageDto> {
        let result = self.call_bridge_method_long_int(
            "getLatestAnime",
            "(JI)Ljava/lang/String;",
            source_id,
            page,
        )?;
        self.parse_result(&result)
    }

    /// Search anime
    pub fn search_anime(
        &self,
        source_id: i64,
        page: i32,
        query: &str,
        filters_json: &str,
    ) -> Result<MangasPageDto> {
        let rust_string = self.call_static_string("searchAnime", |env, class| {
            let query_str = env.new_string(query)?;
            let filters_str = env.new_string(filters_json)?;
            let query_obj: JObject = query_str.into();
            let filters_obj: JObject = filters_str.into();
            env.call_static_method(
                class,
                "searchAnime",
                "(JILjava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Long(source_id),
                    JValue::Int(page),
                    JValue::Object(&query_obj),
                    JValue::Object(&filters_obj),
                ],
            )
            .and_then(|r| r.l())
            .map_err(|e| anyhow::Error::from(e).context("Failed to call searchAnime"))
        })?;

        self.parse_result(&rust_string)
    }

    /// Get anime details
    pub fn get_anime_details(&self, source_id: i64, anime_json: &str) -> Result<MangaDto> {
        let result = self.call_bridge_method_long_string(
            "getAnimeDetails",
            "(JLjava/lang/String;)Ljava/lang/String;",
            source_id,
            anime_json,
        )?;
        self.parse_result(&result)
    }

    /// Get episode list for anime
    pub fn get_episode_list(&self, source_id: i64, anime_json: &str) -> Result<Vec<EpisodeDto>> {
        let result = self.call_bridge_method_long_string(
            "getEpisodeList",
            "(JLjava/lang/String;)Ljava/lang/String;",
            source_id,
            anime_json,
        )?;
        let response: EpisodeListResult = self.parse_result(&result)?;
        Ok(response.episodes)
    }

    /// Get video list for episode
    pub fn get_video_list(&self, source_id: i64, episode_json: &str) -> Result<Vec<VideoDto>> {
        let result = self.call_bridge_method_long_string(
            "getVideoList",
            "(JLjava/lang/String;)Ljava/lang/String;",
            source_id,
            episode_json,
        )?;
        let response: VideoListResult = self.parse_result(&result)?;
        Ok(response.videos)
    }

    // ========== Helper Methods ==========

    fn call_bridge_method_no_args(&self, method: &str, sig: &str) -> Result<String> {
        self.call_static_string(method, |env, class| {
            env.call_static_method(class, method, sig, &[])
                .and_then(|r| r.l())
                .map_err(|e| {
                    anyhow::Error::from(e).context(format!("Failed to call bridge method {method}"))
                })
        })
    }

    fn call_bridge_method_one_string(&self, method: &str, sig: &str, arg: &str) -> Result<String> {
        self.call_static_string(method, |env, class| {
            let jstring = env.new_string(arg)?;
            let obj: JObject = jstring.into();
            env.call_static_method(class, method, sig, &[JValue::Object(&obj)])
                .and_then(|r| r.l())
                .map_err(|e| {
                    anyhow::Error::from(e).context(format!("Failed to call bridge method {method}"))
                })
        })
    }

    fn call_bridge_method_two_strings(
        &self,
        method: &str,
        sig: &str,
        arg1: &str,
        arg2: &str,
    ) -> Result<String> {
        self.call_static_string(method, |env, class| {
            let jstring1 = env.new_string(arg1)?;
            let jstring2 = env.new_string(arg2)?;
            let obj1: JObject = jstring1.into();
            let obj2: JObject = jstring2.into();
            env.call_static_method(
                class,
                method,
                sig,
                &[JValue::Object(&obj1), JValue::Object(&obj2)],
            )
            .and_then(|r| r.l())
            .map_err(|e| {
                anyhow::Error::from(e).context(format!("Failed to call bridge method {method}"))
            })
        })
    }

    fn call_bridge_method_long(&self, method: &str, sig: &str, arg: i64) -> Result<String> {
        self.call_static_string(method, |env, class| {
            env.call_static_method(class, method, sig, &[JValue::Long(arg)])
                .and_then(|r| r.l())
                .map_err(|e| {
                    anyhow::Error::from(e).context(format!("Failed to call bridge method {method}"))
                })
        })
    }

    fn call_bridge_method_long_int(
        &self,
        method: &str,
        sig: &str,
        arg1: i64,
        arg2: i32,
    ) -> Result<String> {
        self.call_static_string(method, |env, class| {
            env.call_static_method(class, method, sig, &[JValue::Long(arg1), JValue::Int(arg2)])
                .and_then(|r| r.l())
                .map_err(|e| {
                    anyhow::Error::from(e).context(format!("Failed to call bridge method {method}"))
                })
        })
    }

    fn call_bridge_method_long_string(
        &self,
        method: &str,
        sig: &str,
        arg1: i64,
        arg2: &str,
    ) -> Result<String> {
        self.call_static_string(method, |env, class| {
            let jstring_arg = env.new_string(arg2)?;
            let obj: JObject = jstring_arg.into();
            env.call_static_method(
                class,
                method,
                sig,
                &[JValue::Long(arg1), JValue::Object(&obj)],
            )
            .and_then(|r| r.l())
            .map_err(|e| {
                anyhow::Error::from(e).context(format!("Failed to call bridge method {method}"))
            })
        })
    }

    fn parse_result<T: serde::de::DeserializeOwned>(&self, json: &str) -> Result<T> {
        // First check if it's an error response
        if let Ok(error) = serde_json::from_str::<ErrorResponse>(json) {
            if error.error.is_some() {
                bail!("JVM error: {}", error.full_error_message());
            }
        }

        serde_json::from_str(json).with_context(|| {
            format!(
                "Failed to parse JSON response ({} bytes): {}",
                json.len(),
                payload_excerpt(json)
            )
        })
    }

    fn check_success(&self, json: &str) -> Result<()> {
        // Check for error
        if let Ok(error) = serde_json::from_str::<ErrorResponse>(json) {
            if error.error.is_some() {
                bail!("JVM error: {}", error.full_error_message());
            }
        }

        // Check for success
        if let Ok(success) = serde_json::from_str::<SuccessResponse>(json) {
            if success.success {
                return Ok(());
            }
        }

        bail!("Unexpected response: {}", json)
    }
}

#[derive(serde::Deserialize)]
struct ErrorResponse {
    error: Option<String>,
    #[serde(rename = "stackTrace")]
    stack_trace: Option<String>,
}

impl ErrorResponse {
    /// Format the error message together with its stack trace.
    ///
    /// The exception *class name* (e.g. `NoClassDefFoundError`,
    /// `NoSuchMethodError`) only appears in the stack trace, not in the
    /// `message`. Including it lets callers (and the integration-test error
    /// classifier) match on the exception type to distinguish real
    /// code/compat-layer bugs from transient network conditions.
    fn full_error_message(&self) -> String {
        match &self.stack_trace {
            Some(trace) if !trace.is_empty() => format!(
                "{}\n{}",
                self.error.as_deref().unwrap_or("Unknown error"),
                trace
            ),
            _ => self
                .error
                .clone()
                .unwrap_or_else(|| "Unknown error".to_string()),
        }
    }
}

#[derive(serde::Deserialize)]
struct SuccessResponse {
    success: bool,
}

#[derive(serde::Deserialize)]
struct SourceTypeResponse {
    r#type: String,
}

#[derive(serde::Deserialize)]
struct SourceIdsResult {
    #[serde(rename = "sourceIds")]
    source_ids: Vec<i64>,
}

#[derive(serde::Deserialize)]
struct ChapterListResult {
    chapters: Vec<ChapterDto>,
}

#[derive(serde::Deserialize)]
struct PageListResult {
    pages: Vec<PageDto>,
}

/// Wrapper for the JSON payload returned by `MihonBridge.getPageText`.
#[derive(serde::Deserialize, Debug)]
pub struct PageTextResult {
    pub text: String,
}

/// Describes and clears a pending Java exception, turning it into an error.
/// Any further JNI call with an exception pending aborts the process on ART.
pub(crate) fn clear_pending_exception(env: &mut jni::JNIEnv, what: &str) -> Result<()> {
    if !env.exception_check()? {
        return Ok(());
    }
    let throwable = env.exception_occurred()?;
    env.exception_describe()?;
    env.exception_clear()?;
    let detail = throwable_text(env, &throwable);
    let _ = env.delete_local_ref(throwable);
    bail!("Java exception thrown while calling {what}: {detail}")
}

/// The throwable's `toString()` (class name and message), so the error says
/// more than that something was thrown.
fn throwable_text(env: &mut jni::JNIEnv, throwable: &JObject) -> String {
    let text = env
        .call_method(throwable, "toString", "()Ljava/lang/String;", &[])
        .and_then(|value| value.l())
        .and_then(|value| {
            let value = JString::from(value);
            let text = env.get_string(&value).map(String::from);
            let _ = env.delete_local_ref(value);
            text
        });
    // toString itself may throw; nothing may stay pending.
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    text.unwrap_or_else(|_| "no detail available".to_string())
}

/// Caps how much of a bridge payload an error quotes; a page list or a
/// search result can be megabytes.
fn payload_excerpt(json: &str) -> &str {
    const MAX: usize = 500;
    if json.len() <= MAX {
        return json;
    }
    let mut end = MAX;
    while !json.is_char_boundary(end) {
        end -= 1;
    }
    &json[..end]
}
