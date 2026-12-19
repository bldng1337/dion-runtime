// pub mod auth;
pub mod client_data;
pub mod data;
pub mod extension;
pub mod file_url;
pub mod logger;
pub mod store;

#[allow(unused_variables)]
#[allow(dead_code)]
#[allow(unreachable_code)]
#[cfg(test)]
mod test {

    use std::{collections::HashMap, sync::Arc};

    use crate::{
        client_data::{AdapterClient, ExtensionClient},
        data::{
            action::{Action, EventData, EventResult},
            activity::EntryActivity,
            auth::Account,
            extension::ExtensionData,
            extension_repo::{ExtensionRepo, RemoteExtension, RemoteExtensionResult},
            permission::Permission,
            settings::{Setting, SettingValue},
            source::{
                EntryDetailed, EntryDetailedResult, EntryId, EntryListResult, EpisodeId, Link,
                Source, SourceResult,
            },
        },
        extension::{Adapter, Extension},
        store::{
            auth::AuthStore, permission::PermissionStore, settings::SettingStore, ExtensionStore,
        },
    };

    use anyhow::Result;
    use tokio::sync::RwLock;
    use tokio_util::sync::CancellationToken;

    struct TestExtensionManager {
        manager: Box<dyn AdapterClient>,
    }

    impl TestExtensionManager {
        fn new(client: Box<dyn AdapterClient>) -> Self {
            Self { manager: client }
        }
    }

    #[async_trait::async_trait()]
    impl Adapter for TestExtensionManager {
        async fn get_extensions(&self) -> Result<Vec<Box<dyn Extension>>> {
            let client = self
                .manager
                .get_extension_client(ExtensionData {
                    ..Default::default()
                })
                .await?;
            Ok(vec![Box::new(
                TestExtension::new("Some Extension".to_string(), client).await,
            )])
        }

        async fn get_remote_extension(
            &self,
            url: &ExtensionRepo,
            extension_id: String,
        ) -> Result<Option<RemoteExtension>> {
            Ok(None)
        }

        async fn install(&self, url: &str) -> Result<Box<dyn Extension>> {
            let client = self
                .manager
                .get_extension_client(ExtensionData {
                    ..Default::default()
                })
                .await?;
            Ok(Box::new(TestExtension::new(url.to_string(), client).await))
        }

        async fn uninstall(&self, ext: &Box<dyn Extension>) -> Result<()> {
            Ok(())
        }

        async fn get_repo(&self, url: &str) -> Result<ExtensionRepo> {
            Ok(ExtensionRepo {
                name: "TestRepo".to_string(),
                description: "Test".to_string(),
                remote_id: "testrepo".to_string(),
                url: todo!(),
            })
        }

        async fn browse_repo(
            &self,
            repo: &ExtensionRepo,
            page: i32,
        ) -> Result<RemoteExtensionResult> {
            Ok(RemoteExtensionResult {
                ..Default::default()
            })
        }
    }

    struct TestExtension {
        enabled: bool,
        name: String,
        client: Box<dyn ExtensionClient>,
        store: Arc<RwLock<ExtensionStore>>,
    }

    impl TestExtension {
        async fn new(name: String, client: Box<dyn ExtensionClient>) -> Self {
            Self {
                enabled: false,
                name,
                store: Arc::new(RwLock::new(ExtensionStore {
                    data: ExtensionData::default(),
                    permission: PermissionStore::new(client.as_ref()).await,
                    settings: SettingStore::new(client.as_ref()).await,
                    auth: AuthStore::new(client.as_ref()).await,
                })),
                client,
            }
        }
    }

    #[async_trait::async_trait()]
    impl Extension for TestExtension {
        async fn validate(
            &self,
            account: Account,
            token: Option<CancellationToken>,
        ) -> Result<Option<Account>> {
            Ok(Some(account))
        }

        fn is_enabled(&self) -> bool {
            self.enabled
        }

        fn get_data(&self) -> &RwLock<ExtensionStore> {
            &self.store
        }

        fn get_client(&self) -> &dyn ExtensionClient {
            self.client.as_ref()
        }

        async fn set_enabled(&mut self, enabled: bool) -> Result<()> {
            self.enabled = enabled;
            Ok(())
        }

