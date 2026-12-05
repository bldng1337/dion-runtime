use std::collections::HashSet;

use boa_engine::object::builtins::JsArray;
use boa_engine::{Context, JsError, JsNativeError, JsObject, JsResult, JsValue, js_string};
use serde_json::{Map, Value};

/// Limits for converting extension-controlled JS values to JSON. boa's own
/// `JsValue::to_json` preallocates by array length and recurses without a
/// depth limit, so a sparse `new Array(1e9)` or a deeply nested object aborts
/// the whole process instead of failing the call.
pub const MAX_DEPTH: usize = 128;
pub const MAX_NODES: usize = 2_000_000;
pub const MAX_STRING_BYTES: usize = 256 * 1024 * 1024;

/// Converts `value` like `JSON.stringify` would (honoring `toJSON`, skipping
/// functions, symbols and `undefined` in objects), but with [MAX_DEPTH],
/// [MAX_NODES] and [MAX_STRING_BYTES] enforced. Returns `None` for a value
/// JSON has no representation for at the top level.
pub fn to_json(value: &JsValue, context: &mut Context) -> JsResult<Option<Value>> {
    let keys = context
        .intrinsics()
        .constructors()
        .object()
        .constructor()
        .get(js_string!("keys"), context)?
        .as_callable()
        .ok_or_else(|| JsNativeError::typ().with_message("Object.keys is missing"))?
        .clone();
    let mut converter = Converter {
        keys,
        nodes: 0,
        string_bytes: 0,
        stack: HashSet::new(),
    };
    converter.convert(value, context, 0)
}

struct Converter {
    keys: JsObject,
    nodes: usize,
    string_bytes: usize,
    stack: HashSet<JsObject>,
}

fn limit_error(message: &str) -> JsError {
    JsNativeError::range()
        .with_message(message.to_string())
        .into()
}

impl Converter {
    fn count(&mut self, nodes: usize) -> JsResult<()> {
        self.nodes = self.nodes.saturating_add(nodes);
        if self.nodes > MAX_NODES {
            return Err(limit_error("value has too many elements to convert"));
        }
        Ok(())
    }

    fn convert(
        &mut self,
        value: &JsValue,
        context: &mut Context,
        depth: usize,
    ) -> JsResult<Option<Value>> {
        self.count(1)?;
        if let Some(string) = value.as_string() {
            let string = string.to_std_string_lossy();
            self.string_bytes = self.string_bytes.saturating_add(string.len());
            if self.string_bytes > MAX_STRING_BYTES {
                return Err(limit_error("value has too much text to convert"));
            }
            return Ok(Some(Value::String(string)));
        }
        if value.is_null() {
            return Ok(Some(Value::Null));
        }
        if value.is_undefined() || value.is_symbol() {
            return Ok(None);
        }
        if let Some(boolean) = value.as_boolean() {
            return Ok(Some(Value::Bool(boolean)));
        }
        if let Some(int) = value.as_i32() {
            return Ok(Some(Value::from(int)));
        }
        if let Some(number) = value.as_number() {
            return Ok(Some(Value::from(number)));
        }
        if value.is_bigint() {
            return Err(JsNativeError::typ()
                .with_message("cannot convert bigint to JSON")
                .into());
        }
        let Some(object) = value.as_object() else {
            return Ok(None);
        };
        if depth >= MAX_DEPTH {
            return Err(limit_error("value is nested too deeply to convert"));
        }
        let to_json = object.get(js_string!("toJSON"), context)?;
        if let Some(to_json) = to_json.as_callable() {
            let result = to_json.call(value, &[], context)?;
            return self.convert(&result, context, depth + 1);
        }
        if object.is_callable() {
            return Ok(None);
        }
        if !self.stack.insert(object.clone()) {
            return Err(JsNativeError::typ()
                .with_message("cyclic object value")
                .into());
        }
        let result = if object.is_array() {
            self.convert_array(&object, context, depth)
        } else {
            self.convert_object(&object, value, context, depth)
        };
        self.stack.remove(&object);
        result.map(Some)
    }

