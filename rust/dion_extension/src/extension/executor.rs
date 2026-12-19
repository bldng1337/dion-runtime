use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use crate::extension::container::{DionExtension, InnerExtension};
use crate::extension_executor::JSExecutor;
use crate::extension_manager::HostModule;
use crate::js;
use crate::js_loop::{JsLoop, Queue};
use crate::proxy::{ProxyResult, request_to_value};
use crate::utils::{AbortOnDrop, MapJsResult, ReadOnlyUserContextContainer, VirtualModuleLoader};
use anyhow::{Context as ErrorContext, Result, anyhow};
use boa_engine::object::builtins::{JsPromise, JsUint8Array};
use boa_engine::property::Attribute;
use boa_engine::{Context, JsObject, JsValue, Module, js_string};
use boa_runtime::Console;
use boa_runtime::extensions::{
    AbortControllerExtension, MicrotaskExtension, StructuredCloneExtension, TimeoutExtension,
};
use dion_runtime::data::action::{EventData, EventResult};
use dion_runtime::data::activity::EntryActivity;
use dion_runtime::data::auth::Account;
use dion_runtime::data::settings::Setting;
use dion_runtime::data::source::{
    EntryDetailed, EntryDetailedResult, EntryId, EntryListResult, EpisodeId, Source, SourceResult,
};
use hyper::Request;
use hyper::body::Bytes;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::oneshot::Sender;
use tokio_util::sync::CancellationToken;

const MAX_LOOP_ITERATIONS: u64 = 500_000_000;

/// Calls the host makes without a caller-supplied token would otherwise wait
/// forever on a promise that never settles while a timer keeps the loop alive,
/// blocking every later task of the extension.
const LOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
const PROXY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

fn timeout_token(
    after: std::time::Duration,
) -> (CancellationToken, AbortOnDrop<tokio::task::JoinHandle<()>>) {
    let token = CancellationToken::new();
    let cancel = token.clone();
    let timer = tokio::spawn(async move {
        tokio::time::sleep(after).await;
        cancel.cancel();
    });
    (token, AbortOnDrop::new(timer))
}
#[derive(Debug)]
pub(crate) enum Task {
    Validate {
        account: Account,

        token: Option<CancellationToken>,
        send: Sender<Result<Option<Account>>>,
    },
    HandleProxy {
        req: Request<String>,

        send: Sender<Result<ProxyResult>>,
    },
    Browse {
        page: i32,
        settings: HashMap<String, Setting>,

        token: Option<CancellationToken>,
        send: Sender<Result<EntryListResult>>,
    },
    Search {
        page: i32,
        filter: String,
        settings: HashMap<String, Setting>,

        token: Option<CancellationToken>,
        send: Sender<Result<EntryListResult>>,
    },
    Event {
        event: EventData,

        token: Option<CancellationToken>,
        send: Sender<Result<Option<EventResult>>>,
    },
    HandleUrl {
        url: String,

        token: Option<CancellationToken>,
        send: Sender<Result<bool>>,
    },
    Source {
        epid: EpisodeId,
        settings: HashMap<String, Setting>,

        token: Option<CancellationToken>,
        send: Sender<Result<SourceResult>>,
    },
    Detail {
        entryid: EntryId,
        settings: HashMap<String, Setting>,

        token: Option<CancellationToken>,
        send: Sender<Result<EntryDetailedResult>>,
    },
    Refresh {
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,

        token: Option<CancellationToken>,
        send: Sender<Result<EntryDetailedResult>>,
    },
    MapEntry {
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
        send: Sender<Result<EntryDetailedResult>>,
    },
    OnEntryActivity {
        activity: EntryActivity,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
        send: Sender<Result<()>>,
    },
    ProcessSource {
        source: Source,
        epid: EpisodeId,
        entry: EntryDetailed,
        settings: HashMap<String, Setting>,
        token: Option<CancellationToken>,
        send: Sender<Result<SourceResult>>,
    },
}

pub(super) struct ExtensionExecutor {
    code: String,
    data: Weak<InnerExtension>,
    host_modules: Arc<[HostModule]>,
}

impl ExtensionExecutor {
    pub(super) fn create(ext: &DionExtension) -> Self {
        Self {
            code: ext.code.clone(),
            data: Arc::downgrade(&ext.data),
            host_modules: ext.host_modules.clone(),
        }
    }

