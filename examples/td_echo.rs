// Copyright 2026 Softwell S.r.l. - Licensed under Apache License 2.0
//! Decode and encode again each document read from stdin.
//!
//! One JSON object per line: {"transport": "json"|"xml"|"msgpack", "wire": text}.
//! A MessagePack wire is hexadecimal. The output has the same form.
//! test-cross-language/td_echo.py and td_echo.js of genro-tytx are the same program.

use std::error::Error;
use std::io::BufRead;

use genro_tytx::{from_tytx, to_tytx, Encoded, Registry, Transport};

fn echo(
    registry: &Registry,
    request: &serde_json::Value,
) -> Result<serde_json::Value, Box<dyn Error>> {
    let name = request["transport"].as_str().ok_or("no transport")?;
    let wire = request["wire"].as_str().ok_or("no wire")?;
    let (transport, encoded) = match name {
        "json" => (Transport::Json, Encoded::from(wire)),
        "xml" => (Transport::Xml, Encoded::from(wire)),
        "msgpack" => {
            let bytes: Result<Vec<u8>, _> = (0..wire.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&wire[i..i + 2], 16))
                .collect();
            (Transport::Msgpack, Encoded::from(bytes?))
        }
        other => return Err(format!("Unknown transport: {other}").into()),
    };
    let value = from_tytx(registry, Some(&encoded), Some(transport))?;
    let result = match to_tytx(registry, &value, Some(transport), false, false, false)? {
        Encoded::Str(s) => s,
        Encoded::Bytes(b) => b.iter().map(|b| format!("{b:02x}")).collect(),
    };
    Ok(serde_json::json!({"transport": name, "wire": result}))
}

fn main() -> Result<(), Box<dyn Error>> {
    let registry = Registry::default();
    for line in std::io::stdin().lock().lines() {
        println!("{}", echo(&registry, &serde_json::from_str(&line?)?)?);
    }
    Ok(())
}
