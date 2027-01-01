// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Rust stand-in for the dynamic Python values that TYTX handles.
//!
//! Python functions take `Any`. Rust needs one type for these values:
//! `Value`. `TypeKey` stands for the Python type object of a value, used as
//! the key of the registry. `Display` gives Python `str(value)`, `repr`
//! gives Python `repr(value)`, and `PartialEq` gives Python `==`.

use std::any::{Any, TypeId};
use std::fmt;
use std::sync::Arc;

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Utc};
use indexmap::IndexMap;
use rust_decimal::Decimal;

use crate::pystd::{
    bytes_repr, date_isoformat, datetime_isoformat, decimal_str, float_repr, str_repr,
    time_isoformat,
};
use crate::timedelta::TimeDelta;

/// Rust stand-in for a Python type object, as a key of the registry.
///
/// The built-in variants are the Python types the reference names.
/// `Custom` is a Rust type registered through `register_type`: its
/// `TypeId` and its short name (Python `__name__`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeKey {
    /// Python `type(None)`.
    NoneType,
    /// Python `bool`.
    Bool,
    /// Python `int`.
    Int,
    /// Python `float`.
    Float,
    /// Python `str`.
    Str,
    /// Python `decimal.Decimal`.
    Decimal,
    /// Python `datetime.date`.
    Date,
    /// Python `datetime.datetime`, naive or aware.
    DateTime,
    /// Python `datetime.time`.
    Time,
    /// Python `genro_tytx.TimeDelta`.
    TimeDelta,
    /// Python `bytes`.
    Bytes,
    /// Python `list`.
    List,
    /// Python `dict`.
    Dict,
    /// A Rust type registered through `register_type`.
    Custom(TypeId, &'static str),
}

impl TypeKey {
    /// The key of the Rust type `T`, for `register_type` and `register_subtype`.
    pub fn of<T: Any>() -> TypeKey {
        let full = std::any::type_name::<T>();
        let base = full.split('<').next().unwrap_or(full);
        let name = base.rsplit("::").next().unwrap_or(base);
        TypeKey::Custom(TypeId::of::<T>(), name)
    }

    /// Python `cls.__name__`.
    pub fn name(&self) -> &'static str {
        match self {
            TypeKey::NoneType => "NoneType",
            TypeKey::Bool => "bool",
            TypeKey::Int => "int",
            TypeKey::Float => "float",
            TypeKey::Str => "str",
            TypeKey::Decimal => "Decimal",
            TypeKey::Date => "date",
            TypeKey::DateTime => "datetime",
            TypeKey::Time => "time",
            TypeKey::TimeDelta => "TimeDelta",
            TypeKey::Bytes => "bytes",
            TypeKey::List => "list",
            TypeKey::Dict => "dict",
            TypeKey::Custom(_, name) => name,
        }
    }

    /// Python `cls.__module__ + "." + cls.__qualname__`, without the
    /// "builtins." prefix. orjson and msgpack use it in their messages.
    pub fn qualified_name(&self) -> String {
        match self {
            TypeKey::Decimal => "decimal.Decimal".to_string(),
            TypeKey::Date => "datetime.date".to_string(),
            TypeKey::DateTime => "datetime.datetime".to_string(),
            TypeKey::Time => "datetime.time".to_string(),
            other => other.name().to_string(),
        }
    }
}

/// Rust stand-in for the dynamic Python values that TYTX handles.
///
/// Known difference: `Int` is an i64, while Python int has no size limit.
#[derive(Clone)]
pub enum Value {
    /// Python `None`.
    Null,
    /// Python `bool`.
    Bool(bool),
    /// Python `int`, limited to i64.
    Int(i64),
    /// Python `float`.
    Float(f64),
    /// Python `str`.
    Str(String),
    /// Python `decimal.Decimal`. The scale is kept: "100.50" stays "100.50".
    Decimal(Decimal),
    /// Python `datetime.date`.
    Date(NaiveDate),
    /// Python aware `datetime.datetime`, held in UTC.
    DateTime(DateTime<Utc>),
    /// Python naive `datetime.datetime`. TYTX treats it as UTC.
    NaiveDateTime(NaiveDateTime),
    /// Python `datetime.time` (naive).
    Time(NaiveTime),
    /// Python `genro_tytx.TimeDelta`.
    TimeDelta(TimeDelta),
    /// Python `bytes`.
    Bytes(Vec<u8>),
    /// Python `list`.
    List(Vec<Value>),
    /// Python `dict` with `str` keys, in insertion order.
    Dict(IndexMap<String, Value>),
    /// An instance of a Rust type registered through `register_type`.
    Custom(TypeKey, Arc<dyn Any + Send + Sync>),
}

