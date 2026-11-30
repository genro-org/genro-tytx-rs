// Copyright 2025 Softwell S.r.l. - Licensed under Apache License 2.0
//! Rust stand-ins for the Python standard library calls of the reference.
//!
//! The reference calls `Decimal(s)`, `str(Decimal)`, `repr(float)`,
//! `int(s)`, `float(s)`, `date.fromisoformat`, `time.fromisoformat`,
//! `datetime.fromisoformat`, `isoformat`, `base64.b64encode` and
//! `base64.b64decode(validate=True)`. Python has these in its standard
//! library. Rust does not, so this module holds one function for each call.
//! Each function names the Python call it stands for.

use base64::Engine;
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc};
use rust_decimal::Decimal;

use crate::error::{Error, Result};
use crate::value::Value;

// =============================================================================
// NUMBERS
// =============================================================================

/// Python numeric literals accept one "_" between two digits (PEP 515).
/// Returns the text without the underscores, or None for a misplaced "_".
fn strip_underscores(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, c) in chars.iter().enumerate() {
        if *c == '_' {
            let before = i > 0 && chars[i - 1].is_ascii_digit();
            let after = chars.get(i + 1).is_some_and(|n| n.is_ascii_digit());
            if !(before && after) {
                return None;
            }
            continue;
        }
        out.push(*c);
    }
    Some(out)
}

/// Python `Decimal(s)`.
///
/// rust_decimal has no positive exponent, no NaN and no Infinity, and keeps
/// at most 28 decimal places: "1E+2" becomes 100, "NaN" is an error.
pub fn decimal_new(s: &str) -> Result<Decimal> {
    let conversion_syntax =
        || Error::InvalidOperation("[<class 'decimal.ConversionSyntax'>]".to_string());
    let text = strip_underscores(s.trim()).ok_or_else(conversion_syntax)?;
    let parsed = if text.contains(['e', 'E']) {
        Decimal::from_scientific(&text)
    } else {
        Decimal::from_str_exact(&text)
    };
    parsed.map_err(|_| conversion_syntax())
}

/// Python `str(Decimal)`: the `__str__` algorithm of the decimal module
/// (scientific notation when the adjusted exponent is below -6).
pub fn decimal_str(d: &Decimal) -> String {
    let sign = if d.is_sign_negative() { "-" } else { "" };
    let digits = d.mantissa().unsigned_abs().to_string();
    let exp = -i64::from(d.scale());
    let leftdigits = exp + digits.len() as i64;
    let dotplace = if exp <= 0 && leftdigits > -6 {
        leftdigits
    } else {
        1
    };
    let (intpart, fracpart) = if dotplace <= 0 {
        (
            "0".to_string(),
            format!(".{}{}", "0".repeat((-dotplace) as usize), digits),
        )
    } else if dotplace >= digits.len() as i64 {
        (
            format!("{}{}", digits, "0".repeat(dotplace as usize - digits.len())),
            String::new(),
        )
    } else {
        (
            digits[..dotplace as usize].to_string(),
            format!(".{}", &digits[dotplace as usize..]),
        )
    };
    let exp_str = if leftdigits == dotplace {
        String::new()
    } else {
        format!("E{:+}", leftdigits - dotplace)
    };
    format!("{sign}{intpart}{fracpart}{exp_str}")
}

/// Python `int(s)` with base 10.
///
/// The result is an i64: Python int has no size limit.
pub fn int_new(s: &str) -> Result<i64> {
    let invalid = || {
        Error::ValueError(format!(
            "invalid literal for int() with base 10: {}",
            str_repr(s)
        ))
    };
    let text = strip_underscores(s.trim()).ok_or_else(invalid)?;
    let body = text.strip_prefix(['+', '-']).unwrap_or(&text);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid());
    }
    text.parse::<i64>()
        .map_err(|_| Error::ValueError(format!("int value {text} is out of the i64 range")))
}

/// Python `float(s)`.
pub fn float_new(s: &str) -> Result<f64> {
    let invalid = || {
        Error::ValueError(format!(
            "could not convert string to float: {}",
            str_repr(s)
        ))
    };
    let text = strip_underscores(s.trim()).ok_or_else(invalid)?;
    text.parse::<f64>().map_err(|_| invalid())
}

