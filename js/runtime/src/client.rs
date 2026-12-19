#![deny(clippy::all)]

use anyhow::bail;
use anyhow::Result;
use chrono::{DateTime, Utc};
use dion_runtime::data::library::{EntryImport, ImportResult, LibraryEntry, TrackStatus};
use dion_runtime::data::settings::SettingValue;
use dion_runtime::data::source::EntryId;
use dion_runtime::{
  client_data::{AdapterClient, ExtensionClient},
  data::{action::Action, extension::ExtensionData, permission::Permission},
};
use napi::{
  bindgen_prelude::{FnArgs, Reference},
  threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode},
  tokio::sync::oneshot,
};
use napi_derive::napi;
use std::{
  fmt::Debug,
  sync::{Arc, RwLock},
};

fn secure_key(key: &str) -> String {
  format!("__secure__.{key}")
}

struct ClientExtensionHandlerInner {
  load_data: ThreadsafeFunction<String, String>,
  store_data: ThreadsafeFunction<FnArgs<(String, String)>, ()>,
  do_action: ThreadsafeFunction<serde_json::Value, ()>,
  request_permission: ThreadsafeFunction<FnArgs<(serde_json::Value, Option<String>)>, bool>,
  get_path: ThreadsafeFunction<(), String>,
  set_entry_setting:
    ThreadsafeFunction<FnArgs<(serde_json::Value, serde_json::Value, serde_json::Value)>, ()>,
  store_set: ThreadsafeFunction<FnArgs<(String, serde_json::Value)>, ()>,
  library: RwLock<Option<Arc<LibraryHandlers>>>,
}

type SetFieldFn =
  ThreadsafeFunction<FnArgs<(serde_json::Value, serde_json::Value, serde_json::Value)>, bool>;

struct LibraryHandlers {
  get_entries: ThreadsafeFunction<(), serde_json::Value>,
  set_rating: SetFieldFn,
  set_status: SetFieldFn,
  import_entries: ThreadsafeFunction<serde_json::Value, serde_json::Value>,
  remove_entry: ThreadsafeFunction<serde_json::Value, bool>,
}

impl Debug for ClientExtensionHandlerInner {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_struct("ClientExtensionHandlerInner").finish()
  }
}

#[napi(js_name = "ExtensionClient")]
#[derive(Debug)]
pub struct ClientExtensionHandler {
  inner: Arc<ClientExtensionHandlerInner>,
}

impl Clone for ClientExtensionHandler {
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
    }
  }
}

#[napi]
impl ClientExtensionHandler {
  #[napi(
    constructor,
    ts_args_type = "loadData: ((err: Error | null, key: string) => string), storeData: ((err: Error | null, key: string, value: string) => void), doAction: ((err: Error | null, action: Action) => void), requestPermission: ((err: Error | null, permission: Permission, msg?: string | undefined | null) => boolean), getPath: ((err: Error | null, ) => string), setEntrySetting: ((err: Error | null, entry: EntryId, key: string, value: SettingValue) => void), storeSet: ((err: Error | null, key: string, value: unknown) => void)"
  )]
  pub fn new(
    load_data: ThreadsafeFunction<String, String>,
    store_data: ThreadsafeFunction<FnArgs<(String, String)>, ()>,
    do_action: ThreadsafeFunction<serde_json::Value, ()>,
    request_permission: ThreadsafeFunction<FnArgs<(serde_json::Value, Option<String>)>, bool>,
    get_path: ThreadsafeFunction<(), String>,
    set_entry_setting: ThreadsafeFunction<
      FnArgs<(serde_json::Value, serde_json::Value, serde_json::Value)>,
      (),
    >,
    store_set: ThreadsafeFunction<FnArgs<(String, serde_json::Value)>, ()>,
  ) -> Self {
    Self {
      inner: Arc::new(ClientExtensionHandlerInner {
        load_data,
        store_data,
        do_action,
        request_permission,
        get_path,
        set_entry_setting,
        store_set,
        library: RwLock::new(None),
      }),
    }
  }

  /// Gives the extensions using this client a library. Without one, every
  /// call of the `library` module fails.
  #[napi(
    ts_args_type = "getEntries: ((err: Error | null, ) => LibraryEntry[]), setRating: ((err: Error | null, entry: EntryId, rating: number | null, changedAt: string | null) => boolean), setStatus: ((err: Error | null, entry: EntryId, status: TrackStatus | null, changedAt: string | null) => boolean), importEntries: ((err: Error | null, entries: EntryImport[]) => ImportResult[]), removeEntry: ((err: Error | null, entry: EntryId) => boolean)"
  )]
  pub fn set_library(
    &self,
    get_entries: ThreadsafeFunction<(), serde_json::Value>,
    set_rating: SetFieldFn,
    set_status: SetFieldFn,
    import_entries: ThreadsafeFunction<serde_json::Value, serde_json::Value>,
    remove_entry: ThreadsafeFunction<serde_json::Value, bool>,
  ) {
    let handlers = LibraryHandlers {
      get_entries,
      set_rating,
      set_status,
      import_entries,
      remove_entry,
    };
    *self
      .inner
      .library
      .write()
      .unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(handlers));
  }
}

impl ClientExtensionHandler {
  fn library(&self) -> Result<Arc<LibraryHandlers>> {
    match &*self.inner.library.read().unwrap_or_else(|e| e.into_inner()) {
      Some(library) => Ok(library.clone()),
      None => bail!("this client has no library, call setLibrary first"),
    }
  }
}

