// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! TYTX Utilities.
//!
//! Provides:
//! - walk: recursive data structure transformation
//! - tytx_equivalent: semantic equivalence for roundtrip testing

use chrono::{NaiveDateTime, Timelike};

use crate::error::Result;
use crate::registry::{get_type_entry, Registry};
use crate::value::Value;

/// Encode a scalar value to TYTX string with suffix.
///
/// Args:
///     value: scalar value (Decimal, date, datetime, time)
///     force_suffix: If true, force suffix for all types (including int/bool/float)
///
/// Returns:
///     (true, "serialized::SUFFIX") if type is registered and needs suffix
///     (false, str(value)) if type not registered or json_native without force
///
/// Errors: the error of the serializer, as the Python exception goes up.
pub fn raw_encode(
    registry: &Registry,
    value: &Value,
    force_suffix: bool,
) -> Result<(bool, String)> {
    let Some(entry) = get_type_entry(registry, value) else {
        return Ok((false, value.to_string()));
    };
    let (suffix, serializer, json_native) = entry;
    if *json_native && !force_suffix {
        return Ok((false, value.to_string()));
    }
    Ok((
        true,
        format!("{}::{}", serializer(registry, value)?, suffix),
    ))
}

/// Decode a string with TYTX suffix.
///
/// Args:
///     s: String possibly ending with ::XX where XX is a registered suffix
///
/// Returns:
///     (true, decoded_value) if suffix found and decoded
///     (false, original_value) if no valid suffix
pub fn raw_decode(registry: &Registry, s: &str) -> Result<(bool, Value)> {
    let Some((value, suffix)) = s.rsplit_once("::") else {
        return Ok((false, Value::Str(s.to_string())));
    };
    let Some(entry) = registry.suffix_to_type.get(suffix) else {
        return Ok((false, Value::Str(s.to_string())));
    };
    let (_, decoder) = entry;
    Ok((true, decoder(registry, value)?))
}

/// Walk a data structure and apply callback to values matching filtercb.
///
/// Args:
///     data: Data structure to walk
///     callback: Function to apply to matching values
///     filtercb: Filter function. Applies callback when filtercb(value) is true.
pub fn walk(
    data: &Value,
    callback: &dyn Fn(&Value) -> Result<Value>,
    filtercb: &dyn Fn(&Value) -> bool,
) -> Result<Value> {
    if let Value::Dict(map) = data {
        let mut result = indexmap::IndexMap::with_capacity(map.len());
        for (k, v) in map {
            result.insert(k.clone(), walk(v, callback, filtercb)?);
        }
        return Ok(Value::Dict(result));
    }
    if let Value::List(items) = data {
        let result: Result<Vec<Value>> = items
            .iter()
            .map(|item| walk(item, callback, filtercb))
            .collect();
        return Ok(Value::List(result?));
    }
    if filtercb(data) {
        return callback(data);
    }
    Ok(data.clone())
}

/// Truncate microseconds to milliseconds (TYTX precision).
fn truncate_to_millis(dt: NaiveDateTime) -> NaiveDateTime {
    let millis = dt.nanosecond() / 1000 / 1000 * 1000;
    dt.with_nanosecond(millis * 1000)
        .expect("a truncated sub-second value is valid")
}

/// Check if two datetimes represent the same instant in time.
///
/// TYTX serializes all datetimes as UTC (DHZ) with millisecond precision.
/// On deserialization, naive datetimes become aware (UTC). This function
/// handles the semantic equivalence for roundtrip comparison where:
/// - a = original datetime (naive, treated as UTC)
/// - b = decoded datetime (always aware UTC)
///
/// Both arguments must be `Value::DateTime` or `Value::NaiveDateTime`.
///
/// Returns:
///     true if both represent the same instant in time (within ms precision)
pub fn datetime_equivalent(a: &Value, b: &Value) -> bool {
    // Treat naive as UTC: an aware Value::DateTime is already UTC.
    let as_utc = |v: &Value| match v {
        Value::DateTime(dt) => dt.naive_utc(),
        Value::NaiveDateTime(dt) => *dt,
        other => panic!("datetime_equivalent received a {} value", other.type_name()),
    };
    // Truncate to milliseconds (TYTX precision)
    let a = truncate_to_millis(as_utc(a));
    let b = truncate_to_millis(as_utc(b));
    a == b
}

/// Check if two values are semantically equivalent after TYTX roundtrip.
///
/// Handles special cases:
/// - datetime: naive vs aware UTC equivalence
/// - dict/list: recursive comparison
/// - other types: standard equality
///
/// Args:
///     a: Original value (before roundtrip)
///     b: Decoded value (after roundtrip)
///
/// Returns:
///     true if values are semantically equivalent
pub fn tytx_equivalent(a: &Value, b: &Value) -> bool {
    // Fast path: identical values
    if a == b {
        return true;
    }

    // datetime special case: naive vs aware UTC equivalence
    let is_datetime = |v: &Value| matches!(v, Value::DateTime(_) | Value::NaiveDateTime(_));
    if is_datetime(a) && is_datetime(b) {
        return datetime_equivalent(a, b);
    }

    // dict: recursive comparison (needed to find nested datetimes)
    if let (Value::Dict(a), Value::Dict(b)) = (a, b) {
        return a.len() == b.len()
            && a.keys().all(|k| b.contains_key(k))
            && a.iter().all(|(k, v)| tytx_equivalent(v, &b[k]));
    }

    // list: recursive comparison (needed to find nested datetimes)
    if let (Value::List(a), Value::List(b)) = (a, b) {
        return a.len() == b.len() && a.iter().zip(b).all(|(ai, bi)| tytx_equivalent(ai, bi));
    }

    false
}
