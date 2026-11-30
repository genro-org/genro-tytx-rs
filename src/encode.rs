// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! TYTX Encoding - values to TYTX format.
//!
//! Supports multiple transports: json, xml, msgpack.
//!
//! Python picks a JSON engine at import time: orjson when installed
//! (HAS_ORJSON, USE_ORJSON), else the stdlib json module with compact
//! separators and ensure_ascii=False. Both engines give the same bytes.
//! Rust has one engine, `engine_dumps`, with the same output as orjson.

use crate::error::{Error, Result};
use crate::pystd::{
    date_isoformat, datetime_isoformat, dtoa_shortest, fixed_notation, time_isoformat,
};
use crate::registry::{get_type_entry, Registry};
use crate::utils::raw_encode;
use crate::value::Value;

/// Python `Literal["json", "xml", "msgpack"]`: the transport parameter.
///
/// Python takes `None` for the default: Rust takes `Option<Transport>`.
/// Python raises "Unknown transport" for any other string; the Rust enum
/// has no other value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// Python "json".
    Json,
    /// Python "xml".
    Xml,
    /// Python "msgpack".
    Msgpack,
}

/// Python `str | bytes`: the encoded data that `to_tytx` returns and that
/// `from_tytx` takes (str for json/xml, bytes for msgpack).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Encoded {
    /// Python `str`.
    Str(String),
    /// Python `bytes`.
    Bytes(Vec<u8>),
}

impl Encoded {
    /// Python `cast(str, data)`: the reference casts the result of a
    /// transport that always gives str.
    pub fn cast_str(self) -> String {
        match self {
            Encoded::Str(s) => s,
            Encoded::Bytes(_) => panic!("cast(str, ...) received bytes"),
        }
    }
}

impl From<&str> for Encoded {
    fn from(s: &str) -> Encoded {
        Encoded::Str(s.to_string())
    }
}

impl From<String> for Encoded {
    fn from(s: String) -> Encoded {
        Encoded::Str(s)
    }
}

impl From<Vec<u8>> for Encoded {
    fn from(b: Vec<u8>) -> Encoded {
        Encoded::Bytes(b)
    }
}

impl From<&[u8]> for Encoded {
    fn from(b: &[u8]) -> Encoded {
        Encoded::Bytes(b.to_vec())
    }
}

// =============================================================================
// JSON ENGINE
// =============================================================================

/// The JSON engine call of `_to_json` and `_dumps_bytes`: Python
/// `orjson.dumps(value, default=...)` or `json.dumps(value, default=...)`.
///
/// JSON-native values (None, bool, int, float, str, list, dict) are written
/// directly. Every other value goes through `default`, and the string it
/// returns is written as a JSON string. Output: compact separators,
/// non-ASCII characters left unescaped, floats written as orjson writes them.
fn engine_dumps(
    value: &Value,
    default: &mut dyn FnMut(&Value) -> Result<String>,
) -> Result<String> {
    let mut out = String::new();
    engine_write(value, default, &mut out)?;
    Ok(out)
}

fn engine_write(
    value: &Value,
    default: &mut dyn FnMut(&Value) -> Result<String>,
    out: &mut String,
) -> Result<()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::Float(f) => engine_write_float(*f, out),
        Value::Str(s) => engine_write_str(s, out),
        Value::List(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                engine_write(item, default, out)?;
            }
            out.push(']');
        }
        Value::Dict(map) => {
            out.push('{');
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                engine_write_str(k, out);
                out.push(':');
                engine_write(v, default, out)?;
            }
            out.push('}');
        }
        other => {
            let s = default(other)?;
            engine_write_str(&s, out);
        }
    }
    Ok(())
}

