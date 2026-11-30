// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! TYTX Query String Encoding/Decoding.
//!
//! QS format is a flat key=value structure separated by &:
//!     alfa=33::L&date=2025-12-14::D::QS -> {"alfa": 33, "date": date(2025, 12, 14)}
//!     alfa&beta&gamma::QS -> ["alfa", "beta", "gamma"]
//!
//! Rules:
//! - All items with = -> dict
//! - All items without = -> list
//! - Mixed -> error (use ::JS embedded for complex structures)

use indexmap::IndexMap;

use crate::decode::from_tytx;
use crate::encode::Encoded;
use crate::error::{Error, Result};
use crate::registry::Registry;
use crate::utils::raw_encode;
use crate::value::Value;

/// Encode a dict or list to TYTX QS string.
///
/// Args:
///     value: dict with scalar values or list of strings
///
/// Returns:
///     QS string with typed values marked
///
/// Example:
///     to_qs({"alfa": 33, "date": date(2025, 12, 14)}) -> 'alfa=33::L&date=2025-12-14::D'
///     to_qs(["alfa", "beta", "gamma"]) -> 'alfa&beta&gamma'
pub fn to_qs(registry: &Registry, value: &Value) -> Result<String> {
    if let Value::List(items) = value {
        let parts: Vec<String> = items.iter().map(|item| item.to_string()).collect();
        return Ok(parts.join("&"));
    }

    if let Value::Dict(map) = value {
        let mut parts = Vec::with_capacity(map.len());
        for (k, v) in map {
            let (encoded, result) = raw_encode(registry, v, true)?;
            if encoded {
                parts.push(format!("{k}={result}"));
            } else {
                parts.push(format!("{k}={v}"));
            }
        }
        return Ok(parts.join("&"));
    }

    Err(Error::TypeError(format!(
        "to_qs expects dict or list, got {}",
        value.type_name()
    )))
}

/// Decode a TYTX QS string to dict or list.
///
/// Args:
///     data: QS string (without ::QS suffix)
///
/// Returns:
///     dict if all items have =, list if none have =
///
/// Errors:
///     ValueError: if mixed (some with =, some without)
///
/// Example:
///     from_qs('alfa=33::L&date=2025-12-14::D') -> {"alfa": 33, "date": date(2025, 12, 14)}
///     from_qs('alfa&beta&gamma') -> ["alfa", "beta", "gamma"]
pub fn from_qs(registry: &Registry, data: &str) -> Result<Value> {
    if data.is_empty() {
        return Ok(Value::List(Vec::new()));
    }

    let parts: Vec<&str> = data.split('&').collect();
    let has_eq: Vec<bool> = parts.iter().map(|p| p.contains('=')).collect();

    let all_with_eq = has_eq.iter().all(|x| *x);
    let none_with_eq = !has_eq.iter().any(|x| *x);

    if !all_with_eq && !none_with_eq {
        return Err(Error::ValueError(
            "QS format error: mixed items with and without '='".to_string(),
        ));
    }

    if none_with_eq {
        // List mode: decode each item
        let items: Result<Vec<Value>> = parts
            .iter()
            .map(|p| from_tytx(registry, Some(&Encoded::from(*p)), None))
            .collect();
        return Ok(Value::List(items?));
    }

    // Dict mode: split key=value and decode values
    let mut result = IndexMap::with_capacity(parts.len());
    for part in parts {
        let (key, value) = part.split_once('=').expect("dict mode: every part has '='");
        result.insert(
            key.to_string(),
            from_tytx(registry, Some(&Encoded::from(value)), None)?,
        );
    }
    Ok(Value::Dict(result))
}