impl Value {
    /// An instance of the registered Rust type `T`.
    pub fn custom<T: Any + Send + Sync>(object: T) -> Value {
        Value::Custom(TypeKey::of::<T>(), Arc::new(object))
    }

    /// Python `type(value)`.
    pub fn type_key(&self) -> TypeKey {
        match self {
            Value::Null => TypeKey::NoneType,
            Value::Bool(_) => TypeKey::Bool,
            Value::Int(_) => TypeKey::Int,
            Value::Float(_) => TypeKey::Float,
            Value::Str(_) => TypeKey::Str,
            Value::Decimal(_) => TypeKey::Decimal,
            Value::Date(_) => TypeKey::Date,
            Value::DateTime(_) | Value::NaiveDateTime(_) => TypeKey::DateTime,
            Value::Time(_) => TypeKey::Time,
            Value::TimeDelta(_) => TypeKey::TimeDelta,
            Value::Bytes(_) => TypeKey::Bytes,
            Value::List(_) => TypeKey::List,
            Value::Dict(_) => TypeKey::Dict,
            Value::Custom(key, _) => *key,
        }
    }

    /// Python `type(value).__name__`.
    pub fn type_name(&self) -> &'static str {
        self.type_key().name()
    }

    /// Python `repr(value)`.
    pub fn repr(&self) -> String {
        match self {
            Value::Str(s) => str_repr(s),
            Value::Decimal(d) => format!("Decimal('{}')", decimal_str(d)),
            Value::Date(d) => format!("datetime.date({}, {}, {})", d.year(), d.month(), d.day()),
            Value::DateTime(dt) => format!(
                "datetime.datetime({}, tzinfo=datetime.timezone.utc)",
                datetime_repr_args(&dt.naive_utc())
            ),
            Value::NaiveDateTime(dt) => format!("datetime.datetime({})", datetime_repr_args(dt)),
            Value::Time(t) => format!("datetime.time({})", time_repr_args(t)),
            Value::TimeDelta(td) => format!(
                "TimeDelta(months={}, days={}, microseconds={})",
                td.months, td.days, td.microseconds
            ),
            Value::List(items) => {
                let parts: Vec<String> = items.iter().map(Value::repr).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Dict(map) => {
                let parts: Vec<String> = map
                    .iter()
                    .map(|(k, v)| format!("{}: {}", str_repr(k), v.repr()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
            other => other.to_string(),
        }
    }
}

/// The arguments of Python `repr(time)`: hour and minute always, second
/// when second or microsecond is set, microsecond when set.
fn time_repr_args(t: &NaiveTime) -> String {
    let microsecond = t.nanosecond() / 1000;
    let mut args = format!("{}, {}", t.hour(), t.minute());
    if t.second() != 0 || microsecond != 0 {
        args.push_str(&format!(", {}", t.second()));
    }
    if microsecond != 0 {
        args.push_str(&format!(", {microsecond}"));
    }
    args
}

/// The date and time arguments of Python `repr(datetime)`.
fn datetime_repr_args(dt: &NaiveDateTime) -> String {
    format!(
        "{}, {}, {}, {}",
        dt.year(),
        dt.month(),
        dt.day(),
        time_repr_args(&dt.time())
    )
}

impl fmt::Display for Value {
    /// Python `str(value)`.
    ///
    /// A custom value writes "<Name object>": Python writes the default
    /// object repr with the module and the memory address.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => f.write_str("None"),
            Value::Bool(true) => f.write_str("True"),
            Value::Bool(false) => f.write_str("False"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => f.write_str(&float_repr(*x)),
            Value::Str(s) => f.write_str(s),
            Value::Decimal(d) => f.write_str(&decimal_str(d)),
            Value::Date(d) => f.write_str(&date_isoformat(d)),
            Value::DateTime(dt) => write!(
                f,
                "{}+00:00",
                datetime_isoformat(&dt.naive_utc(), ' ', "auto")
            ),
            Value::NaiveDateTime(dt) => f.write_str(&datetime_isoformat(dt, ' ', "auto")),
            Value::Time(t) => f.write_str(&time_isoformat(t, "auto")),
            Value::TimeDelta(td) => write!(f, "{td}"),
            Value::Bytes(b) => f.write_str(&bytes_repr(b)),
            Value::List(_) | Value::Dict(_) => f.write_str(&self.repr()),
            Value::Custom(key, _) => write!(f, "<{} object>", key.name()),
        }
    }
}

impl fmt::Debug for Value {
    /// Python `repr(value)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.repr())
    }
}

impl PartialEq for Value {
    /// Python `==`.
    ///
    /// bool, int, float and Decimal compare by numeric value, as in Python.
    /// A naive and an aware datetime are never equal. Custom values compare
    /// by identity (Python `is`): Rust cannot call the `__eq__` of an
    /// `Arc<dyn Any>`.
    fn eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Bytes(a), Value::Bytes(b)) => a == b,
            (Value::Date(a), Value::Date(b)) => a == b,
            (Value::DateTime(a), Value::DateTime(b)) => a == b,
            (Value::NaiveDateTime(a), Value::NaiveDateTime(b)) => a == b,
            (Value::Time(a), Value::Time(b)) => a == b,
            (Value::TimeDelta(a), Value::TimeDelta(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Dict(a), Value::Dict(b)) => a == b,
            (Value::Custom(ka, a), Value::Custom(kb, b)) => ka == kb && Arc::ptr_eq(a, b),
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Decimal(a), Value::Decimal(b)) => a == b,
            (Value::Bool(_) | Value::Int(_), Value::Bool(_) | Value::Int(_)) => {
                as_int(self) == as_int(other)
            }
            (Value::Bool(_) | Value::Int(_), Value::Float(f))
            | (Value::Float(f), Value::Bool(_) | Value::Int(_)) => {
                let i = as_int(self).or(as_int(other)).expect("one side is an int");
                f.fract() == 0.0 && (*f as i128) == i128::from(i) && f.is_finite()
            }
            (Value::Bool(_) | Value::Int(_), Value::Decimal(d))
            | (Value::Decimal(d), Value::Bool(_) | Value::Int(_)) => {
                let i = as_int(self).or(as_int(other)).expect("one side is an int");
                *d == Decimal::from(i)
            }
            (Value::Float(f), Value::Decimal(d)) | (Value::Decimal(d), Value::Float(f)) => {
                Decimal::from_f64_retain(*f).is_some_and(|exact| exact == *d)
            }
            _ => false,
        }
    }
}

