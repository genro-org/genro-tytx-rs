// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Type Registry for TYTX Base.
//!
//! Maps Python types to/from TYTX suffixes.
//! Only scalar types are supported in base version.
//!
//! Python keeps TYPE_REGISTRY, SUFFIX_TO_TYPE, CUSTOM_TYPES and SUBTYPE_DICTS
//! at module level. Rust keeps them as fields of `Registry`: there is no
//! global state. `Registry::default()` holds the built-in entries.

use std::any::Any;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};

use crate::error::{Error, Result};
use crate::pystd::{
    b64decode_validate, b64encode, date_fromisoformat, date_isoformat, datetime_fromisoformat,
    datetime_isoformat, decimal_new, decimal_str, float_new, float_repr, int_new, str_repr,
    time_fromisoformat, time_isoformat,
};
use crate::timedelta::parse_timedelta;
use crate::value::{TypeKey, Value};

/// A type code is one or more uppercase ASCII letters ("N", "QS", "DHZ"). No
/// length limit. The grammar rules out ":" so a code can never be confused with
/// the "::" suffix separator or with the ":" that splits the msgpack ext-4
/// payload. `register_type` checks it as a full match.
pub const SUFFIX_PATTERN: &str = "[A-Z]+";

/// Python `Callable[[Any], str]`: the serializer of a registry entry.
///
/// The Python serializer reads the module-level registry when it needs it
/// (genro-bag `_to_tytx_payload` encodes its rows with it), and it can raise.
/// The Rust serializer gets the registry as its first argument and returns a
/// Result, as the deserializer does.
pub type Serializer = Arc<dyn Fn(&Registry, &Value) -> Result<String> + Send + Sync>;

/// Python `Callable[[str], Any]`: the deserializer of a registry entry.
///
/// The Python deserializer reads the module-level registry when it needs it
/// (`_deserialize_qs`). The Rust deserializer gets the registry as its first
/// argument.
pub type Deserializer = Arc<dyn Fn(&Registry, &str) -> Result<Value> + Send + Sync>;

// =============================================================================
// SERIALIZERS (Python type -> string)
// =============================================================================
//
// Each serializer receives the value of its own registry entry. Another
// value is a TypeError: Python raises when the method of the value is missing.

fn wrong_value(name: &str, v: &Value) -> Error {
    Error::TypeError(format!("{name} received a {} value", v.type_name()))
}

fn serialize_decimal(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        Value::Decimal(d) => Ok(decimal_str(d)),
        other => Err(wrong_value("serialize_decimal", other)),
    }
}

fn serialize_date(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        Value::Date(d) => Ok(date_isoformat(d)),
        other => Err(wrong_value("serialize_date", other)),
    }
}

/// Serialize datetime with millisecond precision (3 decimal places).
///
/// Microseconds are truncated to milliseconds for cross-language compatibility
/// (JavaScript Date has millisecond precision).
fn serialize_datetime(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        // Naive datetime -> DHZ format (UTC assumption)
        Value::NaiveDateTime(dt) => Ok(datetime_isoformat(dt, 'T', "milliseconds") + "Z"),
        // Aware datetime -> convert to UTC and use milliseconds
        Value::DateTime(utc_dt) => Ok(format!(
            "{}+00:00",
            datetime_isoformat(&utc_dt.naive_utc(), 'T', "milliseconds")
        )
        .replace("+00:00", "Z")),
        other => Err(wrong_value("serialize_datetime", other)),
    }
}

/// Serialize time with millisecond precision (3 decimal places).
///
/// Microseconds are truncated to milliseconds for cross-language compatibility
/// (JavaScript Date has millisecond precision).
fn serialize_time(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        Value::Time(t) => Ok(time_isoformat(t, "milliseconds")),
        other => Err(wrong_value("serialize_time", other)),
    }
}

fn serialize_bool(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        Value::Bool(b) => Ok(if *b { "true" } else { "false" }.to_string()),
        other => Err(wrong_value("serialize_bool", other)),
    }
}

fn serialize_int(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        Value::Int(i) => Ok(i.to_string()),
        other => Err(wrong_value("serialize_int", other)),
    }
}

