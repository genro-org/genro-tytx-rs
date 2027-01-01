// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! TYTX MessagePack Encoding/Decoding.
//!
//! Uses MessagePack extension types to carry TYTX type information directly in the protocol:
//! - Ext -1: datetime (msgpack native Timestamp, tz-aware UTC)
//! - Ext  1: Decimal  (payload: UTF-8 string, e.g. "100.50")
//! - Ext  2: date     (payload: ISO "YYYY-MM-DD")
//! - Ext  3: time     (payload: ISO "HH:MM:SS.ffffff")
//! - Ext  4: TimeDelta and registered custom types (payload: UTF-8 "SUFFIX:serialized",
//!   split at the first ":"; unknown suffixes on the receiving side
//!   degrade to the string "serialized::SUFFIX", like the json path)
//!
//! Python uses the msgpack package: `msgpack.packb`, `msgpack.unpackb`,
//! `msgpack.ExtType` and `msgpack.Timestamp`. Rust has a stand-in for each
//! of them in this module, on top of rmp and rmpv. The msgpack package is an
//! optional Python dependency (`_check_msgpack`); in Rust it is always present.

use chrono::{DateTime, TimeZone, Timelike, Utc};
use indexmap::IndexMap;

use crate::error::{Error, Result};
use crate::pystd::{
    date_fromisoformat, date_isoformat, decimal_new, decimal_str, time_fromisoformat,
    time_isoformat,
};
use crate::registry::{get_type_entry, Registry};
use crate::value::Value;

/// Python `msgpack.ExtType(code, data)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtType {
    /// Extension type code.
    pub code: i8,
    /// Extension payload.
    pub data: Vec<u8>,
}

/// Python `msgpack.Timestamp`: seconds and nanoseconds since the epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timestamp {
    /// Seconds since 1970-01-01T00:00:00Z.
    pub seconds: i64,
    /// Nanoseconds, 0..1_000_000_000.
    pub nanoseconds: u32,
}

impl Timestamp {
    /// Python `Timestamp(seconds, nanoseconds)`: the range check.
    fn new(seconds: i64, nanoseconds: u32) -> Result<Timestamp> {
        if nanoseconds >= 1_000_000_000 {
            return Err(Error::ValueError(
                "nanoseconds must be a non-negative integer less than 999999999.".to_string(),
            ));
        }
        Ok(Timestamp {
            seconds,
            nanoseconds,
        })
    }

    /// Python `Timestamp.from_datetime(dt)`:
    /// `Timestamp(seconds=int(dt.timestamp()), nanoseconds=dt.microsecond * 1000)`.
    ///
    /// `int()` truncates toward zero: before the epoch, a datetime with
    /// microseconds gets one second more, exactly as in Python.
    pub fn from_datetime(dt: &DateTime<Utc>) -> Timestamp {
        let microsecond = dt.nanosecond() / 1000;
        let whole = dt.timestamp();
        let seconds = if whole < 0 && microsecond > 0 {
            whole + 1
        } else {
            whole
        };
        Timestamp {
            seconds,
            nanoseconds: microsecond * 1000,
        }
    }

    /// Python `Timestamp.to_bytes()`: the payload of extension type -1.
    pub fn to_bytes(&self) -> Vec<u8> {
        if (self.seconds >> 34) == 0 {
            // seconds is non-negative and fits in 34 bits
            let data64 = (u64::from(self.nanoseconds) << 34) | self.seconds as u64;
            if data64 & 0xFFFF_FFFF_0000_0000 == 0 {
                // nanoseconds is zero and seconds < 2**32, so timestamp 32
                return (data64 as u32).to_be_bytes().to_vec();
            }
            // timestamp 64
            return data64.to_be_bytes().to_vec();
        }
        // timestamp 96
        let mut data = self.nanoseconds.to_be_bytes().to_vec();
        data.extend_from_slice(&self.seconds.to_be_bytes());
        data
    }

    /// Python `Timestamp.from_bytes(b)`.
    pub fn from_bytes(b: &[u8]) -> Result<Timestamp> {
        match b.len() {
            4 => Timestamp::new(
                i64::from(u32::from_be_bytes(b.try_into().expect("4 bytes"))),
                0,
            ),
            8 => {
                let data64 = u64::from_be_bytes(b.try_into().expect("8 bytes"));
                Timestamp::new(
                    (data64 & 0x0000_0003_FFFF_FFFF) as i64,
                    (data64 >> 34) as u32,
                )
            }
            12 => Timestamp::new(
                i64::from_be_bytes(b[4..].try_into().expect("8 bytes")),
                u32::from_be_bytes(b[..4].try_into().expect("4 bytes")),
            ),
            _ => Err(Error::ValueError(
                "Timestamp type can only be created from 32, 64, or 96-bit byte objects"
                    .to_string(),
            )),
        }
    }

