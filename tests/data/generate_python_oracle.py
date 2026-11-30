# Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
"""Write python_oracle.json: the wire output of Python genro-tytx for each case.

Run it with the Python package on the path:

    PYTHONPATH=<genro-tytx>/src python3 tests/data/generate_python_oracle.py

The Rust test tests/python_oracle.rs reads the file and compares the Rust
output with it, byte for byte. Typed values are written as
{"_type": <name>, "value": <text>}, the convention of expected.json.
"""

import base64
import json
from datetime import date, datetime, time, timedelta, timezone
from decimal import Decimal
from pathlib import Path

import genro_tytx
from genro_tytx import from_tytx, json_dumps, to_tytx, to_tytx_iter

UTC = timezone.utc

CASES = [
    1, -5, 0, 2**40, True, False, None,
    3.14, 1e16, 1e-7, 1e-5, 0.0, -0.0, 123000000.0, 0.1,
    "", "hello", "àè😀", "line\nbreak\t\"q\"\\", "\x01\x7f", "42", "x::N", "a::b", '"q"',
    Decimal("100.50"), Decimal("0"), Decimal("-999.99"), Decimal("0.0000001"),
    Decimal("123456.789012"),
    date(2025, 1, 15), date(1, 1, 1),
    datetime(2025, 1, 15, 10, 30), datetime(2025, 1, 15, 10, 30, 0, 123456),
    datetime(2025, 1, 15, 10, 30, tzinfo=UTC),
    datetime(2025, 1, 15, 11, 30, tzinfo=timezone(timedelta(hours=1))),
    datetime(1969, 12, 31, 23, 59, 59, 500000, tzinfo=UTC),
    datetime(2025, 1, 15, 10, 30, 0, 1000, tzinfo=UTC),
    datetime(2600, 1, 1, tzinfo=UTC),
    time(10, 30), time(10, 30, 45, 123456), time(0, 0),
    b"", b"\x00ab", bytes(range(256)),
    [], {}, [1, "a", True, None, 2.5],
    {"a": 1, "b": [Decimal("1.1"), {"c": date(2025, 6, 15)}], "z": None},
    {"price": Decimal("999.99"), "at": datetime(2025, 6, 15, 14, 30, tzinfo=UTC),
     "t": time(8, 0), "s": "è", "n": 200, "neg": -129, "big": 70000},
    {"root": {"attrs": {"id": 123, "s": "x<&>\"\n\t", "d": Decimal("1.5"), "b": True,
                        "f": 3.14, "n": None, "l": [1, Decimal("2")]},
              "value": "a<b&c>"}},
    {"root": {"value": [{"item": {"value": "a"}}, {"item": {"attrs": {}, "value": Decimal("2")}}]}},
    {"root": {"value": []}},
    {"root": {"value": [{"item": {"value": 1}}, 5]}},
    {"root": {"value": None}},
    {"root": {"value": {"child": {"value": "x"}}}},
    {"root": {"attrs": {"a": "1"}, "value": [1, 2, 3]}},
    {"alfa": 33, "date": date(2025, 12, 14), "s": "txt", "f": 1.5, "b": True, "n": None,
     "d": Decimal("1.50"), "nested": {"k": 1}},
    ["alfa", "beta", "gamma"],
    [1, 2.5, None, True, "x", Decimal("3")],
]


def spec(v):
    """A value in the expected.json convention."""
    if isinstance(v, bool) or v is None or isinstance(v, (int, float, str)):
        return v
    if isinstance(v, Decimal):
        return {"_type": "Decimal", "value": str(v)}
    if isinstance(v, datetime):
        if v.tzinfo is None:
            return {"_type": "datetime_naive", "value": v.isoformat()}
        return {"_type": "datetime", "value": v.isoformat()}
    if isinstance(v, date):
        return {"_type": "date", "value": v.isoformat()}
    if isinstance(v, time):
        return {"_type": "time", "value": v.isoformat()}
    if isinstance(v, bytes):
        return {"_type": "bytes", "value": base64.b64encode(v).decode("ascii")}
    if isinstance(v, list):
        return [spec(x) for x in v]
    if isinstance(v, dict):
        return {k: spec(x) for k, x in v.items()}
    raise TypeError(type(v))


def outcome(fn):
    try:
        result = fn()
    except Exception as e:  # noqa: BLE001
        name = type(e).__name__
        if name == "JSONEncodeError":
            name = "TypeError"
        return {"error": [name, str(e)]}
    if isinstance(result, bytes):
        return {"hex": result.hex()}
    return {"ok": result}


def roundtrip(value, transport):
    encoded = to_tytx(value, transport)
    return spec(from_tytx(encoded, transport))


def main():
    rows = []
    for value in CASES:
        row = {"value": spec(value)}
        row["json_none"] = outcome(lambda: to_tytx(value))
        row["json"] = outcome(lambda: to_tytx(value, "json"))
        row["xml"] = outcome(lambda: to_tytx(value, "xml"))
        row["msgpack"] = outcome(lambda: to_tytx(value, "msgpack"))
        row["raw_json"] = outcome(lambda: to_tytx(value, raw=True))
        row["raw_msgpack"] = outcome(lambda: to_tytx(value, "msgpack", raw=True))
        row["qs"] = outcome(lambda: to_tytx(value, qs=True))
        row["force_suffix"] = outcome(lambda: to_tytx(value, _force_suffix=True))
        row["json_dumps"] = outcome(lambda: json_dumps(value))
        row["iter"] = outcome(lambda: spec(next(to_tytx_iter([value]))))
        for transport in ("json_none", "json", "xml", "msgpack"):
            name = None if transport == "json_none" else transport
            row[f"decoded_{transport}"] = outcome(lambda: spec(roundtrip(value, name)))
        if isinstance(value, (dict, list)):
            row["decoded_qs"] = outcome(lambda: spec(from_tytx(to_tytx(value, qs=True))))
        rows.append(row)
    out = {"python_version": genro_tytx.__version__, "cases": rows}
    path = Path(__file__).parent / "python_oracle.json"
    path.write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"Wrote {len(rows)} cases to {path}")


if __name__ == "__main__":
    main()
