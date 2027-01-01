// Copyright 2026 Softwell S.r.l. - Licensed under Apache License 2.0
//! TimeDelta: the value of the TD suffix (Time Delta / Interval).
//!
//! A TimeDelta has three independent signed integer components: months, days
//! and microseconds. No component is converted into another one: one month is
//! not 30 days, and one day is not 24 hours.
//!
//! Python checks the type and the range of each component in
//! `_check_component`. In Rust the i64 type gives both, so only
//! `parse_timedelta` has a range error.

use std::fmt;

use crate::error::{Error, Result};

/// An immutable interval of months, days and microseconds.
///
/// Two values are equal when all three components are equal. There is no
/// order: one month and 30 days cannot be compared without a calendar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TimeDelta {
    /// Calendar months.
    pub months: i64,
    /// Calendar days.
    pub days: i64,
    /// Elapsed microseconds.
    pub microseconds: i64,
}

impl TimeDelta {
    /// Python `TimeDelta(months, days, microseconds)`.
    pub fn new(months: i64, days: i64, microseconds: i64) -> TimeDelta {
        TimeDelta {
            months,
            days,
            microseconds,
        }
    }
}

impl fmt::Display for TimeDelta {
    /// The TD payload: "months,days,microseconds".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{},{}", self.months, self.days, self.microseconds)
    }
}

/// Python `COMPONENT_PATTERN.fullmatch(part)`: `0|-?[1-9][0-9]{0,18}`.
///
/// The canonical text of one component. No "+", no "-0", no leading zero, no
/// space. A signed 64-bit integer has 19 digits at most.
fn component_pattern_fullmatch(part: &str) -> bool {
    let digits = part.strip_prefix('-').unwrap_or(part);
    part == "0"
        || ((1..=19).contains(&digits.len())
            && !digits.starts_with('0')
            && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Python `_check_component(name, int(part))`: the range check.
fn check_component(name: &str, part: &str) -> Result<i64> {
    part.parse().map_err(|_| {
        Error::ValueError(format!(
            "TimeDelta {name} is out of the signed 64-bit range: {part}"
        ))
    })
}

/// Read a TD payload. Only the canonical text is accepted.
///
/// Errors:
///     ValueError: if the text is not canonical, or a component is out of
///         the signed 64-bit range
pub fn parse_timedelta(s: &str) -> Result<TimeDelta> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 3 || !parts.iter().all(|part| component_pattern_fullmatch(part)) {
        return Err(Error::ValueError(format!(
            "TD payload is not canonical 'months,days,microseconds': '{s}'"
        )));
    }
    Ok(TimeDelta::new(
        check_component("months", parts[0])?,
        check_component("days", parts[1])?,
        check_component("microseconds", parts[2])?,
    ))
}