#[async_trait::async_trait]
impl ExtensionClient for ClientExtensionHandler {
  async fn set_entry_setting(
    &self,
    entry: EntryId,
    key: String,
    value: SettingValue,
  ) -> Result<()> {
    self
      .inner
      .set_entry_setting
      .call_async(Ok(
        (
          serde_json::to_value(entry)?,
          serde_json::to_value(key)?,
          serde_json::to_value(value)?,
        )
          .into(),
      ))
      .await?;
    Ok(())
  }

  async fn load_data(&self, key: &str) -> Result<String> {
    let res = self.inner.load_data.call_async(Ok(key.to_string())).await?;
    Ok(res)
  }

  // This is not secure, but the js bindings are mostly used for testing, so its fine for this usecase.
  async fn load_data_secure(&self, key: &str) -> Result<String> {
    self.load_data(&secure_key(key)).await
  }

  async fn store_data_secure(&self, key: &str, data: String) -> Result<()> {
    self.store_data(&secure_key(key), data).await
  }

  async fn store_data(&self, key: &str, data: String) -> Result<()> {
    self
      .inner
      .store_data
      .call_async(Ok((key.to_string(), data).into()))
      .await?;
    Ok(())
  }

  async fn do_action(&self, action: &Action) -> Result<()> {
    self
      .inner
      .do_action
      .call_async(Ok(serde_json::to_value(action)?))
      .await?;
    Ok(())
  }

  async fn store_set(&self, key: &str, value: serde_json::Value) -> Result<()> {
    self
      .inner
      .store_set
      .call_async(Ok((key.to_string(), value).into()))
      .await?;
    Ok(())
  }

  async fn request_permission(&self, permission: &Permission, msg: Option<String>) -> Result<bool> {
    let res = self
      .inner
      .request_permission
      .call_async(Ok((serde_json::to_value(permission)?, msg).into()))
      .await?;
    Ok(res)
  }

  async fn get_path(&self) -> Result<String> {
    let res = self.inner.get_path.call_async(Ok(())).await?;
    Ok(res)
  }

  async fn get_library_entries(&self) -> Result<Vec<LibraryEntry>> {
    let res = self.library()?.get_entries.call_async(Ok(())).await?;
    Ok(serde_json::from_value(res)?)
  }

  async fn set_entry_rating(
    &self,
    entry: EntryId,
    rating: Option<f64>,
    changed_at: Option<DateTime<Utc>>,
  ) -> Result<bool> {
    let args = (
      serde_json::to_value(entry)?,
      serde_json::to_value(rating)?,
      serde_json::to_value(changed_at)?,
    );
    Ok(
      self
        .library()?
        .set_rating
        .call_async(Ok(args.into()))
        .await?,
    )
  }

  async fn set_entry_status(
    &self,
    entry: EntryId,
    status: Option<TrackStatus>,
    changed_at: Option<DateTime<Utc>>,
  ) -> Result<bool> {
    let args = (
      serde_json::to_value(entry)?,
      serde_json::to_value(status)?,
      serde_json::to_value(changed_at)?,
    );
    Ok(
      self
        .library()?
        .set_status
        .call_async(Ok(args.into()))
        .await?,
    )
  }

  async fn import_entries(&self, entries: Vec<EntryImport>) -> Result<Vec<ImportResult>> {
    let res = self
      .library()?
      .import_entries
      .call_async(Ok(serde_json::to_value(entries)?))
      .await?;
    Ok(serde_json::from_value(res)?)
  }

  async fn remove_entry(&self, entry: EntryId) -> Result<bool> {
    Ok(
      self
        .library()?
        .remove_entry
        .call_async(Ok(serde_json::to_value(entry)?))
        .await?,
    )
  }
}

struct ClientManagerInner {
  get_client: ThreadsafeFunction<serde_json::Value, Reference<ClientExtensionHandler>>,
  get_path: ThreadsafeFunction<(), String>,
}

#[napi(js_name = "ManagerClient")]
pub struct ClientManagerHandler {
  inner: Arc<ClientManagerInner>,
}

#[napi]
impl ClientManagerHandler {
  #[napi(
    constructor,
    ts_args_type = "getClient: ((err: Error | null, arg: ExtensionData) => ExtensionClient), getPath: ((err: Error | null, ) => string)"
  )]
  pub fn new(
    get_client: ThreadsafeFunction<serde_json::Value, Reference<ClientExtensionHandler>>,
    get_path: ThreadsafeFunction<(), String>,
  ) -> Self {
    Self {
      inner: Arc::new(ClientManagerInner {
        get_client,
        get_path,
      }),
    }
  }
}

impl Clone for ClientManagerHandler {
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
    }
  }
}

#[async_trait::async_trait]
impl AdapterClient for ClientManagerHandler {
  async fn get_extension_client(
    &self,
    extension: ExtensionData,
  ) -> Result<Box<dyn ExtensionClient>> {
    let (send, resp) = oneshot::channel();
    let status = self.inner.get_client.call_with_return_value(
      Ok(serde_json::to_value(extension)?),
      ThreadsafeFunctionCallMode::Blocking,
      |res, _env| {
        let res = res.map(|handler| Box::new((*handler).clone()));
        let _ = send.send(res);
        Ok(())
      },
    );
    if status != napi::Status::Ok {
      bail!("Failed to call getClient: {status}");
    }
    let res = resp
      .await
      .map_err(|_| anyhow::anyhow!("getClient never returned a client"))?;
    Ok(res?)
  }

  async fn get_path(&self) -> Result<String> {
    Ok(self.inner.get_path.call_async(Ok(())).await?)
  }
}
