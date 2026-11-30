// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! TYTX Decoding - TYTX format to values.
//!
//! Supports multiple transports: json, xml, msgpack.
//!
//! Python parses JSON with orjson when installed (HAS_ORJSON), else with the
//! stdlib json module, and catches the JSON-decode errors of both. Rust has
//! one engine: serde_json, with key order kept.

use indexmap::IndexMap;

use crate::encode::{Encoded, Transport};
use crate::error::{Error, Result};
use crate::registry::Registry;
use crate::utils::{raw_decode, walk};
use crate::value::Value;

/// The marker that ends a TYTX JSON structure.
pub const TYTX_MARKER: &str = "::JS";

/// Raw JSON loads: the JSON engine.
///
/// A JSON integer outside the i64 range is a ValueError: Python int has no
/// size limit.
fn loads(data: &[u8]) -> Result<Value> {
    let parsed: serde_json::Value =
        serde_json::from_slice(data).map_err(|e| Error::JSONDecodeError(e.to_string()))?;
    from_engine(parsed)
}

/// The value that the JSON engine gives, as a `Value`. Python needs no
/// conversion: orjson gives Python values.
fn from_engine(parsed: serde_json::Value) -> Result<Value> {
    Ok(match parsed {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Int(i)
            } else if n.is_u64() {
                return Err(Error::ValueError(format!(
                    "int value {n} is out of the i64 range"
                )));
            } else {
                Value::Float(
                    n.as_f64()
                        .expect("a JSON number that is not an integer is a float"),
                )
            }
        }
        serde_json::Value::String(s) => Value::Str(s),
        serde_json::Value::Array(items) => {
            Value::List(items.into_iter().map(from_engine).collect::<Result<_>>()?)
        }
        serde_json::Value::Object(map) => {
            let mut result = IndexMap::with_capacity(map.len());
            for (k, v) in map {
                result.insert(k, from_engine(v)?);
            }
            Value::Dict(result)
        }
    })
}

/// Parse JSON from str or bytes (untyped path).
pub fn json_loads(data: impl AsRef<[u8]>) -> Result<Value> {
    loads(data.as_ref())
}

/// Filter for string values.
pub fn is_string(v: &Value) -> bool {
    matches!(v, Value::Str(_))
}

/// Decode a TYTX JSON string to values (internal).
///
/// Args:
///     data: JSON string with ::JS suffix (struct) or ::T suffix (scalar)
///
/// Returns:
///     Value with typed values hydrated
///
/// Python also takes `use_orjson` to force an engine. Rust has one engine.
fn from_json(registry: &Registry, data: &str) -> Result<Value> {
    // Try raw_decode first (scalar with type suffix, including ::QS)
    let (decoded, value) = raw_decode(registry, data)?;
    if decoded {
        return Ok(value);
    }

    let data = data.strip_suffix(TYTX_MARKER).unwrap_or(data);
    let parsed = match loads(data.as_bytes()) {
        Ok(parsed) => parsed,
        Err(Error::JSONDecodeError(_)) => return Ok(Value::Str(data.to_string())),
        Err(other) => return Err(other),
    };
    walk(&parsed, &|s| decode_item(registry, s), &is_string)
}

/// Python `_decode_item(s)`. It receives str values only: `is_string`
/// filters the walk.
fn decode_item(registry: &Registry, s: &Value) -> Result<Value> {
    let Value::Str(s) = s else {
        unreachable!("is_string lets only str values reach decode_item")
    };
    if !s.contains("::") {
        return Ok(Value::Str(s.clone()));
    }
    Ok(raw_decode(registry, s)?.1)
}

/// Decode a TYTX XML string to values (internal).
fn from_xml(registry: &Registry, data: &str) -> Result<Value> {
    let result = crate::xml::from_xml(registry, data)?;
    // If result is a string with TYTX suffix, hydrate it via JSON decoder
    if let Value::Str(s) = result {
        return from_tytx(registry, Some(&Encoded::Str(s)), None);
    }
    Ok(result)
}

/// Decode TYTX MessagePack bytes to values (internal).
fn from_msgpack(registry: &Registry, data: &[u8]) -> Result<Value> {
    crate::msgpack::from_msgpack(registry, data)
}

/// Decode TYTX format to values.
///
/// Args:
///     data: Encoded data (str for json/xml, bytes for msgpack), or None
///     transport: Input format - json, xml, or msgpack
///
/// Returns:
///     Value with typed values hydrated, or Null if data is None
///
/// Example:
///     from_tytx('{"price":"100.50::N"}::JS') -> {"price": Decimal("100.50")}
///     from_tytx('<root>100::N</root>', xml) -> {"root": {"attrs": {}, "value": Decimal("100")}}
pub fn from_tytx(
    registry: &Registry,
    data: Option<&Encoded>,
    transport: Option<Transport>,
) -> Result<Value> {
    let Some(data) = data else {
        return Ok(Value::Null);
    };

    match transport {
        None | Some(Transport::Json) => {
            // Python cast(str, data): bytes fail on the first str operation.
            let s = match data {
                Encoded::Str(s) => s.as_str(),
                Encoded::Bytes(_) if transport.is_none() => {
                    return Err(Error::TypeError(
                        "a bytes-like object is required, not 'str'".to_string(),
                    ))
                }
                Encoded::Bytes(_) => {
                    return Err(Error::TypeError(
                        "startswith first arg must be bytes or a tuple of bytes, not str"
                            .to_string(),
                    ))
                }
            };
            let mut s = s;
            if transport == Some(Transport::Json) && s.starts_with('"') && s.ends_with('"') {
                // Remove surrounding quotes (TYTX-wrapped). Python s[1:-1]
                // gives "" for the one-character string '"'.
                s = s.get(1..s.len() - 1).unwrap_or("");
            }
            from_json(registry, s)
        }
        Some(Transport::Xml) => {
            // ET.fromstring accepts str and bytes.
            let s = match data {
                Encoded::Str(s) => s.clone(),
                Encoded::Bytes(b) => {
                    String::from_utf8(b.clone()).map_err(|e| Error::ParseError(e.to_string()))?
                }
            };
            from_xml(registry, &s)
        }
        Some(Transport::Msgpack) => match data {
            Encoded::Bytes(b) => from_msgpack(registry, b),
            Encoded::Str(_) => Err(Error::TypeError(
                "a bytes-like object is required, not 'str'".to_string(),
            )),
        },
    }
}

/// Decode an iterable of already parsed objects, one record at a time.
///
/// Every string ending with a registered "::SUFFIX" becomes its typed value;
/// everything else passes unchanged.
///
/// Python also accepts an async source and then gives an async iterator.
/// Rust translates only the sync form.
pub fn from_tytx_iter<'r, I>(
    registry: &'r Registry,
    records: I,
) -> impl Iterator<Item = Result<Value>> + 'r
where
    I: IntoIterator<Item = Value>,
    I::IntoIter: 'r,
{
    records
        .into_iter()
        .map(move |record| walk(&record, &|s| decode_item(registry, s), &is_string))
}
