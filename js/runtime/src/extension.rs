use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use dion_runtime::{
  data::{
    activity::EntryActivity,
    auth::Account,
    permission::Permission,
    settings::{Setting, SettingKind, SettingValue},
    source::{EntryDetailed, Source},
  },
  extension::Extension,
};
use napi_derive::napi;
use tokio::sync::RwLock;

use crate::{cancel::CancelTokenProxy, error::ErrorConverter};

#[napi(js_name = "Extension")]
pub struct ExtensionProxy {
  pub(crate) extension: RwLock<Box<dyn Extension>>,
  /// Answers `enabled` while an enable or reload holds the lock.
  last_enabled: AtomicBool,
}

impl From<Box<dyn Extension>> for ExtensionProxy {
  fn from(value: Box<dyn Extension>) -> Self {
    Self {
      last_enabled: AtomicBool::new(value.is_enabled()),
      extension: RwLock::new(value),
    }
  }
}

#[napi]
impl ExtensionProxy {
  #[napi(getter)]
  pub fn enabled(&self) -> bool {
    match self.extension.try_read() {
      Ok(extension) => extension.is_enabled(),
      Err(_) => self.last_enabled.load(Ordering::Relaxed),
    }
  }

  #[napi(
    ts_args_type = "account: Account,  token?: CancelToken",
    ts_return_type = "Promise<Account | null | undefined>"
  )]
  pub async fn validate(
    &self,
    account: serde_json::Value,
    token: Option<&CancelTokenProxy>,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let account: Account = serde_json::from_value(account).map_to_node()?;
    let inner = extension.validate(account, token).await.map_to_node()?;
    serde_json::to_value(inner).map_to_node()
  }

  #[napi]
  pub async fn set_enabled(&self, enabled: bool) -> Result<(), napi::Error> {
    let mut extension = self.extension.write().await;
    let result = extension.set_enabled(enabled).await;
    self
      .last_enabled
      .store(extension.is_enabled(), Ordering::Relaxed);
    result.map_to_node()
  }

  #[napi]
  pub async fn reload(&self) -> Result<(), napi::Error> {
    let mut extension = self.extension.write().await;
    let result = extension.reload().await;
    self
      .last_enabled
      .store(extension.is_enabled(), Ordering::Relaxed);
    result.map_to_node()
  }

  #[napi(
    ts_args_type = "page: number, settings: Record<string, Setting>, token?: CancelToken",
    ts_return_type = "Promise<EntryListResult>"
  )]
  pub async fn browse(
    &self,
    page: i32,
    settings: HashMap<String, serde_json::Value>,
    token: Option<&CancelTokenProxy>,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let settings = parse_settings(settings)?;
    let inner = extension
      .browse(page, settings, token)
      .await
      .map_to_node()?;
    serde_json::to_value(inner).map_to_node()
  }

  #[napi(
    ts_args_type = "page: number, filter: string, settings: Record<string, Setting>, token?: CancelToken",
    ts_return_type = "Promise<EntryListResult>"
  )]
  pub async fn search(
    &self,
    page: i32,
    filter: String,
    settings: HashMap<String, serde_json::Value>,
    token: Option<&CancelTokenProxy>,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let settings = parse_settings(settings)?;
    let inner = extension
      .search(page, filter, settings, token)
      .await
      .map_to_node()?;
    serde_json::to_value(inner).map_to_node()
  }

  #[napi]
  pub async fn fromurl(
    &self,
    url: String,
    token: Option<&CancelTokenProxy>,
  ) -> Result<bool, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    extension.handle_url(url, token).await.map_to_node()
  }

  #[napi(
    ts_args_type = "entryid: EntryId, settings: Record<string, Setting>, token?: CancelToken",
    ts_return_type = "Promise<EntryDetailedResult>"
  )]
  pub async fn detail(
    &self,
    entryid: serde_json::Value,
    settings: HashMap<String, serde_json::Value>,
    token: Option<&CancelTokenProxy>,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let mut mapsettings: HashMap<String, Setting> = HashMap::with_capacity(settings.capacity());
    for (key, value) in settings.into_iter() {
      let value = serde_json::from_value(value).map_to_node()?;
      mapsettings.insert(key, value);
    }
    let inner = extension
      .detail(
        serde_json::from_value(entryid).map_to_node()?,
        mapsettings,
        token,
      )
      .await
      .map_to_node()?;
    serde_json::to_value(inner).map_to_node()
  }

  #[napi(
    ts_args_type = "entry: EntryDetailed, settings: Record<string, Setting>, token?: CancelToken",
    ts_return_type = "Promise<EntryDetailedResult>"
  )]
  pub async fn refresh(
    &self,
    entry: serde_json::Value,
    settings: HashMap<String, serde_json::Value>,
    token: Option<&CancelTokenProxy>,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let mut mapsettings: HashMap<String, Setting> = HashMap::with_capacity(settings.capacity());
    let entry: EntryDetailed = serde_json::from_value(entry).map_to_node()?;
    for (key, value) in settings.into_iter() {
      let value = serde_json::from_value(value).map_to_node()?;
      mapsettings.insert(key, value);
    }
    let inner = extension
      .refresh(entry, mapsettings, token)
      .await
      .map_to_node()?;
    serde_json::to_value(inner).map_to_node()
  }

  #[napi(
    ts_args_type = "epid: EpisodeId, settings: Record<string, Setting>, token?: CancelToken",
    ts_return_type = "Promise<SourceResult>"
  )]
  pub async fn source(
    &self,
    epid: serde_json::Value,
    settings: HashMap<String, serde_json::Value>,
    token: Option<&CancelTokenProxy>,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let mut mapsettings: HashMap<String, Setting> = HashMap::with_capacity(settings.capacity());
    for (key, value) in settings.into_iter() {
      let value = serde_json::from_value(value).map_to_node()?;
      mapsettings.insert(key, value);
    }
    let inner = extension
      .source(
        serde_json::from_value(epid).map_to_node()?,
        mapsettings,
        token,
      )
      .await
      .map_to_node()?;
    serde_json::to_value(inner).map_to_node()
  }

  #[napi(
    ts_args_type = "entry:EntryDetailed, settings: Record<string, Setting>, token?: CancelToken",
    ts_return_type = "Promise<EntryDetailedResult>"
  )]
  pub async fn map_entry(
    &self,
    entry: serde_json::Value,
    settings: HashMap<String, serde_json::Value>,
    token: Option<&CancelTokenProxy>,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let mut mapsettings: HashMap<String, Setting> = HashMap::with_capacity(settings.capacity());
    let entry: EntryDetailed = serde_json::from_value(entry).map_to_node()?;
    for (key, value) in settings.into_iter() {
      let value = serde_json::from_value(value).map_to_node()?;
      mapsettings.insert(key, value);
    }
    let inner = extension
      .map_entry(entry, mapsettings, token)
      .await
      .map_to_node()?;
    serde_json::to_value(inner).map_to_node()
  }

  #[napi(
    ts_args_type = "activity: EntryActivity, entry: EntryDetailed, settings: Record<string, Setting>, token?: CancelToken"
  )]
  pub async fn on_entry_activity(
    &self,
    activity: serde_json::Value,
    entry: serde_json::Value,
    settings: HashMap<String, serde_json::Value>,
    token: Option<&CancelTokenProxy>,
  ) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let mut mapsettings: HashMap<String, Setting> = HashMap::with_capacity(settings.capacity());
    let entry: EntryDetailed = serde_json::from_value(entry).map_to_node()?;
    let activity: EntryActivity = serde_json::from_value(activity).map_to_node()?;
    for (key, value) in settings.into_iter() {
      let value = serde_json::from_value(value).map_to_node()?;
      mapsettings.insert(key, value);
    }
    extension
      .on_entry_activity(activity, entry, mapsettings, token)
      .await
      .map_to_node()?;
    Ok(())
  }

  #[napi(
    ts_args_type = "source: Source, epid: EpisodeId, entry: EntryDetailed, settings: Record<string, Setting>, token?: CancelToken",
    ts_return_type = "Promise<SourceResult>"
  )]
  pub async fn map_source(
    &self,
    source: serde_json::Value,
    epid: serde_json::Value,
    entry: serde_json::Value,
    settings: HashMap<String, serde_json::Value>,
    token: Option<&CancelTokenProxy>,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let token = token.map(|v| v.take_token());
    let mut mapsettings: HashMap<String, Setting> = HashMap::with_capacity(settings.capacity());
    let source: Source = serde_json::from_value(source).map_to_node()?;
    for (key, value) in settings.into_iter() {
      let value = serde_json::from_value(value).map_to_node()?;
      mapsettings.insert(key, value);
    }
    let inner = extension
      .map_source(
        source,
        serde_json::from_value(epid).map_to_node()?,
        serde_json::from_value(entry).map_to_node()?,
        mapsettings,
        token,
      )
      .await
      .map_to_node()?;
    serde_json::to_value(inner).map_to_node()
  }

  #[napi(ts_return_type = "Promise<ExtensionData>")]
  pub async fn get_data(&self) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let res = extension.get_data().read().await.data.clone();
    serde_json::to_value(res).map_to_node()
  }

  /// How much storage this extension uses, split into `cache`, `extension`
  /// (the bundle) and `data` (everything else in its private data dir).
  #[napi(ts_return_type = "Promise<StorageUsage>")]
  pub async fn storage_usage(&self) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let usage = extension.storage_usage().await.map_to_node()?;
    serde_json::to_value(usage).map_to_node()
  }

  /// Drops all runtime-managed caches (JS `cache` module data and the HTTP
  /// cache). Settings, cookies and extension-written files are kept.
  #[napi]
  pub async fn clear_cache(&self) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    extension.clear_cache().await.map_to_node()
  }

  #[napi]
  pub async fn save(&self) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    let client = extension.get_client();
    // Snapshot the stores instead of holding the read guard across the
    // store_data round-trip into JS: the host callback may re-enter any of
    // these napi methods, which would deadlock on the store RwLock. A
    // concurrent writer winning between snapshot and save is accepted
    // (last-writer-wins).
    let (settings, permission) = {
      let extdata = extension.get_data().read().await;
      (extdata.settings.clone(), extdata.permission.clone())
    };
    settings.save_state(client).await.map_to_node()?;
    permission.save_state(client).await.map_to_node()?;
    Ok(())
  }

  #[napi(ts_return_type = "Promise<Permission[]>")]
  pub async fn get_permissions(&self) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let extdata = extension.get_data().read().await;
    let perms = extdata.permission.get_permissions().clone();
    serde_json::to_value(perms).map_to_node()
  }

  #[napi(ts_args_type = "permission: Permission")]
  pub async fn has_permission(&self, permission: serde_json::Value) -> Result<bool, napi::Error> {
    let extension = self.extension.read().await;
    let extdata = extension.get_data().read().await;
    let permission: Permission = serde_json::from_value(permission).map_to_node()?;
    Ok(extdata.permission.has_permission(&permission))
  }

  #[napi(ts_args_type = "permission:Permission, msg?: string")]
  pub async fn request_permission(
    &self,
    permission: serde_json::Value,
    msg: Option<String>,
  ) -> Result<bool, napi::Error> {
    let extension = self.extension.read().await;
    let permission: Permission = serde_json::from_value(permission).map_to_node()?;
    let client = extension.get_client();
    {
      let extdata = extension.get_data().read().await;
      if extdata.permission.has_permission(&permission) {
        return Ok(true);
      }
    }
    // Prompt without holding the store lock: the host prompt may run JS (or
    // re-enter these napi methods) and would deadlock on the RwLock above.
    let granted = client
      .request_permission(&permission, msg)
      .await
      .map_to_node()?;
    if granted {
      let mut extdata = extension.get_data().write().await;
      extdata.permission.grant(permission);
    }
    Ok(granted)
  }

  #[napi(ts_args_type = "permission: Permission")]
  pub async fn remove_permission(&self, permission: serde_json::Value) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    let permission: Permission = serde_json::from_value(permission).map_to_node()?;
    let mut extdata = extension.get_data().write().await;
    extdata.permission.remove_permission(permission);
    Ok(())
  }

  #[napi(
    ts_return_type = "Promise<Setting>",
    ts_args_type = "id: string, kind: SettingKind"
  )]
  pub async fn get_setting(
    &self,
    id: String,
    kind: String,
  ) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let extdata = extension.get_data().read().await;
    let kind: SettingKind = parse_setting_kind(&kind)?;
    let res = extdata
      .settings
      .get_setting(id.as_str(), &kind)
      .map_to_node()?;
    serde_json::to_value(res).map_to_node()
  }

  #[napi(
    ts_return_type = "Promise<Record<string, Setting>>",
    ts_args_type = "kind: SettingKind"
  )]
  pub async fn get_settings(&self, kind: String) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let extdata = extension.get_data().read().await;
    let kind_parsed: SettingKind = parse_setting_kind(&kind)?;
    let settings_map = extdata.settings.get_settings(&kind_parsed);
    serde_json::to_value(settings_map).map_to_node()
  }

  #[napi(ts_args_type = "id: string, kind: SettingKind, value: SettingValue")]
  pub async fn set_setting(
    &self,
    id: String,
    kind: String,
    value: serde_json::Value,
  ) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    let mut extdata = extension.get_data().write().await;
    let kind_parsed: SettingKind = parse_setting_kind(&kind)?;
    let setting_value: SettingValue = serde_json::from_value(value).map_to_node()?;
    extdata
      .settings
      .set_setting(id.as_str(), &kind_parsed, setting_value)
      .map_to_node()?;
    Ok(())
  }

  #[napi(ts_args_type = "id: string, kind: SettingKind")]
  pub async fn remove_setting(&self, id: String, kind: String) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    let mut extdata = extension.get_data().write().await;
    let kind_parsed: SettingKind = parse_setting_kind(&kind)?;
    extdata
      .settings
      .remove_setting(id.as_str(), &kind_parsed)
      .map_to_node()?;
    Ok(())
  }

  #[napi(
    ts_return_type = "Promise<string[]>",
    ts_args_type = "kind: SettingKind"
  )]
  pub async fn get_setting_ids(&self, kind: String) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let extdata = extension.get_data().read().await;
    let kind_parsed: SettingKind = parse_setting_kind(&kind)?;
    let ids = extdata.settings.get_setting_ids(&kind_parsed);
    serde_json::to_value(ids).map_to_node()
  }

  #[napi(ts_args_type = "id: string, kind: SettingKind, definition: Setting")]
  pub async fn merge_setting_definition(
    &self,
    id: String,
    kind: String,
    definition: serde_json::Value,
  ) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    let mut extdata = extension.get_data().write().await;
    let kind_parsed: SettingKind = parse_setting_kind(&kind)?;
    let setting_def: Setting = serde_json::from_value(definition).map_to_node()?;
    extdata
      .settings
      .merge_setting_definition(id, &kind_parsed, setting_def)
      .map_to_node()?;
    Ok(())
  }

  #[napi(ts_return_type = "Promise<Account[]>")]
  pub async fn get_accounts(&self) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let extdata = extension.get_data().read().await;
    let accounts = extdata.auth.get_accounts().clone();
    serde_json::to_value(accounts).map_to_node()
  }

  #[napi(ts_args_type = "account: Account")]
  pub async fn merge_auth(&self, account: serde_json::Value) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    let account: Account = serde_json::from_value(account).map_to_node()?;
    let client = extension.get_client();
    // Mutate under the lock, then persist from a snapshot so the write guard
    // is never held across the JS round-trip (re-entrant host calls would
    // deadlock). Last-writer-wins on concurrent merges.
    let auth = {
      let mut extdata = extension.get_data().write().await;
      extdata.auth.merge_auth(&account);
      extdata.auth.clone()
    };
    auth.save_state(client).await.map_to_node()
  }

  #[napi(ts_args_type = "domain: string")]
  pub async fn is_logged_in(&self, domain: String) -> Result<bool, napi::Error> {
    let extension = self.extension.read().await;
    let extdata = extension.get_data().read().await;
    Ok(extdata.auth.is_logged_in(&domain))
  }

  #[napi(ts_args_type = "domain: string")]
  pub async fn invalidate(&self, domain: String) -> Result<(), napi::Error> {
    let extension = self.extension.read().await;
    let client = extension.get_client();
    // Same lock discipline as merge_auth: mutate under the guard, persist from
    // a snapshot without holding it across the JS round-trip.
    let auth = {
      let mut extdata = extension.get_data().write().await;
      extdata.auth.invalidate(&domain);
      extdata.auth.clone()
    };
    auth.save_state(client).await.map_to_node()
  }

  #[napi(ts_return_type = "Promise<AuthCreds>", ts_args_type = "domain: string")]
  pub async fn get_auth_secret(&self, domain: String) -> Result<serde_json::Value, napi::Error> {
    let extension = self.extension.read().await;
    let extdata = extension.get_data().read().await;
    let account = extdata
      .auth
      .get_accounts()
      .iter()
      .find(|acc| acc.domain == domain)
      .ok_or_else(|| {
        napi::Error::from_reason(format!("Account for domain {} not found", domain))
      })?;

    let creds = account.creds.as_ref().ok_or_else(|| {
      napi::Error::from_reason(format!("Account for domain {} is not logged in", domain))
    })?;

    serde_json::to_value(creds.clone()).map_to_node()
  }
}

fn parse_settings(
  settings: HashMap<String, serde_json::Value>,
) -> Result<HashMap<String, Setting>, napi::Error> {
  settings
    .into_iter()
    .map(|(key, value)| Ok((key, serde_json::from_value(value).map_to_node()?)))
    .collect()
}

fn parse_setting_kind(kind: &str) -> Result<SettingKind, napi::Error> {
  match kind.to_lowercase().as_str() {
    "extension" => Ok(SettingKind::Extension),
    _ => Err(napi::Error::from_reason("Incorrect SettingKind")),
  }
}