    fn get_plugin(context: &mut Context) -> Result<JsObject> {
        let val = context
            .global_object()
            .get(js_string!("__plugin"), context)
            .map_anyhow_ctx(context)
            .context("Failed to get extension in JS VM")?;
        Ok(val
            .as_object()
            .ok_or(anyhow!("__plugin is not an object"))
            .context("Extension not an object")?
            .clone())
    }

    /// Calls a plugin function and returns the raw JS value it resolved with
    /// (before any JSON conversion).
    async fn exec_value(
        js: &JsLoop<'_>,
        func: &str,
        token: Option<CancellationToken>,
        args: impl FnOnce(&mut Context) -> Result<Vec<JsValue>>,
    ) -> Result<JsValue> {
        if token.as_ref().is_some_and(CancellationToken::is_cancelled) {
            return Err(anyhow!("Task was cancelled before {func} started"));
        }
        let promise = js.with(|context| -> Result<JsPromise> {
            let args = args(context)?;
            let plugin = Self::get_plugin(context)?;
            plugin
                .get(js_string!(func), context)
                .map_anyhow_ctx(context)
                .context(format!("Failed to get Function {func}"))?
                .as_callable()
                .ok_or(anyhow!("Function {func} is not callable "))?
                .call(&plugin.into(), &args, context)
                .map_anyhow_ctx(context)
                .context(format!("Failed sync call of Function {func}"))?
                .as_promise()
                .ok_or(anyhow!(
                    "Function {func} didnt return a Promise or is not async"
                ))
        })?;
        let result = js.await_promise(&promise, token.as_ref()).await;
        js.with(|context| result.map_anyhow_ctx(context))
            .context(format!("Error while evaluating {func}"))
    }

    async fn exec<T: DeserializeOwned>(
        js: &JsLoop<'_>,
        func: &str,
        token: Option<CancellationToken>,
        args: impl FnOnce(&mut Context) -> Result<Vec<JsValue>>,
    ) -> Result<T> {
        let val = Self::exec_value(js, func, token, args).await?;
        let json = js
            .with(|context| crate::json::to_json(&val, context).map_anyhow_ctx(context))
            .context(format!("Failed to convert result of {func}"))?;
        Ok(serde_json::from_value(json.unwrap_or(Value::Null))?)
    }
}

fn js_arg<T: Serialize>(value: T, what: &str, context: &mut Context) -> Result<JsValue> {
    let value = serde_json::to_value(value)
        .with_context(|| format!("Failed to convert {what} to serde Value"))?;
    JsValue::from_json(&value, context)
        .map_anyhow_ctx(context)
        .with_context(|| format!("Failed to convert {what} to js"))
}

pub type ExtensionRuntimeDataContainer = ReadOnlyUserContextContainer<Weak<InnerExtension>>;

/// Converts a `handleProxy` result. A `response` body may be a `Uint8Array`;
/// raw bytes cannot survive the JSON round-trip, so they are lifted out
/// beforehand and attached to the parsed response directly.
fn proxy_result_from_value(val: JsValue, context: &mut Context) -> Result<ProxyResult> {
    let mut body_bytes: Option<Vec<u8>> = None;
    if let Some(object) = val.as_object() {
        let kind = object
            .get(js_string!("type"), context)
            .map_anyhow_ctx(context)
            .context("Failed to read handleProxy result type")?;
        if kind
            .as_string()
            .is_some_and(|kind| kind.to_std_string_escaped() == "response")
        {
            let body = object
                .get(js_string!("body"), context)
                .map_anyhow_ctx(context)
                .context("Failed to read handleProxy response body")?;
            if let Some(array_object) = body.as_object()
                && let Ok(array) = JsUint8Array::from_object(array_object.clone())
            {
                body_bytes = Some(
                    array
                        .to_vec(context)
                        .map_anyhow_ctx(context)
                        .context("Failed to read Uint8Array proxy body")?,
                );
                object
                    .set(js_string!("body"), js_string!(""), false, context)
                    .map_anyhow_ctx(context)?;
            }
        }
    }
    let json = crate::json::to_json(&val, context)
        .map_anyhow_ctx(context)
        .context("Failed to convert handleProxy result")?
        .unwrap_or(Value::Null);
    let mut result: ProxyResult = json
        .try_into()
        .context("Failed to convert serde Value to ProxyResult")?;
    if let (Some(bytes), ProxyResult::Response(response)) = (body_bytes, &mut result) {
        *response.body_mut() = Bytes::from(bytes);
    }
    Ok(result)
}

