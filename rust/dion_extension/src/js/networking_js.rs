use crate::utils::MapJsResult;
use crate::utils::VirtualModuleLoader;
use anyhow::Context as ErrorContext;
use anyhow::Result;
use boa_engine::boa_class;
use boa_engine::{
    Context, JsData, JsError, JsNativeError, JsResult, JsString, JsValue, boa_module,
    object::builtins::{JsMap, JsUint8Array},
};
use boa_gc::{Finalize, Trace};
use http::{HeaderMap, StatusCode};
use std::rc::Rc;
pub fn declare(context: &mut Context, loader: &Rc<VirtualModuleLoader>) -> Result<()> {
    context
        .register_global_class::<Response>()
        .map_anyhow_ctx(context)
        .context("Failed to Register Response class")?;
    loader.insert("network".to_string(), network::boa_module(None, context));
    Ok(())
}

#[boa_module]
mod network {
    use super::Response;
    use crate::extension::executor::ExtensionRuntimeDataContainer;
    use crate::network::OutboundRequest;
    use boa_engine::{
        Context, JsError, JsNativeError, JsResult, JsString, JsValue,
        class::Class,
        job::NativeAsyncJob,
        js_object, js_string,
        object::builtins::{JsArray, JsPromise, JsUint8Array},
        value::Type,
    };
    use cookie::Expiration;
    use hyper::body::Bytes;
    use reqwest::Method;
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
    use serde_json::Value;
    use std::cell::RefCell;