    /// Python `Timestamp.to_datetime()`: epoch plus seconds plus
    /// `nanoseconds // 1000` microseconds, aware UTC.
    pub fn to_datetime(&self) -> Result<DateTime<Utc>> {
        Utc.timestamp_opt(self.seconds, self.nanoseconds / 1000 * 1000)
            .single()
            .ok_or_else(|| Error::ValueError("timestamp out of range for datetime".to_string()))
    }
}

/// Python: the `default` parameter of `msgpack.packb`.
type PackbDefault<'a> = Option<&'a dyn Fn(&Value) -> Result<ExtType>>;

/// Python `msgpack.packb(value, default=default)`.
///
/// None, bool, int, float, str, bytes, list and dict are native. Every other
/// value goes through `default`, which gives an extension type. Without
/// `default` the value is a TypeError.
pub(crate) fn packb(value: &Value, default: PackbDefault) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    pack_into(value, default, &mut out)?;
    Ok(out)
}

fn write_error(e: impl std::fmt::Display) -> Error {
    Error::ValueError(e.to_string())
}

fn pack_into(value: &Value, default: PackbDefault, out: &mut Vec<u8>) -> Result<()> {
    match value {
        Value::Null => rmp::encode::write_nil(out).map_err(write_error)?,
        Value::Bool(b) => rmp::encode::write_bool(out, *b).map_err(write_error)?,
        Value::Int(i) => {
            rmp::encode::write_sint(out, *i).map_err(write_error)?;
        }
        Value::Float(f) => rmp::encode::write_f64(out, *f).map_err(write_error)?,
        Value::Str(s) => rmp::encode::write_str(out, s).map_err(write_error)?,
        Value::Bytes(b) => rmp::encode::write_bin(out, b).map_err(write_error)?,
        Value::List(items) => {
            rmp::encode::write_array_len(out, items.len() as u32).map_err(write_error)?;
            for item in items {
                pack_into(item, default, out)?;
            }
        }
        Value::Dict(map) => {
            rmp::encode::write_map_len(out, map.len() as u32).map_err(write_error)?;
            for (k, v) in map {
                rmp::encode::write_str(out, k).map_err(write_error)?;
                pack_into(v, default, out)?;
            }
        }
        other => {
            let Some(default) = default else {
                return Err(Error::TypeError(format!(
                    "can not serialize '{}' object",
                    other.type_key().qualified_name()
                )));
            };
            let ext = default(other)?;
            rmp::encode::write_ext_meta(out, ext.data.len() as u32, ext.code)
                .map_err(write_error)?;
            out.extend_from_slice(&ext.data);
        }
    }
    Ok(())
}

/// Python `msgpack.unpackb(data, raw=False, ext_hook=ext_hook, timestamp=3)`.
///
/// Extension type -1 becomes an aware UTC datetime; the other extension
/// types go through `ext_hook`. Map keys must be str (strict_map_key=True).
fn unpackb(registry: &Registry, data: &[u8]) -> Result<Value> {
    let mut cursor = data;
    let parsed =
        rmpv::decode::read_value(&mut cursor).map_err(|e| Error::ValueError(e.to_string()))?;
    if !cursor.is_empty() {
        return Err(Error::ExtraData(
            "unpack(b) received extra data.".to_string(),
        ));
    }
    from_unpacked(registry, parsed)
}

/// The value that rmpv reads, as a `Value`. Python needs no conversion:
/// msgpack gives Python values.
fn from_unpacked(registry: &Registry, parsed: rmpv::Value) -> Result<Value> {
    Ok(match parsed {
        rmpv::Value::Nil => Value::Null,
        rmpv::Value::Boolean(b) => Value::Bool(b),
        rmpv::Value::Integer(n) => match n.as_i64() {
            Some(i) => Value::Int(i),
            None => {
                return Err(Error::ValueError(format!(
                    "int value {n} is out of the i64 range"
                )))
            }
        },
        rmpv::Value::F32(f) => Value::Float(f64::from(f)),
        rmpv::Value::F64(f) => Value::Float(f),
        rmpv::Value::String(s) => Value::Str(
            s.into_str()
                .ok_or_else(|| Error::ValueError("'utf-8' codec can't decode bytes".to_string()))?,
        ),
        rmpv::Value::Binary(b) => Value::Bytes(b),
        rmpv::Value::Array(items) => Value::List(
            items
                .into_iter()
                .map(|item| from_unpacked(registry, item))
                .collect::<Result<_>>()?,
        ),
        rmpv::Value::Map(pairs) => {
            let mut result = IndexMap::with_capacity(pairs.len());
            for (k, v) in pairs {
                let key = match k {
                    rmpv::Value::String(s) => s.into_str().ok_or_else(|| {
                        Error::ValueError("'utf-8' codec can't decode bytes".to_string())
                    })?,
                    other => {
                        let name = match other {
                            rmpv::Value::Nil => "NoneType",
                            rmpv::Value::Boolean(_) => "bool",
                            rmpv::Value::Integer(_) => "int",
                            rmpv::Value::F32(_) | rmpv::Value::F64(_) => "float",
                            rmpv::Value::Binary(_) => "bytes",
                            rmpv::Value::Array(_) => "list",
                            rmpv::Value::Map(_) => "dict",
                            _ => "ExtType",
                        };
                        return Err(Error::ValueError(format!(
                            "{name} is not allowed for map key when strict_map_key=True"
                        )));
                    }
                };
                result.insert(key, from_unpacked(registry, v)?);
            }
            Value::Dict(result)
        }
        rmpv::Value::Ext(-1, data) => Value::DateTime(Timestamp::from_bytes(&data)?.to_datetime()?),
        rmpv::Value::Ext(code, data) => ext_hook(registry, code, &data)?,
    })
}