    fn convert_array(
        &mut self,
        object: &JsObject,
        context: &mut Context,
        depth: usize,
    ) -> JsResult<Value> {
        let length = object
            .get(js_string!("length"), context)?
            .to_length(context)?;
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        if length > MAX_NODES.saturating_sub(self.nodes) {
            return Err(limit_error("array is too long to convert"));
        }
        let mut items = Vec::with_capacity(length);
        for index in 0..length {
            let item = object.get(index, context)?;
            items.push(
                self.convert(&item, context, depth + 1)?
                    .unwrap_or(Value::Null),
            );
        }
        Ok(Value::Array(items))
    }

    fn convert_object(
        &mut self,
        object: &JsObject,
        value: &JsValue,
        context: &mut Context,
        depth: usize,
    ) -> JsResult<Value> {
        let keys = self
            .keys
            .call(&JsValue::undefined(), std::slice::from_ref(value), context)?;
        let keys = keys
            .as_object()
            .and_then(|keys| JsArray::from_object(keys).ok())
            .ok_or_else(|| JsNativeError::typ().with_message("Object.keys result"))?;
        let length = usize::try_from(keys.length(context)?).unwrap_or(usize::MAX);
        if length > MAX_NODES.saturating_sub(self.nodes) {
            return Err(limit_error("object has too many keys to convert"));
        }
        let mut map = Map::new();
        for index in 0..length {
            let key = keys.at(index as i64, context)?;
            let property_key = key.to_property_key(context)?;
            let item = object.get(property_key, context)?;
            if let Some(item) = self.convert(&item, context, depth + 1)? {
                map.insert(key.to_string(context)?.to_std_string_lossy(), item);
            }
        }
        Ok(Value::Object(map))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use boa_engine::Source;

    fn eval(context: &mut Context, code: &str) -> JsValue {
        context.eval(Source::from_bytes(code)).expect("eval failed")
    }

    #[test]
    fn converts_like_json_stringify() {
        let mut context = Context::default();
        let value = eval(
            &mut context,
            "({ a: 1, b: 'x', c: [1, undefined, () => 1], d: undefined, e: () => 1, \
             f: { toJSON() { return 'hooked'; } }, g: null, h: 1.5, i: NaN })",
        );
        let json = to_json(&value, &mut context).unwrap().unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "a": 1, "b": "x", "c": [1, null, null], "f": "hooked",
                "g": null, "h": 1.5, "i": null,
            })
        );
        let undefined = JsValue::undefined();
        assert_eq!(to_json(&undefined, &mut context).unwrap(), None);
    }

    #[test]
    fn lone_surrogates_become_replacement_characters() {
        let mut context = Context::default();
        let value = eval(
            &mut context,
            "({ ['k' + String.fromCharCode(0xd800)]: 'a' + String.fromCharCode(0xdc00) })",
        );
        let json = to_json(&value, &mut context).unwrap().unwrap();
        assert_eq!(json, serde_json::json!({ "k\u{fffd}": "a\u{fffd}" }));
    }

    #[test]
    fn rejects_huge_sparse_arrays() {
        let mut context = Context::default();
        let value = eval(&mut context, "new Array(1e9)");
        assert!(to_json(&value, &mut context).is_err());
    }

    #[test]
    fn rejects_deep_nesting() {
        let mut context = Context::default();
        let value = eval(
            &mut context,
            "(() => { let o = {}; for (let i = 0; i < 100000; i++) o = { o }; return o; })()",
        );
        assert!(to_json(&value, &mut context).is_err());
    }

    #[test]
    fn rejects_cycles_and_exponential_sharing() {
        let mut context = Context::default();
        let cyclic = eval(
            &mut context,
            "(() => { const o = { items: [] }; o.items.push(o); return o; })()",
        );
        assert!(to_json(&cyclic, &mut context).is_err());
        let shared = eval(
            &mut context,
            "(() => { let o = { leaf: 1 }; for (let i = 0; i < 60; i++) o = { a: o, b: o }; return o; })()",
        );
        assert!(to_json(&shared, &mut context).is_err());
        let siblings = eval(
            &mut context,
            "(() => { const o = { x: 1 }; return [o, o]; })()",
        );
        assert!(to_json(&siblings, &mut context).is_ok());
    }
}
