// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Tests for to_tytx_iter / from_tytx_iter: iterables of objects in, iterators out.
//!
//! Translation of tests/test_iter.py. The async tests are not translated:
//! Rust translates only the sync form of the two functions.

mod common;

use std::cell::RefCell;
use std::sync::Arc;

use common::{date, dec, dict, list, s, time, utc};
use genro_tytx::{
    from_tytx_iter, json_dumps, json_loads, register_type, to_tytx, to_tytx_iter, Error, Registry,
    TypeKey, Value,
};

fn record() -> Value {
    dict(&[
        ("id", Value::Int(1)),
        ("price", dec("12.50")),
        ("day", date(2026, 10, 22)),
        ("at", utc(2026, 10, 22, 10, 30, 0, 0)),
        ("hour", time(10, 30, 0, 0)),
        ("note", s("line1\nline2")),
        ("ratio", Value::Float(0.5)),
        ("active", Value::Bool(true)),
        ("missing", Value::Null),
        (
            "rows",
            list(&[dec("1.5"), dict(&[("due", date(2026, 1, 1))])]),
        ),
    ])
}

fn encoded() -> Value {
    dict(&[
        ("id", Value::Int(1)),
        ("price", s("12.50::N")),
        ("day", s("2026-10-22::D")),
        ("at", s("2026-10-22T10:30:00.000Z::DHZ")),
        ("hour", s("10:30:00.000::H")),
        ("note", s("line1\nline2")),
        ("ratio", Value::Float(0.5)),
        ("active", Value::Bool(true)),
        ("missing", Value::Null),
        (
            "rows",
            list(&[s("1.5::N"), dict(&[("due", s("2026-01-01::D"))])]),
        ),
    ])
}

#[derive(Debug, PartialEq)]
struct Point {
    x: i64,
    y: i64,
}

fn point_registry() -> Registry {
    let mut registry = Registry::default();
    register_type(
        &mut registry,
        TypeKey::of::<Point>(),
        "PT",
        Arc::new(|_r: &Registry, v: &Value| {
            let Value::Custom(_, p) = v else {
                unreachable!()
            };
            let p = p.downcast_ref::<Point>().unwrap();
            Ok(format!("{},{}", p.x, p.y))
        }),
        Arc::new(|_r: &Registry, text: &str| {
            let (x, y) = text.split_once(',').unwrap();
            Ok(Value::custom(Point {
                x: x.parse().unwrap(),
                y: y.parse().unwrap(),
            }))
        }),
        false,
    )
    .unwrap();
    registry
}

fn as_point(v: &Value) -> &Point {
    let Value::Custom(_, p) = v else {
        panic!("not a custom value: {v:?}")
    };
    p.downcast_ref::<Point>().unwrap()
}

#[test]
fn encodes_typed_values() {
    let registry = Registry::default();
    let result: Vec<Value> = to_tytx_iter(&registry, vec![record()])
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(result, vec![encoded()]);
}

