pub mod cache;
pub mod content;
pub(crate) mod extension;
mod extension_executor;
pub mod extension_manager;
mod filesystem;
pub mod http;
mod js;
mod js_loop;
mod json;
mod metadata;
mod network;
mod oauth;
mod proxy;
mod range_file;
mod specta;
mod utils;

pub use proxy::resolve_proxy_url;

#[cfg(test)]
#[allow(unused_variables)]
mod tests {

    use anyhow::{Result, bail};
    use dion_runtime::client_data::{AdapterClient, ExtensionClient};
    use dion_runtime::data::action::{Action, EventData};
    use dion_runtime::data::activity::EntryActivity;
    use dion_runtime::data::extension::ExtensionData;
    use dion_runtime::data::permission::Permission;
    use dion_runtime::data::settings::{Setting, SettingKind, SettingValue};
    use dion_runtime::data::source::{Entry, EntryDetailed, EntryId, EpisodeId, Source};
    use dion_runtime::extension::{Adapter, Extension};
    use httpmock::Method::GET;
    use httpmock::MockServer;
    use std::collections::HashMap;

    use crate::extension_manager::DionExtensionAdapter;

    struct TestAdapterClient {
        path: String,
    }

    #[async_trait::async_trait()]
    impl AdapterClient for TestAdapterClient {
        async fn get_extension_client(
            &self,
            _extension: ExtensionData,
        ) -> Result<Box<dyn ExtensionClient>> {
            Ok(Box::new(TestExtensionClient {
                path: self.path.clone() + "/data",
            }))
        }

        async fn get_path(&self) -> Result<String> {
            Ok(self.path.clone())
        }
    }

    #[derive(Debug)]
    struct TestExtensionClient {
        path: String,
    }

    #[async_trait::async_trait()]
    impl ExtensionClient for TestExtensionClient {
        async fn load_data(&self, _key: &str) -> Result<String> {
            bail!("No loading implemented")
        }

        async fn set_entry_setting(
            &self,
            _entry: EntryId,
            _key: String,
            _value: SettingValue,
        ) -> Result<()> {
            Ok(())
        }

        async fn store_data(&self, _key: &str, _data: String) -> Result<()> {
            Ok(())
        }

        async fn load_data_secure(&self, _key: &str) -> Result<String> {
            bail!("No loading implemented")
        }

        async fn store_data_secure(&self, _key: &str, _data: String) -> Result<()> {
            Ok(())
        }

        async fn do_action(&self, _action: &Action) -> Result<()> {
            Ok(())
        }

        async fn store_set(&self, _key: &str, _value: serde_json::Value) -> Result<()> {
            Ok(())
        }

        async fn request_permission(
            &self,
            _permission: &Permission,
            _msg: Option<String>,
        ) -> Result<bool> {
            Ok(true)
        }

        async fn get_path(&self) -> Result<String> {
            Ok(self.path.clone())
        }
    }

    fn test_entry() -> EntryDetailed {
        EntryDetailed {
            id: EntryId {
                uid: "Some".to_string(),
                iddata: Default::default(),
            },
            poster: Default::default(),
            url: Default::default(),
            titles: Default::default(),
            author: Default::default(),
            ui: Default::default(),
            meta: Default::default(),
            media_type: Default::default(),
            status: Default::default(),
            description: Default::default(),
            language: Default::default(),
            cover: Default::default(),
            episodes: Default::default(),
            genres: Default::default(),
            rating: Default::default(),
            views: Default::default(),
            length: Default::default(),
        }
    }

