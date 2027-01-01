// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Helpers shared by the integration tests.
#![allow(dead_code)]

use std::str::FromStr;

use chrono::{NaiveDate, NaiveTime, TimeZone, Utc};
use genro_tytx::pystd::{b64decode_validate, datetime_fromisoformat, decimal_new};
use genro_tytx::timedelta::parse_timedelta;
use genro_tytx::{Error, Value};
use indexmap::IndexMap;
use rust_decimal::Decimal;

/// Python `{k: v, ...}`.
pub fn dict(items: &[(&str, Value)]) -> Value {
    Value::Dict(
        items
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect::<IndexMap<_, _>>(),
    )
}

/// Python `[...]`.
pub fn list(items: &[Value]) -> Value {
    Value::List(items.to_vec())
}

/// Python `Decimal(s)`.
pub fn dec(s: &str) -> Value {
    Value::Decimal(Decimal::from_str_exact(s).unwrap())
}

/// Python `date(y, m, d)`.
pub fn date(y: i32, m: u32, d: u32) -> Value {
    Value::Date(NaiveDate::from_ymd_opt(y, m, d).unwrap())
}

/// Python naive `datetime(...)`.
pub fn naive(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> Value {
    Value::NaiveDateTime(
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_micro_opt(h, mi, s, us)
            .unwrap(),
    )
}

/// Python aware `datetime(..., tzinfo=timezone.utc)`.
pub fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> Value {
    let Value::NaiveDateTime(n) = naive(y, mo, d, h, mi, s, us) else {
        unreachable!()
    };
    Value::DateTime(Utc.from_utc_datetime(&n))
}

/// Python `time(h, m, s, us)`.
pub fn time(h: u32, m: u32, s: u32, us: u32) -> Value {
    Value::Time(NaiveTime::from_hms_micro_opt(h, m, s, us).unwrap())
}

/// Python `str`.
pub fn s(text: &str) -> Value {
    Value::Str(text.to_string())
}

/// A value from the expected.json convention: {"_type": name, "value": text}.
pub fn build(spec: &serde_json::Value) -> Value {
    match spec {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => match n.as_i64() {
            Some(i) => Value::Int(i),
            None => Value::Float(n.as_f64().unwrap()),
        },
        serde_json::Value::String(text) => Value::Str(text.clone()),
        serde_json::Value::Array(items) => Value::List(items.iter().map(build).collect()),
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(kind)) = map.get("_type") {
                let text = map["value"].as_str().unwrap();
                return match kind.as_str() {
                    "Decimal" => Value::Decimal(decimal_new(text).unwrap()),
                    "date" => Value::Date(NaiveDate::from_str(text).unwrap()),
                    "datetime" | "datetime_naive" => datetime_fromisoformat(text).unwrap(),
                    "time" => Value::Time(NaiveTime::from_str(text).unwrap()),
                    "timedelta" => Value::TimeDelta(parse_timedelta(text).unwrap()),
                    "bytes" => Value::Bytes(b64decode_validate(text).unwrap()),
                    other => panic!("unknown _type {other}"),
                };
            }
            Value::Dict(
                map.iter()
                    .map(|(k, v)| (k.clone(), build(v)))
                    .collect::<IndexMap<_, _>>(),
            )
        }
    }
}

/// The Python exception class name of an error.
pub fn error_name(e: &Error) -> &'static str {
    match e {
        Error::ValueError(_) => "ValueError",
        Error::TypeError(_) => "TypeError",
        Error::AttributeError(_) => "AttributeError",
        Error::InvalidOperation(_) => "InvalidOperation",
        Error::BinasciiError(_) => "Error",
        Error::JSONDecodeError(_) => "JSONDecodeError",
        Error::ParseError(_) => "ParseError",
        Error::ExtraData(_) => "ExtraData",
    }
}

/// Decimal from text, for tests that need the raw rust_decimal value.
pub fn decimal(text: &str) -> Decimal {
    Decimal::from_str(text).unwrap()
}