#[async_trait::async_trait(?Send)]
impl JSExecutor<Task> for ExtensionExecutor {
    async fn init(&self) -> Result<Context> {
        let queue = Queue::new();
        let loader: Rc<VirtualModuleLoader> = Rc::new(
            VirtualModuleLoader::new()
                .map_anyhow()
                .context("Failed to init VirtualModuleLoader")?,
        );
        let mut ctx = Context::builder()
            .job_executor(Rc::new(queue))
            .module_loader(loader.clone())
            .build()
            .map_anyhow()
            .context("Failed to build JsContext")?;

        ctx.runtime_limits_mut()
            .set_loop_iteration_limit(MAX_LOOP_ITERATIONS);

        let container = ExtensionRuntimeDataContainer::new(self.data.clone());
        ctx.insert_data::<ExtensionRuntimeDataContainer>(container);

        let console = Console::init(&mut ctx);
        ctx.register_global_property(Console::NAME, console, Attribute::all())
            .map_anyhow_ctx(&mut ctx)
            .context("Failed to init console")?;
        js::declare(&mut ctx, &loader)?;
        boa_runtime::register_extensions(
            (
                TimeoutExtension,
                MicrotaskExtension,
                StructuredCloneExtension,
                AbortControllerExtension,
            ),
            None,
            &mut ctx,
        )
        .map_anyhow_ctx(&mut ctx)
        .context("Failed to register timer and abort globals")?;
        for host_module in self.host_modules.iter() {
            let module = Module::parse(
                boa_engine::Source::from_bytes(host_module.source.as_ref()),
                None,
                &mut ctx,
            )
            .map_anyhow_ctx(&mut ctx)
            .with_context(|| format!("Failed parsing host module {}", host_module.name))?;
            loader.insert(host_module.name.clone(), module);
        }

        let module = Module::parse(boa_engine::Source::from_bytes(&self.code), None, &mut ctx)
            .map_anyhow_ctx(&mut ctx)
            .context("Failed parsing Extension Source Code")?;
        loader.insert("extension".to_string(), module.clone());
        let (token, _timer) = timeout_token(LOAD_TIMEOUT);
        let js = JsLoop::new(&mut ctx)?;
        js.run(async {
            let promise = js.with(|ctx| module.load_link_evaluate(ctx));
            let evaluated = js.await_promise(&promise, Some(&token)).await;
            js.with(|ctx| evaluated.map_anyhow_ctx(ctx))
                .context("Failed evaluating Extension Source")?;
            let loading = js.with(|ctx| -> Result<Option<JsPromise>> {
                let val = module
                    .get_value(js_string!("default"), ctx)
                    .map_anyhow_ctx(ctx)
                    .context("Failed to get Extension class")?;
                let class = val
                    .as_constructor()
                    .ok_or(anyhow!("Pluginclass is not a constructor"))?;
                let plugin = class
                    .construct(&[], None, ctx)
                    .map_anyhow_ctx(ctx)
                    .context("Failed to construct Extension Class")?;
                ctx.global_object()
                    .set(js_string!("__plugin"), plugin.clone(), true, ctx)
                    .map_anyhow_ctx(ctx)
                    .context("Failed to set plugin var")?;
                if !plugin
                    .has_property(js_string!("load"), ctx)
                    .map_anyhow_ctx(ctx)
                    .context("Failed to check for load function")?
                {
                    return Ok(None);
                }
                let val = plugin
                    .get(js_string!("load"), ctx)
                    .map_anyhow_ctx(ctx)
                    .context("Failed to get load function")?
                    .as_callable()
                    .ok_or(anyhow!("field load is not a function"))?
                    .call(&plugin.into(), &[], ctx)
                    .map_anyhow_ctx(ctx)
                    .context("Failed to call load")?;
                Ok(val.as_promise())
            })?;
            if let Some(promise) = loading {
                let loaded = js.await_promise(&promise, Some(&token)).await;
                js.with(|ctx| loaded.map_anyhow_ctx(ctx))
                    .context("Extension failed loading")?;
            }
            anyhow::Ok(())
        })
        .await?;
        drop(js);
        Ok(ctx)
    }

