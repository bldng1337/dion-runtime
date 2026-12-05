use anyhow::Result;

use crate::{client_data::ExtensionClient, data::auth::Account};

#[derive(Debug, Clone)]
pub struct AuthStore {
    accounts: Vec<Account>,
    /// Whether the persisted accounts were read. Until they are, saving would
    /// replace them with whatever was registered since, so it is skipped.
    loaded: bool,
}

impl AuthStore {
    pub async fn new(client: &dyn ExtensionClient) -> Self {
        let mut ret = Self {
            accounts: Default::default(),
            loaded: false,
        };
        // A failed load must not abort startup: the extension stays usable,
        // and the persisted state is left untouched for a later launch.
        match ret.load_data(client).await {
            Ok(()) => ret.loaded = true,
            Err(err) => log::warn!("Failed to load stored accounts: {err:?}"),
        }
        ret
    }

    async fn load_data(&mut self, client: &dyn ExtensionClient) -> Result<()> {
        let data = client.load_data_secure("auth").await?;
        if data.trim().is_empty() {
            return Ok(());
        }
        self.accounts = serde_json::from_str(&data)?;
        Ok(())
    }

    pub async fn save_state(&self, client: &dyn ExtensionClient) -> Result<()> {
        if !self.loaded {
            log::warn!("Not saving accounts: the stored ones could not be loaded");
            return Ok(());
        }
        client
            .store_data_secure("auth", serde_json::to_string(&self.accounts)?)
            .await
    }

    pub fn get_mut(&mut self, domain: &str) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|acc| acc.domain == domain)
    }

    pub fn merge_auth(&mut self, account: &Account) {
        if !self.accounts.iter().any(|acc| acc.domain == account.domain) {
            self.accounts.push(account.clone());
            return;
        }
        self.accounts
            .iter_mut()
            .filter(|acc| acc.domain == account.domain)
            .for_each(|acc| {
                if acc.auth != account.auth {
                    let preserved_creds = account.creds.clone().or_else(|| acc.creds.clone());
                    *acc = account.clone();
                    acc.creds = preserved_creds;
                } else if account.creds.is_some() {
                    acc.creds = account.creds.clone();
                }
                if account.cover.is_some() {
                    acc.cover = account.cover.clone();
                }
                if account.user_name.is_some() {
                    acc.user_name = account.user_name.clone();
                }
            });
    }

    pub fn get_accounts(&self) -> &Vec<Account> {
        &self.accounts
    }

    pub fn is_logged_in(&self, domain: &str) -> bool {
        self.accounts
            .iter()
            .filter(|acc| acc.domain == domain)
            .any(|acc| acc.creds.is_some())
    }

    pub fn invalidate(&mut self, domain: &str) {
        self.accounts
            .iter_mut()
            .filter(|acc| acc.domain == domain)
            .for_each(|acc| acc.creds = None);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use anyhow::bail;
    use serde_json::Value;

    use super::*;
    use crate::data::{
        action::Action, auth::AuthData, permission::Permission, settings::SettingValue,
        source::EntryId,
    };

    #[derive(Debug, Default)]
    struct Stored {
        auth: String,
        writes: Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl ExtensionClient for Stored {
        async fn load_data(&self, _key: &str) -> Result<String> {
            Ok(String::new())
        }
        async fn store_data(&self, _key: &str, _data: String) -> Result<()> {
            Ok(())
        }
        async fn load_data_secure(&self, _key: &str) -> Result<String> {
            Ok(self.auth.clone())
        }
        async fn store_data_secure(&self, _key: &str, data: String) -> Result<()> {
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

    fn account() -> Account {
        Account {
            domain: "example.com".into(),
            auth: AuthData::Cookie {
                loginpage: "https://example.com/login".into(),
                logonpage: "https://example.com/".into(),
            },
            creds: None,
            user_name: None,
            cover: None,
        }
    }

    #[tokio::test]
    async fn unreadable_accounts_are_not_overwritten() {
        let client = Stored {
            auth: r#"[{"from":"a newer version"}]"#.into(),
            ..Default::default()
        };
        let mut store = AuthStore::new(&client).await;
        store.merge_auth(&account());
        store.save_state(&client).await.unwrap();
        assert!(client.writes.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn loaded_accounts_are_saved() {
        let client = Stored::default();
        let mut store = AuthStore::new(&client).await;
        store.merge_auth(&account());
        store.save_state(&client).await.unwrap();
        assert_eq!(client.writes.lock().unwrap().len(), 1);
    }
}
