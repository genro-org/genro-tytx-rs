// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Tests for the stand-ins of the Python standard library calls.
//!
//! Each expected text is the output of Python 3.12 for the same input.

// 3.14 is a value of the Python test data, not an approximation of pi.
#![allow(clippy::approx_constant)]

mod common;

use common::{naive, utc};
use genro_tytx::pystd::{
    bytes_repr, date_fromisoformat, datetime_fromisoformat, decimal_new, decimal_str, float_repr,
    int_new, str_repr, time_fromisoformat,
};
use genro_tytx::Error;

#[test]
fn decimal_str_follows_python() {
    let cases = [
        ("0.000001", "0.000001"),
        ("0.0000001", "1E-7"),
        ("100.50", "100.50"),
        ("-0.5", "-0.5"),
        ("0.00", "0.00"),
        ("123.4500", "123.4500"),
        ("1.5e1", "15"),
        (" 1.5 ", "1.5"),
        ("1_000", "1000"),
    ];
    for (text, expected) in cases {
        assert_eq!(decimal_str(&decimal_new(text).unwrap()), expected, "{text}");
    }
    assert_eq!(
        decimal_new("abc"),
        Err(Error::InvalidOperation(
            "[<class 'decimal.ConversionSyntax'>]".to_string()
        ))
    );
}

#[test]
fn float_repr_follows_python() {
    let cases = [
        (1e16, "1e+16"),
        (1e-5, "1e-05"),
        (0.0001, "0.0001"),
        (1e15, "1000000000000000.0"),
        (-0.0, "-0.0"),
        (f64::INFINITY, "inf"),
        (5e-324, "5e-324"),
        (1.7976931348623157e308, "1.7976931348623157e+308"),
        (3.14, "3.14"),
    ];
    for (value, expected) in cases {
        assert_eq!(float_repr(value), expected);
    }
}

#[test]
fn int_new_follows_python() {
    assert_eq!(int_new(" 42 "), Ok(42));
    assert_eq!(int_new("-1_000"), Ok(-1000));
    assert_eq!(
        int_new("4.5"),
        Err(Error::ValueError(
            "invalid literal for int() with base 10: '4.5'".to_string()
        ))
    );
}

#[test]
fn repr_follows_python() {
    assert_eq!(str_repr("a'b"), r#""a'b""#);
    assert_eq!(str_repr("a'b\""), r#"'a\'b"'"#);
    assert_eq!(str_repr("\u{0}\u{2028}é"), "'\\x00\\u2028é'");
    assert_eq!(bytes_repr(b"a'\x00\xff"), r#"b"a'\x00\xff""#);
    assert_eq!(
        utc(2025, 1, 15, 10, 30, 0, 5).to_string(),
        "2025-01-15 10:30:00.000005+00:00"
    );
}

#[test]
fn date_fromisoformat_follows_python() {
    let error = |text: &str| Err(Error::ValueError(text.to_string()));
    assert_eq!(
        date_fromisoformat("2025-13-01"),
        error("month must be in 1..12")
    );
    assert_eq!(
        date_fromisoformat("2025-02-30"),
        error("day is out of range for month")
    );
    assert_eq!(
        date_fromisoformat("2025-1-1"),
        error("Invalid isoformat string: '2025-1-1'")
    );
    assert_eq!(
        date_fromisoformat("0000-01-01"),
        error("year 0 is out of range")
    );
    assert!(date_fromisoformat("20250115").is_ok());
}

#[test]
fn time_fromisoformat_follows_python() {
    let error = |text: &str| Err(Error::ValueError(text.to_string()));
    assert_eq!(time_fromisoformat("25:00"), error("hour must be in 0..23"));
    assert_eq!(
        time_fromisoformat("10:61"),
        error("minute must be in 0..59")
    );
    assert_eq!(
        time_fromisoformat("10:30:60"),
        error("second must be in 0..59")
    );
    assert_eq!(
        time_fromisoformat("10:30:45."),
        error("Invalid isoformat string: '10:30:45.'")
    );
    let micro = |text: &str| time_fromisoformat(text).unwrap().to_string();
    assert_eq!(micro("10"), "10:00:00");
    assert_eq!(micro("10:30:45.1"), "10:30:45.100");
    assert_eq!(micro("10:30:45.1234567"), "10:30:45.123456");
    assert_eq!(micro("10:30:45,5"), "10:30:45.500");
    assert_eq!(micro("103045"), "10:30:45");
}

#[test]
fn datetime_fromisoformat_follows_python() {
    assert_eq!(
        datetime_fromisoformat("2025-01-15T10:30:00.5+05:30").unwrap(),
        utc(2025, 1, 15, 5, 0, 0, 500000)
    );
    assert_eq!(
        datetime_fromisoformat("2025-01-15T10:30:00Z").unwrap(),
        utc(2025, 1, 15, 10, 30, 0, 0)
    );
    assert_eq!(
        datetime_fromisoformat("2025-01-15 10:30").unwrap(),
        naive(2025, 1, 15, 10, 30, 0, 0)
    );
    assert_eq!(
        datetime_fromisoformat("20250115T103000").unwrap(),
        naive(2025, 1, 15, 10, 30, 0, 0)
    );
    assert_eq!(
        datetime_fromisoformat("2025-01-15").unwrap(),
        naive(2025, 1, 15, 0, 0, 0, 0)
    );
    assert_eq!(
        datetime_fromisoformat("2025-01-15T25:00"),
        Err(Error::ValueError("hour must be in 0..23".to_string()))
    );
    assert!(matches!(
        datetime_fromisoformat("abc"),
        Err(Error::ValueError(m)) if m == "Invalid isoformat string: 'abc'"
    ));
}