fn serialize_float(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        Value::Float(f) => Ok(float_repr(*f)),
        other => Err(wrong_value("serialize_float", other)),
    }
}

fn serialize_none(_registry: &Registry, _v: &Value) -> Result<String> {
    Ok(String::new())
}

/// Standard base64 (RFC 4648, padded). Text transports only: msgpack
/// carries bytes as its native bin type and never reaches this hook.
fn serialize_raw(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        Value::Bytes(b) => Ok(b64encode(b)),
        other => Err(wrong_value("serialize_raw", other)),
    }
}

fn serialize_timedelta(_registry: &Registry, v: &Value) -> Result<String> {
    match v {
        Value::TimeDelta(td) => Ok(td.to_string()),
        other => Err(wrong_value("serialize_timedelta", other)),
    }
}

// =============================================================================
// DESERIALIZERS (string -> Python type)
// =============================================================================

fn deserialize_decimal(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::Decimal(decimal_new(s)?))
}

fn deserialize_date(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::Date(date_fromisoformat(s)?))
}

fn deserialize_datetime(_registry: &Registry, s: &str) -> Result<Value> {
    // Handle Z suffix
    if let Some(head) = s.strip_suffix('Z') {
        return datetime_fromisoformat(&format!("{head}+00:00"));
    }
    datetime_fromisoformat(s)
}

fn deserialize_time(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::Time(time_fromisoformat(s)?))
}

fn deserialize_bool(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::Bool(s.to_lowercase() == "true"))
}

fn deserialize_int(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::Int(int_new(s)?))
}

fn deserialize_float(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::Float(float_new(s)?))
}

fn deserialize_str(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::Str(s.to_string()))
}

fn deserialize_none(_registry: &Registry, _s: &str) -> Result<Value> {
    Ok(Value::Null)
}

fn deserialize_raw(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::Bytes(b64decode_validate(s)?))
}

fn deserialize_timedelta(_registry: &Registry, s: &str) -> Result<Value> {
    Ok(Value::TimeDelta(parse_timedelta(s)?))
}

fn deserialize_qs(registry: &Registry, s: &str) -> Result<Value> {
    crate::qs::from_qs(registry, s)
}

// =============================================================================
// REGISTRY
// =============================================================================

/// The four Python module-level registry dictionaries, as one value.
#[derive(Clone)]
pub struct Registry {
    /// Python `TYPE_REGISTRY`: type -> (suffix, serializer, json_native).
    /// json_native=true means JSON handles it natively (no suffix needed in JSON).
    pub type_registry: IndexMap<TypeKey, (String, Serializer, bool)>,
    /// Python `SUFFIX_TO_TYPE`: suffix -> (type, deserializer), includes all
    /// for decoding. Accepts both DH (deprecated) and DHZ (canonical) for datetime.
    pub suffix_to_type: IndexMap<String, (TypeKey, Deserializer)>,
    /// Python `CUSTOM_TYPES`: classes added through register_type.
    pub custom_types: IndexSet<TypeKey>,
    /// Python `SUBTYPE_DICTS`: suffix -> subtype dictionary. TYTX stores it
    /// and never reads it: the type that owns the suffix decides its content
    /// (for "X": symbolic name -> class).
    pub subtype_dicts: IndexMap<String, IndexMap<String, TypeKey>>,
}

