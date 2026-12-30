//! A change's time: RFC 3339, to the nanosecond, compared as an instant.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Seconds since the Unix epoch and the nanoseconds after them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant {
    pub seconds: i64,
    pub nanos: u32,
}

/// The seconds of 0001-01-01T00:00:00Z, which Go's `time.Time` has for no time.
const NO_TIME: i64 = -62_135_596_800;

/// The seconds of the first and of the last time that RFC 3339 can say in UTC.
const FIRST: i64 = -62_167_219_200;
const LAST: i64 = 253_402_300_799;

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let index = (5 * of_year + 2) / 153;
    let month = if index < 10 { index + 3 } else { index - 9 };
    (
        year + era * 400 + i64::from(month <= 2),
        month,
        of_year - (153 * index + 2) / 5 + 1,
    )
}

fn days_in(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl<'de> Deserialize<'de> for Instant {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom("this is no time"))
    }
}

impl Serialize for Instant {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.rfc3339())
    }
}

impl Instant {
    /// No time, as Go's zero `time.Time`: a change dated before it never moves an item's latest time.
    pub const NONE: Self = Self {
        seconds: NO_TIME,
        nanos: 0,
    };

    /// Reads an RFC 3339 time; `None` for anything else, and for Go's "no time".
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::read(text).filter(|time| *time != Self::NONE)
    }

    /// Reads an RFC 3339 time, Go's "no time" too.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let digits = |from: usize, to: usize| -> Option<i64> {
            let part = bytes.get(from..to)?;
            part.iter().all(u8::is_ascii_digit).then(|| {
                part.iter()
                    .fold(0, |sum, digit| sum * 10 + i64::from(digit - b'0'))
            })
        };
        let is = |at: usize, wanted: u8| bytes.get(at) == Some(&wanted);
        if !(is(4, b'-') && is(7, b'-') && is(10, b'T') && is(13, b':') && is(16, b':')) {
            return None;
        }
        let (year, month, day) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
        let (hour, minute, second) = (digits(11, 13)?, digits(14, 16)?, digits(17, 19)?);
        if !(1..=12).contains(&month)
            || !(1..=days_in(year, month)).contains(&day)
            || hour > 23
            || minute > 59
            || second > 59
        {
            return None;
        }
        let mut at = 19;
        let mut nanos = 0_u32;
        if is(at, b'.') {
            let fraction = bytes[at + 1..]
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if fraction == 0 {
                return None;
            }
            for place in 0..9 {
                let digit = if place < fraction {
                    bytes[at + 1 + place] - b'0'
                } else {
                    0
                };
                nanos = nanos * 10 + u32::from(digit);
            }
            at += 1 + fraction;
        }
        let offset = match (bytes.get(at)?, bytes.len() - at) {
            (b'Z', 1) => 0,
            (sign @ (b'+' | b'-'), 6) if is(at + 3, b':') => {
                let (hours, minutes) = (digits(at + 1, at + 3)?, digits(at + 4, at + 6)?);
                if hours > 23 || minutes > 59 {
                    return None;
                }
                let offset = hours * 3600 + minutes * 60;
                if *sign == b'-' { -offset } else { offset }
            }
            _ => return None,
        };
        let seconds =
            days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset;
        Some(Self { seconds, nanos })
    }

    /// Whether RFC 3339 can say it.
    pub(crate) fn is_sayable(self) -> bool {
        (FIRST..=LAST).contains(&self.seconds)
    }

    /// The time in RFC 3339, UTC, its fraction no longer than it needs to be. An offset can put a time outside the
    /// years 0 to 9999, which RFC 3339 cannot say: it is then the first or the last that it can.
    #[must_use]
    pub fn rfc3339(self) -> String {
        if self.seconds < FIRST {
            return "0000-01-01T00:00:00Z".to_owned();
        }
        if self.seconds > LAST {
            return "9999-12-31T23:59:59Z".to_owned();
        }
        let (year, month, day) = civil_from_days(self.seconds.div_euclid(86_400));
        let of_day = self.seconds.rem_euclid(86_400);
        let (hour, minute, second) = (of_day / 3600, of_day % 3600 / 60, of_day % 60);
        let fraction = if self.nanos == 0 {
            String::new()
        } else {
            format!(".{}", format!("{:09}", self.nanos).trim_end_matches('0'))
        };
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}Z")
    }

    /// Whole milliseconds since the Unix epoch.
    #[must_use]
    pub fn millis(self) -> i64 {
        self.seconds * 1000 + i64::from(self.nanos / 1_000_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Go folds such a time as it is and has no text for it, so no case can hold this.
    #[test]
    fn a_time_past_what_rfc_3339_can_say_is_written_as_the_nearest_it_can() {
        for (text, written) in [
            ("0000-01-01T00:00:00Z", "0000-01-01T00:00:00Z"),
            ("0000-01-01T00:00:00+01:00", "0000-01-01T00:00:00Z"),
            ("0000-01-01T00:00:59+00:01", "0000-01-01T00:00:00Z"),
            ("9999-12-31T23:59:59.5Z", "9999-12-31T23:59:59.5Z"),
            ("9999-12-31T23:59:59-01:00", "9999-12-31T23:59:59Z"),
            ("9999-12-31T23:59:00-00:01", "9999-12-31T23:59:59Z"),
        ] {
            assert_eq!(Instant::parse(text).expect("a time").rfc3339(), written);
        }
    }
}