    async fn setup_extension(path: &str, server: &MockServer) -> Result<Box<dyn Extension>> {
        let manager = DionExtensionAdapter::new(Box::new(TestAdapterClient {
            path: path.to_string(),
        }))
        .await?;
        let exts = manager.get_extensions().await?;
        if let Some(mut extension) = exts.into_iter().next() {
            extension
                .get_data()
                .write()
                .await
                .settings
                .merge_setting_definition(
                    "testdataserver".to_string(),
                    &SettingKind::Extension,
                    Setting {
                        label: "Server".to_string(),
                        value: SettingValue::String {
                            data: server.base_url(),
                        },
                        default: SettingValue::String {
                            data: server.base_url(),
                        },
                        visible: true,
                        ui: None,
                    },
                )?;
            extension.set_enabled(true).await?;
            return Ok(extension);
        }
        if let Ok(read_dir) = std::fs::read_dir(path) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                println!("{:?}", path);
            }
        }
        panic!("No Extension found")
    }

    mod install {
        use super::*;
        use crate::extension_manager::ExtensionMetadata;
        use dion_runtime::data::extension_repo::ExtensionRepo;
        use std::path::{Path, PathBuf};

        const CODE: &str = "export default class {}";

        fn manifest(id: &str) -> ExtensionMetadata {
            ExtensionMetadata {
                id: id.to_string(),
                version: "1.0.0".to_string(),
                api_version: "*".to_string(),
                ..Default::default()
            }
        }

        fn setting(label: &str) -> Setting {
            let value = SettingValue::String {
                data: label.to_string(),
            };
            Setting {
                label: label.to_string(),
                value: value.clone(),
                default: value,
                visible: true,
                ui: None,
            }
        }

        fn with_setting(mut manifest: ExtensionMetadata, id: &str) -> ExtensionMetadata {
            manifest.settings.insert(
                SettingKind::Extension,
                [(id.to_string(), setting(id))].into(),
            );
            manifest
        }

        fn write_extension(path: &Path, manifest: &ExtensionMetadata) -> String {
            let contents = format!("//{}\n{CODE}", serde_json::to_string(manifest).unwrap());
            std::fs::write(path, &contents).unwrap();
            contents
        }

        async fn adapter(name: &str) -> (DionExtensionAdapter, PathBuf) {
            let dir = std::env::temp_dir().join(format!("dion-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let adapter = DionExtensionAdapter::new(Box::new(TestAdapterClient {
                path: dir.to_string_lossy().into_owned(),
            }))
            .await
            .unwrap();
            (adapter, dir)
        }

        fn file_url(path: &Path) -> String {
            format!("file://{}", path.display())
        }

        #[tokio::test]
        async fn failed_update_keeps_the_installed_version() {
            let (adapter, dir) = adapter("update").await;
            let source = dir.join("source.js");
            let good = write_extension(&source, &manifest("updated"));
            adapter.install(&file_url(&source)).await.unwrap();
            let installed = dir.join("updated.dion.js");
            assert_eq!(std::fs::read_to_string(&installed).unwrap(), good);

            // Ids containing '/' are rejected while the extension is created.
            write_extension(&source, &with_setting(manifest("updated"), "bad/id"));
            assert!(adapter.install(&file_url(&source)).await.is_err());

            assert_eq!(std::fs::read_to_string(&installed).unwrap(), good);
            assert!(!dir.join("updated.dion.js.installing").exists());
            let _ = std::fs::remove_dir_all(dir);
        }

        #[tokio::test]
        async fn reload_applies_the_new_manifest_and_survives_a_missing_file() {
            let (adapter, dir) = adapter("reload").await;
            let source = dir.join("source.js");
            write_extension(&source, &manifest("reloaded"));
            let mut extension = adapter.install(&file_url(&source)).await.unwrap();
            extension.set_enabled(true).await.unwrap();
            let installed = dir.join("reloaded.dion.js");

            write_extension(&installed, &with_setting(manifest("reloaded"), "added"));
            extension.reload().await.unwrap();
            assert!(
                extension
                    .get_data()
                    .read()
                    .await
                    .settings
                    .get_setting("added", &SettingKind::Extension)
                    .is_ok()
            );

            std::fs::remove_file(&installed).unwrap();
            assert!(extension.reload().await.is_err());
            assert!(extension.is_enabled());
            let _ = std::fs::remove_dir_all(dir);
        }

        #[tokio::test]
        async fn reload_with_broken_code_keeps_the_running_version() {
            let (adapter, dir) = adapter("reload-broken").await;
            let source = dir.join("source.js");
            write_extension(&source, &manifest("broken"));
            let mut extension = adapter.install(&file_url(&source)).await.unwrap();
            extension.set_enabled(true).await.unwrap();
            let installed = dir.join("broken.dion.js");

            let manifest = serde_json::to_string(&manifest("broken")).unwrap();
            std::fs::write(&installed, format!("//{manifest}\nthis is not javascript(")).unwrap();
            assert!(extension.reload().await.is_err());
            assert!(extension.is_enabled());
            let _ = std::fs::remove_dir_all(dir);
        }

        #[tokio::test]
        async fn remote_extension_is_found_in_the_repo_index() {
            let (adapter, dir) = adapter("remote").await;
            let server = MockServer::start_async().await;
            let index = serde_json::json!({
                "repo_index_version": 1,
                "name": "repo",
                "url": "https://repo.example",
                "description": "",
                "icon": "",
                "content": [{ "path": "known.dion.js", "extdata": manifest("known") }],
            });
            server
                .mock_async(|when, then| {
                    when.method(GET).path("/index.repo.json");
                    then.status(200).json_body(index.clone());
                })
                .await;
            let repo = ExtensionRepo {
                remote_id: server.url("/index.repo.json"),
                name: "repo".to_string(),
                description: String::new(),
                url: "https://repo.example".to_string(),
            };

            let found = adapter
                .get_remote_extension(&repo, "known".to_string())
                .await
                .unwrap();
            let missing = adapter
                .get_remote_extension(&repo, "unknown".to_string())
                .await
                .unwrap();

            assert_eq!(found.unwrap().id, "known");
            assert!(missing.is_none());
            let _ = std::fs::remove_dir_all(dir);
        }

        #[tokio::test]
        async fn install_verifies_the_repository_hash() {
            use sha2::Digest;
            let (adapter, dir) = adapter("hash").await;
            let server = MockServer::start_async().await;
            let body = format!(
                "//{}
{CODE}",
                serde_json::to_string(&manifest("hashed")).unwrap()
            );
            let hash: String = sha2::Sha256::digest(body.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            server
                .mock_async(|when, then| {
                    when.method(GET).path("/hashed.dion.js");
                    then.status(200).body(body.clone());
                })
                .await;
            let url = server.url("/hashed.dion.js");

            assert!(
                adapter
                    .install(&format!("{url}#sha256={}", "0".repeat(64)))
                    .await
                    .is_err()
            );
            assert!(!dir.join("hashed.dion.js").exists());
            adapter
                .install(&format!("{url}#sha256={hash}"))
                .await
                .unwrap();
            assert!(dir.join("hashed.dion.js").exists());
            let _ = std::fs::remove_dir_all(dir);
        }

        /// Headers of a GitHub release asset: a long-past Last-Modified and no
        /// Cache-Control, which the HTTP cache treats as heuristically fresh.
        const OLD_LAST_MODIFIED: &str = "Mon, 01 Jan 2024 00:00:00 GMT";

        fn index_with_version(version: &str) -> serde_json::Value {
            let mut known = manifest("known");
            known.version = version.to_string();
            serde_json::json!({
                "repo_index_version": 1,
                "name": "repo",
                "url": "https://repo.example",
                "description": "",
                "icon": "",
                "content": [{ "path": "known.dion.js", "extdata": known }],
            })
        }

        #[tokio::test]
        async fn updated_repo_index_is_not_served_from_cache() {
            let (adapter, dir) = adapter("repo-cache").await;
            let server = MockServer::start_async().await;
            let old = server
                .mock_async(|when, then| {
                    when.method(GET).path("/index.repo.json");
                    then.status(200)
                        .header("last-modified", OLD_LAST_MODIFIED)
                        .json_body(index_with_version("1.0.0"));
                })
                .await;
            let repo = adapter
                .get_repo(&server.url("/index.repo.json"))
                .await
                .unwrap();
            let before = adapter.browse_repo(&repo, 0).await.unwrap();
            old.delete_async().await;
            server
                .mock_async(|when, then| {
                    when.method(GET).path("/index.repo.json");
                    then.status(200)
                        .header("last-modified", OLD_LAST_MODIFIED)
                        .json_body(index_with_version("2.0.0"));
                })
                .await;

            let after = adapter.browse_repo(&repo, 0).await.unwrap();

            assert_eq!(before.content[0].version, "1.0.0");
            assert_eq!(after.content[0].version, "2.0.0");
            let _ = std::fs::remove_dir_all(dir);
        }

        #[tokio::test]
        async fn updated_extension_is_not_installed_from_cache() {
            let (adapter, dir) = adapter("install-cache").await;
            let server = MockServer::start_async().await;
            let source = |version: &str| {
                let mut known = manifest("known");
                known.version = version.to_string();
                format!(
                    "//{}
{CODE}",
                    serde_json::to_string(&known).unwrap()
                )
            };
            let old = server
                .mock_async(|when, then| {
                    when.method(GET).path("/known.dion.js");
                    then.status(200)
                        .header("last-modified", OLD_LAST_MODIFIED)
                        .body(source("1.0.0"));
                })
                .await;
            let url = server.url("/known.dion.js");
            let before = adapter.install(&url).await.unwrap();
            let before = before.get_data().read().await.data.version.clone();
            old.delete_async().await;
            server
                .mock_async(|when, then| {
                    when.method(GET).path("/known.dion.js");
                    then.status(200)
                        .header("last-modified", OLD_LAST_MODIFIED)
                        .body(source("2.0.0"));
                })
                .await;

            let after = adapter.install(&url).await.unwrap();
            let after = after.get_data().read().await.data.version.clone();

            assert_eq!(before, "1.0.0");
            assert_eq!(after, "2.0.0");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn trigger_doing_doaction_survives_a_delayed_permission_prompt() -> Result<()> {
        struct PromptingAdapter {
            path: String,
            reply: std::sync::Mutex<Option<tokio::sync::oneshot::Receiver<bool>>>,
            actions: std::sync::Arc<std::sync::Mutex<Vec<Action>>>,
        }

        #[async_trait::async_trait()]
        impl AdapterClient for PromptingAdapter {
            async fn get_extension_client(
                &self,
                _extension: ExtensionData,
            ) -> Result<Box<dyn ExtensionClient>> {
                Ok(Box::new(PromptingClient {
                    path: self.path.clone(),
                    reply: std::sync::Mutex::new(self.reply.lock().unwrap().take()),
                    actions: self.actions.clone(),
                }))
            }

            async fn get_path(&self) -> Result<String> {
                Ok(self.path.clone())
            }
        }

        #[derive(Debug)]
        struct PromptingClient {
            path: String,
            reply: std::sync::Mutex<Option<tokio::sync::oneshot::Receiver<bool>>>,
            actions: std::sync::Arc<std::sync::Mutex<Vec<Action>>>,
        }

        #[async_trait::async_trait()]
        impl ExtensionClient for PromptingClient {
            async fn load_data(&self, _key: &str) -> Result<String> {
                Ok(String::new())
            }

            async fn set_entry_setting(
                &self,
                _entry: EntryId,
                _key: String,
                _value: SettingValue,
            ) -> Result<()> {
                Ok(())
            }

            async fn store_data(&self, _key: &str, _data: String) -> Result<()> {
                Ok(())
            }

            async fn load_data_secure(&self, _key: &str) -> Result<String> {
                Ok(String::new())
            }

            async fn store_data_secure(&self, _key: &str, _data: String) -> Result<()> {
                Ok(())
            }

            async fn do_action(&self, action: &Action) -> Result<()> {
                self.actions.lock().unwrap().push(action.clone());
                Ok(())
            }

            async fn store_set(&self, _key: &str, _value: serde_json::Value) -> Result<()> {
                Ok(())
            }

            async fn request_permission(
                &self,
                _permission: &Permission,
                _msg: Option<String>,
            ) -> Result<bool> {
                let reply = self.reply.lock().unwrap().take();
                match reply {
                    Some(reply) => Ok(reply.await.unwrap_or(false)),
                    None => Ok(true),
                }
            }

            async fn get_path(&self) -> Result<String> {
                Ok(self.path.clone())
            }
        }

        let dir =
            std::env::temp_dir().join(format!("dion-prompt-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;

        // The extension mimics novellist: the trigger writes a signal, then
        // does a Nav action, which prompts for the ActionPopup permission.
        let code = r#"
import { doAction } from "action";
import { set } from "store";

export default class {
    async load() {}
    async mapEntry(entry) {
        return { entry, settings: {} };
    }
    async onEvent(data) {
        if (data.type === "Invoke" && data.handler === "navSearch") {
            await set("query", "some query");
            await doAction({
                type: "Nav",
                title: "Bind",
                content: { type: "Text", text: "hi", style: null },
            });
        }
        return undefined;
    }
}
"#;
        let manifest = serde_json::json!({
            "id": "prompting",
            "name": "prompting",
            "url": "https://prompting.example",
            "icon": "https://prompting.example/icon.png",
            "nsfw": false,
            "media_type": [],
            "extension_type": [],
            "version": "1.0.0",
            "license": "MIT",
            "api_version": "*",
        });
        let source = format!("//{manifest}\n{code}");

        let (send_reply, reply) = tokio::sync::oneshot::channel::<bool>();
        let actions: std::sync::Arc<std::sync::Mutex<Vec<Action>>> = Default::default();
        let adapter = DionExtensionAdapter::new(Box::new(PromptingAdapter {
            path: dir.to_string_lossy().into_owned(),
            reply: std::sync::Mutex::new(Some(reply)),
            actions: actions.clone(),
        }))
        .await?;

        let mut extension = adapter.install_source(source).await?;
        extension.set_enabled(true).await?;

        // The host answers the prompt from another thread, like the user
        // clicking Allow while the dialog has the extension waiting. The
        // delay stays well under the test-mode PROMPT_TIMEOUT.
        let click_allow = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            send_reply.send(true).unwrap();
        });

        // The trigger event runs `doAction(Nav)`, which prompts for the
        // ActionPopup permission and must finish once the host granted it.
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            extension.event(
                EventData::Invoke {
                    handler: "navSearch".to_string(),
                    payload: "{}".to_string(),
                },
                None,
            ),
        )
        .await
        .expect("trigger event never finished: the executor is stuck")?;
        // Triggers return nothing; only the completion itself matters here.

        click_allow.await.unwrap();
        assert_eq!(
            actions.lock().unwrap().len(),
            1,
            "the Nav action did not run"
        );
        assert!(
            extension
                .get_data()
                .read()
                .await
                .permission
                .has_permission(&Permission::ActionPopup)
        );

        // The executor must be free again: another entry's mapEntry completes.
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            extension.map_entry(
                EntryDetailed {
                    id: EntryId {
                        uid: "Some".to_string(),
                        iddata: Default::default(),
                    },
                    poster: Default::default(),
                    url: Default::default(),
                    titles: Default::default(),
                    author: Default::default(),
                    ui: Default::default(),
                    meta: Default::default(),
                    media_type: Default::default(),
                    status: Default::default(),
                    description: Default::default(),
                    language: Default::default(),
                    cover: Default::default(),
                    episodes: Default::default(),
                    genres: Default::default(),
                    rating: Default::default(),
                    views: Default::default(),
                    length: Default::default(),
                },
                Default::default(),
                None,
            ),
        )
        .await
        .expect("queued map_entry never finished: the executor is stuck")?;
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    /// A host that never answers a permission prompt must not wedge the
    /// extension's single JS executor forever: the task fails after
    /// `PROMPT_TIMEOUT` and later tasks (other entries) still run.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn never_answered_permission_prompt_frees_the_executor() -> Result<()> {
        struct SilentAdapter {
            path: String,
        }

        #[async_trait::async_trait()]
        impl AdapterClient for SilentAdapter {
            async fn get_extension_client(
                &self,
                _extension: ExtensionData,
            ) -> Result<Box<dyn ExtensionClient>> {
                Ok(Box::new(SilentClient {
                    path: self.path.clone(),
                }))
            }

            async fn get_path(&self) -> Result<String> {
                Ok(self.path.clone())
            }
        }

        #[derive(Debug)]
        struct SilentClient {
            path: String,
        }

        #[async_trait::async_trait()]
        impl ExtensionClient for SilentClient {
            async fn load_data(&self, _key: &str) -> Result<String> {
                Ok(String::new())
            }

            async fn set_entry_setting(
                &self,
                _entry: EntryId,
                _key: String,
                _value: SettingValue,
            ) -> Result<()> {
                Ok(())
            }

            async fn store_data(&self, _key: &str, _data: String) -> Result<()> {
                Ok(())
            }

            async fn load_data_secure(&self, _key: &str) -> Result<String> {
                Ok(String::new())
            }

            async fn store_data_secure(&self, _key: &str, _data: String) -> Result<()> {
                Ok(())
            }

            async fn do_action(&self, _action: &Action) -> Result<()> {
                Ok(())
            }

            async fn store_set(&self, _key: &str, _value: serde_json::Value) -> Result<()> {
                Ok(())
            }

            async fn request_permission(
                &self,
                _permission: &Permission,
                _msg: Option<String>,
            ) -> Result<bool> {
                // The host dialog is stuck: the reply never arrives.
                std::future::pending::<()>().await;
                unreachable!()
            }

            async fn get_path(&self) -> Result<String> {
                Ok(self.path.clone())
            }
        }

        let dir =
            std::env::temp_dir().join(format!("dion-silent-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;

        let code = r#"
import { doAction } from "action";

export default class {
    async load() {}
    async mapEntry(entry) {
        return { entry, settings: {} };
    }
    async onEvent(data) {
        if (data.type === "Invoke" && data.handler === "navSearch") {
            await doAction({
                type: "Nav",
                title: "Bind",
                content: { type: "Text", text: "hi", style: null },
            });
        }
        return undefined;
    }
}
"#;
        let manifest = serde_json::json!({
            "id": "silent",
            "name": "silent",
            "url": "https://silent.example",
            "icon": "https://silent.example/icon.png",
            "nsfw": false,
            "media_type": [],
            "extension_type": [],
            "version": "1.0.0",
            "license": "MIT",
            "api_version": "*",
        });
        let source = format!("//{manifest}\n{code}");

        let adapter = DionExtensionAdapter::new(Box::new(SilentAdapter {
            path: dir.to_string_lossy().into_owned(),
        }))
        .await?;
        let mut extension = adapter.install_source(source).await?;
        extension.set_enabled(true).await?;

        // The trigger waits on the never-answering prompt; it must error out
        // on the (test-shortened) prompt timeout, not hang forever.
        let stalled = extension.event(
            EventData::Invoke {
                handler: "navSearch".to_string(),
                payload: "{}".to_string(),
            },
            None,
        );
        let resolved = tokio::time::timeout(std::time::Duration::from_secs(5), stalled)
            .await
            .expect("the stalled trigger did not time out: the executor is wedged")
            .unwrap_err();
        assert!(
            resolved
                .chain()
                .any(|cause| cause.to_string().contains("got no answer")),
            "unexpected error: {resolved:#}"
        );

        // The executor must be free again afterwards.
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            extension.map_entry(
                EntryDetailed {
                    id: EntryId {
                        uid: "Some".to_string(),
                        iddata: Default::default(),
                    },
                    poster: Default::default(),
                    url: Default::default(),
                    titles: Default::default(),
                    author: Default::default(),
                    ui: Default::default(),
                    meta: Default::default(),
                    media_type: Default::default(),
                    status: Default::default(),
                    description: Default::default(),
                    language: Default::default(),
                    cover: Default::default(),
                    episodes: Default::default(),
                    genres: Default::default(),
                    rating: Default::default(),
                    views: Default::default(),
                    length: Default::default(),
                },
                Default::default(),
                None,
            ),
        )
        .await
        .expect("queued map_entry never finished: the executor is wedged")?;
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    fn setup_mock_server() -> MockServer {
        let server: MockServer = MockServer::start();

        // Create a mock on the server.
        let _ = server.mock(|when, then| {
            when.method(GET).path("/getEntry");
            then.status(200)
                .header("content-type", "application/json")
                .body(
                    serde_json::to_string(&EntryDetailed {
                        id: EntryId {
                            uid: "Some".to_string(),
                            iddata: Default::default(),
                        },
                        poster: Default::default(),
                        url: Default::default(),
                        titles: Default::default(),
                        author: Default::default(),
                        ui: Default::default(),
                        meta: Default::default(),
                        media_type: Default::default(),
                        status: Default::default(),
                        description: Default::default(),
                        language: Default::default(),
                        cover: Default::default(),
                        episodes: Default::default(),
                        genres: Default::default(),
                        rating: Default::default(),
                        views: Default::default(),
                        length: Default::default(),
                    })
                    .unwrap(),
                );
        });
        let _ = server.mock(|when, then| {
            when.method(GET).path("/getEntries");
            then.status(200)
                .header("content-type", "application/json")
                .body(
                    serde_json::to_string(&vec![Entry {
                        author: Default::default(),
                        cover: Default::default(),
                        id: EntryId {
                            uid: "Some".to_string(),
                            iddata: Default::default(),
                        },
                        length: Default::default(),
                        media_type: Default::default(),
                        rating: Default::default(),
                        title: Default::default(),
                        views: Default::default(),
                        url: Default::default(),
                    }])
                    .unwrap(),
                );
        });
        let _ = server.mock(|when, then| {
            when.method(GET).path("/getSource");
            then.status(200)
                .header("content-type", "application/json")
                .body(
                    serde_json::to_string(&Source::Paragraphlist {
                        paragraphs: vec![],
                        audio: None,
                    })
                    .unwrap(),
                );
        });
        server
    }

    const EXTENSION_PATH: &str = r#"../../tests/extensions/native/.dist"#;
    const ARGUMENTS_EXTENSION_PATH: &str = r#"../../tests/extensions/arguments/.dist"#;

    #[tokio::test]
    async fn browse() -> Result<()> {
        simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        extension.browse(1, HashMap::new(), None).await?;
        Ok(())
    }

    #[tokio::test]
    async fn search() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        extension
            .search(1, "".to_string(), HashMap::new(), None)
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn handle_url() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        extension.handle_url("Some".to_string(), None).await?;
        Ok(())
    }

    #[tokio::test]
    async fn detail() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        let entry = extension
            .detail(
                EntryId {
                    uid: "Some".to_string(),
                    iddata: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn refresh_fallback() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        let detail = extension
            .detail(
                EntryId {
                    uid: "Some".to_string(),
                    iddata: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        // The native test extension exports no refresh, so this must fall
        // back to a plain detail fetch of the stored entry's id.
        let refreshed = extension
            .refresh(detail.entry, Default::default(), None)
            .await?;
        assert_eq!(refreshed.entry.id.uid, "Some");
        Ok(())
    }

    #[tokio::test]
    async fn refresh() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(ARGUMENTS_EXTENSION_PATH, &server).await?;
        let detail = extension
            .detail(
                EntryId {
                    uid: "Some".to_string(),
                    iddata: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        // The arguments test extension refreshes by echoing the received
        // entry with an extra title, proving the stored entry reached JS.
        let refreshed = extension
            .refresh(detail.entry, Default::default(), None)
            .await?;
        assert!(
            refreshed
                .entry
                .titles
                .contains(&"refreshed by refresh".to_string())
        );
        Ok(())
    }

    #[tokio::test]
    async fn source() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        let source = extension
            .source(
                EpisodeId {
                    uid: "Some".to_string(),
                    iddata: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn map_entry() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        let entry = extension
            .map_entry(
                EntryDetailed {
                    id: EntryId {
                        uid: "Some".to_string(),
                        iddata: Default::default(),
                    },
                    poster: Default::default(),
                    url: Default::default(),
                    titles: Default::default(),
                    author: Default::default(),
                    ui: Default::default(),
                    meta: Default::default(),
                    media_type: Default::default(),
                    status: Default::default(),
                    description: Default::default(),
                    language: Default::default(),
                    cover: Default::default(),
                    episodes: Default::default(),
                    genres: Default::default(),
                    rating: Default::default(),
                    views: Default::default(),
                    length: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn on_entry_activity() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        extension
            .on_entry_activity(
                EntryActivity::EpisodeActivity { progress: 43 },
                EntryDetailed {
                    id: EntryId {
                        uid: "Some".to_string(),
                        iddata: Default::default(),
                    },
                    poster: Default::default(),
                    url: Default::default(),
                    titles: Default::default(),
                    author: Default::default(),
                    ui: Default::default(),
                    meta: Default::default(),
                    media_type: Default::default(),
                    status: Default::default(),
                    description: Default::default(),
                    language: Default::default(),
                    cover: Default::default(),
                    episodes: Default::default(),
                    genres: Default::default(),
                    rating: Default::default(),
                    views: Default::default(),
                    length: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn map_source() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        let source = extension
            .map_source(
                Source::Paragraphlist {
                    paragraphs: vec![],
                    audio: None,
                },
                EpisodeId {
                    uid: "Some".to_string(),
                    iddata: Default::default(),
                },
                test_entry(),
                Default::default(),
                None,
            )
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn reload() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let mut extension = setup_extension(EXTENSION_PATH, &server).await?;
        extension.reload().await?;
        Ok(())
    }

    #[tokio::test]
    async fn get_data() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let extension = setup_extension(EXTENSION_PATH, &server).await?;
        let data = extension.get_data().read().await;
        Ok(())
    }

    #[tokio::test]
    async fn end_to_end() -> Result<()> {
        // simple_logger::SimpleLogger::new().env().init().unwrap();
        let server = setup_mock_server();
        let mut extension = setup_extension(EXTENSION_PATH, &server).await?;
        extension.browse(1, HashMap::new(), None).await?;
        extension
            .search(1, "".to_string(), HashMap::new(), None)
            .await?;
        extension.handle_url("Some".to_string(), None).await?;
        let entry = extension
            .detail(
                EntryId {
                    uid: "Some".to_string(),
                    iddata: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        extension
            .map_entry(entry.entry, Default::default(), None)
            .await?;
        extension
            .on_entry_activity(
                EntryActivity::EpisodeActivity { progress: 43 },
                EntryDetailed {
                    id: EntryId {
                        uid: "Some".to_string(),
                        iddata: Default::default(),
                    },
                    poster: Default::default(),
                    url: Default::default(),
                    titles: Default::default(),
                    author: Default::default(),
                    ui: Default::default(),
                    meta: Default::default(),
                    media_type: Default::default(),
                    status: Default::default(),
                    description: Default::default(),
                    language: Default::default(),
                    cover: Default::default(),
                    episodes: Default::default(),
                    genres: Default::default(),
                    rating: Default::default(),
                    views: Default::default(),
                    length: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        let source = extension
            .source(
                EpisodeId {
                    uid: "Some".to_string(),
                    iddata: Default::default(),
                },
                Default::default(),
                None,
            )
            .await?;
        extension
            .map_source(
                source.source,
                EpisodeId {
                    uid: "Some".to_string(),
                    iddata: Default::default(),
                },
                test_entry(),
                Default::default(),
                None,
            )
            .await?;
        extension.reload().await?;
        Ok(())
    }

    async fn auth_secrets_after_expiry(
        name: &str,
        server: &MockServer,
        expected: serde_json::Value,
    ) -> Result<(Box<dyn Extension>, std::path::PathBuf)> {
        use dion_runtime::data::auth::{Account, AuthCreds, AuthData};

        let dir = std::env::temp_dir().join(format!("dion-oauth-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let code = r#"
import { getAuthSecret } from "auth";

export default class {
    async load() {}
    async onEvent(data) {
        const results = await Promise.allSettled([
            getAuthSecret("oauth.example"),
            getAuthSecret("oauth.example"),
        ]);
        const tokens = JSON.stringify(
            results.map((r) => (r.status === "fulfilled" ? r.value.access_token : "error")),
        );
        if (tokens !== data.payload) {
            throw new Error(`getAuthSecret gave ${tokens}`);
        }
        return undefined;
    }
}
"#;
        let manifest = serde_json::json!({
            "id": name, "name": name, "url": "https://oauth.example",
            "icon": "https://oauth.example/icon.png", "nsfw": false, "media_type": [],
            "extension_type": [], "version": "1.0.0", "license": "MIT", "api_version": "*",
        });
        let adapter = DionExtensionAdapter::new(Box::new(TestAdapterClient {
            path: dir.to_string_lossy().into_owned(),
        }))
        .await?;
        let mut extension = adapter
            .install_source(format!("//{manifest}\n{code}"))
            .await?;
        extension
            .get_data()
            .write()
            .await
            .auth
            .merge_auth(&Account {
                domain: "oauth.example".to_string(),
                user_name: None,
                cover: None,
                auth: AuthData::OAuth {
                    authorization_url: server.url("/authorize"),
                    token_url: Some(server.url("/token")),
                    client_id: "client".to_string(),
                    client_secret: None,
                    scope: None,
                },
                creds: Some(AuthCreds::OAuth {
                    access_token: "expired".to_string(),
                    refresh_token: Some("refresh-1".to_string()),
                    expires_at: Some(1),
                }),
            });
        extension.set_enabled(true).await?;
        extension
            .event(
                EventData::Invoke {
                    handler: "secret".to_string(),
                    payload: expected.to_string(),
                },
                None,
            )
            .await?;
        Ok((extension, dir))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn expired_oauth_token_is_refreshed_once() -> Result<()> {
        use dion_runtime::data::auth::AuthCreds;
        use httpmock::Method::POST;

        let server = MockServer::start_async().await;
        let refresh = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path("/token")
                    .body_contains("grant_type=refresh_token")
                    .body_contains("refresh_token=refresh-1")
                    .body_contains("client_id=client");
                then.status(200).json_body(serde_json::json!({
                    "access_token": "fresh",
                    "refresh_token": "refresh-2",
                    "expires_in": 3600,
                }));
            })
            .await;
        let (extension, dir) = auth_secrets_after_expiry(
            "oauth-refresh",
            &server,
            serde_json::json!(["fresh", "fresh"]),
        )
        .await?;

        refresh.assert_hits_async(1).await;
        let store = extension.get_data().read().await;
        let creds = store.auth.get_accounts()[0].creds.clone();
        assert!(matches!(
            creds,
            Some(AuthCreds::OAuth { access_token, refresh_token: Some(r), expires_at: Some(_) })
                if access_token == "fresh" && r == "refresh-2"
        ));
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn refused_oauth_refresh_signs_out() -> Result<()> {
        use httpmock::Method::POST;

        let server = MockServer::start_async().await;
        let refresh = server
            .mock_async(|when, then| {
                when.method(POST).path("/token");
                then.status(400)
                    .json_body(serde_json::json!({ "error": "invalid_grant" }));
            })
            .await;
        let (extension, dir) = auth_secrets_after_expiry(
            "oauth-refused",
            &server,
            serde_json::json!(["error", "error"]),
        )
        .await?;

        refresh.assert_hits_async(1).await;
        assert!(
            !extension
                .get_data()
                .read()
                .await
                .auth
                .is_logged_in("oauth.example")
        );
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    mod concurrency {
        use super::*;
        use std::sync::{Arc, OnceLock};
        use std::time::Duration;

        type Slot = Arc<OnceLock<Arc<dyn Extension>>>;

        struct ReentrantAdapter {
            path: String,
            slot: Slot,
        }

        #[async_trait::async_trait()]
        impl AdapterClient for ReentrantAdapter {
            async fn get_extension_client(
                &self,
                _extension: ExtensionData,
            ) -> Result<Box<dyn ExtensionClient>> {
                Ok(Box::new(ReentrantClient {
                    path: self.path.clone(),
                    slot: self.slot.clone(),
                }))
            }

            async fn get_path(&self) -> Result<String> {
                Ok(self.path.clone())
            }
        }

        /// Answers `doAction` by calling back into the extension that asked,
        /// like the app does when an import maps the new entry through the
        /// importing tracker.
        struct ReentrantClient {
            path: String,
            slot: Slot,
        }

        impl std::fmt::Debug for ReentrantClient {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct("ReentrantClient").finish_non_exhaustive()
            }
        }

        #[async_trait::async_trait()]
        impl ExtensionClient for ReentrantClient {
            async fn load_data(&self, _key: &str) -> Result<String> {
                Ok(String::new())
            }

            async fn set_entry_setting(
                &self,
                _entry: EntryId,
                _key: String,
                _value: SettingValue,
            ) -> Result<()> {
                Ok(())
            }

            async fn store_data(&self, _key: &str, _data: String) -> Result<()> {
                Ok(())
            }

            async fn load_data_secure(&self, _key: &str) -> Result<String> {
                Ok(String::new())
            }

            async fn store_data_secure(&self, _key: &str, _data: String) -> Result<()> {
                Ok(())
            }

            async fn do_action(&self, _action: &Action) -> Result<()> {
                let extension = self.slot.get().cloned().expect("extension not set");
                extension
                    .map_entry(test_entry(), Default::default(), None)
                    .await?;
                Ok(())
            }

            async fn store_set(&self, _key: &str, _value: serde_json::Value) -> Result<()> {
                Ok(())
            }

            async fn request_permission(
                &self,
                _permission: &Permission,
                _msg: Option<String>,
            ) -> Result<bool> {
                Ok(true)
            }

            async fn get_path(&self) -> Result<String> {
                Ok(self.path.clone())
            }
        }

        const CODE: &str = r#"
import { doAction } from "action";

export default class {
    async load() {}
    async mapEntry(entry) {
        return { entry, settings: {} };
    }
    async onEvent(data) {
        if (data.handler === "reenter") {
            await doAction({ type: "ShowToast", message: "hi", kind: "Info" });
        } else if (data.handler === "hang") {
            // Never settles, and the interval keeps the loop from ever
            // looking idle.
            setInterval(() => {}, 20);
            await new Promise(() => {});
        }
        return undefined;
    }
}
"#;

        async fn install(name: &str) -> Result<(Arc<dyn Extension>, std::path::PathBuf)> {
            let dir = std::env::temp_dir().join(format!("dion-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            let manifest = serde_json::json!({
                "id": name, "name": name, "url": "https://concurrent.example",
                "icon": "https://concurrent.example/icon.png", "nsfw": false,
                "media_type": [], "extension_type": [], "version": "1.0.0",
                "license": "MIT", "api_version": "*",
            });
            let slot: Slot = Default::default();
            let adapter = DionExtensionAdapter::new(Box::new(ReentrantAdapter {
                path: dir.to_string_lossy().into_owned(),
                slot: slot.clone(),
            }))
            .await?;
            let mut extension = adapter
                .install_source(format!("//{manifest}\n{CODE}"))
                .await?;
            extension.set_enabled(true).await?;
            let extension: Arc<dyn Extension> = Arc::from(extension);
            let _ = slot.set(extension.clone());
            Ok((extension, dir))
        }

        fn invoke(handler: &str) -> EventData {
            EventData::Invoke {
                handler: handler.to_string(),
                payload: "{}".to_string(),
            }
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn host_calling_back_into_a_waiting_extension_does_not_deadlock() -> Result<()> {
            let (extension, dir) = install("reentrant").await?;
            tokio::time::timeout(
                Duration::from_secs(10),
                extension.event(invoke("reenter"), None),
            )
            .await
            .expect("the extension deadlocked on the host calling back into it")?;
            let _ = std::fs::remove_dir_all(dir);
            Ok(())
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_hanging_task_does_not_block_the_next_one() -> Result<()> {
            let (extension, dir) = install("hanging").await?;
            let hung = extension.clone();
            let hanging = tokio::spawn(async move { hung.event(invoke("hang"), None).await });
            tokio::time::sleep(Duration::from_millis(100)).await;
            tokio::time::timeout(
                Duration::from_secs(10),
                extension.map_entry(test_entry(), Default::default(), None),
            )
            .await
            .expect("a hanging task blocked the rest of the extension")?;
            assert!(!hanging.is_finished());
            hanging.abort();
            let _ = std::fs::remove_dir_all(dir);
            Ok(())
        }
    }

    mod jobs {
        use super::*;
        use dion_runtime::data::settings::SettingsUI;
        use std::sync::{Arc, Mutex};

        struct RecordingAdapter {
            path: String,
            actions: Arc<Mutex<Vec<Action>>>,
        }

        #[async_trait::async_trait()]
        impl AdapterClient for RecordingAdapter {
            async fn get_extension_client(
                &self,
                _extension: ExtensionData,
            ) -> Result<Box<dyn ExtensionClient>> {
                Ok(Box::new(RecordingClient {
                    path: self.path.clone(),
                    actions: self.actions.clone(),
                }))
            }

            async fn get_path(&self) -> Result<String> {
                Ok(self.path.clone())
            }
        }

        #[derive(Debug)]
        struct RecordingClient {
            path: String,
            actions: Arc<Mutex<Vec<Action>>>,
        }

        #[async_trait::async_trait()]
        impl ExtensionClient for RecordingClient {
            async fn load_data(&self, _key: &str) -> Result<String> {
                Ok(String::new())
            }

            async fn set_entry_setting(
                &self,
                _entry: EntryId,
                _key: String,
                _value: SettingValue,
            ) -> Result<()> {
                Ok(())
            }

            async fn store_data(&self, _key: &str, _data: String) -> Result<()> {
                Ok(())
            }

            async fn load_data_secure(&self, _key: &str) -> Result<String> {
                Ok(String::new())
            }

            async fn store_data_secure(&self, _key: &str, _data: String) -> Result<()> {
                Ok(())
            }

            async fn do_action(&self, action: &Action) -> Result<()> {
                self.actions.lock().unwrap().push(action.clone());
                Ok(())
            }

            async fn store_set(&self, _key: &str, _value: serde_json::Value) -> Result<()> {
                Ok(())
            }

            async fn request_permission(
                &self,
                permission: &Permission,
                _msg: Option<String>,
            ) -> Result<bool> {
                bail!("job progress must not prompt, asked for {permission:?}")
            }

            async fn get_path(&self) -> Result<String> {
                Ok(self.path.clone())
            }
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn periodic_trigger_registers_its_setting_and_reports_progress() -> Result<()> {
            let dir = std::env::temp_dir().join(format!("dion-jobs-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            let actions: Arc<Mutex<Vec<Action>>> = Default::default();
            let adapter = DionExtensionAdapter::new(Box::new(RecordingAdapter {
                path: dir.to_string_lossy().into_owned(),
                actions: actions.clone(),
            }))
            .await?;
            let source =
                std::fs::read_to_string("../../tests/extensions/customui/.dist/customui.dion.js")?;
            let mut extension = adapter.install_source(source).await?;
            extension.set_enabled(true).await?;

            {
                let store = extension.get_data().read().await;
                let setting = store
                    .settings
                    .get_setting("job:customui_job", &SettingKind::Extension)
                    .expect("the job setting was not registered");
                assert_eq!(setting.label, "Demo job");
                assert!(matches!(setting.value, SettingValue::Number { data } if data == 6.0));
                assert!(matches!(
                    &setting.ui,
                    Some(SettingsUI::Job { trigger, description: Some(d) })
                        if trigger == "customui_job" && d == "Counts to two"
                ));
            }

            extension
                .event(
                    EventData::Invoke {
                        handler: "customui_job".to_string(),
                        payload: String::new(),
                    },
                    None,
                )
                .await?;
            let progress: Vec<(String, String, Option<f64>)> = actions
                .lock()
                .unwrap()
                .iter()
                .map(|a| match a {
                    Action::JobProgress {
                        job,
                        status,
                        progress,
                    } => (job.clone(), status.clone(), *progress),
                    other => panic!("unexpected action {other:?}"),
                })
                .collect();
            let job = "customui_job".to_string();
            assert_eq!(
                progress,
                vec![
                    (job.clone(), "Counting".to_string(), None),
                    (job.clone(), "One of two".to_string(), Some(0.5)),
                    (job, "Counted to two".to_string(), Some(1.0)),
                ]
            );
            let _ = std::fs::remove_dir_all(dir);
            Ok(())
        }
    }
}