impl Default for Registry {
    /// The built-in entries, in the order of the Python module.
    fn default() -> Registry {
        let mut type_registry: IndexMap<TypeKey, (String, Serializer, bool)> = IndexMap::new();
        let mut add_type = |cls: TypeKey, suffix: &str, serializer: Serializer, json_native| {
            type_registry.insert(cls, (suffix.to_string(), serializer, json_native));
        };
        add_type(TypeKey::Decimal, "N", Arc::new(serialize_decimal), false);
        add_type(TypeKey::Date, "D", Arc::new(serialize_date), false);
        add_type(
            TypeKey::DateTime,
            "DHZ",
            Arc::new(serialize_datetime),
            false,
        );
        add_type(TypeKey::Time, "H", Arc::new(serialize_time), false);
        add_type(TypeKey::Bool, "B", Arc::new(serialize_bool), true);
        add_type(TypeKey::Int, "L", Arc::new(serialize_int), true);
        add_type(TypeKey::Float, "R", Arc::new(serialize_float), true);
        add_type(TypeKey::NoneType, "NN", Arc::new(serialize_none), true);
        add_type(TypeKey::Bytes, "RAW", Arc::new(serialize_raw), false);
        add_type(
            TypeKey::TimeDelta,
            "TD",
            Arc::new(serialize_timedelta),
            false,
        );

        let mut suffix_to_type: IndexMap<String, (TypeKey, Deserializer)> = IndexMap::new();
        let mut add_suffix = |suffix: &str, cls: TypeKey, deserializer: Deserializer| {
            suffix_to_type.insert(suffix.to_string(), (cls, deserializer));
        };
        add_suffix("N", TypeKey::Decimal, Arc::new(deserialize_decimal));
        add_suffix("D", TypeKey::Date, Arc::new(deserialize_date));
        add_suffix("DH", TypeKey::DateTime, Arc::new(deserialize_datetime)); // deprecated, still accepted
        add_suffix("DHZ", TypeKey::DateTime, Arc::new(deserialize_datetime)); // canonical
        add_suffix("H", TypeKey::Time, Arc::new(deserialize_time));
        add_suffix("L", TypeKey::Int, Arc::new(deserialize_int));
        add_suffix("R", TypeKey::Float, Arc::new(deserialize_float));
        add_suffix("T", TypeKey::Str, Arc::new(deserialize_str));
        add_suffix("B", TypeKey::Bool, Arc::new(deserialize_bool));
        add_suffix("NN", TypeKey::NoneType, Arc::new(deserialize_none));
        add_suffix("QS", TypeKey::Dict, Arc::new(deserialize_qs));
        add_suffix("RAW", TypeKey::Bytes, Arc::new(deserialize_raw));
        add_suffix("TD", TypeKey::TimeDelta, Arc::new(deserialize_timedelta));

        Registry {
            type_registry,
            suffix_to_type,
            custom_types: IndexSet::new(),
            subtype_dicts: IndexMap::new(),
        }
    }
}

// =============================================================================
// CUSTOM TYPE REGISTRATION
// =============================================================================

/// Return the registry entry (suffix, serializer, json_native) for a value.
///
/// The exact type wins. Returns None when nothing matches.
///
/// Python then walks `type(value).__mro__` and uses the nearest ancestor
/// registered through register_type. Rust types have no ancestors, so only
/// the exact-type lookup is translated.
pub fn get_type_entry<'r>(
    registry: &'r Registry,
    value: &Value,
) -> Option<&'r (String, Serializer, bool)> {
    registry.type_registry.get(&value.type_key())
}

/// Store the subtype dictionary of a suffix, replacing the previous one.
///
/// Nothing is checked: the suffix need not be registered and the content is
/// up to the type that owns the suffix. To add one class, use
/// register_subtype.
pub fn set_subtype_dict(
    registry: &mut Registry,
    suffix: &str,
    subtypes: IndexMap<String, TypeKey>,
) {
    registry.subtype_dicts.insert(suffix.to_string(), subtypes);
}

/// Return the subtype dictionary stored for a suffix, or {} if none was set.
///
/// Python returns the stored dict itself. Rust returns a copy.
pub fn get_subtype_dict(registry: &Registry, suffix: &str) -> IndexMap<String, TypeKey> {
    registry
        .subtype_dicts
        .get(suffix)
        .cloned()
        .unwrap_or_default()
}

