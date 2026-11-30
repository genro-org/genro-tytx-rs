// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Extended roundtrip tests for all TYTX transports and types.
//!
//! Translation of tests/test_extended.py. The Python tests also run each case
//! with and without orjson; Rust has one JSON engine. The HTTP tests against
//! the JavaScript echo server are not translated.

// 3.14 is a value of the Python test data, not an approximation of pi.
#![allow(clippy::approx_constant)]

mod common;

use chrono::{FixedOffset, TimeZone, Utc};
use common::{date, dec, dict, list, naive, s, time, utc};
use genro_tytx::utils::tytx_equivalent;
use genro_tytx::{from_tytx, json_loads, to_tytx, Encoded, Error, Registry, Transport, Value};

const TRANSPORTS: [Option<Transport>; 4] = [
    None,
    Some(Transport::Json),
    Some(Transport::Msgpack),
    Some(Transport::Xml),
];

fn xml_node(attrs: Value, value: Value) -> Value {
    dict(&[("attrs", attrs), ("value", value)])
}

/// (value, transports): None means every transport.
fn datasets() -> Vec<(Value, Option<Vec<Option<Transport>>>)> {
    let i = Value::Int;
    let xml = Some(vec![Some(Transport::Xml)]);
    let plus_one = FixedOffset::east_opt(3600)
        .unwrap()
        .with_ymd_and_hms(2025, 1, 15, 11, 30, 0)
        .unwrap()
        .with_timezone(&Utc);
    vec![
        (i(1), None),
        (s("alfa"), None),
        (Value::Bool(true), None),
        (Value::Bool(false), None),
        (Value::Null, None),
        (Value::Float(3.14), None),
        (i(0), None),
        (s(""), None),
        (s("hello world"), None),
        (dec("100.50"), None),
        (dec("0"), None),
        (dec("-999.99"), None),
        (date(2025, 1, 15), None),
        (naive(2025, 1, 15, 10, 30, 0, 0), None),
        (time(10, 30, 0, 0), None),
        (list(&[i(1), i(2), i(3)]), None),
        (dict(&[("a", i(1)), ("b", i(2))]), None),
        (
            list(&[i(1), s("alfa"), Value::Bool(true), Value::Null]),
            None,
        ),
        (
            dict(&[("a", Value::Bool(true)), ("b", i(23)), ("c", s("hello"))]),
            None,
        ),
        (list(&[list(&[i(1), i(2)]), list(&[i(3), i(4)])]), None),
        (dict(&[("nested", dict(&[("a", i(1)), ("b", i(2))]))]), None),
        (list(&[Value::Null, Value::Null, Value::Null]), None),
        (dict(&[("a", Value::Null), ("b", Value::Null)]), None),
        (list(&[s(""), s(""), s("")]), None),
        (dict(&[("a", s("")), ("b", s(""))]), None),
        (list(&[i(1), Value::Null, s(""), Value::Bool(true)]), None),
        (
            dict(&[
                ("a", i(1)),
                ("b", Value::Null),
                ("c", s("")),
                ("d", Value::Bool(true)),
            ]),
            None,
        ),
        (
            list(&[
                list(&[list(&[i(1), i(2)]), list(&[i(3), i(4)])]),
                list(&[list(&[i(5), i(6)]), list(&[i(7), i(8)])]),
            ]),
            None,
        ),
        (
            dict(&[(
                "l1",
                dict(&[("l2", dict(&[("l3", dict(&[("l4", i(42))]))]))]),
            )]),
            None,
        ),
        (
            list(&[
                dict(&[("a", list(&[i(1), i(2)]))]),
                dict(&[("b", list(&[i(3), i(4)]))]),
            ]),
            None,
        ),
        (
            dict(&[("x", list(&[dict(&[("y", i(1))]), dict(&[("y", i(2))])]))]),
            None,
        ),
        (list(&[i(1), dec("10.50"), date(2025, 1, 15)]), None),
        (
            dict(&[("price", dec("100.50")), ("date", date(2025, 1, 15))]),
            None,
        ),
        (
            list(&[
                dict(&[("price", dec("10.00"))]),
                dict(&[("price", dec("20.00"))]),
            ]),
            None,
        ),
        (
            dict(&[("items", list(&[dec("1.1"), dec("2.2"), dec("3.3")]))]),
            None,
        ),
        (
            dict(&[(
                "order",
                dict(&[
                    ("total", dec("999.99")),
                    ("created", naive(2025, 1, 15, 10, 30, 0, 0)),
                ]),
            )]),
            None,
        ),
        (
            list(&[dec("10.50"), Value::Null, s(""), date(2025, 1, 15)]),
            None,
        ),
        (
            dict(&[
                ("price", dec("100.50")),
                ("empty", Value::Null),
                ("text", s("")),
                ("date", date(2025, 1, 15)),
            ]),
            None,
        ),
        (
            list(&[
                list(&[dec("1.1"), dec("2.2")]),
                list(&[dec("3.3"), dec("4.4")]),
            ]),
            None,
        ),
        (
            dict(&[(
                "l1",
                dict(&[(
                    "l2",
                    dict(&[("amount", dec("999.99")), ("date", date(2025, 6, 15))]),
                )]),
            )]),
            None,
        ),
        (
            list(&[
                dict(&[("dt", naive(2025, 1, 1, 0, 0, 0, 1000))]),
                dict(&[("dt", naive(2025, 12, 31, 23, 59, 0, 1000))]),
            ]),
            None,
        ),
        (
            dict(&[(
                "times",
                list(&[time(8, 0, 0, 0), time(12, 30, 0, 0), time(18, 0, 0, 0)]),
            )]),
            None,
        ),
        (
            dict(&[(
                "info",
                dict(&[
                    ("amount", dec("100")),
                    ("empty", Value::Null),
                    ("text", s("")),
                ]),
            )]),
            None,
        ),
        (
            list(&[
                dict(&[("a", Value::Null), ("b", dec("1"))]),
                dict(&[("a", s("")), ("b", date(2025, 1, 1))]),
            ]),
            None,
        ),
        (
            dict(&[(
                "outer",
                dict(&[(
                    "inner",
                    list(&[Value::Null, s(""), dec("0"), date(2025, 1, 1)]),
                )]),
            )]),
            None,
        ),
        // XML-only (attrs/value structure)
        (
            dict(&[("root", xml_node(dict(&[]), s("text")))]),
            xml.clone(),
        ),
        (
            dict(&[("root", xml_node(dict(&[("id", i(123))]), Value::Null))]),
            xml.clone(),
        ),
        (
            dict(&[(
                "root",
                xml_node(dict(&[("price", dec("100.50"))]), s("content")),
            )]),
            xml.clone(),
        ),
        (
            dict(&[(
                "root",
                xml_node(dict(&[("date", date(2025, 1, 15))]), i(42)),
            )]),
            xml.clone(),
        ),
        (
            dict(&[(
                "order",
                xml_node(
                    dict(&[("id", i(1))]),
                    dict(&[("item", xml_node(dict(&[]), s("apple")))]),
                ),
            )]),
            xml.clone(),
        ),
        (
            dict(&[(
                "root",
                xml_node(
                    dict(&[]),
                    dict(&[("child", xml_node(dict(&[("x", i(1))]), dec("99.99")))]),
                ),
            )]),
            xml.clone(),
        ),
        (
            dict(&[(
                "data",
                xml_node(
                    dict(&[("created", naive(2025, 1, 15, 10, 30, 0, 0))]),
                    dict(&[("name", xml_node(dict(&[]), s("test")))]),
                ),
            )]),
            xml.clone(),
        ),
        // Aware datetime (with timezone)
        (utc(2025, 1, 15, 10, 30, 0, 0), None),
        (dict(&[("dt", utc(2025, 6, 15, 14, 30, 0, 0))]), None),
        // Aware datetime with non-UTC timezone: Value::DateTime holds it in UTC
        (Value::DateTime(plus_one), None),
        // XML with bool/float attrs
        (
            dict(&[(
                "root",
                xml_node(
                    dict(&[("active", Value::Bool(true)), ("rate", Value::Float(3.14))]),
                    s("data"),
                ),
            )]),
            xml.clone(),
        ),
        (
            dict(&[(
                "root",
                xml_node(
                    dict(&[
                        ("disabled", Value::Bool(false)),
                        ("score", Value::Float(0.0)),
                    ]),
                    i(123),
                ),
            )]),
            xml.clone(),
        ),
        // XML with multiple children
        (
            dict(&[(
                "root",
                xml_node(
                    dict(&[]),
                    list(&[
                        dict(&[("item", xml_node(dict(&[]), s("a")))]),
                        dict(&[("item", xml_node(dict(&[]), s("b")))]),
                    ]),
                ),
            )]),
            xml.clone(),
        ),
        // XML with scalar list value
        (
            dict(&[("root", xml_node(dict(&[]), list(&[i(1), i(2), i(3)])))]),
            xml,
        ),
    ]
}