    fn fetch(resource: String, options: JsValue, context: &mut Context) -> JsResult<JsValue> {
        let network: Option<&ExtensionRuntimeDataContainer> = context.get_data();
        let network = network.cloned();

        // A binary request body cannot ride the JSON conversion below; lift it
        // out beforehand and blank the field so the JSON path only ever sees
        // string bodies. The field is put back afterwards: the options object
        // belongs to the caller, who may reuse it for a retry.
        let mut body_bytes: Option<Vec<u8>> = None;
        let mut lifted_body = None;
        if options.get_type() == Type::Object
            && let Some(object) = options.as_object()
        {
            let body = object.get(js_string!("body"), context)?;
            if let Some(array_object) = body.as_object()
                && let Ok(array) = JsUint8Array::from_object(array_object.clone())
            {
                body_bytes = Some(array.to_vec(context)?);
                object.set(js_string!("body"), JsValue::undefined(), false, context)?;
                lifted_body = Some((object.clone(), body));
            }
        }

        let options = match options.get_type() {
            Type::Object => crate::json::to_json(&options, context),
            _ => Ok(Some(Value::Null)),
        };
        if let Some((object, body)) = lifted_body {
            object.set(js_string!("body"), body, false, context)?;
        }

        let (promise, resolve) = JsPromise::new_pending(context);
        let ret = promise.clone();
        context.enqueue_job(NativeAsyncJob::with_realm(
            async move |context: &RefCell<&mut Context>| {
                    match async {
                        let resource = resource;
                        let networkcontainer = network.ok_or(JsError::from_native(JsNativeError::error()))?;
                        let Some(networkcontainer) = networkcontainer.inner.upgrade() else {
                            return Err(JsError::from_native(
                                JsNativeError::error().with_message("Network container has been dropped"),
                            ));
                        };
                        let options = options?.unwrap_or(Value::Null);
                        let options = options.as_object().cloned();
                        if crate::proxy::is_proxy_url(&resource) {
                            // Proxy URLs are for the app: fetching one would call another extension's handleProxy, or deadlock on this extension's own.
                            return Err(JsError::from_native(JsNativeError::error().with_message(
                                format!("Extensions cannot fetch proxy URLs: {resource}"),
                            )));
                        }
                        let url: reqwest::Url = resource.parse().map_err(|_| {
                            JsError::from_native(
                                JsNativeError::error()
                                    .with_message(format!("Invalid URL: {resource}")),
                            )
                        })?;
                        let method = match &options {
                            Some(options) => {
                                if options.contains_key("method") {
                                    match options["method"].as_str() {
                                        Some(m) => Method::from_bytes(m.as_bytes()).map_err(
                                            |_| {
                                                JsError::from_native(
                                                    JsNativeError::error().with_message(format!(
                                                        "Invalid HTTP method: {m}"
                                                    )),
                                                )
                                            },
                                        )?,
                                        None => {
                                            return Err(JsError::from_native(
                                                JsNativeError::error().with_message(
                                                    "Expected method to be a String",
                                                ),
                                            ))
                                        }
                                    }
                                } else {
                                    Method::GET
                                }
                            }
                            None => Method::GET,
                        };
                        let body = if let Some(bytes) = body_bytes.take() {
                            Some(Bytes::from(bytes))
                        } else if let Some(body) = options
                            .as_ref()
                            .and_then(|o| o.get("body"))
                            .filter(|body| !body.is_null())
                        {
                            Some(Bytes::from(
                                body.as_str()
                                    .ok_or(JsError::from_native(
                                        JsNativeError::error().with_message(
                                            "Expected body to be a String or Uint8Array",
                                        ),
                                    ))?
                                    .to_string(),
                            ))
                        } else {
                            None
                        };
                        let mut headers = HeaderMap::new();
                        if let Some(options) = &options &&options.contains_key("headers") {
                            let cheaders = options["headers"].as_object().ok_or(JsError::from_native(
                                JsNativeError::error().with_message("Option Header should be a object"),
                            ))?;
                            for (header, content) in cheaders.iter() {
                                let value = content.as_str().ok_or(JsError::from_native(
                                    JsNativeError::error().with_message(format!(
                                        "Invalid Header value {header} expected String got {content}"
                                    )),
                                ))?;
                                headers.append(
                                    HeaderName::from_bytes(header.as_bytes())
                                        .map_err(JsError::from_rust)?,
                                    HeaderValue::from_str(value).map_err(JsError::from_rust)?,
                                );
                            }
                        }
                        let request = OutboundRequest { method, url, headers, body };
                        let response = networkcontainer
                            .network
                            .send_following_redirects(request, async |url: &reqwest::Url| {
                                networkcontainer.authorize_url(url).await
                            })
                            .await
                            .map_err(|e| JsError::from_rust(&*e))?;
                        let status = response.status();
                        let header = response.headers().clone();
                        let url = response.url().to_string();
                        let content = crate::http::read_body(response, crate::http::MAX_FETCH_BYTES)
                            .await
                            .map_err(|e| JsError::from_rust(&*e))?;
                        let res = Response { status, header, url, content };
                        // The request above may have updated the cookie jar;
                        // persist it (debounced) so logins survive restarts.
                        networkcontainer.network.save_cookies_debounced();
                        let res=Class::from_data(res, &mut context.borrow_mut())?;
                        Ok(res.into())
                    }.await as JsResult<JsValue>
                    {
                        Ok(val) => {
                            resolve
                                .resolve
                                .call(&promise.into(), &[val], &mut context.borrow_mut())?
                        }
                        Err(err) => {
                            let mut context = context.borrow_mut();
                            resolve.reject.call(
                                &promise.into(),
                                &[crate::utils::error_to_reject_value(err, &mut context)],
                                &mut context,
                            )?
                        },
                    };
                    Ok(JsValue::undefined())
            },
            context.realm().clone(),
        ).into());
        Ok(ret.into())
    }

