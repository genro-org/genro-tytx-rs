// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Errors of the TYTX functions.
//!
//! Python raises built-in exception classes and has no error type of its own.
//! Each variant names the Python exception class that the reference raises.
//! The message text is the text of the Python exception.

use std::fmt;

/// The Python exception that a TYTX function raises.
///
/// Python has no name for this type: the reference raises built-in
/// exceptions. Each variant carries the message, identical to `str(exc)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Python `ValueError`.
    ValueError(String),
    /// Python `TypeError`.
    TypeError(String),
    /// Python `AttributeError`.
    AttributeError(String),
    /// Python `decimal.InvalidOperation`, a subclass of `ArithmeticError`.
    InvalidOperation(String),
    /// Python `binascii.Error`, a subclass of `ValueError`.
    BinasciiError(String),
    /// Python `orjson.JSONDecodeError` / `json.JSONDecodeError`.
    /// The text comes from serde_json, not from orjson.
    JSONDecodeError(String),
    /// Python `xml.etree.ElementTree.ParseError`.
    /// The text comes from roxmltree, not from expat.
    ParseError(String),
    /// Python `msgpack.ExtraData`.
    ExtraData(String),
}

impl fmt::Display for Error {
    /// Python `str(exc)`: the message only.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Error::ValueError(m)
            | Error::TypeError(m)
            | Error::AttributeError(m)
            | Error::InvalidOperation(m)
            | Error::BinasciiError(m)
            | Error::JSONDecodeError(m)
            | Error::ParseError(m)
            | Error::ExtraData(m) => m,
        };
        f.write_str(message)
    }
}

impl std::error::Error for Error {}

/// Result of a TYTX function: the value, or the Python exception.
pub type Result<T> = std::result::Result<T, Error>;