/// Add one class to the subtype dictionary of a suffix.
///
/// The name defaults to the class name, identical in Python and JavaScript:
/// the wire carries only the name. Registering the same class under the same
/// name again is accepted; a name owned by another class raises ValueError.
/// The suffix need not be registered.
///
/// Python stores the class object. Rust stores its `TypeKey`.
pub fn register_subtype(
    registry: &mut Registry,
    suffix: &str,
    cls: TypeKey,
    name: Option<&str>,
) -> Result<()> {
    let subtype_name = name.unwrap_or(cls.name()).to_string();
    let mut subtypes = get_subtype_dict(registry, suffix);
    if let Some(existing) = subtypes.get(&subtype_name) {
        if *existing != cls {
            return Err(Error::ValueError(format!(
                "TYTX subtype name '{subtype_name}' is already registered for suffix '{suffix}' by {}",
                existing.name()
            )));
        }
    }
    subtypes.insert(subtype_name, cls);
    set_subtype_dict(registry, suffix, subtypes);
    Ok(())
}

/// Register a custom type for TYTX serialization.
///
/// Lets an external package (e.g. genro-bag) extend TYTX without creating a
/// circular dependency: the package calls this when it sets up its registry.
///
/// The exact type is matched. Re-registering the same class replaces its
/// hooks; reusing a suffix owned by a different type is an error.
///
/// Args:
///     cls: The type to register (`TypeKey::of::<T>()`)
///     suffix: The TYTX suffix: uppercase ASCII letters (e.g. "X" for Bag)
///     serializer: Pre-JSON hook - converts obj to string
///     deserializer: Post-JSON hook - converts string back to obj
///     json_native: If true, skip suffix when value is JSON-native
///
/// Errors:
///     ValueError: if the suffix does not match SUFFIX_PATTERN, or is already
///         registered for a different type
pub fn register_type(
    registry: &mut Registry,
    cls: TypeKey,
    suffix: &str,
    serializer: Serializer,
    deserializer: Deserializer,
    json_native: bool,
) -> Result<()> {
    // SUFFIX_PATTERN.fullmatch(suffix): one or more of "A".."Z".
    if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(Error::ValueError(format!(
            "TYTX suffix {} is invalid: expected uppercase ASCII letters only",
            str_repr(suffix)
        )));
    }
    if let Some(existing) = registry.suffix_to_type.get(suffix) {
        if existing.0 != cls {
            return Err(Error::ValueError(format!(
                "TYTX suffix {} is already registered for {}",
                str_repr(suffix),
                existing.0.name()
            )));
        }
    }
    registry
        .type_registry
        .insert(cls, (suffix.to_string(), serializer, json_native));
    registry
        .suffix_to_type
        .insert(suffix.to_string(), (cls, deserializer));
    registry.custom_types.insert(cls);
    Ok(())
}

/// A class that declares its own TYTX hooks, for `register_class`.
///
/// Python has no name for this protocol: register_class reads the class
/// attributes `__tytx_suffix__`, `to_tytx`, `from_tytx` and
/// `__tytx_json_native__`. Each method maps to one of them.
pub trait TytxClass: Any + Send + Sync + Sized {
    /// Python `__tytx_suffix__`: the TYTX suffix (e.g. "X").
    fn tytx_suffix() -> &'static str;
    /// Python `to_tytx(self) -> str`: instance to string.
    fn to_tytx(&self) -> String;
    /// Python `from_tytx(cls, s) -> obj`: classmethod, string to instance.
    fn from_tytx(s: &str) -> Result<Self>;
    /// Python `__tytx_json_native__`: optional bool, default false.
    fn tytx_json_native() -> bool {
        false
    }
}

/// Register a class that declares its own TYTX hooks.
///
/// Python returns the class so that it can be used as a decorator, and
/// raises AttributeError when a hook is missing. In Rust the trait
/// `TytxClass` makes every hook present, and there are no decorators.
pub fn register_class<T: TytxClass>(registry: &mut Registry) -> Result<()> {
    register_type(
        registry,
        TypeKey::of::<T>(),
        T::tytx_suffix(),
        Arc::new(|_registry: &Registry, obj: &Value| match obj {
            Value::Custom(_, object) => Ok(object
                .downcast_ref::<T>()
                .expect("the exact-type lookup gives an instance of the class")
                .to_tytx()),
            other => Err(wrong_value("register_class serializer", other)),
        }),
        Arc::new(|_registry: &Registry, s: &str| Ok(Value::custom(T::from_tytx(s)?))),
        T::tytx_json_native(),
    )
}