#[test]
fn roundtrip() {
    let registry = Registry::default();
    for (index, (value, transports)) in datasets().into_iter().enumerate() {
        let transports = transports.unwrap_or_else(|| TRANSPORTS.to_vec());
        for transport in transports {
            let txt = to_tytx(&registry, &value, transport, false, false, false).unwrap();
            let result = from_tytx(&registry, Some(&txt), transport).unwrap();
            assert!(
                tytx_equivalent(&value, &result),
                "{index} Mismatch: {value:?} -> {txt:?} -> {result:?}"
            );
        }
    }
}

#[test]
fn deserialize_str_suffix() {
    // ::T suffix decodes to string (compatibility).
    let registry = Registry::default();
    assert_eq!(
        from_tytx(&registry, Some(&Encoded::from("hello::T")), None).unwrap(),
        s("hello")
    );
}

#[test]
fn deserialize_datetime_without_z() {
    let registry = Registry::default();
    assert_eq!(
        from_tytx(
            &registry,
            Some(&Encoded::from("2025-01-15T10:30:00+00:00::DHZ")),
            None
        )
        .unwrap(),
        utc(2025, 1, 15, 10, 30, 0, 0)
    );
}

#[test]
fn from_tytx_none() {
    let registry = Registry::default();
    assert_eq!(from_tytx(&registry, None, None).unwrap(), Value::Null);
}