#[test]
fn records_are_json_serialisable() {
    // Each output record is plain JSON: one JSONL line with json_dumps.
    let registry = Registry::default();
    let line = json_dumps(
        &to_tytx_iter(&registry, vec![record()])
            .next()
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert!(!line.contains(&b'\n'));
    assert_eq!(json_loads(&line).unwrap(), encoded());
}

#[test]
fn matches_to_tytx_without_marker() {
    let registry = Registry::default();
    let text = to_tytx(&registry, &record(), None, false, false, false)
        .unwrap()
        .cast_str();
    let expected = json_loads(text.strip_suffix("::JS").unwrap()).unwrap();
    assert_eq!(
        to_tytx_iter(&registry, vec![record()])
            .next()
            .unwrap()
            .unwrap(),
        expected
    );
}

#[test]
fn to_tytx_iter_registered_type() {
    let registry = point_registry();
    let record = dict(&[("p", Value::custom(Point { x: 1, y: 2 }))]);
    let result: Vec<Value> = to_tytx_iter(&registry, vec![record])
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(result, vec![dict(&[("p", s("1,2::PT"))])]);
}

#[test]
fn to_tytx_iter_consumes_the_source_one_record_at_a_time() {
    let registry = Registry::default();
    let consumed = RefCell::new(Vec::new());
    let source = (0..3).map(|n| {
        consumed.borrow_mut().push(n);
        dict(&[("n", Value::Decimal(n.into()))])
    });
    let mut records = to_tytx_iter(&registry, source);
    assert_eq!(records.next().unwrap().unwrap(), dict(&[("n", s("0::N"))]));
    assert_eq!(*consumed.borrow(), vec![0]);
}

#[test]
fn decodes_typed_values() {
    let registry = Registry::default();
    let result: Vec<Value> = from_tytx_iter(&registry, vec![encoded()])
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(result, vec![record()]);
}

#[test]
fn non_tytx_values_pass_unchanged() {
    let registry = Registry::default();
    let plain = dict(&[
        ("s", s("text")),
        ("colons", s("a::b")),
        ("n", Value::Int(3)),
        ("f", Value::Float(1.5)),
        ("b", Value::Bool(false)),
        ("z", Value::Null),
        ("l", list(&[s("x")])),
    ]);
    let result: Vec<Value> = from_tytx_iter(&registry, vec![plain.clone()])
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(result, vec![plain]);
}

#[test]
fn from_tytx_iter_registered_type() {
    let registry = point_registry();
    let decoded = from_tytx_iter(&registry, vec![dict(&[("p", s("1,2::PT"))])])
        .next()
        .unwrap()
        .unwrap();
    let Value::Dict(map) = decoded else {
        unreachable!()
    };
    assert_eq!(as_point(&map["p"]), &Point { x: 1, y: 2 });
}

#[test]
fn records_from_json_lines() {
    let registry = Registry::default();
    let lines = [
        String::from_utf8(json_dumps(&encoded()).unwrap()).unwrap(),
        r#"{"id": 2}"#.to_string(),
    ];
    let result: Vec<Value> =
        from_tytx_iter(&registry, lines.iter().map(|l| json_loads(l).unwrap()))
            .collect::<Result<_, _>>()
            .unwrap();
    assert_eq!(result, vec![record(), dict(&[("id", Value::Int(2))])]);
}

#[test]
fn from_tytx_iter_consumes_the_source_one_record_at_a_time() {
    let registry = Registry::default();
    let consumed = RefCell::new(Vec::new());
    let source = (0..3).map(|n| {
        consumed.borrow_mut().push(n);
        dict(&[("n", s(&format!("{n}::N")))])
    });
    let mut records = from_tytx_iter(&registry, source);
    assert_eq!(
        records.next().unwrap().unwrap(),
        dict(&[("n", Value::Decimal(0.into()))])
    );
    assert_eq!(*consumed.borrow(), vec![0]);
}

#[test]
fn invalid_value_with_a_valid_code_raises() {
    let registry = Registry::default();
    let result: Result<Vec<Value>, Error> =
        from_tytx_iter(&registry, vec![dict(&[("price", s("abc::N"))])]).collect();
    assert_eq!(
        result,
        Err(Error::InvalidOperation(
            "[<class 'decimal.ConversionSyntax'>]".to_string()
        ))
    );
}

#[test]
fn roundtrip_sync() {
    let registry = Registry::default();
    let records = vec![record(), dict(&[("id", Value::Int(2))])];
    let result: Vec<Value> = from_tytx_iter(
        &registry,
        to_tytx_iter(&registry, records.clone()).map(Result::unwrap),
    )
    .collect::<Result<_, _>>()
    .unwrap();
    assert_eq!(result, records);
}

#[test]
fn to_tytx_iter_gives_the_serializer_error() {
    // Python: the exception of the serializer goes up while it iterates.
    let mut registry = Registry::default();
    register_type(
        &mut registry,
        TypeKey::of::<Point>(),
        "PT",
        Arc::new(|_r: &Registry, _v: &Value| Err(Error::ValueError("no point".to_string()))),
        Arc::new(|_r: &Registry, _text: &str| Ok(Value::Null)),
        false,
    )
    .unwrap();
    let record = dict(&[("p", Value::custom(Point { x: 1, y: 2 }))]);
    let mut records = to_tytx_iter(&registry, vec![record]);
    assert_eq!(
        records.next().unwrap(),
        Err(Error::ValueError("no point".to_string()))
    );
}
