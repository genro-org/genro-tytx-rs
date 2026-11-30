// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Parity with Python genro-tytx 0.16.4, byte for byte.
//!
//! tests/data/python_oracle.json holds the Python output for each case:
//! every transport, raw, qs, force_suffix, json_dumps, to_tytx_iter, the
//! decoded value of each round trip, and the exception text of each error.
//! tests/data/generate_python_oracle.py writes the file.

mod common;

use common::{build, error_name};
use genro_tytx::{
    from_tytx, json_dumps, to_tytx, to_tytx_iter, Encoded, Error, Registry, Transport, Value,
};

/// The Python outcome of an encoder as text: "ok:<str>", "hex:<bytes>"
/// or "error:<Class>:<message>".
fn expected_encoded(outcome: &serde_json::Value) -> String {
    if let Some(ok) = outcome.get("ok") {
        return format!("ok:{}", ok.as_str().unwrap());
    }
    if let Some(hex) = outcome.get("hex") {
        return format!("hex:{}", hex.as_str().unwrap());
    }
    expected_error(outcome)
}

fn expected_error(outcome: &serde_json::Value) -> String {
    let error = outcome["error"].as_array().unwrap();
    format!(
        "error:{}:{}",
        error[0].as_str().unwrap(),
        error[1].as_str().unwrap()
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn actual_encoded(result: Result<Encoded, Error>) -> String {
    match result {
        Ok(Encoded::Str(s)) => format!("ok:{s}"),
        Ok(Encoded::Bytes(b)) => format!("hex:{}", hex(&b)),
        Err(e) => format!("error:{}:{}", error_name(&e), e),
    }
}

fn roundtrip(
    registry: &Registry,
    value: &Value,
    transport: Option<Transport>,
) -> Result<Value, Error> {
    let encoded = to_tytx(registry, value, transport, false, false, false)?;
    from_tytx(registry, Some(&encoded), transport)
}

/// Fields where the Rust output differs from Python on purpose. Each entry
/// names the case by the repr of its value, the field, and the documented
/// difference.
const KNOWN_DIFFERENCES: &[(&str, &str, &str)] = &[
    (
        "datetime.datetime(2025, 1, 15, 10, 30, tzinfo=datetime.timezone.utc)",
        "raw_json",
        "Value::DateTime holds UTC: the +01:00 offset of the Python value is not kept",
    ),
    (
        "datetime.datetime(2025, 1, 15, 10, 30, tzinfo=datetime.timezone.utc)",
        "json_dumps",
        "Value::DateTime holds UTC: the +01:00 offset of the Python value is not kept",
    ),
];

#[test]
fn rust_output_equals_python_output() {
    let text = include_str!("data/python_oracle.json");
    let oracle: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(oracle["python_version"], "0.16.4");
    let registry = Registry::default();
    let r = &registry;
    let mut failures = Vec::new();
    let mut known = 0;
    for (index, case) in oracle["cases"].as_array().unwrap().iter().enumerate() {
        let value = build(&case["value"]);
        let value_repr = format!("{value:?}");
        let mut report = |field: &str, python: String, rust: String| {
            if KNOWN_DIFFERENCES
                .iter()
                .any(|(v, f, _)| *v == value_repr && *f == field)
            {
                known += 1;
                return;
            }
            failures.push(format!(
                "case {index} {field}\n  value:  {value_repr}\n  python: {python}\n  rust:   {rust}"
            ));
        };
        // Encoders: the wire text, byte for byte.
        let encoders: Vec<(&str, Result<Encoded, Error>)> = vec![
            ("json_none", to_tytx(r, &value, None, false, false, false)),
            (
                "json",
                to_tytx(r, &value, Some(Transport::Json), false, false, false),
            ),
            (
                "xml",
                to_tytx(r, &value, Some(Transport::Xml), false, false, false),
            ),
            (
                "msgpack",
                to_tytx(r, &value, Some(Transport::Msgpack), false, false, false),
            ),
            ("raw_json", to_tytx(r, &value, None, true, false, false)),
            (
                "raw_msgpack",
                to_tytx(r, &value, Some(Transport::Msgpack), true, false, false),
            ),
            ("qs", to_tytx(r, &value, None, false, true, false)),
            ("force_suffix", to_tytx(r, &value, None, false, false, true)),
            ("json_dumps", json_dumps(&value).map(Encoded::Bytes)),
        ];
        for (field, result) in encoders {
            let python = expected_encoded(&case[field]);
            let rust = actual_encoded(result);
            if python != rust {
                report(field, python, rust);
            }
        }
        // Decoders: the decoded value, compared with Python ==.
        let mut decoders: Vec<(&str, Result<Value, Error>)> = vec![
            (
                "iter",
                Ok(to_tytx_iter(r, vec![value.clone()]).next().unwrap()),
            ),
            ("decoded_json_none", roundtrip(r, &value, None)),
            ("decoded_json", roundtrip(r, &value, Some(Transport::Json))),
            ("decoded_xml", roundtrip(r, &value, Some(Transport::Xml))),
            (
                "decoded_msgpack",
                roundtrip(r, &value, Some(Transport::Msgpack)),
            ),
        ];
        if case.get("decoded_qs").is_some() {
            decoders.push((
                "decoded_qs",
                to_tytx(r, &value, None, false, true, false)
                    .and_then(|e| from_tytx(r, Some(&e), None)),
            ));
        }
        for (field, result) in decoders {
            let outcome = &case[field];
            let equal = match (&result, outcome.get("ok")) {
                (Ok(rust), Some(python)) => *rust == build(python),
                (Err(e), None) => {
                    expected_error(outcome) == format!("error:{}:{}", error_name(e), e)
                }
                _ => false,
            };
            if !equal {
                let python = match outcome.get("ok") {
                    Some(ok) => format!("{:?}", build(ok)),
                    None => expected_error(outcome),
                };
                let rust = match result {
                    Ok(v) => format!("{v:?}"),
                    Err(e) => format!("error:{}:{}", error_name(&e), e),
                };
                report(field, python, rust);
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(known, KNOWN_DIFFERENCES.len());
}
