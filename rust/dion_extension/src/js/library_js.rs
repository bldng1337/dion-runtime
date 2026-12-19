use std::rc::Rc;

use anyhow::Result;
use boa_engine::{Context, JsError, JsNativeError, JsResult, JsValue, boa_module};
use chrono::{DateTime, Utc};
use dion_runtime::data::timestamp::parse_lenient;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::utils::VirtualModuleLoader;

pub fn declare(context: &mut Context, loader: &Rc<VirtualModuleLoader>) -> Result<()> {
    loader.insert("library".to_string(), library::boa_module(None, context));
    Ok(())
}

fn type_error(message: String) -> JsError {
    JsError::from_native(JsNativeError::typ().with_message(message))
}

fn parse<T: DeserializeOwned>(value: &JsValue, what: &str, context: &mut Context) -> JsResult<T> {
    let json = crate::json::to_json(value, context)?.unwrap_or(Value::Null);
    serde_json::from_value(json).map_err(|e| type_error(format!("Invalid {what}: {e}")))
}

fn parse_changed_at(
    value: Option<JsValue>,
    context: &mut Context,
) -> JsResult<Option<DateTime<Utc>>> {
    let Some(value) = value.filter(|v| !v.is_null_or_undefined()) else {
        return Ok(None);
    };
    let text = match crate::json::to_json(&value, context)?.unwrap_or(Value::Null) {
        // JS numbers arrive as floats; the epoch parser wants digits only.
        Value::Number(number) => match number.as_f64() {
            Some(n) if n.fract() == 0.0 => format!("{}", n as i64),
            _ => number.to_string(),
        },
        Value::String(text) => text,
        other => return Err(type_error(format!("Invalid changedAt: {other}"))),
    };
    parse_lenient(&text)
        .map(Some)
        .ok_or_else(|| type_error(format!("Invalid changedAt: {text:?}")))
}

fn parse_rating(value: &JsValue) -> JsResult<Option<f64>> {
    if value.is_null_or_undefined() {
        return Ok(None);
    }
    match value.as_number() {
        Some(rating) if (0.0..=1.0).contains(&rating) => Ok(Some(rating)),
        _ => Err(type_error(
            "rating must be a number from 0 to 1, or null".to_string(),
        )),
    }
}

fn to_js<T: serde::Serialize>(value: T, context: &mut Context) -> JsResult<JsValue> {
    JsValue::from_json(
        &serde_json::to_value(value).map_err(JsError::from_rust)?,
        context,
    )
}

#[boa_module]
mod library {
    use std::sync::Arc;

    use boa_engine::{Context, JsResult, JsValue};
    use dion_runtime::data::{
        library::{EntryImport, TrackStatus},
        permission::Permission,
        source::EntryId,
    };

    use super::{parse, parse_changed_at, parse_rating, to_js};
    use crate::extension::container::InnerExtension;
    use crate::utils::enqueue_job;

    #[boa(rename = "getEntries")]
    fn get_entries(context: &mut Context) -> JsResult<JsValue> {
        enqueue_job(
            context,
            |ext: Arc<InnerExtension>| async move {
                ext.ensure_library_permission(Permission::Library { write: false })
                    .await?;
                ext.client.get_library_entries().await
            },
            to_js,
        )
    }

    #[boa(rename = "setRating")]
    fn set_rating(
        entry: JsValue,
        rating: JsValue,
        changed_at: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let entry: EntryId = parse(&entry, "entry id", context)?;
        let rating = parse_rating(&rating)?;
        let changed_at = parse_changed_at(changed_at, context)?;
        enqueue_job(
            context,
            move |ext: Arc<InnerExtension>| async move {
                ext.ensure_library_permission(Permission::Library { write: true })
                    .await?;
                ext.client.set_entry_rating(entry, rating, changed_at).await
            },
            |applied, _| Ok(applied.into()),
        )
    }

    #[boa(rename = "setStatus")]
    fn set_status(
        entry: JsValue,
        status: JsValue,
        changed_at: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let entry: EntryId = parse(&entry, "entry id", context)?;
        let status: Option<TrackStatus> = parse(&status, "status", context)?;
        let changed_at = parse_changed_at(changed_at, context)?;
        enqueue_job(
            context,
            move |ext: Arc<InnerExtension>| async move {
                ext.ensure_library_permission(Permission::Library { write: true })
                    .await?;
                ext.client.set_entry_status(entry, status, changed_at).await
            },
            |applied, _| Ok(applied.into()),
        )
    }

    #[boa(rename = "importEntries")]
    fn import_entries(entries: JsValue, context: &mut Context) -> JsResult<JsValue> {
        let entries: Vec<EntryImport> = parse(&entries, "entries", context)?;
        enqueue_job(
            context,
            move |ext: Arc<InnerExtension>| async move {
                ext.ensure_library_permission(Permission::LibraryImport)
                    .await?;
                ext.client.import_entries(entries).await
            },
            to_js,
        )
    }

