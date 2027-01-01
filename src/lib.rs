// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! TYTX Base - Typed Text Protocol for Scalar Types
//!
//! This crate translates the Python package genro-tytx 0.16.5 to Rust.
//!
//! Minimal implementation supporting:
//! - Scalar types: Decimal, date, datetime, time, TimeDelta, bool, int, bytes
//! - Encoders/Decoders: JSON, XML, MessagePack, query string
//!
//! Usage:
//!
//! ```
//! use genro_tytx::{from_tytx, to_tytx, Encoded, Registry, Value};
//! use rust_decimal::Decimal;
//! use std::str::FromStr;
//!
//! let registry = Registry::default();
//! let mut data = indexmap::IndexMap::new();
//! data.insert("price".to_string(), Value::Decimal(Decimal::from_str("100.50").unwrap()));
//! let data = Value::Dict(data);
//!
//! // Encode
//! let json_str = to_tytx(&registry, &data, None, false, false, false).unwrap();
//! assert_eq!(json_str, Encoded::from(r#"{"price":"100.50::N"}::JS"#));
//!
//! // Decode
//! let result = from_tytx(&registry, Some(&json_str), None).unwrap();
//! assert_eq!(result, data);
//! ```

pub mod decode;
pub mod encode;
pub mod error;
pub mod msgpack;
pub mod pystd;
pub mod qs;
pub mod registry;
pub mod timedelta;
pub mod utils;
pub mod value;
pub mod xml;

// Unified API
pub use decode::{from_tytx, from_tytx_iter, json_loads};
pub use encode::{json_dumps, to_tytx, to_tytx_iter, Encoded, Transport};
// Transport-specific
pub use msgpack::{from_msgpack, to_msgpack};
pub use qs::{from_qs, to_qs};
pub use xml::{from_xml, to_xml};
// Registry (for extensibility). Python exports SUFFIX_TO_TYPE and
// TYPE_REGISTRY: they are the fields of `Registry`.
pub use registry::{
    get_subtype_dict, register_class, register_subtype, register_type, set_subtype_dict,
    Deserializer, Registry, Serializer, TytxClass, SUFFIX_PATTERN,
};
// Value of the TD suffix
pub use timedelta::TimeDelta;
// Rust stand-ins for the Python values and exceptions.
pub use error::{Error, Result};
pub use value::{TypeKey, Value};

/// Python `__version__`: the version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