/// The shortest decimal digits that give back `f` (Python `_Py_dg_dtoa`
/// mode 0). Returns the digits and the exponent of the first digit.
/// `f` must be finite and not negative.
pub(crate) fn dtoa_shortest(f: f64) -> (String, i32) {
    let text = format!("{f:e}");
    let (mantissa, exp) = text
        .split_once('e')
        .expect("LowerExp output always has an exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    (
        digits,
        exp.parse().expect("LowerExp exponent is an integer"),
    )
}

/// Fixed notation of shortest digits with the decimal point at `decpt`.
/// Python `format_float_short` adds ".0" to an integral value.
pub(crate) fn fixed_notation(digits: &str, decpt: i32) -> String {
    if decpt <= 0 {
        format!("0.{}{}", "0".repeat((-decpt) as usize), digits)
    } else if decpt as usize >= digits.len() {
        format!("{}{}.0", digits, "0".repeat(decpt as usize - digits.len()))
    } else {
        format!(
            "{}.{}",
            &digits[..decpt as usize],
            &digits[decpt as usize..]
        )
    }
}

/// Python `repr(float)` and `str(float)`.
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".to_string();
    }
    let sign = if f.is_sign_negative() { "-" } else { "" };
    if f.is_infinite() {
        return format!("{sign}inf");
    }
    let (digits, exp) = dtoa_shortest(f.abs());
    let decpt = exp + 1;
    if -4 < decpt && decpt <= 16 {
        return format!("{sign}{}", fixed_notation(&digits, decpt));
    }
    let mantissa = if digits.len() > 1 {
        format!("{}.{}", &digits[..1], &digits[1..])
    } else {
        digits.clone()
    };
    let exp_sign = if exp < 0 { '-' } else { '+' };
    format!("{sign}{mantissa}e{exp_sign}{:02}", exp.abs())
}

// =============================================================================
// REPR
// =============================================================================

/// Python `str.isprintable` for one character, for the characters that
/// matter in practice: control characters, separators other than the
/// space, and the common format characters.
fn is_printable(c: char) -> bool {
    !(c.is_control()
        || matches!(c,
            '\u{a0}' | '\u{ad}' | '\u{1680}' | '\u{2000}'..='\u{200f}'
            | '\u{2028}'..='\u{202f}' | '\u{205f}'..='\u{2064}' | '\u{3000}'
            | '\u{feff}' | '\u{e000}'..='\u{f8ff}'))
}