    fn get_cookies(context: &mut Context) -> JsResult<JsValue> {
        let network: ExtensionRuntimeDataContainer = context.get_data().cloned().ok_or(
            JsError::from_native(JsNativeError::error().with_message("Failed to get runtime data")),
        )?;
        let Some(network) = network.inner.upgrade() else {
            return Err(JsError::from_native(
                JsNativeError::error().with_message("Network container has been dropped"),
            ));
        };
        // A poisoned lock means another thread panicked while holding it;
        // surface that as a JS error instead of taking down this thread (a
        // panic here would permanently kill the extension's JS runtime).
        // Copied out so the lock is released before any JS runs: setting a
        // property can call a setter the extension put on Object.prototype,
        // and a setter calling getCookies() again would deadlock on the lock.
        let cookies: Vec<_> = network
            .network
            .cookies
            .lock()
            .map_err(|_| {
                JsError::from_native(
                    JsNativeError::error().with_message("Cookie store lock is poisoned"),
                )
            })?
            .iter_unexpired()
            .cloned()
            .collect();
        let array = JsArray::new(context)?;
        for cookie in &cookies {
            let obj = js_object!({
                "httpOnly": cookie.http_only().unwrap_or_default(),
                "secure": cookie.secure().unwrap_or_default(),
                "name": js_string!(cookie.name()),
                "value": js_string!(if cookie.http_only().unwrap_or_default() {
                    ""
                } else {
                    cookie.value()
                }),
            }, context);
            if let Some(domain) = cookie.domain() {
                obj.set(js_string!("domain"), js_string!(domain), true, context)?;
            }
            if let Some(expires) = cookie.expires() {
                // TODO: feature: temporal on boa
                // match expires {
                //     Expiration::DateTime(time) => {
                //         let (h, m, _) = time.offset().as_hms();
                //         let offset = format!("{:+03}:{:02}", h, m.abs());
                //         context
                //             .realm()
                //             .intrinsics()
                //             .constructors()
                //             .zoned_date_time()
                //             .constructor()
                //             .construct(
                //                 &[
                //                     JsBigInt::from(time.unix_timestamp_nanos()).into(),
                //                     JsString::from(offset).into(),
                //                 ],
                //                 None,
                //                 context,
                //             )?;
                //     }
                //     Expiration::Session => {
                //         obj.set(
                //             js_string!("expires"),
                //             JsString::from("session"),
                //             true,
                //             context,
                //         )?;
                //     }
                // }
                obj.set(
                    js_string!("expires"),
                    JsString::from(match expires {
                        Expiration::DateTime(time) => time.to_string(),
                        Expiration::Session => "session".to_string(),
                    }),
                    true,
                    context,
                )?;
            }
            if let Some(path) = cookie.path() {
                obj.set(js_string!("path"), JsString::from(path), true, context)?;
            }
            // if let Some(max_age) = cookie.max_age() {
            //     let val = context
            //         .realm()
            //         .intrinsics()
            //         .constructors()
            //         .duration()
            //         .constructor()
            //         .construct(
            //             &[
            //                 0.into(),
            //                 0.into(),
            //                 0.into(),
            //                 0.into(),
            //                 0.into(),
            //                 0.into(),
            //                 max_age.as_seconds_f64().into(),
            //             ],
            //             None,
            //             context,
            //         )?;
            //     obj.set(
            //         js_string!("maxAge"),
            //         val, //JsValue::rational(max_age.as_seconds_f64()),
            //         true,
            //         context,
            //     )?;
            // }
            array.push(obj, context)?;
        }
        Ok(array.into())
    }

    fn get_proxy_address(context: &mut Context) -> JsResult<JsValue> {
        let network: ExtensionRuntimeDataContainer = context.get_data().cloned().ok_or(
            JsError::from_native(JsNativeError::error().with_message("Failed to get runtime data")),
        )?;
        let Some(network) = network.inner.upgrade() else {
            return Err(JsError::from_native(
                JsNativeError::error().with_message("Network container has been dropped"),
            ));
        };
        let (promise, resolve) = JsPromise::new_pending(context);
        let ret = promise.clone();
        context.enqueue_job(<boa_engine::job::Job>::from(NativeAsyncJob::with_realm(
            async move |context: &RefCell<&mut Context>| {
                match async {
                    let proxy = network.proxy.read().await;
                    let uri = proxy.get_extension_uri(&network.store.read().await.data);
                    let Some(uri) = uri else {
                        return Ok(JsValue::undefined());
                    };
                    Ok(JsString::from(uri).into())
                }
                .await as JsResult<JsValue>
                {
                    Ok(val) => {
                        resolve
                            .resolve
                            .call(&promise.into(), &[val], &mut context.borrow_mut())?
                    }
                    Err(err) => {
                        let mut context = context.borrow_mut();
                        resolve.reject.call(
                            &promise.into(),
                            &[crate::utils::error_to_reject_value(err, &mut context)],
                            &mut context,
                        )?
                    }
                };
                Ok(JsValue::undefined())
            },
            context.realm().clone(),
        )));
        Ok(ret.into())
    }
}

#[derive(Debug, Trace, Finalize, JsData)]
struct Response {
    #[unsafe_ignore_trace]
    content: Vec<u8>,
    #[unsafe_ignore_trace]
    status: StatusCode,
    #[unsafe_ignore_trace]
    header: HeaderMap,
    url: String,
}