fn utf8(data: &[u8]) -> Result<&str> {
    std::str::from_utf8(data).map_err(|e| Error::ValueError(e.to_string()))
}

/// Encode TYTX types as msgpack extension types.
fn default(registry: &Registry, obj: &Value) -> Result<ExtType> {
    if let Value::Decimal(d) = obj {
        return Ok(ExtType {
            code: 1,
            data: decimal_str(d).into_bytes(),
        });
    }
    if let Value::DateTime(_) | Value::NaiveDateTime(_) = obj {
        // Python checks datetime before date (datetime is a subclass of date).
        let obj = match obj {
            Value::NaiveDateTime(naive) => Utc.from_utc_datetime(naive),
            Value::DateTime(dt) => *dt,
            _ => unreachable!("matched as a datetime above"),
        };
        // Python returns msgpack.Timestamp.from_datetime(obj); msgpack packs
        // it as extension type -1 with the payload of Timestamp.to_bytes().
        return Ok(ExtType {
            code: -1,
            data: Timestamp::from_datetime(&obj).to_bytes(),
        });
    }
    if let Value::Date(d) = obj {
        return Ok(ExtType {
            code: 2,
            data: date_isoformat(d).into_bytes(),
        });
    }
    if let Value::Time(t) = obj {
        return Ok(ExtType {
            code: 3,
            data: time_isoformat(t, "auto").into_bytes(),
        });
    }
    if let Some(entry) = get_type_entry(registry, obj) {
        // same lookup as utils.raw_encode
        let (suffix, serializer, _) = entry;
        return Ok(ExtType {
            code: 4,
            data: format!("{}:{}", suffix, serializer(registry, obj)?).into_bytes(),
        });
    }
    Err(Error::TypeError(format!(
        "Unknown type: <class '{}'>",
        obj.type_name()
    )))
}

/// Decode msgpack extension types back to TYTX types.
///
/// Python returns `msgpack.ExtType(code, data)` for an unknown code. `Value`
/// has no such variant, so Rust raises ValueError.
fn ext_hook(registry: &Registry, code: i8, data: &[u8]) -> Result<Value> {
    if code == 1 {
        return Ok(Value::Decimal(decimal_new(utf8(data)?)?));
    }
    if code == 2 {
        return Ok(Value::Date(date_fromisoformat(utf8(data)?)?));
    }
    if code == 3 {
        return Ok(Value::Time(time_fromisoformat(utf8(data)?)?));
    }
    if code == 4 {
        let text = utf8(data)?;
        let (suffix, payload) = text.split_once(':').unwrap_or((text, ""));
        if let Some(entry) = registry.suffix_to_type.get(suffix) {
            let (_, deserializer) = entry;
            return deserializer(registry, payload);
        }
        // Unknown suffix on the receiving side: degrade to the same
        // pass-through string raw_decode gives on the json path.
        return Ok(Value::Str(format!("{payload}::{suffix}")));
    }
    Err(Error::ValueError(format!(
        "msgpack extension type {code} has no TYTX value"
    )))
}

/// Encode a value to TYTX MessagePack bytes.
///
/// Returns:
///     MessagePack bytes with TYTX types as extension types
pub fn to_msgpack(registry: &Registry, value: &Value) -> Result<Vec<u8>> {
    packb(value, Some(&|obj: &Value| default(registry, obj)))
}

/// Decode TYTX MessagePack bytes to values.
///
/// Returns:
///     Value with TYTX extension types hydrated
pub fn from_msgpack(registry: &Registry, data: &[u8]) -> Result<Value> {
    unpackb(registry, data)
}
