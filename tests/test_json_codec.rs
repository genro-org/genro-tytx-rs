// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Tests for the public untyped JSON codec (json_dumps / json_loads).
//!
//! Translation of tests/test_json_codec.py. The Python tests run each case on
//! the orjson and on the stdlib engine, and check that both engines give the
//! same bytes. Rust has one engine: each case runs once.

// 3.14 is a value of the Python test data, not an approximation of pi.
#![allow(clippy::approx_constant)]

mod common;

use common::{date, dec, dict, list, s};
use genro_tytx::{from_tytx, json_dumps, json_loads, to_tytx, Encoded, Registry, Value};

fn roundtrip_values() -> Vec<Value> {
    vec![
        dict(&[("a", Value::Int(1)), ("b", Value::Int(2))]),
        dict(&[(
            "nested",
            dict(&[("x", list(&[Value::Int(1), Value::Int(2), Value::Int(3)]))]),
        )]),
        list(&[Value::Int(1), s("alfa"), Value::Bool(true), Value::Null]),
        s("hello world"),
        Value::Int(42),
        Value::Float(3.14),
        Value::Bool(true),
        Value::Null,
        list(&[]),
        dict(&[]),
    ]
}

#[test]
fn json_dumps_returns_bytes_without_suffix() {
    let result = json_dumps(&dict(&[
        ("price", Value::Float(100.5)),
        ("date", s("2025-01-15")),
    ]))
    .unwrap();
    let text = String::from_utf8(result).unwrap();
    assert!(!text.contains("::"));
    assert_eq!(text, r#"{"price":100.5,"date":"2025-01-15"}"#);
}

#[test]
fn json_dumps_matches_json_loads() {
    let value = dict(&[
        ("a", Value::Int(1)),
        ("b", list(&[Value::Int(2), Value::Int(3)])),
        ("c", s("x")),
    ]);
    assert_eq!(json_loads(json_dumps(&value).unwrap()).unwrap(), value);
}

#[test]
fn non_ascii_not_escaped() {
    let result = json_dumps(&s("àè")).unwrap();
    assert_eq!(result, "\"àè\"".as_bytes());
    assert!(!String::from_utf8(result).unwrap().contains("\\u"));
}

#[test]
fn json_loads_accepts_str_and_bytes() {
    let expected = dict(&[("a", Value::Int(1))]);
    assert_eq!(json_loads(r#"{"a": 1}"#).unwrap(), expected);
    assert_eq!(json_loads(br#"{"a": 1}"#).unwrap(), expected);
    assert_eq!(
        json_loads(r#"{"a": 1, "b": [2, 3]}"#).unwrap(),
        dict(&[
            ("a", Value::Int(1)),
            ("b", list(&[Value::Int(2), Value::Int(3)]))
        ])
    );
}

#[test]
fn roundtrip() {
    for value in roundtrip_values() {
        assert_eq!(json_loads(json_dumps(&value).unwrap()).unwrap(), value);
    }
}

#[test]
fn non_json_returns_string() {
    // Python issue #37: a non-JSON input falls back to the raw string.
    let registry = Registry::default();
    assert_eq!(
        from_tytx(&registry, Some(&Encoded::from("*/*")), None).unwrap(),
        s("*/*")
    );
    assert_eq!(
        from_tytx(&registry, Some(&Encoded::from(r#"{"a": 1}"#)), None).unwrap(),
        dict(&[("a", Value::Int(1))])
    );
}

#[test]
fn to_tytx_compact_and_unescaped() {
    // Python issue #60: compact separators, non-ASCII characters left unescaped.
    let registry = Registry::default();
    let cases = vec![
        (
            dict(&[("a", Value::Null), ("b", list(&[Value::Int(1), s("è")]))]),
            r#"{"a":null,"b":[1,"è"]}"#,
        ),
        (
            dict(&[
                ("price", dec("1.5")),
                ("day", date(2026, 1, 2)),
                ("name", s("ü")),
            ]),
            r#"{"price":"1.5::N","day":"2026-01-02::D","name":"ü"}::JS"#,
        ),
        (
            list(&[Value::Null, dict(&[("x", list(&[Value::Null]))])]),
            r#"[null,{"x":[null]}]"#,
        ),
        (s("è"), r#""è""#),
        (
            dict(&[("line_sep", s("a\u{2028}b")), ("emoji", s("😀"))]),
            "{\"line_sep\":\"a\u{2028}b\",\"emoji\":\"😀\"}",
        ),
    ];
    for (value, wire) in cases {
        assert_eq!(
            to_tytx(&registry, &value, None, false, false, false).unwrap(),
            Encoded::from(wire)
        );
    }
}
