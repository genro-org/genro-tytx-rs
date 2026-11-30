// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Parity with the cross-language dataset of Python genro-tytx.
//!
//! tests/cross_language_data/ is a copy of
//! genro-tytx/test-cross-language/cross_language_data/ at commit db3ff4e
//! (release 0.16.4). The files were written by cross_language_generate.py.
//!
//! The JSON files match the 0.16.4 encoder byte for byte. The MessagePack
//! and XML files come from an older encoder: MessagePack carries
//! "value::SUFFIX" strings instead of extension types, and XML uses
//! `<_item>` elements and no declaration. 0.16.4 cannot write them again
//! (cross_language_generate.py calls `to_xml(data, declaration=False,
//! root=True)`, which 0.16.4 does not accept). For these two transports the
//! test checks what 0.16.4 gives when it decodes the committed files.

mod common;

use std::path::{Path, PathBuf};

use common::{build, dict};
use genro_tytx::{
    from_msgpack, from_tytx, from_tytx_iter, to_tytx, Encoded, Registry, Transport, Value,
};

const NAMES: &[&str] = &[
    "decimal_simple",
    "date_simple",
    "datetime_utc",
    "time_simple",
    "mixed_types",
    "nested_structure",
    "array_of_decimals",
    "array_of_dates",
];

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cross_language_data")
}

fn expected() -> serde_json::Value {
    let text = std::fs::read_to_string(data_dir().join("expected.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The XML element value {"attrs": {}, "value": v}.
fn node(value: Value) -> Value {
    dict(&[("attrs", dict(&[])), ("value", value)])
}

#[test]
fn json_encode_is_byte_identical() {
    let registry = Registry::default();
    let expected = expected();
    for name in NAMES {
        let value = build(&expected[name]);
        let file = std::fs::read_to_string(data_dir().join(format!("{name}.tytx.json"))).unwrap();
        let encoded = to_tytx(&registry, &value, None, false, false, false).unwrap();
        assert_eq!(encoded, Encoded::Str(file), "{name}");
    }
}

#[test]
fn json_decode_gives_the_expected_values() {
    let registry = Registry::default();
    let expected = expected();
    for name in NAMES {
        let file = std::fs::read_to_string(data_dir().join(format!("{name}.tytx.json"))).unwrap();
        let decoded = from_tytx(&registry, Some(&Encoded::Str(file)), None).unwrap();
        assert_eq!(decoded, build(&expected[name]), "{name}");
    }
}

#[test]
fn msgpack_decode_keeps_the_suffix_strings() {
    // 0.16.4 types only extension values on msgpack: the "value::SUFFIX"
    // strings of the old files stay strings. Walking them with
    // from_tytx_iter gives the expected values.
    let registry = Registry::default();
    let expected = expected();
    for name in NAMES {
        let file = std::fs::read(data_dir().join(format!("{name}.tytx.msgpack"))).unwrap();
        let decoded = from_msgpack(&registry, &file).unwrap();
        let expected_value = build(&expected[name]);
        let hydrated = from_tytx_iter(&registry, vec![decoded.clone()])
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(hydrated, expected_value, "{name}");
        assert_ne!(decoded, expected_value, "{name}: strings are not typed");
    }
    let file = std::fs::read(data_dir().join("decimal_simple.tytx.msgpack")).unwrap();
    assert_eq!(
        from_tytx(
            &registry,
            Some(&Encoded::Bytes(file)),
            Some(Transport::Msgpack)
        )
        .unwrap(),
        dict(&[("price", Value::Str("100.50::N".to_string()))])
    );
}

#[test]
fn xml_decode_unwraps_the_first_child_of_tytx_root() {
    // from_xml keeps only the first child of <tytx_root>.
    let registry = Registry::default();
    let expected = expected();
    let decode = |name: &str| {
        let file = std::fs::read_to_string(data_dir().join(format!("{name}.tytx.xml"))).unwrap();
        from_tytx(&registry, Some(&Encoded::Str(file)), Some(Transport::Xml)).unwrap()
    };
    for name in [
        "decimal_simple",
        "date_simple",
        "datetime_utc",
        "time_simple",
        "mixed_types",
    ] {
        let Value::Dict(map) = build(&expected[name]) else {
            unreachable!()
        };
        let (key, value) = map.first().unwrap();
        assert_eq!(decode(name), dict(&[(key, node(value.clone()))]), "{name}");
    }
    for name in ["array_of_decimals", "array_of_dates"] {
        let Value::List(items) = build(&expected[name]) else {
            unreachable!()
        };
        assert_eq!(
            decode(name),
            dict(&[("_item", node(items[0].clone()))]),
            "{name}"
        );
    }
    let item = |n: &str, price: &str, qty: i64| {
        dict(&[(
            "_item",
            node(Value::List(vec![
                dict(&[("name", node(Value::Str(n.to_string())))]),
                dict(&[("price", node(common::dec(price)))]),
                dict(&[("qty", node(Value::Int(qty)))]),
            ])),
        )])
    };
    let nested = dict(&[(
        "invoice",
        node(Value::List(vec![
            dict(&[("total", node(common::dec("1234.56")))]),
            dict(&[("issued", node(common::date(2025, 3, 1)))]),
            dict(&[(
                "items",
                node(Value::List(vec![
                    item("Item A", "100.00", 2),
                    item("Item B", "200.00", 1),
                ])),
            )]),
        ])),
    )]);
    assert_eq!(decode("nested_structure"), nested);
}

#[test]
fn copied_files_equal_the_python_checkout() {
    // Runs only next to the Python checkout (the meta-genro-modules layout).
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../genro-tytx/test-cross-language/cross_language_data");
    if !source.is_dir() {
        eprintln!("skip: {} not found", source.display());
        return;
    }
    for entry in std::fs::read_dir(data_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            std::fs::read(source.join(name)).unwrap(),
            "{}",
            name.to_string_lossy()
        );
    }
}
