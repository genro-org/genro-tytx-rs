# genro-tytx-rs

TYTX is a typed text protocol. It carries typed values (Decimal, date, datetime, time, bytes) over JSON, XML, MessagePack and query strings. A suffix marks the type of each value: `"100.50::N"` is a Decimal, `"2025-01-15::D"` is a date.

This crate implements the genro-tytx 0.16.5 protocol in Rust. The [shared XML specification](https://github.com/genro-org/genro-tytx/blob/main/spec/TYTX-SPEC.md#4-xml-format) defines how explicit elements and escaped typed payloads travel inside `tytx_root`. Empty elements decode to empty text, `::NN` represents null and `::NN::T` preserves the literal string `::NN`.

```rust
use genro_tytx::{from_tytx, to_tytx, Encoded, Registry, Value};
use rust_decimal::Decimal;
use std::str::FromStr;

let registry = Registry::default();
let mut data = indexmap::IndexMap::new();
data.insert("price".to_string(), Value::Decimal(Decimal::from_str("100.50")?));
let data = Value::Dict(data);

let wire = to_tytx(&registry, &data, None, false, false, false)?;
assert_eq!(wire, Encoded::from(r#"{"price":"100.50::N"}::JS"#));
assert_eq!(from_tytx(&registry, Some(&wire), None)?, data);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Modules

| Python module | Rust module | Content |
|---|---|---|
| `__init__.py` | `lib.rs` | Re-exports the public API |
| `registry.py` | `registry.rs` | `Registry`, built-in serializers and deserializers, `register_type`, `register_class`, `register_subtype`, `set_subtype_dict`, `get_subtype_dict`, `get_type_entry`, `SUFFIX_PATTERN` |
| `timedelta.py` | `timedelta.rs` | `TimeDelta`, `parse_timedelta` |
| `utils.py` | `utils.rs` | `raw_encode`, `raw_decode`, `walk`, `datetime_equivalent`, `tytx_equivalent` |
| `encode.py` | `encode.rs` | `to_tytx`, `to_tytx_iter`, `json_dumps`, `Transport`, `Encoded` |
| `decode.py` | `decode.rs` | `from_tytx`, `from_tytx_iter`, `json_loads`, `is_string`, `TYTX_MARKER` |
| `msgpack.py` | `msgpack.rs` | `to_msgpack`, `from_msgpack`, `ExtType`, `Timestamp` |
| `qs.py` | `qs.rs` | `to_qs`, `from_qs` |
| `xml.py` | `xml.rs` | `to_xml`, `from_xml`, `from_xmlnode`, `Element`, `tostring`, `fromstring` |

Three modules have no Python counterpart:

- `value.rs`: `Value`, the Rust stand-in for the dynamic Python values, and `TypeKey`, the stand-in for a Python type object. `Display` gives Python `str()`, `Value::repr` gives Python `repr()`, `PartialEq` gives Python `==`.
- `error.rs`: `Error`. Each variant names the Python exception class.
- `pystd.rs`: the Python standard library calls of the reference (`Decimal(s)`, `str(Decimal)`, `repr(float)`, `int(s)`, `float(s)`, `fromisoformat`, `isoformat`, `b64encode`, `b64decode(validate=True)`).

## API

The Python module-level registry dictionaries are fields of `Registry`. There is no global state. `Registry::default()` holds the built-in types. A function that reads the registry takes `&Registry` as its first argument. A function that changes it takes `&mut Registry`.

- `to_tytx(registry, value, transport, raw, qs, force_suffix) -> Result<Encoded>`
- `from_tytx(registry, data, transport) -> Result<Value>`
- `to_tytx_iter(registry, records) -> impl Iterator<Item = Result<Value>>`
- `from_tytx_iter(registry, records) -> impl Iterator<Item = Result<Value>>`
- `json_dumps(data) -> Result<Vec<u8>>`, `json_loads(data) -> Result<Value>`
- `to_xml`, `from_xml`, `to_msgpack`, `from_msgpack`, `to_qs`, `from_qs`
- `register_type(registry, cls, suffix, serializer, deserializer, json_native)`
- `register_class::<T: TytxClass>(registry)`
- `register_subtype(registry, suffix, cls, name)`, `set_subtype_dict`, `get_subtype_dict`

`transport` is `Option<Transport>`: `None`, `Some(Transport::Json)`, `Some(Transport::Xml)` or `Some(Transport::Msgpack)`. `Encoded` is Python `str | bytes`.

A serializer is `Fn(&Registry, &Value) -> Result<String>`. A deserializer is `Fn(&Registry, &str) -> Result<Value>`. A Python hook reads the module-level registry and can raise. A Rust hook gets the registry as its first argument and returns a Result. The error of a serializer goes up through `to_tytx` for every transport, through `to_qs` and through each item of `to_tytx_iter`.

A custom type is a Rust type. `TypeKey::of::<T>()` identifies it in the registry. `Value::custom(object)` wraps an instance. `register_class` takes a type that implements `TytxClass`. The trait methods map to the Python class attributes `__tytx_suffix__`, `to_tytx`, `from_tytx` and `__tytx_json_native__`.

## Differences from Python

- `Value::Int` is an i64. Python int has no size limit. A larger integer on the wire is a ValueError.
- `Value::DateTime` holds an aware datetime in UTC. The UTC offset of a decoded datetime is not kept. Python keeps it. The TYTX wire is the same, because TYTX writes datetimes in UTC. The raw JSON path (`raw=true`, `json_dumps`) writes `+00:00` where Python writes the original offset.
- `TimeDelta` holds i64 components. Python and JavaScript check the same range when they create a value, and Rust needs no check.
- `Value::Time` has no UTC offset. A time text with an offset is a ValueError. Python returns an aware time.
- `Value::Decimal` is a rust_decimal. It has no positive exponent, no NaN, no Infinity, no negative zero, and at most 28 decimal places. Python `Decimal("1E+2")` writes `1E+2`; Rust writes `100`.
- Python finds a registered ancestor class through `__mro__` when the exact type is not registered. Rust types have no ancestors. Only the exact-type lookup is translated.
- A custom value is never JSON-native. With `json_native=true` and no `force_suffix`, the JSON encoder refuses it. Python writes a `str` or `int` subclass natively.
- Custom values compare by identity (Python `is`), not by `__eq__`.
- `str()` of a custom value is `<Name object>`. Python writes the module and the memory address.
- The subtype dictionary stores a `TypeKey`. Python stores the class object.
- `register_class` does not return the class: Rust has no decorators. The trait makes every hook present, so the Python AttributeError for a missing hook does not occur.
- A built-in serializer that gets a value of another type returns a TypeError. Python raises the error of the missing method.
- `TytxClass::to_tytx` returns a `String` and cannot fail. A Python `to_tytx` method can raise. Use `register_type` for a serializer that can fail.
- `to_tytx_iter` and `from_tytx_iter` translate only the sync form. Python also accepts an async source and then gives an async iterator.
- Python picks orjson or the stdlib json module (`HAS_ORJSON`, `USE_ORJSON`, `use_orjson`). Rust has one JSON engine. Its output equals the orjson output: compact separators, non-ASCII characters left unescaped, floats such as `1e16` and `0.00001`. The stdlib json module writes `1e+16` and `1e-05` for these floats.
- `Transport` is an enum. The Python "Unknown transport" ValueError does not occur.
- `from_msgpack` raises ValueError for an unknown extension type code. Python returns a `msgpack.ExtType` value. It also raises ValueError for a `bytes` map key, which Python accepts.
- `fromisoformat` does not accept ISO week dates (`2025-W03-1`).
- JSON parse errors (serde_json), XML parse errors (roxmltree) and invalid UTF-8 errors have other texts than in Python. The other error texts are identical.
- Python `repr()` of a non-printable Unicode character is translated for control characters, separators and the common format characters only.

## Verification

Run the checks of the CI workflow:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo publish --dry-run
```

`tests/python_oracle.rs` compares the Rust output with the Python output for every transport, raw mode, query string mode and error case. `tests/data/generate_python_oracle.py` writes the Python output to `tests/data/python_oracle.json`. Use the Python sources with the XML corrections for #73 to regenerate it:

```sh
PYTHONPATH=../genro-tytx/src python3 tests/data/generate_python_oracle.py
```

`tests/cross_language.rs` reads the cross-language dataset of the Python repository. `tests/cross_language_data/` is a copy of it. The JSON files match the 0.16.4 encoder byte for byte. The MessagePack and XML files come from an older encoder. The test checks how 0.16.4 decodes them.

`tests/test_timedelta.rs` reads `tests/data/td_fixtures.json`, a copy of `test-cross-language/td_fixtures.json` of the Python repository. `examples/td_echo.rs` decodes and encodes again the documents on stdin. The Python test `tests/test_timedelta_cross.py` runs it when `TYTX_RS_ECHO` names the program.

The other tests translate the Python unit tests in `tests/`.

## License

Apache License 2.0. See `LICENSE` and `NOTICE`.
