// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Contract tests for top-level strings on JSON and XML (Python issues #43 and #73).
//!
//! Translation of tests/test_string_roundtrip.py. A top-level string is
//! JSON-quoted or protected by the XML text suffix, so a string and the value it
//! spells never encode to the same text. The Python class that drives the
//! JavaScript client through node is not translated.

mod common;

use common::{dict, list, s};
use genro_tytx::{from_tytx, to_tytx, Registry, Transport, Value};

const STRINGS: &[&str] = &[
    "42",
    "true",
    "false",
    "null",
    "1.5",
    "[1,2]",
    r#"{"a":1}"#,
    "hello",
    "",
    "x::JS",
    r#"say "hi""#,
    r#""q""#,
    "àè",
];

const TRANSPORTS: [Option<Transport>; 3] = [None, Some(Transport::Json), Some(Transport::Xml)];

#[test]
fn xml_scalar_contract() {
    let registry = Registry::default();
    let xml = Some(Transport::Xml);
    let read = |x: &str| from_tytx(&registry, Some(&x.into()), xml).unwrap();
    let write = |v: &Value| {
        to_tytx(&registry, v, xml, false, false, false)
            .unwrap()
            .cast_str()
    };
    let item = |v: Value| {
        dict(&[(
            "item",
            dict(&[("attrs", dict(&[("a", v.clone())])), ("value", v)]),
        )])
    };
    for (text, value) in [
        ("::NN", Value::Null),
        ("::NN::T", s("::NN")),
        ("::NN::T::T", s("::NN::T")),
    ] {
        let root = format!("<tytx_root>{text}</tytx_root>");
        assert_eq!(read(&root), value);
        assert!(write(&value).contains(&root));
        let leaf = format!(r#"<item a="{text}">{text}</item>"#);
        assert_eq!(read(&leaf), item(value.clone()));
        assert!(write(&item(value)).contains(&leaf));
    }
    let literal = s("a & <b>\r\n::NN");
    for value in [literal.clone(), item(literal)] {
        assert_eq!(read(&write(&value)), value);
    }
    assert_eq!(read("<tytx_root>42::T</tytx_root>"), s("42"));
    assert_eq!(read("<tytx_root>null::T</tytx_root>"), s("null"));
    assert_eq!(read("<item a=\"\"/>"), item(s("")));
    assert!(write(&dict(&[("item", dict(&[("value", s(""))]))])).contains("<item />"));
}

fn roundtrip(registry: &Registry, value: &Value, transport: Option<Transport>) -> Value {
    let encoded = to_tytx(registry, value, transport, false, false, false).unwrap();
    from_tytx(registry, Some(&encoded), transport).unwrap()
}

#[test]
fn top_level_string_roundtrip() {
    let registry = Registry::default();
    for transport in TRANSPORTS {
        for text in STRINGS {
            let decoded = roundtrip(&registry, &s(text), transport);
            assert_eq!(decoded, s(text), "{text:?} {transport:?}");
        }
    }
}

#[test]
fn string_and_number_encode_differently() {
    let registry = Registry::default();
    for transport in TRANSPORTS {
        assert_ne!(
            to_tytx(&registry, &s("42"), transport, false, false, false).unwrap(),
            to_tytx(&registry, &Value::Int(42), transport, false, false, false).unwrap()
        );
    }
}

#[test]
fn non_strings_unchanged() {
    let registry = Registry::default();
    let values = vec![
        Value::Int(42),
        Value::Float(1.5),
        Value::Bool(true),
        Value::Bool(false),
        Value::Null,
        list(&[Value::Int(1), Value::Int(2)]),
        dict(&[("a", Value::Int(1))]),
        list(&[s("42"), s("true")]),
        dict(&[("code", s("42"))]),
    ];
    for transport in TRANSPORTS {
        for value in &values {
            let decoded = roundtrip(&registry, value, transport);
            assert_eq!(&decoded, value);
            assert_eq!(decoded.type_key(), value.type_key());
        }
    }
}