/// Decodes bytes the way reqwest's `text()` does: charset from the
/// Content-Type header with BOM sniffing, defaulting to UTF-8 with
/// replacement. Unlike reqwest it does not sniff `<meta charset>` inside
/// HTML bodies.
fn decode_text(header: &HeaderMap, content: &[u8]) -> String {
    let charset = header
        .get(http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|content_type| {
            content_type.split(';').find_map(|param| {
                let (name, value) = param.split_once('=')?;
                name.trim()
                    .eq_ignore_ascii_case("charset")
                    .then(|| value.trim().trim_matches(['"', '\'']))
            })
        })
        .and_then(|charset| encoding_rs::Encoding::for_label(charset.as_bytes()));
    let encoding = charset.unwrap_or(encoding_rs::UTF_8);
    let (text, _, _) = encoding.decode(content);
    text.into_owned()
}

#[boa_class]
impl Response {
    #[boa(constructor)]
    fn new() -> JsResult<Self> {
        Err(JsError::from_native(
            JsNativeError::error().with_message("Response cannot be directly constructed"),
        ))
    }

    #[boa(getter)]
    fn body(#[boa(error = "`this` was not an Response")] &self) -> String {
        decode_text(&self.header, &self.content)
    }

    #[boa(getter)]
    fn bytes(
        #[boa(error = "`this` was not an Response")] &self,
        context: &mut Context,
    ) -> JsResult<JsUint8Array> {
        JsUint8Array::from_iter(self.content.clone(), context)
    }

    #[boa(getter)]
    fn headers(
        #[boa(error = "`this` was not an Response")] &self,
        context: &mut Context,
    ) -> JsResult<JsMap> {
        let header = &self.header;
        let map = JsMap::new(context);
        for name in header.keys() {
            let values: Vec<&str> = header
                .get_all(name)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .collect();
            if values.is_empty() {
                continue;
            }
            map.set(
                JsString::from(name.as_str()),
                JsString::from(values.join(", ")),
                context,
            )?;
        }
        Ok(map)
    }

    #[boa(getter)]
    #[boa(rename = "headerList")]
    fn header_list(
        #[boa(error = "`this` was not an Response")] &self,
        context: &mut Context,
    ) -> JsResult<boa_engine::object::builtins::JsArray> {
        use boa_engine::object::builtins::JsArray;
        let list = JsArray::new(context)?;
        for (name, value) in self.header.iter() {
            let Ok(value) = value.to_str() else {
                continue;
            };
            let pair = JsArray::from_iter(
                [
                    JsValue::from(JsString::from(name.as_str())),
                    JsValue::from(JsString::from(value)),
                ],
                context,
            );
            list.push(pair, context)?;
        }
        Ok(list)
    }

    #[boa(getter)]
    fn json(
        #[boa(error = "`this` was not an Response")] &self,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let ret = serde_json::from_slice(&self.content).map_err(|err| {
            JsError::from_native(JsNativeError::error().with_message(err.to_string()))
        })?;
        let ret = JsValue::from_json(&ret, context)?;
        Ok(ret)
    }

    #[boa(getter)]
    fn ok(#[boa(error = "`this` was not an Response")] &self) -> bool {
        self.status.is_success()
    }

    #[boa(getter)]
    fn status(#[boa(error = "`this` was not an Response")] &self) -> u16 {
        self.status.as_u16()
    }

    #[boa(getter)]
    fn url(#[boa(error = "`this` was not an Response")] &self) -> String {
        self.url.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(content_type: &str, content: &[u8]) -> String {
        let mut header = HeaderMap::new();
        header.insert(http::header::CONTENT_TYPE, content_type.parse().unwrap());
        decode_text(&header, content)
    }

    #[test]
    fn charset_is_read_case_insensitively_and_unquoted() {
        let latin1 = [0x63, 0x61, 0x66, 0xe9];
        assert_eq!(decoded("text/html; Charset=ISO-8859-1", &latin1), "café");
        assert_eq!(decoded("text/html;charset=\"iso-8859-1\"", &latin1), "café");
        assert_eq!(decoded("text/html", "café".as_bytes()), "café");
    }
}