/// Python bool is a subclass of int: True == 1.
fn as_int(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Int(i) => Some(*i),
        _ => None,
    }
}

// Conversions from Rust values. Python needs none: its literals are values.

impl From<bool> for Value {
    fn from(v: bool) -> Value {
        Value::Bool(v)
    }
}

impl From<i64> for Value {
    fn from(v: i64) -> Value {
        Value::Int(v)
    }
}

impl From<i32> for Value {
    fn from(v: i32) -> Value {
        Value::Int(i64::from(v))
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Value {
        Value::Float(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Value {
        Value::Str(v.to_string())
    }
}

impl From<String> for Value {
    fn from(v: String) -> Value {
        Value::Str(v)
    }
}

impl From<Decimal> for Value {
    fn from(v: Decimal) -> Value {
        Value::Decimal(v)
    }
}

impl From<NaiveDate> for Value {
    fn from(v: NaiveDate) -> Value {
        Value::Date(v)
    }
}

impl From<DateTime<Utc>> for Value {
    fn from(v: DateTime<Utc>) -> Value {
        Value::DateTime(v)
    }
}

impl From<NaiveDateTime> for Value {
    fn from(v: NaiveDateTime) -> Value {
        Value::NaiveDateTime(v)
    }
}

impl From<NaiveTime> for Value {
    fn from(v: NaiveTime) -> Value {
        Value::Time(v)
    }
}

impl From<TimeDelta> for Value {
    fn from(v: TimeDelta) -> Value {
        Value::TimeDelta(v)
    }
}

impl From<Vec<Value>> for Value {
    fn from(v: Vec<Value>) -> Value {
        Value::List(v)
    }
}

impl From<IndexMap<String, Value>> for Value {
    fn from(v: IndexMap<String, Value>) -> Value {
        Value::Dict(v)
    }
}
