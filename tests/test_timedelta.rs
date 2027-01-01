// Copyright 2026 Softwell S.r.l. - Licensed under Apache License 2.0
//! Tests for TimeDelta, the value of the TD suffix.
//!
//! tests/data/td_fixtures.json is a copy of
//! genro-tytx/test-cross-language/td_fixtures.json. The Python
//! tests/test_timedelta.py and js/test/test_timedelta.js read the same cases.

mod common;

use common::{build, dict, s};
use genro_tytx::{
    from_tytx, from_tytx_iter, json_loads, register_type, to_tytx, to_tytx_iter, Encoded, Error,
    Registry, TimeDelta, Transport, TypeKey, Value,
};
use std::sync::Arc;

fn fixtures() -> serde_json::Value {
    serde_json::from_str(include_str!("data/td_fixtures.json")).unwrap()
}

fn text<'a>(case: &'a serde_json::Value, key: &str) -> &'a str {
    case[key].as_str().unwrap()
}

fn unhex(hex: &str) -> Encoded {
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    Encoded::Bytes(bytes)
}

fn encode(r: &Registry, value: &Value, transport: Option<Transport>) -> Encoded {
    to_tytx(r, value, transport, false, false, false).unwrap()
}

#[test]
fn scalar_wire_and_components() {
    let r = Registry::default();
    for case in fixtures()["valid"].as_array().unwrap() {
        let component = |key: &str| text(case, key).parse::<i64>().unwrap();
        let expected = TimeDelta::new(
            component("months"),
            component("days"),
            component("microseconds"),
        );
        let suffixed = format!("{}::TD", text(case, "payload"));
        let xml = format!("<?xml version=\"1.0\" ?><tytx_root>{suffixed}</tytx_root>");
        for (transport, wire) in [
            (None, Encoded::from(suffixed.clone())),
            (
                Some(Transport::Json),
                Encoded::from(format!("\"{suffixed}\"")),
            ),
            (Some(Transport::Xml), Encoded::from(xml)),
            (Some(Transport::Msgpack), unhex(text(case, "msgpack"))),
        ] {
            assert_eq!(encode(&r, &Value::from(expected), transport), wire);
            let decoded = from_tytx(&r, Some(&wire), transport).unwrap();
            let Value::TimeDelta(td) = decoded else {
                panic!("{decoded:?} is not a TimeDelta")
            };
            assert_eq!(td, expected);
            assert_eq!(encode(&r, &decoded, transport), wire);
        }
    }
}

#[test]
fn invalid_payload_is_an_error() {
    let r = Registry::default();
    for case in fixtures()["invalid"].as_array().unwrap() {
        let payload = text(case, "payload");
        let ext = format!("TD:{payload}").into_bytes();
        let mut packed = vec![0xc8];
        packed.extend((ext.len() as u16).to_be_bytes());
        packed.push(4);
        packed.extend(ext);
        let inner = serde_json::json!({"a": format!("{payload}::TD")}).to_string();
        for (data, transport) in [
            (Encoded::from(format!("{payload}::TD")), None),
            (Encoded::from(format!("{inner}::JS")), None),
            (Encoded::from(packed), Some(Transport::Msgpack)),
        ] {
            assert_eq!(
                from_tytx(&r, Some(&data), transport).unwrap_err(),
                Error::ValueError(text(case, "error").to_string())
            );
        }
    }
}

#[test]
fn documents_and_records() {
    let r = Registry::default();
    for case in fixtures()["documents"].as_array().unwrap() {
        let value = build(&case["value"]);
        for (transport, wire) in [
            (None, Encoded::from(text(case, "json"))),
            (Some(Transport::Xml), Encoded::from(text(case, "xml"))),
            (Some(Transport::Msgpack), unhex(text(case, "msgpack"))),
        ] {
            assert_eq!(encode(&r, &value, transport), wire);
            assert_eq!(from_tytx(&r, Some(&wire), transport).unwrap(), value);
        }
        let record = json_loads(text(case, "line")).unwrap();
        let encoded: Vec<Value> = to_tytx_iter(&r, vec![value.clone()])
            .map(Result::unwrap)
            .collect();
        assert_eq!(encoded, vec![record.clone()]);
        let decoded: Vec<Value> = from_tytx_iter(&r, vec![record])
            .map(Result::unwrap)
            .collect();
        assert_eq!(decoded, vec![value]);
    }
}