    #[boa(rename = "removeEntry")]
    fn remove_entry(entry: JsValue, context: &mut Context) -> JsResult<JsValue> {
        let entry: EntryId = parse(&entry, "entry id", context)?;
        enqueue_job(
            context,
            move |ext: Arc<InnerExtension>| async move {
                ext.ensure_library_permission(Permission::LibraryImport)
                    .await?;
                ext.client.remove_entry(entry).await
            },
            |removed, _| Ok(removed.into()),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use anyhow::Result;
    use chrono::{DateTime, Utc};
    use dion_runtime::client_data::{AdapterClient, ExtensionClient};
    use dion_runtime::data::action::{Action, EventData};
    use dion_runtime::data::extension::ExtensionData;
    use dion_runtime::data::library::{EntryImport, ImportResult, LibraryEntry, TrackStatus};
    use dion_runtime::data::permission::Permission;
    use dion_runtime::data::settings::SettingValue;
    use dion_runtime::data::source::EntryId;
    use serde_json::{Value, json};

    use crate::extension_manager::DionExtensionAdapter;

    type Calls = Arc<Mutex<Vec<Value>>>;

    struct Adapter {
        path: String,
        calls: Calls,
    }

    #[async_trait::async_trait]
    impl AdapterClient for Adapter {
        async fn get_extension_client(
            &self,
            _extension: ExtensionData,
        ) -> Result<Box<dyn ExtensionClient>> {
            Ok(Box::new(Client {
                path: self.path.clone(),
                calls: self.calls.clone(),
            }))
        }

        async fn get_path(&self) -> Result<String> {
            Ok(self.path.clone())
        }
    }

    #[derive(Debug)]
    struct Client {
        path: String,
        calls: Calls,
    }

    impl Client {
        fn record(&self, call: Value) {
            self.calls.lock().unwrap().push(call);
        }
    }

    #[async_trait::async_trait]
    impl ExtensionClient for Client {
        async fn load_data(&self, _key: &str) -> Result<String> {
            Ok(String::new())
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
        async fn store_set(&self, key: &str, value: Value) -> Result<()> {
            self.record(json!({ "store": key, "value": value }));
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
            permission: &Permission,
            _msg: Option<String>,
        ) -> Result<bool> {
            Ok(!matches!(permission, Permission::LibraryImport))
        }
        async fn get_path(&self) -> Result<String> {
            Ok(self.path.clone())
        }

        async fn get_library_entries(&self) -> Result<Vec<LibraryEntry>> {
            Ok(vec![LibraryEntry {
                entry: serde_json::from_value(json!({
                    "id": { "uid": "a" },
                    "url": "https://tracker.example/a",
                    "titles": ["A"],
                    "media_type": "Comic",
                    "status": "Releasing",
                    "description": "",
                    "language": "en",
                    "episodes": [],
                }))?,
                settings: Default::default(),
                bound: true,
                rating: Some(0.4),
                note: None,
                status: Some(TrackStatus::Current),
                progress: 3,
            }])
        }

        async fn set_entry_rating(
            &self,
            entry: EntryId,
            rating: Option<f64>,
            changed_at: Option<DateTime<Utc>>,
        ) -> Result<bool> {
            self.record(json!({ "rating": rating, "entry": entry.uid, "at": changed_at.map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)) }));
            Ok(true)
        }

        async fn set_entry_status(
            &self,
            entry: EntryId,
            status: Option<TrackStatus>,
            changed_at: Option<DateTime<Utc>>,
        ) -> Result<bool> {
            self.record(json!({ "status": status, "entry": entry.uid, "at": changed_at.map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)) }));
            Ok(false)
        }

        async fn import_entries(&self, entries: Vec<EntryImport>) -> Result<Vec<ImportResult>> {
            self.record(json!({ "import": entries.len() }));
            Ok(vec![])
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn library_calls_reach_the_host_behind_their_permissions() -> Result<()> {
        let code = r#"
import { getEntries, setRating, setStatus, importEntries } from "library";
import { set } from "store";

export default class {
    async load() {}
    async onEvent(data) {
        const entries = await getEntries();
        await set("entries", entries.map((e) => [e.entry.id.uid, e.rating, e.status, e.progress]));
        await set("rating", await setRating({ uid: "a" }, 0.5, 1700000000000));
        await set("status", await setStatus({ uid: "a" }, "Completed", "2024-01-01T00:00:00Z"));
        await set("cleared", await setRating({ uid: "a" }, null));
        try {
            await importEntries([]);
            await set("import", "allowed");
        } catch (e) {
            await set("import", "denied");
        }
        try {
            await setRating({ uid: "a" }, 2);
            await set("range", "accepted");
        } catch (e) {
            await set("range", "rejected");
        }
        return undefined;
    }
}
"#;
        let manifest = json!({
            "id": "tracker",
            "name": "tracker",
            "url": "https://tracker.example",
            "icon": "https://tracker.example/icon.png",
            "nsfw": false,
            "media_type": [],
            "extension_type": [],
            "version": "1.0.0",
            "license": "MIT",
            "api_version": "*",
        });
        let dir = std::env::temp_dir().join(format!("dion-library-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let calls: Calls = Default::default();
        let adapter = DionExtensionAdapter::new(Box::new(Adapter {
            path: dir.to_string_lossy().into_owned(),
            calls: calls.clone(),
        }))
        .await?;
        let mut extension = adapter
            .install_source(format!("//{manifest}\n{code}"))
            .await?;
        extension.set_enabled(true).await?;
        extension
            .event(
                EventData::Invoke {
                    handler: "sync".to_string(),
                    payload: "{}".to_string(),
                },
                None,
            )
            .await?;

        let calls = calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            vec![
                json!({ "store": "entries", "value": [["a", 0.4, "Current", 3]] }),
                json!({ "rating": 0.5, "entry": "a", "at": "2023-11-14T22:13:20Z" }),
                json!({ "store": "rating", "value": true }),
                json!({ "status": "Completed", "entry": "a", "at": "2024-01-01T00:00:00Z" }),
                json!({ "store": "status", "value": false }),
                json!({ "rating": null, "entry": "a", "at": null }),
                json!({ "store": "cleared", "value": true }),
                json!({ "store": "import", "value": "denied" }),
                json!({ "store": "range", "value": "rejected" }),
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
