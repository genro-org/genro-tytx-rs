// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Contract tests for the RAW type: bytes over JSON, XML and MessagePack.
//!
//! Translation of tests/test_raw.py. On the text transports bytes travel as
//! standard base64 under the "RAW" code; on msgpack they are the native bin
//! type, with no base64 and no extension. The Python class that drives the
//! JavaScript client through node is not translated.

mod common;

use common::{dict, list, s};
use genro_tytx::{from_tytx, to_tytx, Encoded, Error, Registry, Transport, Value};

fn samples() -> Vec<Vec<u8>> {
    vec![
        b"".to_vec(),
        b"\x00".to_vec(),
        b"\x00\x00\x00".to_vec(),
        b"a".to_vec(),
        b"ab".to_vec(),
        b"abc".to_vec(),
        b"abcd".to_vec(),
        b"\xff\xfe\xfd".to_vec(),
        (0..=255).collect(),
    ]
}

/// The shape every test round-trips: bytes inside a dict and inside a list.
fn wrapped(blob: &[u8]) -> Value {
    dict(&[
        ("blob", Value::Bytes(blob.to_vec())),
        (
            "items",
            list(&[Value::Bytes(blob.to_vec()), s("k"), Value::Int(1)]),
        ),
        ("n", Value::Int(blob.len() as i64)),
    ])
}

fn encode(registry: &Registry, value: &Value, transport: Option<Transport>) -> Encoded {
    to_tytx(registry, value, transport, false, false, false).unwrap()
}

#[test]
fn scalar_is_standard_base64() {
    let registry = Registry::default();
    let wire = |b: &[u8]| encode(&registry, &Value::Bytes(b.to_vec()), None);
    assert_eq!(wire(b"ab"), Encoded::from("YWI=::RAW"));
    assert_eq!(wire(b""), Encoded::from("::RAW"));
    assert_eq!(wire(b"\x00"), Encoded::from("AA==::RAW"));
    assert_eq!(wire(&[0, 1, 2]), Encoded::from("AAEC::RAW"));
}

#[test]
fn inside_structure_marks_the_json() {
    let registry = Registry::default();
    let value = dict(&[("b", Value::Bytes(vec![0]))]);
    assert_eq!(
        encode(&registry, &value, None),
        Encoded::from(r#"{"b":"AA==::RAW"}::JS"#)
    );
}

#[test]
fn msgpack_is_native_bin() {
    // No base64 and no extension type: a plain msgpack reader sees the bytes.
    let registry = Registry::default();
    let value = dict(&[("b", Value::Bytes(b"\x00ab".to_vec()))]);
    let Encoded::Bytes(packed) = encode(&registry, &value, Some(Transport::Msgpack)) else {
        panic!("msgpack gives bytes")
    };
    assert_eq!(packed, b"\x81\xa1b\xc4\x03\x00ab");
}

#[test]
fn invalid_base64_is_an_error() {
    let registry = Registry::default();
    let decode = |text: &str| from_tytx(&registry, Some(&Encoded::from(text)), None);
    assert!(matches!(
        decode("not base64!::RAW"),
        Err(Error::BinasciiError(_))
    ));
    // Missing padding, inner space, character outside the alphabet,
    // trailing newline, short padding: refused, same as the JS client.
    let refused = [
        ("YQ::RAW", "Incorrect padding"),
        ("Y Q==::RAW", "Only base64 data is allowed"),
        ("Y*==::RAW", "Only base64 data is allowed"),
        ("YQ==\n::RAW", "Excess data after padding"),
        ("YQ=::RAW", "Incorrect padding"),
        (" YQ==::RAW", "Only base64 data is allowed"),
    ];
    for (bad, message) in refused {
        assert_eq!(
            decode(bad),
            Err(Error::BinasciiError(message.to_string())),
            "{bad:?}"
        );
    }
}

#[test]
fn dict_and_list_roundtrip() {
    let registry = Registry::default();
    for blob in samples() {
        for transport in [None, Some(Transport::Json), Some(Transport::Msgpack)] {
            let value = wrapped(&blob);
            let decoded = from_tytx(
                &registry,
                Some(&encode(&registry, &value, transport)),
                transport,
            )
            .unwrap();
            assert_eq!(decoded, value);
            let Value::Dict(map) = decoded else {
                unreachable!()
            };
            assert!(matches!(map["blob"], Value::Bytes(_)));
        }
    }
}

#[test]
fn xml_text_and_attribute() {
    let registry = Registry::default();
    for blob in samples() {
        let value = dict(&[(
            "root",
            dict(&[
                ("attrs", dict(&[("sig", Value::Bytes(blob.clone()))])),
                ("value", wrapped(&blob)),
            ]),
        )]);
        let encoded = encode(&registry, &value, Some(Transport::Xml));
        let decoded = from_tytx(&registry, Some(&encoded), Some(Transport::Xml)).unwrap();
        let Value::Dict(decoded) = decoded else {
            unreachable!()
        };
        let Value::Dict(root) = &decoded["root"] else {
            unreachable!()
        };
        assert_eq!(root["attrs"], dict(&[("sig", Value::Bytes(blob.clone()))]));
        assert_eq!(root["value"], wrapped(&blob));
    }
}