        async fn reload(&mut self) -> Result<()> {
            Ok(())
        }

        async fn event(
            &self,
            event: EventData,
            token: Option<CancellationToken>,
        ) -> Result<Option<EventResult>> {
            Ok(None)
        }

        async fn browse(
            &self,
            page: i32,
            settings: HashMap<String, Setting>,
            token: Option<CancellationToken>,
        ) -> Result<EntryListResult> {
            Ok(EntryListResult {
                settings,
                ..Default::default()
            })
        }

        async fn search(
            &self,
            page: i32,
            filter: String,
            settings: HashMap<String, Setting>,
            token: Option<CancellationToken>,
        ) -> Result<EntryListResult> {
            Ok(EntryListResult {
                settings,
                ..Default::default()
            })
        }

        async fn handle_url(&self, url: String, token: Option<CancellationToken>) -> Result<bool> {
            Ok(true)
        }

        async fn detail(
            &self,
            entryid: EntryId,
            settings: HashMap<String, Setting>,
            token: Option<CancellationToken>,
        ) -> Result<EntryDetailedResult> {
            todo!()
        }

        async fn source(
            &self,
            epid: EpisodeId,
            settings: HashMap<String, Setting>,
            token: Option<CancellationToken>,
        ) -> Result<SourceResult> {
            Ok(SourceResult {
                source: Source::Pdf {
                    link: Link {
                        url: "some".to_string(),
                        header: None,
                    },
                },
                settings,
            })
        }

        async fn map_entry(
            &self,
            entry: EntryDetailed,
            settings: HashMap<String, Setting>,
            token: Option<CancellationToken>,
        ) -> Result<EntryDetailedResult> {
            Ok(EntryDetailedResult { entry, settings })
        }

        async fn on_entry_activity(
            &self,
            activity: EntryActivity,
            entry: EntryDetailed,
            settings: HashMap<String, Setting>,
            token: Option<CancellationToken>,
        ) -> Result<()> {
            Ok(())
        }

        async fn map_source(
            &self,
            source: Source,
            epid: EpisodeId,
            _entry: EntryDetailed,
            settings: HashMap<String, Setting>,
            token: Option<CancellationToken>,
        ) -> Result<SourceResult> {
            Ok(SourceResult { source, settings })
        }
    }

    struct TestClientManagerData {}

    #[async_trait::async_trait()]
    impl AdapterClient for TestClientManagerData {
        async fn get_extension_client(
            &self,
            extension: ExtensionData,
        ) -> Result<Box<dyn ExtensionClient>> {
            Ok(Box::new(TestClientExtensionData {}))
        }

        async fn get_path(&self) -> Result<String> {
            Ok(String::new())
        }
    }

    #[derive(Debug)]
    struct TestClientExtensionData {}

    #[async_trait::async_trait()]
    impl ExtensionClient for TestClientExtensionData {
        async fn load_data(&self, key: &str) -> Result<String> {
            Ok(String::new())
        }

        async fn store_data(&self, key: &str, data: String) -> Result<()> {
            Ok(())
        }

        async fn set_entry_setting(
            &self,
            entry: EntryId,
            key: String,
            value: SettingValue,
        ) -> Result<()> {
            Ok(())
        }

        async fn load_data_secure(&self, key: &str) -> Result<String> {
            Ok(String::new())
        }

        async fn store_data_secure(&self, key: &str, data: String) -> Result<()> {
            Ok(())
        }

        async fn do_action(&self, action: &Action) -> Result<()> {
            Ok(())
        }

        async fn store_set(&self, _key: &str, _value: serde_json::Value) -> Result<()> {
            Ok(())
        }

        async fn request_permission(
            &self,
            permission: &Permission,
            msg: Option<String>,
        ) -> Result<bool> {
            Ok(true)
        }

        async fn get_path(&self) -> Result<String> {
            Ok(String::new())
        }
    }

    #[tokio::test]
    async fn simple_test() {
        let testclient = TestExtensionManager::new(Box::new(TestClientManagerData {}));
        for mut extension in testclient.get_extensions().await.unwrap() {
            assert!(!extension.is_enabled());
            extension.set_enabled(true).await.unwrap();
            assert!(extension.is_enabled());
        }
    }
}