#[test]
fn xml_element_and_query_string() {
    let r = Registry::default();
    let fixtures = fixtures();
    let case = &fixtures["xml_element"];
    let value = build(&case["value"]);
    let wire = Encoded::from(text(case, "xml"));
    assert_eq!(encode(&r, &value, Some(Transport::Xml)), wire);
    assert_eq!(
        from_tytx(&r, Some(&wire), Some(Transport::Xml)).unwrap(),
        value
    );

    let case = &fixtures["query_string"];
    let value = build(&case["value"]);
    let wire = Encoded::from(text(case, "qs"));
    assert_eq!(to_tytx(&r, &value, None, false, true, false).unwrap(), wire);
    assert_eq!(from_tytx(&r, Some(&wire), None).unwrap(), value);
}

#[test]
fn distinct_values() {
    let td = |m, d, us| Value::from(TimeDelta::new(m, d, us));
    assert_ne!(td(0, 1, 0), td(0, 0, 86_400_000_000));
    assert_ne!(td(1, 0, 0), td(0, 30, 0));
    assert_ne!(td(0, 0, 0), Value::Null);
    assert_eq!(Value::from(TimeDelta::default()), td(0, 0, 0));
    assert_eq!(
        td(1, -1, 1).repr(),
        "TimeDelta(months=1, days=-1, microseconds=1)"
    );
}

#[test]
fn literal_strings() {
    // ::T protects a literal string. XML adds it, the JSON encoder does not.
    let r = Registry::default();
    let literal = dict(&[("a", s("1,0,0::TD"))]);
    let wire = Encoded::from(r#"{"a":"1,0,0::TD::T"}::JS"#);
    assert_eq!(from_tytx(&r, Some(&wire), None).unwrap(), literal);
    for (value, transport) in [
        (s("1,0,0::TD"), Transport::Xml),
        (literal.clone(), Transport::Msgpack),
    ] {
        let wire = encode(&r, &value, Some(transport));
        assert_eq!(from_tytx(&r, Some(&wire), Some(transport)).unwrap(), value);
    }
}

#[test]
fn reader_without_td() {
    // An older reader has no TD entry: the value arrives as its text.
    let r = Registry::default();
    let mut old = Registry::default();
    old.suffix_to_type.shift_remove("TD");
    let value = dict(&[("a", Value::from(TimeDelta::new(1, -2, 3)))]);
    for transport in [None, Some(Transport::Msgpack)] {
        let wire = encode(&r, &value, transport);
        assert_eq!(
            from_tytx(&old, Some(&wire), transport).unwrap(),
            dict(&[("a", s("1,-2,3::TD"))])
        );
    }
}

#[test]
fn td_is_reserved() {
    struct Other;
    let mut r = Registry::default();
    let error = register_type(
        &mut r,
        TypeKey::of::<Other>(),
        "TD",
        Arc::new(|_, _| Ok(String::new())),
        Arc::new(|_, _| Ok(Value::Null)),
        false,
    )
    .unwrap_err();
    assert_eq!(
        error,
        Error::ValueError("TYTX suffix 'TD' is already registered for TimeDelta".to_string())
    );
}

#[test]
fn untyped_paths_refuse_it() {
    // Never written as a plain object without the suffix.
    let r = Registry::default();
    let value = dict(&[("a", Value::from(TimeDelta::new(1, 0, 0)))]);
    for (transport, message) in [
        (None, "Type is not JSON serializable: TimeDelta"),
        (
            Some(Transport::Msgpack),
            "can not serialize 'TimeDelta' object",
        ),
    ] {
        let error = to_tytx(&r, &value, transport, true, false, false).unwrap_err();
        assert_eq!(error, Error::TypeError(message.to_string()));
    }
}
