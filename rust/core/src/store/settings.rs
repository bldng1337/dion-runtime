use std::{collections::HashMap, fmt::Display};

use crate::{
    client_data::ExtensionClient,
    data::settings::{Setting, SettingKind, SettingValue},
};
use anyhow::{anyhow, bail, Context, Result};

#[derive(Debug, Clone)]
pub struct SettingStore {
    extension_setting: HashMap<String, Setting>,
    /// Whether the persisted settings were read. Until they are, saving would
    /// replace them with defaults, so it is skipped.
    loaded: bool,
}

impl SettingStore {
    pub async fn new(client: &dyn ExtensionClient) -> Self {
        let mut ret = SettingStore {
            extension_setting: Default::default(),
            loaded: false,
        };
        // A failed load must not abort startup: the extension stays usable,
        // and the persisted state is left untouched for a later launch.
        match ret.load_state(client).await {
            Ok(()) => ret.loaded = true,
            Err(err) => log::warn!("Failed to load stored settings: {err:?}"),
        }
        ret
    }

    async fn load_state(&mut self, client: &dyn ExtensionClient) -> Result<()> {
        let extension_data = client.load_data("extension_settings").await?;
        if !extension_data.trim().is_empty() {
            self.extension_setting = serde_json::from_str(&extension_data)?;
        }
        Ok(())
    }

    pub async fn save_state(&self, client: &dyn ExtensionClient) -> Result<()> {
        if !self.loaded {
            log::warn!("Not saving settings: the stored ones could not be loaded");
            return Ok(());
        }
        client
            .store_data(
                "extension_settings",
                serde_json::to_string(&self.extension_setting)?,
            )
            .await?;
        Ok(())
    }

    pub fn get_settings(&self, kind: &SettingKind) -> &HashMap<String, Setting> {
        match kind {
            SettingKind::Extension => &self.extension_setting,
        }
    }

    fn get_settings_mut(&mut self, kind: &SettingKind) -> &mut HashMap<String, Setting> {
        match kind {
            SettingKind::Extension => &mut self.extension_setting,
        }
    }

    pub fn remove_setting(&mut self, id: &str, kind: &SettingKind) -> Result<()> {
        let map = self.get_settings_mut(kind);
        map.remove(id)
            .ok_or(anyhow!("Couldnt find {} Setting: {}", kind, id))?;
        Ok(())
    }

    pub fn set_setting(&mut self, id: &str, kind: &SettingKind, value: SettingValue) -> Result<()> {
        let map = self.get_settings_mut(kind);
        map.get_mut(id)
            .ok_or(anyhow!("Couldnt find {} Setting: {}", kind, id))?
            .value
            .overwrite(&value)
            .with_context(|| format!("Failed setting {kind} Setting {id}"))
    }

    pub fn get_setting(&self, id: &str, kind: &SettingKind) -> Result<&Setting> {
        let map = self.get_settings(kind);
        map.get(id)
            .ok_or(anyhow!("Couldnt find {} Setting: {}", kind, id))
    }

    pub fn get_setting_ids(&self, kind: &SettingKind) -> Vec<String> {
        let map = self.get_settings(kind);
        map.keys().cloned().collect()
    }

    pub fn merge_setting_definition(
        &mut self,
        id: String,
        kind: &SettingKind,
        mut definition: Setting,
    ) -> Result<()> {
        if id.contains("/") {
            bail!("Failed merging setting with id {}: id cant include '/'", id);
        }
        let map = self.get_settings_mut(kind);
        if let Some(current) = map.get(&id) {
            // Try to carry the value over if the type is the same, otherwise ignore it
            let _ = definition.value.overwrite(&current.value);
        }
        map.insert(id, definition);
        Ok(())
    }
}

impl Display for SettingKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SettingKind::Extension => f.write_str("Extension"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_setting_rejects_a_value_of_another_type() {
        let mut store = SettingStore {
            extension_setting: HashMap::new(),
            loaded: true,
        };
        let value = SettingValue::Number { data: 1.0 };
        store
            .merge_setting_definition(
                "count".to_string(),
                &SettingKind::Extension,
                Setting {
                    label: "Count".to_string(),
                    value: value.clone(),
                    default: value,
                    visible: true,
                    ui: None,
                },
            )
            .unwrap();

        let wrong = SettingValue::String {
            data: "x".to_string(),
        };
        assert!(store
            .set_setting("count", &SettingKind::Extension, wrong)
            .is_err());
        store
            .set_setting(
                "count",
                &SettingKind::Extension,
                SettingValue::Number { data: 2.0 },
            )
            .unwrap();
        assert!(matches!(
            store.get_setting("count", &SettingKind::Extension).unwrap().value,
            SettingValue::Number { data } if data == 2.0
        ));
    }
}