#[test]
fn from_xml_single_child() {
    let registry = Registry::default();
    let result = from_tytx(
        &registry,
        Some(&Encoded::from("<order><item>100::N</item></order>")),
        Some(Transport::Xml),
    )
    .unwrap();
    assert_eq!(
        result,
        dict(&[(
            "order",
            xml_node(
                dict(&[]),
                dict(&[("item", xml_node(dict(&[]), dec("100")))])
            ),
        )])
    );
}

#[test]
fn raw_json() {
    let registry = Registry::default();
    let data = dict(&[
        ("price", Value::Float(100.5)),
        ("name", s("test")),
        ("active", Value::Bool(true)),
    ]);
    let result = to_tytx(&registry, &data, None, true, false, false)
        .unwrap()
        .cast_str();
    assert_eq!(json_loads(&result).unwrap(), data);
    assert!(!result.contains("::JS"));
    assert!(!result.contains("::N"));
}

#[test]
fn raw_json_with_transport() {
    let registry = Registry::default();
    let data = dict(&[(
        "items",
        list(&[Value::Int(1), Value::Int(2), Value::Int(3)]),
    )]);
    let result = to_tytx(&registry, &data, Some(Transport::Json), true, false, false)
        .unwrap()
        .cast_str();
    assert_eq!(json_loads(&result).unwrap(), data);
}

#[test]
fn raw_msgpack() {
    let registry = Registry::default();
    let data = dict(&[
        ("count", Value::Int(42)),
        (
            "values",
            list(&[Value::Int(1), Value::Int(2), Value::Int(3)]),
        ),
    ]);
    let result = to_tytx(
        &registry,
        &data,
        Some(Transport::Msgpack),
        true,
        false,
        false,
    )
    .unwrap();
    // msgpack.packb({"count": 42, "values": [1, 2, 3]})
    assert_eq!(
        result,
        Encoded::Bytes(b"\x82\xa5count*\xa6values\x93\x01\x02\x03".to_vec())
    );
}

#[test]
fn raw_xml_not_supported() {
    let registry = Registry::default();
    assert_eq!(
        to_tytx(
            &registry,
            &dict(&[("a", Value::Int(1))]),
            Some(Transport::Xml),
            true,
            false,
            false
        ),
        Err(Error::ValueError(
            "raw=True is not supported for XML transport".to_string()
        ))
    );
}