/// Python `repr(str)`.
pub fn str_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if !is_printable(c) => {
                let code = c as u32;
                if code < 0x100 {
                    out.push_str(&format!("\\x{code:02x}"));
                } else if code < 0x10000 {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    out.push_str(&format!("\\U{code:08x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// Python `repr(bytes)`, which is also `str(bytes)`.
pub fn bytes_repr(b: &[u8]) -> String {
    let quote = if b.contains(&b'\'') && !b.contains(&b'"') {
        b'"'
    } else {
        b'\''
    };
    let mut out = String::with_capacity(b.len() + 3);
    out.push('b');
    out.push(quote as char);
    for &c in b {
        match c {
            b'\\' => out.push_str("\\\\"),
            b'\t' => out.push_str("\\t"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            c if c == quote => {
                out.push('\\');
                out.push(c as char);
            }
            c if !(0x20..0x7f).contains(&c) => out.push_str(&format!("\\x{c:02x}")),
            c => out.push(c as char),
        }
    }
    out.push(quote as char);
    out
}

// =============================================================================
// ISOFORMAT
// =============================================================================

/// Python `date.isoformat()`.
pub fn date_isoformat(d: &NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// Python `time.isoformat(timespec=...)` for a naive time.
/// `timespec` is "auto" or "milliseconds", the two values the reference uses.
pub fn time_isoformat(t: &NaiveTime, timespec: &str) -> String {
    let base = format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second());
    let microsecond = t.nanosecond() / 1000;
    match timespec {
        "auto" if microsecond == 0 => base,
        "auto" => format!("{base}.{microsecond:06}"),
        "milliseconds" => format!("{base}.{:03}", microsecond / 1000),
        other => panic!("timespec {other:?} is not used by TYTX"),
    }
}

/// Python `datetime.isoformat(sep, timespec)` for the naive part of a
/// datetime. An aware caller adds the UTC offset after it.
pub fn datetime_isoformat(dt: &NaiveDateTime, sep: char, timespec: &str) -> String {
    format!(
        "{}{}{}",
        date_isoformat(&dt.date()),
        sep,
        time_isoformat(&dt.time(), timespec)
    )
}

fn invalid_isoformat(s: &str) -> Error {
    Error::ValueError(format!("Invalid isoformat string: {}", str_repr(s)))
}

/// `n` ASCII digits at `pos`, as a number.
fn digits(b: &[u8], pos: usize, n: usize) -> Option<u32> {
    let part = b.get(pos..pos + n)?;
    if !part.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(part.iter().fold(0, |acc, c| acc * 10 + u32::from(c - b'0')))
}

/// The date part: "YYYY-MM-DD" or "YYYYMMDD".
fn parse_isoformat_date(b: &[u8]) -> Option<(u32, u32, u32)> {
    if b.len() == 10 && b[4] == b'-' && b[7] == b'-' {
        return Some((digits(b, 0, 4)?, digits(b, 5, 2)?, digits(b, 8, 2)?));
    }
    if b.len() == 8 {
        return Some((digits(b, 0, 4)?, digits(b, 4, 2)?, digits(b, 6, 2)?));
    }
    None
}

/// The time part: "HH[:MM[:SS[.f...]]]" or "HH[MM[SS[.f...]]]".
/// Returns hour, minute, second and microsecond.
fn parse_isoformat_time(b: &[u8]) -> Option<(u32, u32, u32, u32)> {
    let hour = digits(b, 0, 2)?;
    let mut pos = 2;
    if pos == b.len() {
        return Some((hour, 0, 0, 0));
    }
    let has_sep = b[pos] == b':';
    if has_sep {
        pos += 1;
    }
    let minute = digits(b, pos, 2)?;
    pos += 2;
    if pos == b.len() {
        return Some((hour, minute, 0, 0));
    }
    if has_sep {
        if b[pos] != b':' {
            return None;
        }
        pos += 1;
    }
    let second = digits(b, pos, 2)?;
    pos += 2;
    if pos == b.len() {
        return Some((hour, minute, second, 0));
    }
    if b[pos] != b'.' && b[pos] != b',' {
        return None;
    }
    let fraction = &b[pos + 1..];
    if fraction.is_empty() || !fraction.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let microsecond = (0..6).fold(0, |acc, i| {
        acc * 10 + fraction.get(i).map_or(0, |c| u32::from(c - b'0'))
    });
    Some((hour, minute, second, microsecond))
}

/// Python `date(year, month, day)`: the range checks and their messages.
fn new_date(year: u32, month: u32, day: u32) -> Result<NaiveDate> {
    if !(1..=9999).contains(&year) {
        return Err(Error::ValueError(format!("year {year} is out of range")));
    }
    if !(1..=12).contains(&month) {
        return Err(Error::ValueError("month must be in 1..12".to_string()));
    }
    NaiveDate::from_ymd_opt(year as i32, month, day)
        .ok_or_else(|| Error::ValueError("day is out of range for month".to_string()))
}

/// Python `time(hour, minute, second, microsecond)`: the range checks.
fn new_time(hour: u32, minute: u32, second: u32, microsecond: u32) -> Result<NaiveTime> {
    if hour > 23 {
        return Err(Error::ValueError("hour must be in 0..23".to_string()));
    }
    if minute > 59 {
        return Err(Error::ValueError("minute must be in 0..59".to_string()));
    }
    if second > 59 {
        return Err(Error::ValueError("second must be in 0..59".to_string()));
    }
    Ok(
        NaiveTime::from_hms_micro_opt(hour, minute, second, microsecond)
            .expect("components are checked above"),
    )
}

/// Python `date.fromisoformat(s)`.
///
/// ISO week dates ("2025-W03-1") are not accepted.
pub fn date_fromisoformat(s: &str) -> Result<NaiveDate> {
    let (year, month, day) =
        parse_isoformat_date(s.as_bytes()).ok_or_else(|| invalid_isoformat(s))?;
    new_date(year, month, day)
}

/// Python `time.fromisoformat(s)`.
///
/// A time with a UTC offset is an error: NaiveTime has no offset, while
/// Python returns an aware time.
pub fn time_fromisoformat(s: &str) -> Result<NaiveTime> {
    let (hour, minute, second, microsecond) =
        parse_isoformat_time(s.as_bytes()).ok_or_else(|| invalid_isoformat(s))?;
    new_time(hour, minute, second, microsecond)
}

/// Python `datetime.fromisoformat(s)`.
///
/// Returns `Value::NaiveDateTime` when the text has no UTC offset, and
/// `Value::DateTime` (converted to UTC) when it has one.
pub fn datetime_fromisoformat(s: &str) -> Result<Value> {
    let b = s.as_bytes();
    let date_len = if b.len() > 4 && b[4] == b'-' { 10 } else { 8 };
    let date_part = b.get(..date_len).ok_or_else(|| invalid_isoformat(s))?;
    let (year, month, day) = parse_isoformat_date(date_part).ok_or_else(|| invalid_isoformat(s))?;
    let rest = &s[date_len..];
    let Some(sep) = rest.chars().next() else {
        let date = new_date(year, month, day)?;
        return Ok(Value::NaiveDateTime(date.and_time(NaiveTime::MIN)));
    };
    let time_text = &rest[sep.len_utf8()..];
    let (time_part, offset_part) = match time_text.find(['+', '-', 'Z']) {
        Some(i) => (&time_text[..i], Some(&time_text[i..])),
        None => (time_text, None),
    };
    let (hour, minute, second, microsecond) =
        parse_isoformat_time(time_part.as_bytes()).ok_or_else(|| invalid_isoformat(s))?;
    let offset = match offset_part {
        None => None,
        Some("Z") => Some(Duration::zero()),
        Some(text) => {
            let (oh, om, os, ous) =
                parse_isoformat_time(&text.as_bytes()[1..]).ok_or_else(|| invalid_isoformat(s))?;
            let size = Duration::hours(i64::from(oh))
                + Duration::minutes(i64::from(om))
                + Duration::seconds(i64::from(os))
                + Duration::microseconds(i64::from(ous));
            Some(if text.starts_with('-') { -size } else { size })
        }
    };
    let date = new_date(year, month, day)?;
    let naive = date.and_time(new_time(hour, minute, second, microsecond)?);
    Ok(match offset {
        None => Value::NaiveDateTime(naive),
        Some(offset) => Value::DateTime(Utc.from_utc_datetime(&(naive - offset))),
    })
}

// =============================================================================
// BASE64
// =============================================================================

/// Python `base64.b64encode(v).decode("ascii")`.
pub fn b64encode(v: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(v)
}

/// Python `base64.b64decode(s, validate=True)`: the strict mode of
/// `binascii.a2b_base64`, with its error messages.
pub fn b64decode_validate(s: &str) -> Result<Vec<u8>> {
    let error = |message: &str| Error::BinasciiError(message.to_string());
    let data = s.as_bytes();
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let mut quad_pos = 0;
    let mut left_char: u8 = 0;
    let mut pads = 0;
    let mut padding_started = false;
    for (i, &c) in data.iter().enumerate() {
        if c == b'=' {
            padding_started = true;
            if quad_pos == 0 {
                return Err(error(if i == 0 {
                    "Leading padding not allowed"
                } else {
                    "Excess padding not allowed"
                }));
            }
            if quad_pos >= 2 {
                pads += 1;
                if quad_pos + pads >= 4 {
                    if i + 1 < data.len() {
                        return Err(error("Excess data after padding"));
                    }
                    return Ok(out);
                }
            }
            continue;
        }
        let this_ch = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(error("Only base64 data is allowed")),
        };
        if padding_started {
            return Err(error("Discontinuous padding not allowed"));
        }
        pads = 0;
        match quad_pos {
            0 => {
                quad_pos = 1;
                left_char = this_ch;
            }
            1 => {
                quad_pos = 2;
                out.push((left_char << 2) | (this_ch >> 4));
                left_char = this_ch & 0x0f;
            }
            2 => {
                quad_pos = 3;
                out.push((left_char << 4) | (this_ch >> 2));
                left_char = this_ch & 0x03;
            }
            _ => {
                quad_pos = 0;
                out.push((left_char << 6) | this_ch);
                left_char = 0;
            }
        }
    }
    match quad_pos {
        0 => Ok(out),
        1 => Err(Error::BinasciiError(format!(
            "Invalid base64-encoded string: number of data characters ({}) cannot be 1 more than a multiple of 4",
            out.len() / 3 * 4 + 1
        ))),
        _ => Err(error("Incorrect padding")),
    }
}
