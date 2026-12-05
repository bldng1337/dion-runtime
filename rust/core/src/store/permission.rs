use std::sync::Arc;

use anyhow::Result;
use tokio::sync::{Mutex, RwLock};

use crate::{client_data::ExtensionClient, data::permission::Permission, store::ExtensionStore};

pub const PERMISSION_STORAGE_KEY: &str = "permission";

#[derive(Debug, Clone, Default)]
pub struct PermissionStore {
    permissions: Vec<Permission>,
    /// Orders writes made through `persist_current`.
    persist_lock: Arc<Mutex<()>>,
}

impl PermissionStore {
    pub async fn new(client: &dyn ExtensionClient) -> Self {
        let mut ret = Self::default();
        // A failed load must not abort startup: the extension stays usable and
        // the persisted state is kept for a later successful load. Starting
        // empty here means the next save overwrites persisted permissions, but
        // failing would leave the user without a working extension AND without
        // their data.
        let _ = ret.load_data(client).await;
        ret
    }

    async fn load_data(&mut self, client: &dyn ExtensionClient) -> Result<()> {
        let data = client.load_data_secure(PERMISSION_STORAGE_KEY).await?;
        if data.trim().is_empty() {
            return Ok(());
        }
        self.permissions = serde_json::from_str(&data)?;
        Ok(())
    }

    pub async fn save_state(&self, client: &dyn ExtensionClient) -> Result<()> {
        Self::persist(&self.permissions, client).await
    }

    pub async fn persist(permissions: &[Permission], client: &dyn ExtensionClient) -> Result<()> {
        client
            .store_data_secure(PERMISSION_STORAGE_KEY, serde_json::to_string(permissions)?)
            .await
    }

    /// Persists the permissions of `store` as they are once earlier writes
    /// have finished. A snapshot taken before awaiting could land after a
    /// newer one, bringing a revoked permission back after a restart. No store
    /// lock is held while writing: the host round-trip may re-enter the
    /// runtime.
    pub async fn persist_current(
        store: &RwLock<ExtensionStore>,
        client: &dyn ExtensionClient,
    ) -> Result<()> {
        let persist_lock = store.read().await.permission.persist_lock.clone();
        let _ordered = persist_lock.lock().await;
        let snapshot = store.read().await.permission.permissions.clone();
        Self::persist(&snapshot, client).await
    }

    pub fn has_permission(&self, permission: &Permission) -> bool {
        self.permissions.iter().any(|p| p.allows(permission))
    }

    pub async fn request_permission(
        &mut self,
        client: &dyn ExtensionClient,
        permission: Permission,
        msg: Option<String>,
    ) -> Result<bool> {
        if self.has_permission(&permission) {
            return Ok(true);
        }
        if client.request_permission(&permission, msg).await? {
            self.permissions.push(permission);
            return Ok(true);
        }
        Ok(false)
    }

    /// Record a granted permission without any host round-trip. Used by
    /// callers that perform the permission prompt themselves (without holding
    /// the store lock across the potentially re-entrant host call).
    pub fn grant(&mut self, permission: Permission) {
        if !self.has_permission(&permission) {
            self.permissions.push(permission);
        }
    }

    pub fn grant_exact(&mut self, permission: Permission) {
        if !self.permissions.contains(&permission) {
            self.permissions.push(permission);
        }
    }

    pub fn has_exact(&self, permission: &Permission) -> bool {
        self.permissions.iter().any(|p| {
            std::mem::discriminant(p) == std::mem::discriminant(permission) && p.allows(permission)
        })
    }

    /// Remove exactly the stored permission equal to `permission`.
    pub fn remove_permission(&mut self, permission: Permission) {
        self.permissions.retain(|item| *item != permission);
    }

    pub fn get_permissions(&self) -> &Vec<Permission> {
        &self.permissions
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex as StdMutex;

    use anyhow::bail;
    use serde_json::Value;

    use super::*;
    use crate::data::{action::Action, settings::SettingValue, source::EntryId};
    use crate::store::{auth::AuthStore, settings::SettingStore};

    /// Holds the first write back for a few polls, like a slow host.
    #[derive(Debug, Default)]
    struct SlowFirstWrite {
        writes: StdMutex<Vec<String>>,
        started: StdMutex<usize>,
    }

    #[async_trait::async_trait]
    impl ExtensionClient for SlowFirstWrite {
        async fn load_data(&self, _key: &str) -> Result<String> {
            Ok(String::new())
        }
        async fn store_data(&self, _key: &str, _data: String) -> Result<()> {
            Ok(())
        }
        async fn load_data_secure(&self, _key: &str) -> Result<String> {
            Ok(String::new())
        }
        async fn store_data_secure(&self, _key: &str, data: String) -> Result<()> {
            let first = {
                let mut started = self.started.lock().unwrap();
                *started += 1;
                *started == 1
            };
            if first {
                for _ in 0..20 {
                    tokio::task::yield_now().await;
                }
            }
            self.writes.lock().unwrap().push(data);
            Ok(())
        }
        async fn do_action(&self, _action: &Action) -> Result<()> {
            Ok(())
        }
        async fn store_set(&self, _key: &str, _value: Value) -> Result<()> {
            Ok(())
        }
        async fn set_entry_setting(
            &self,
            _entry: EntryId,
            _key: String,
            _value: SettingValue,
        ) -> Result<()> {
            Ok(())
        }
        async fn request_permission(
            &self,
            _permission: &Permission,
            _msg: Option<String>,
        ) -> Result<bool> {
            bail!("unused")
        }
        async fn get_path(&self) -> Result<String> {
            Ok(String::new())
        }
    }

    #[tokio::test]
    async fn a_revoke_persisted_after_a_grant_is_the_state_that_stays() {
        let client = SlowFirstWrite::default();
        let store = RwLock::new(ExtensionStore {
            data: Default::default(),
            settings: SettingStore::new(&client).await,
            permission: PermissionStore::new(&client).await,
            auth: AuthStore::new(&client).await,
        });
        store.write().await.permission.grant(network("a.example"));

        let grant = PermissionStore::persist_current(&store, &client);
        let revoke = async {
            tokio::task::yield_now().await;
            store
                .write()
                .await
                .permission
                .remove_permission(network("a.example"));
            PermissionStore::persist_current(&store, &client).await
        };
        let (granted, revoked) = tokio::join!(grant, revoke);
        granted.unwrap();
        revoked.unwrap();

        let writes = client.writes.lock().unwrap();
        assert_eq!(writes.last().map(String::as_str), Some("[]"));
    }

    fn network(domain: &str) -> Permission {
        Permission::Network {
            domains: vec![domain.to_string()],
        }
    }

    #[test]
    fn remove_permission_drops_only_the_matching_entry() {
        let mut store = PermissionStore {
            permissions: vec![network("a.example"), network("b.example")],
            ..Default::default()
        };

        store.remove_permission(network("a.example"));

        assert_eq!(store.get_permissions(), &vec![network("b.example")]);
    }
}