/// orjson float output: fixed notation when the decimal exponent is in
/// -5..=15, else "1e16" / "1e-7" style. NaN and infinities become null.
fn engine_write_float(f: f64, out: &mut String) {
    if !f.is_finite() {
        out.push_str("null");
        return;
    }
    if f.is_sign_negative() {
        out.push('-');
    }
    let (digits, exp) = dtoa_shortest(f.abs());
    if (-5..=15).contains(&exp) {
        out.push_str(&fixed_notation(&digits, exp + 1));
        return;
    }
    out.push_str(&digits[..1]);
    if digits.len() > 1 {
        out.push('.');
        out.push_str(&digits[1..]);
    }
    out.push_str(&format!("e{exp}"));
}

/// orjson / stdlib json string output with ensure_ascii=False.
fn engine_write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{0c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

// =============================================================================
// ENCODER
// =============================================================================

/// JSON encoder that tracks if special types were found.
///
/// Python `_TYTXEncoder` (stdlib engine). Python `_OrjsonDefault` is the
/// same hook for the orjson engine and is not translated.
struct TytxEncoder {
    has_special: bool,
}

impl TytxEncoder {
    fn new() -> TytxEncoder {
        TytxEncoder { has_special: false }
    }

    fn default(&mut self, registry: &Registry, obj: &Value) -> Result<String> {
        let (encoded, result) = raw_encode(registry, obj, false)?;
        if encoded {
            self.has_special = true;
            return Ok(result);
        }
        Err(Error::TypeError(format!(
            "Type is not JSON serializable: {}",
            obj.type_name()
        )))
    }

    fn encode(&mut self, registry: &Registry, value: &Value) -> Result<String> {
        engine_dumps(value, &mut |obj| self.default(registry, obj))
    }
}

/// Encode a value to TYTX JSON string (internal).
///
/// Args:
///     value: object to encode
///     force_suffix: If true, add suffix for all types (int/bool/float)
///
/// Returns:
///     JSON string. For dict/list with typed values: adds ::JS suffix.
///     For scalar typed values: returns value with type suffix only (no ::JS).
fn to_json(registry: &Registry, value: &Value, force_suffix: bool) -> Result<String> {
    let (encoded, result) = raw_encode(registry, value, force_suffix)?;
    if encoded {
        return Ok(result);
    }

    // Same bytes as orjson: compact separators, non-ASCII left unescaped.
    let mut encoder = TytxEncoder::new();
    let result = encoder.encode(registry, value)?;
    if encoder.has_special {
        return Ok(format!("{result}::JS"));
    }
    Ok(result)
}

/// Encode a value to TYTX MessagePack bytes (internal).
fn to_msgpack(registry: &Registry, value: &Value) -> Result<Vec<u8>> {
    crate::msgpack::to_msgpack(registry, value)
}

/// Raw JSON engine: the orjson bytes.
///
/// orjson writes date, datetime and time natively as ISO strings; it raises
/// TypeError for every other non-JSON value.
fn dumps_bytes(value: &Value) -> Result<Vec<u8>> {
    let result = engine_dumps(value, &mut |obj| match obj {
        Value::Date(d) => Ok(date_isoformat(d)),
        Value::DateTime(dt) => Ok(format!(
            "{}+00:00",
            datetime_isoformat(&dt.naive_utc(), 'T', "auto")
        )),
        Value::NaiveDateTime(dt) => Ok(datetime_isoformat(dt, 'T', "auto")),
        Value::Time(t) => Ok(time_isoformat(t, "auto")),
        other => Err(Error::TypeError(format!(
            "Type is not JSON serializable: {}",
            other.type_key().qualified_name()
        ))),
    })?;
    Ok(result.into_bytes())
}

/// Serialize data to UTF-8 JSON bytes (untyped path, no TYTX suffixes).
pub fn json_dumps(data: &Value) -> Result<Vec<u8>> {
    dumps_bytes(data)
}

/// Encode a value to raw JSON string (no TYTX suffix).
fn to_raw_json(value: &Value) -> Result<String> {
    let bytes = dumps_bytes(value)?;
    Ok(String::from_utf8(bytes).expect("the JSON engine writes UTF-8"))
}

/// Encode a value to raw MessagePack bytes (no TYTX processing).
fn to_raw_msgpack(value: &Value) -> Result<Vec<u8>> {
    crate::msgpack::packb(value, None)
}

/// Encode a value to TYTX format.
///
/// Args:
///     value: object to encode
///     transport: Output format - json, xml, or msgpack (None: json without quotes)
///     raw: If true, output raw format without TYTX type suffixes
///     qs: If true, output as query string format (flat dict or list only)
///     force_suffix: Internal - force suffix for all types (int/bool/float).
///         Python names it `_force_suffix`.
///
/// Returns:
///     Encoded data (str for json/xml, bytes for msgpack)
///
/// Example:
///     to_tytx({"price": Decimal("100.50")}) -> '{"price":"100.50::N"}::JS'
///     to_tytx({"price": 100.50}, raw=true) -> '{"price":100.5}'
///     to_tytx({"alfa": 33, "date": date(2025, 12, 14)}, qs=true)
///         -> 'alfa=33::L&date=2025-12-14::D::QS'
pub fn to_tytx(
    registry: &Registry,
    value: &Value,
    transport: Option<Transport>,
    raw: bool,
    qs: bool,
    force_suffix: bool,
) -> Result<Encoded> {
    if qs {
        return Ok(Encoded::Str(format!(
            "{}::QS",
            crate::qs::to_qs(registry, value)?
        )));
    }

    if raw {
        return match transport {
            None | Some(Transport::Json) => Ok(Encoded::Str(to_raw_json(value)?)),
            Some(Transport::Msgpack) => Ok(Encoded::Bytes(to_raw_msgpack(value)?)),
            Some(Transport::Xml) => Err(Error::ValueError(
                "raw=True is not supported for XML transport".to_string(),
            )),
        };
    }

    match transport {
        None | Some(Transport::Json) => {
            let result = to_json(registry, value, force_suffix)?;
            if transport == Some(Transport::Json) {
                return Ok(Encoded::Str(format!("\"{result}\"")));
            }
            Ok(Encoded::Str(result))
        }
        Some(Transport::Xml) => {
            let result = crate::xml::to_xml(registry, value)?;
            Ok(Encoded::Str(format!(
                "<?xml version=\"1.0\" ?><tytx_root>{result}</tytx_root>"
            )))
        }
        Some(Transport::Msgpack) => Ok(Encoded::Bytes(to_msgpack(registry, value)?)),
    }
}

/// Return value with every non-JSON-native typed value as a "serialized::SUFFIX" string.
///
/// A registered type wins over the container check, as in the JSON serializer.
/// Python also walks tuples; Rust values have no tuple.
fn encode_value(registry: &Registry, value: &Value) -> Result<Value> {
    if let Some(entry) = get_type_entry(registry, value) {
        let (suffix, serializer, json_native) = entry;
        return Ok(if *json_native {
            value.clone()
        } else {
            Value::Str(format!("{}::{}", serializer(registry, value)?, suffix))
        });
    }
    if let Value::Dict(map) = value {
        return Ok(Value::Dict(
            map.iter()
                .map(|(k, v)| Ok((k.clone(), encode_value(registry, v)?)))
                .collect::<Result<_>>()?,
        ));
    }
    if let Value::List(items) = value {
        return Ok(Value::List(
            items
                .iter()
                .map(|item| encode_value(registry, item))
                .collect::<Result<_>>()?,
        ));
    }
    Ok(value.clone())
}

/// Encode an iterable of objects, one record at a time.
///
/// Each record comes out as plain JSON data: typed values become
/// "serialized::SUFFIX" strings, with no "::JS" marker, so any JSON or JSONL
/// writer can serialize it.
///
/// Python also accepts an async source and then gives an async iterator.
/// Rust translates only the sync form. An item is an error when the
/// serializer fails: Python raises it while it iterates.
pub fn to_tytx_iter<'r, I>(
    registry: &'r Registry,
    records: I,
) -> impl Iterator<Item = Result<Value>> + 'r
where
    I: IntoIterator<Item = Value>,
    I::IntoIter: 'r,
{
    records
        .into_iter()
        .map(move |record| encode_value(registry, &record))
}