    async fn handle(&self, value: Task, js: &JsLoop<'_>) {
        match value {
            Task::Validate {
                account,
                token,
                send,
            } => {
                let res = Self::exec(js, "validate", token, |c| {
                    Ok(vec![js_arg(account, "Account", c)?])
                })
                .await
                .context("Failed to call validate");
                let _ = send.send(res);
            }
            Task::HandleProxy { req, send } => {
                let res = async {
                    let request = request_to_value(&req)
                        .context("Failed to convert Request to serde Value")?;
                    let (token, _timer) = timeout_token(PROXY_TIMEOUT);
                    let val = Self::exec_value(js, "handleProxy", Some(token), |c| {
                        Ok(vec![js_arg(request, "Request", c)?])
                    })
                    .await
                    .context("Failed to call handleProxy")?;
                    js.with(|c| proxy_result_from_value(val, c))
                        .context("Failed to convert serde Value to ProxyResult")
                }
                .await;
                let _ = send.send(res);
            }
            Task::Browse {
                page,
                settings,
                token,
                send,
            } => {
                let res = Self::exec(js, "browse", token, |c| {
                    Ok(vec![page.into(), js_arg(settings, "Settings", c)?])
                })
                .await
                .context("Failed to call browse");
                let _ = send.send(res);
            }
            Task::Search {
                page,
                filter,
                settings,
                token,
                send,
            } => {
                let res = Self::exec(js, "search", token, |c| {
                    Ok(vec![
                        page.into(),
                        js_arg(filter, "filter", c)?,
                        js_arg(settings, "Settings", c)?,
                    ])
                })
                .await
                .context("Failed to call search");
                let _ = send.send(res);
            }
            Task::HandleUrl { url, token, send } => {
                let res = Self::exec(js, "handleUrl", token, |c| Ok(vec![js_arg(url, "url", c)?]))
                    .await
                    .context("Failed to call handleUrl");
                let _ = send.send(res);
            }
            Task::Event { event, token, send } => {
                let res = Self::exec(js, "onEvent", token, |c| {
                    Ok(vec![js_arg(event, "Event", c)?])
                })
                .await
                .context("Failed to call onEvent");
                let _ = send.send(res);
            }
            Task::Detail {
                entryid,
                token,
                settings,
                send,
            } => {
                let res = Self::exec(js, "detail", token, |c| {
                    Ok(vec![
                        js_arg(entryid, "EntryId", c)?,
                        js_arg(settings, "Settings", c)?,
                    ])
                })
                .await
                .context("Failed to call detail");
                let _ = send.send(res);
            }
            Task::Refresh {
                entry,
                settings,
                token,
                send,
            } => {
                let res = async {
                    let has_refresh = js.with(|c| -> Result<bool> {
                        Self::get_plugin(c)?
                            .has_property(js_string!("refresh"), c)
                            .map_anyhow_ctx(c)
                            .context("Failed to check for refresh function")
                    })?;
                    if has_refresh {
                        Self::exec::<EntryDetailedResult>(js, "refresh", token, |c| {
                            Ok(vec![
                                js_arg(entry, "Entry", c)?,
                                js_arg(settings, "Settings", c)?,
                            ])
                        })
                        .await
                        .context("Failed to call refresh")
                    } else {
                        // No incremental refresh on the extension: fall back to
                        // a plain detail fetch of the stored entry's id so
                        // callers can always use refresh with cached entries.
                        Self::exec::<EntryDetailedResult>(js, "detail", token, |c| {
                            Ok(vec![
                                js_arg(entry.id, "EntryId", c)?,
                                js_arg(settings, "Settings", c)?,
                            ])
                        })
                        .await
                        .context("Failed to call detail")
                    }
                }
                .await;
                let _ = send.send(res);
            }
            Task::Source {
                epid,
                settings,
                token,
                send,
            } => {
                let res = Self::exec::<SourceResult>(js, "source", token, |c| {
                    Ok(vec![
                        js_arg(epid, "EpisodeId", c)?,
                        js_arg(settings, "Settings", c)?,
                    ])
                })
                .await
                .context("Failed to call source");
                let _ = send.send(res);
            }
            Task::MapEntry {
                entry,
                settings,
                token,
                send,
            } => {
                let res = Self::exec(js, "mapEntry", token, |c| {
                    Ok(vec![
                        js_arg(entry, "Entry", c)?,
                        js_arg(settings, "Settings", c)?,
                    ])
                })
                .await
                .context("Failed to call mapEntry");
                let _ = send.send(res);
            }
            Task::OnEntryActivity {
                activity,
                entry,
                settings,
                token,
                send,
            } => {
                let res = Self::exec(js, "onEntryActivity", token, |c| {
                    Ok(vec![
                        js_arg(activity, "EntryActivity", c)?,
                        js_arg(entry, "Entry", c)?,
                        js_arg(settings, "Settings", c)?,
                    ])
                })
                .await
                .context("Failed to call onEntryActivity");
                let _ = send.send(res);
            }
            Task::ProcessSource {
                source,
                epid,
                entry,
                settings,
                token,
                send,
            } => {
                let res = Self::exec(js, "mapSource", token, |c| {
                    Ok(vec![
                        js_arg(source, "Source", c)?,
                        js_arg(epid, "EpisodeId", c)?,
                        js_arg(settings, "Settings", c)?,
                        js_arg(entry, "Entry", c)?,
                    ])
                })
                .await
                .context("Failed to call mapSource");
                let _ = send.send(res);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use boa_engine::builtins::promise::PromiseState;

    #[test]
    fn modules_are_strict_without_forcing_strict_mode() {
        let mut context = Context::default();
        let module = Module::parse(
            boa_engine::Source::from_bytes("undeclared = 1;"),
            None,
            &mut context,
        )
        .expect("parse failed");
        let promise = module.load_link_evaluate(&mut context);
        context.run_jobs().expect("jobs failed");
        assert!(matches!(promise.state(), PromiseState::Rejected(_)));
    }

    #[test]
    fn temporal_globals_and_stringify() {
        let mut context = Context::default();
        // The boa `temporal` feature must be enabled for extension JS.
        context
            .eval(boa_engine::Source::from_bytes(
                "typeof Temporal === 'object' && typeof Temporal.Instant === 'function'",
            ))
            .expect("Temporal globals missing")
            .as_boolean()
            .expect("expected boolean")
            .then_some(())
            .expect("Temporal.Instant not available");

        let value = context
            .eval(boa_engine::Source::from_bytes(
                "({ aired: Temporal.Instant.from('2024-01-02T03:04:05Z'), list: [Temporal.PlainDate.from('2024-01-02')] })",
            ))
            .expect("eval failed");
        let json = crate::json::to_json(&value, &mut context)
            .expect("to_json failed")
            .expect("expected json");
        assert_eq!(json["aired"], "2024-01-02T03:04:05Z");
        assert_eq!(json["list"][0], "2024-01-02");

        // ZonedDateTime strings (with the bracketed zone annotation) are
        // handed through as strings; the Rust side strips the annotation.
        let zoned = context
            .eval(boa_engine::Source::from_bytes(
                "new Temporal.ZonedDateTime(0n, 'UTC').toJSON()",
            ))
            .expect("zdt failed");
        let json = crate::json::to_json(&zoned, &mut context).unwrap().unwrap();
        assert_eq!(json, "1970-01-01T00:00:00+00:00[UTC]");
    }

    #[test]
    fn non_temporal_objects_pass_through() {
        let mut context = Context::default();
        let value = context
            .eval(boa_engine::Source::from_bytes(
                "({ nested: { keep: new Date(0) } })",
            ))
            .expect("eval failed");
        let json = crate::json::to_json(&value, &mut context).unwrap().unwrap();
        // boa's own Date JSON handling stays intact (ISO string).
        assert!(
            json["nested"]["keep"]
                .as_str()
                .unwrap()
                .starts_with("1970-01-01")
        );
    }

    #[test]
    fn frozen_objects_are_converted_without_being_modified() {
        let mut context = Context::default();
        let value = context
            .eval(boa_engine::Source::from_bytes(
                "Object.freeze({ when: new Date(0), list: Object.freeze([new Date(0)]) })",
            ))
            .expect("eval failed");

        let json = crate::json::to_json(&value, &mut context).unwrap().unwrap();
        assert!(json["when"].as_str().unwrap().starts_with("1970-01-01"));
        assert!(json["list"][0].as_str().unwrap().starts_with("1970-01-01"));
    }
}
