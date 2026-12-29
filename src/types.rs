//! Value types shared by every DATEX II version.

use std::fmt;

/// A calendar date.
///
/// The fields are public, so a value can hold a date that does not exist. The reader never
/// produces one, [`Date::new`] refuses it, and the writers refuse to write it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Date {
    /// Year, may be negative.
    pub year: i32,
    /// Month, 1 to 12.
    pub month: u8,
    /// Day of the month, 1 to 31.
    pub day: u8,
}

impl Date {
    /// A date of the Gregorian calendar, or `None` when it does not exist.
    ///
    /// ```
    /// use datex2::Date;
    /// assert!(Date::new(2028, 2, 29).is_some());
    /// assert!(Date::new(2026, 2, 29).is_none());
    /// ```
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let date = Self { year, month, day };
        date.is_valid().then_some(date)
    }

    /// Whether the date exists. XML Schema 1.0 has no year zero and at least four digits.
    pub(crate) fn is_valid(&self) -> bool {
        // The year before 1 is written -0001 and is a leap year.
        let y = if self.year < 0 {
            self.year + 1
        } else {
            self.year
        };
        let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
        let days = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return false,
        };
        self.year != 0 && (1..=days).contains(&self.day)
    }
}

/// A time of day with nanosecond precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Time {
    /// Hour, 0 to 23, or 24 in `24:00:00`, the end of the day.
    pub hour: u8,
    /// Minute, 0 to 59.
    pub minute: u8,
    /// Second, 0 to 59. A leap second (60) is read, but the schemas do not allow writing one.
    pub second: u8,
    /// Fraction of the second in nanoseconds.
    pub nanosecond: u32,
    /// How many digits of the fraction the document wrote, 0 to 9. A value read keeps them, so
    /// that `12:00:00.010` is written back as `12:00:00.010`. When the nanoseconds need more
    /// digits than this, they are written anyway.
    pub fraction_digits: u8,
}

impl Time {
    /// A time of day to the second, or `None` when there is no such time.
    ///
    /// ```
    /// use datex2::Time;
    /// assert_eq!(Time::new(8, 30, 0).unwrap().to_string(), "08:30:00");
    /// assert!(Time::new(24, 30, 0).is_none());
    /// ```
    pub fn new(hour: u8, minute: u8, second: u8) -> Option<Self> {
        let time = Self {
            hour,
            minute,
            second,
            nanosecond: 0,
            fraction_digits: 0,
        };
        time.is_valid().then_some(time)
    }

    /// Whether the schemas accept the time.
    pub(crate) fn is_valid(&self) -> bool {
        let end_of_day =
            self.hour == 24 && self.minute == 0 && self.second == 0 && self.nanosecond == 0;
        (self.hour < 24 || end_of_day)
            && self.minute < 60
            && self.second < 60
            && self.nanosecond < 1_000_000_000
    }
}

/// A point in time as written in the document.
///
/// Nothing is converted: the offset is kept as given, and a timestamp without a time zone keeps
/// `offset_minutes == None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DateTime {
    /// The date part.
    pub date: Date,
    /// The time part.
    pub time: Time,
    /// Offset from UTC in minutes; `Some(0)` for `Z`, `None` when the document gave no time zone.
    pub offset_minutes: Option<i16>,
}

impl DateTime {
    /// The point in time `seconds` after 1970-01-01T00:00:00Z, written with the given offset from
    /// UTC in minutes. `None` when the offset is beyond 14 hours or the year has more than nine
    /// digits.
    ///
    /// ```
    /// use datex2::DateTime;
    /// let t = DateTime::from_unix_timestamp(1_795_112_822, 60).unwrap();
    /// assert_eq!(t.to_string(), "2026-11-19T19:27:02+01:00");
    /// assert_eq!(t.unix_timestamp(), Some(1_795_112_822));
    /// ```
    pub fn from_unix_timestamp(seconds: i64, offset_minutes: i16) -> Option<Self> {
        if offset_minutes.unsigned_abs() > MAX_OFFSET {
            return None;
        }
        let local = seconds.checked_add(i64::from(offset_minutes) * 60)?;
        let (days, rest) = (local.div_euclid(86_400), local.rem_euclid(86_400));
        // Civil from days (Howard Hinnant's algorithm).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        // Astronomical year 0 is the year -1 of XML Schema 1.0.
        let year = if year <= 0 { year - 1 } else { year };
        if year.abs() > 999_999_999 {
            return None;
        }
        Some(Self {
            date: Date {
                year: year as i32,
                month: month as u8,
                day: (doy - (153 * mp + 2) / 5 + 1) as u8,
            },
            time: Time {
                hour: (rest / 3600) as u8,
                minute: (rest / 60 % 60) as u8,
                second: (rest % 60) as u8,
                nanosecond: 0,
                fraction_digits: 0,
            },
            offset_minutes: Some(offset_minutes),
        })
    }

    /// Whether the schemas accept the value.
    pub(crate) fn is_valid(&self) -> bool {
        self.date.is_valid() && self.time.is_valid() && self.has_valid_offset()
    }

    fn has_valid_offset(&self) -> bool {
        self.offset_minutes
            .is_none_or(|m| m.unsigned_abs() <= MAX_OFFSET)
    }

    /// Seconds since 1970-01-01T00:00:00Z, or `None` when the timestamp has no time zone.
    pub fn unix_timestamp(&self) -> Option<i64> {
        let offset = i64::from(self.offset_minutes?);
        let d = self.date;
        // Days from civil (Howard Hinnant's algorithm).
        let year = i64::from(d.year) + i64::from(d.year < 0);
        let y = year - i64::from(d.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let m = i64::from(d.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        let t = self.time;
        Some(
            days * 86_400
                + i64::from(t.hour) * 3600
                + i64::from(t.minute) * 60
                + i64::from(t.second)
                - offset * 60,
        )
    }
}

/// Largest offset from UTC, in minutes: 14 hours.
const MAX_OFFSET: u16 = 14 * 60;

impl From<std::time::SystemTime> for DateTime {
    /// The time to the second, in UTC.
    ///
    /// # Panics
    ///
    /// When the clock is more than 999,999,999 years from 1970.
    fn from(time: std::time::SystemTime) -> Self {
        let seconds = match time.duration_since(std::time::UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_secs()).ok(),
            // Rounded towards the past, as for times after 1970.
            Err(before) => i64::try_from(before.duration().as_secs_f64().ceil() as u64)
                .ok()
                .map(|s| -s),
        };
        seconds
            .and_then(|s| Self::from_unix_timestamp(s, 0))
            .expect("a clock within a billion years of 1970")
    }
}

fn write_offset(f: &mut fmt::Formatter<'_>, offset: Option<i16>) -> fmt::Result {
    match offset {
        None => Ok(()),
        Some(0) => f.write_str("Z"),
        Some(m) => {
            let sign = if m < 0 { '-' } else { '+' };
            let m = m.unsigned_abs();
            write!(f, "{sign}{:02}:{:02}", m / 60, m % 60)
        }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.year < 0 { "-" } else { "" };
        let year = self.year.unsigned_abs();
        write!(f, "{sign}{year:04}-{:02}-{:02}", self.month, self.day)
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}:{:02}", self.hour, self.minute, self.second)?;
        let all = format!("{:09}", self.nanosecond.min(999_999_999));
        let needed = all.trim_end_matches('0').len();
        let shown = needed.max(usize::from(self.fraction_digits.min(9)));
        if shown > 0 {
            write!(f, ".{}", &all[..shown])?;
        }
        Ok(())
    }
}

impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}T{}", self.date, self.time)?;
        write_offset(f, self.offset_minutes)
    }
}

/// A decimal number kept exactly as written, so that prices never pass through a float.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Decimal(String);

impl Decimal {
    /// The number as written in the document.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The nearest `f64`.
    pub fn to_f64(&self) -> f64 {
        self.0.parse().unwrap_or(f64::NAN)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A text in one language.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LangString {
    /// The language code as written (usually ISO 639-1, but feeds vary).
    pub lang: String,
    /// The text.
    pub text: String,
}

/// A text given in zero or more languages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct MultilingualString {
    /// One entry per language, in document order.
    pub values: Vec<LangString>,
}

impl MultilingualString {
    /// A text in one language.
    ///
    /// ```
    /// let name = datex2::MultilingualString::new("de", "Ladepark Mitte");
    /// assert_eq!(name.get("de"), Some("Ladepark Mitte"));
    /// ```
    ///
    /// For more languages, push to [`values`](Self::values).
    pub fn new(lang: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            values: vec![LangString {
                lang: lang.into(),
                text: text.into(),
            }],
        }
    }

    /// The text in the given language, compared without regard to case.
    pub fn get(&self, lang: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|v| v.lang.eq_ignore_ascii_case(lang))
            .map(|v| v.text.as_str())
    }

    /// The first text, whatever its language.
    pub fn first(&self) -> Option<&str> {
        self.values.first().map(|v| v.text.as_str())
    }
}

/// Content of an extension slot, kept as it was written.
///
/// DATEX II lets every class carry extension content defined outside the standard. The reader does
/// not interpret it; it keeps it in the encoding it came in, so that it can be parsed by whoever
/// knows the extension and written back unchanged. Content read from XML cannot be written as JSON
/// and the reverse; the writer says so.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Extension {
    /// XML: the content between the start and end tag of the extension element.
    pub xml: String,
    /// XML: prefix and namespace URI of the bindings in scope that the content uses; the default
    /// namespace has an empty prefix.
    pub namespaces: Vec<(String, String)>,
    /// JSON: the extension object as written, braces included.
    pub json: String,
}

impl Extension {
    /// The namespace declarations the content needs, as attribute text (` xmlns:p="uri"` …),
    /// leaving out those for which `already` holds.
    pub(crate) fn declarations(&self, already: impl Fn(&str) -> bool) -> String {
        use fmt::Write as _;
        let mut out = String::new();
        for (prefix, uri) in &self.namespaces {
            let name = if prefix.is_empty() {
                "xmlns".to_owned()
            } else {
                format!("xmlns:{prefix}")
            };
            let safe = prefix
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
                && !uri.contains(['"', '<', '&']);
            if safe && !already(&name) {
                let _ = write!(out, " {name}=\"{uri}\"");
            }
        }
        out
    }
}

/// A value that can be read from the text of an element or attribute.
pub(crate) trait FromText: Sized {
    /// Words for "what was expected" in an error.
    const EXPECTED: &'static str;
    /// Whether a `Z` is a formality that carries no zone. The AFIR profile's JSON demands one on
    /// every time of day.
    const Z_IS_LOCAL: bool = false;
    /// Parses trimmed text.
    fn from_text(text: &str) -> Option<Self>;
    /// The value of a text in a wrong form that has only one meaning, and its right form.
    fn repaired(_text: &str) -> Option<(Self, String)> {
        None
    }
    /// The time zone in the text, for a type that has no place to keep it.
    fn dropped_zone(_text: &str) -> Option<&str> {
        None
    }
}

macro_rules! from_text_parse {
    ($($t:ty => $e:literal),*) => {$(
        impl FromText for $t {
            const EXPECTED: &'static str = $e;
            fn from_text(text: &str) -> Option<Self> {
                text.strip_prefix('+').unwrap_or(text).parse().ok()
            }
        }
    )*};
}
from_text_parse!(i32 => "an integer", i64 => "an integer", u64 => "a non-negative integer");

macro_rules! from_text_float {
    ($($t:ty),*) => {$(
        impl FromText for $t {
            const EXPECTED: &'static str = "a number";
            fn from_text(text: &str) -> Option<Self> {
                match text {
                    "INF" | "+INF" => Some(<$t>::INFINITY),
                    "-INF" => Some(<$t>::NEG_INFINITY),
                    "NaN" => Some(<$t>::NAN),
                    // Rust accepts spellings XML Schema does not ("inf", "nan", "infinity").
                    _ if text.bytes().any(|b| b.is_ascii_alphabetic() && b != b'e' && b != b'E') => None,
                    _ => text.parse().ok(),
                }
            }
        }
    )*};
}
from_text_float!(f64);

impl FromText for bool {
    const EXPECTED: &'static str = "true or false";
    fn from_text(text: &str) -> Option<Self> {
        match text {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        }
    }
}

impl FromText for Decimal {
    const EXPECTED: &'static str = "a decimal number";
    fn from_text(text: &str) -> Option<Self> {
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        let ok = !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && digits.bytes().filter(|&b| b == b'.').count() <= 1
            && digits.bytes().any(|b| b.is_ascii_digit());
        ok.then(|| Decimal(text.to_owned()))
    }
}

fn digits<T: std::str::FromStr>(s: &str, len: usize) -> Option<T> {
    (s.len() == len && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())?
}

/// Splits a trailing `Z` or `±hh:mm` off `s`.
fn split_offset(s: &str) -> Option<(&str, Option<i16>)> {
    if let Some(rest) = s.strip_suffix('Z') {
        return Some((rest, Some(0)));
    }
    let b = s.as_bytes();
    if b.len() >= 6 && matches!(b[b.len() - 6], b'+' | b'-') && b[b.len() - 3] == b':' {
        let (rest, off) = s.split_at(s.len() - 6);
        let h: i16 = digits(&off[1..3], 2)?;
        let m: i16 = digits(&off[4..6], 2)?;
        if m > 59 || h * 60 + m > MAX_OFFSET as i16 {
            return None;
        }
        let total = h * 60 + m;
        return Some((
            rest,
            Some(if off.starts_with('-') { -total } else { total }),
        ));
    }
    Some((s, None))
}

fn parse_date(s: &str) -> Option<Date> {
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let mut parts = s.splitn(3, '-');
    let y = parts.next()?;
    let year: i32 = (y.len() >= 4 && y.len() <= 9 && y.bytes().all(|b| b.is_ascii_digit()))
        .then(|| y.parse().ok())??;
    let month: u8 = digits(parts.next()?, 2)?;
    let day: u8 = digits(parts.next()?, 2)?;
    Date::new(if neg { -year } else { year }, month, day)
}

fn parse_time(s: &str) -> Option<Time> {
    let (hms, frac) = match s.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    if hms.len() != 8 || hms.as_bytes()[2] != b':' || hms.as_bytes()[5] != b':' {
        return None;
    }
    let hour: u8 = digits(&hms[0..2], 2)?;
    let minute: u8 = digits(&hms[3..5], 2)?;
    let second: u8 = digits(&hms[6..8], 2)?;
    let (nanosecond, fraction_digits) = match frac {
        None => (0, 0),
        Some(f) => {
            if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            // Digits beyond nanoseconds are dropped.
            let kept = &f[..f.len().min(9)];
            (
                kept.parse::<u32>().ok()? * 10u32.pow(9 - kept.len() as u32),
                kept.len() as u8,
            )
        }
    };
    let time = Time {
        hour,
        minute,
        second,
        nanosecond,
        fraction_digits,
    };
    // A leap second is a real time that XML Schema 1.0 cannot express: read it, never write it.
    let checked = Time {
        second: second.min(if second == 60 { 59 } else { second }),
        ..time
    };
    checked.is_valid().then_some(time)
}

impl std::str::FromStr for DateTime {
    type Err = ParseValueError;

    /// Parses the XML Schema form, for example `2026-01-31T12:00:00Z` or `2026-01-31T13:00:00.5+01:00`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::from_text(text.trim()).ok_or(ParseValueError(Self::EXPECTED))
    }
}

impl std::str::FromStr for Date {
    type Err = ParseValueError;

    /// Parses the XML Schema form, for example `2026-01-31`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::from_text(text.trim()).ok_or(ParseValueError(Self::EXPECTED))
    }
}

impl std::str::FromStr for Time {
    type Err = ParseValueError;

    /// Parses the XML Schema form, for example `12:00:00`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::from_text(text.trim()).ok_or(ParseValueError(Self::EXPECTED))
    }
}

impl std::str::FromStr for Decimal {
    type Err = ParseValueError;

    /// Parses digits with an optional sign and decimal point, for example `12.50`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::from_text(text.trim()).ok_or(ParseValueError(Self::EXPECTED))
    }
}

/// The text is not a value of the type asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseValueError(&'static str);

impl fmt::Display for ParseValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "expected {}", self.0)
    }
}

impl std::error::Error for ParseValueError {}

impl FromText for DateTime {
    const EXPECTED: &'static str = "a date and time such as 2026-01-31T12:00:00Z";
    fn from_text(text: &str) -> Option<Self> {
        let (date, rest) = text.split_once('T')?;
        let (time, offset_minutes) = split_offset(rest)?;
        Some(DateTime {
            date: parse_date(date)?,
            time: parse_time(time)?,
            offset_minutes,
        })
    }
}

impl FromText for Date {
    const EXPECTED: &'static str = "a date such as 2026-01-31";
    fn from_text(text: &str) -> Option<Self> {
        let zone = Self::dropped_zone(text).map_or(0, str::len);
        parse_date(&text[..text.len() - zone])
    }

    // Longer than a date without a zone; a shorter text ends in `-mm-dd`, which is no offset.
    fn dropped_zone(text: &str) -> Option<&str> {
        let (rest, zone) = split_offset(text)?;
        (zone.is_some() && rest.len() >= 10).then(|| &text[rest.len()..])
    }
}

impl FromText for Time {
    const EXPECTED: &'static str = "a time such as 12:00:00";
    fn from_text(text: &str) -> Option<Self> {
        let (time, _) = split_offset(text)?;
        parse_time(time)
    }

    const Z_IS_LOCAL: bool = true;

    /// `07:00`: the hour and the minute are there, and nothing else can be meant.
    fn repaired(text: &str) -> Option<(Self, String)> {
        let (time, _) = split_offset(text)?;
        let time = (time.len() == 5).then(|| parse_time(&format!("{time}:00")))??;
        Some((time, time.to_string()))
    }

    fn dropped_zone(text: &str) -> Option<&str> {
        let (rest, zone) = split_offset(text)?;
        zone.map(|_| &text[rest.len()..])
    }
}

/// Decodes base64, ignoring white space.
pub(crate) fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits, mut pad) = (0u32, 0u32, 0u32);
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                pad += 1;
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        if pad > 0 {
            return None;
        }
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (pad <= 2 && acc == 0 && bits < 6).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> DateTime {
        DateTime::from_text(s).unwrap_or_else(|| panic!("{s}"))
    }

    #[test]
    fn date_time_keeps_what_was_written() {
        for s in [
            "2026-11-19T18:22:38Z",
            "2026-11-19T18:22:38.729813995Z",
            "2026-11-19T18:22:38.010Z",
            "2026-11-19T18:22:38.500+01:00",
            "2026-11-19T19:27:02.41+01:00",
            "2026-10-19T00:00:00",
            "1899-12-30T00:00:00+02:00",
            "2026-01-01T00:00:00-05:30",
        ] {
            assert_eq!(dt(s).to_string(), s);
        }
        assert_eq!(
            dt("2026-11-19T18:22:38.729813995Z").time.nanosecond,
            729_813_995
        );
        assert_eq!(dt("2026-11-19T18:22:38+00:00").offset_minutes, Some(0));
        assert_eq!(dt("2026-10-19T00:00:00").offset_minutes, None);
    }

    #[test]
    fn date_time_rejects_nonsense() {
        for s in [
            "",
            "2026-11-19",
            "2026-13-01T00:00:00Z",
            "2026-11-19T25:00:00Z",
            "2026-11-19T10:00Z",
            "2026-11-19T10:00:00.Z",
            "2026-02-31T10:00:00Z",
            "0000-01-01T10:00:00Z",
            "2026-11-19T24:00:01Z",
            "2026-11-19T10:00:00+14:01",
            "x",
        ] {
            assert!(DateTime::from_text(s).is_none(), "{s}");
        }
    }

    #[test]
    fn unix_timestamp() {
        assert_eq!(dt("1970-01-01T00:00:00Z").unix_timestamp(), Some(0));
        assert_eq!(
            dt("2026-11-19T19:27:02+01:00").unix_timestamp(),
            Some(1_795_112_822)
        );
        assert_eq!(dt("2026-10-19T00:00:00").unix_timestamp(), None);
    }

    #[test]
    fn unix_timestamps_convert_both_ways() {
        for seconds in [
            0,
            -1,
            951_782_400,     // 2000-02-29
            1_795_112_822,   // 2026-11-19
            -62_135_596_800, // 0001-01-01
            -62_135_596_801, // the last second of the year -1
            -99_999_999_999, // the year -1200
            253_402_300_800, // 10000-01-01
        ] {
            for offset in [0, 60, -330, 840, -840] {
                let t = DateTime::from_unix_timestamp(seconds, offset).unwrap();
                assert!(t.is_valid(), "{t}");
                assert_eq!(t.unix_timestamp(), Some(seconds), "{t}");
                assert_eq!(dt(&t.to_string()), t);
            }
        }
        assert_eq!(DateTime::from_unix_timestamp(0, 841), None);
        assert_eq!(DateTime::from_unix_timestamp(i64::MAX, 1), None);
        let before = std::time::UNIX_EPOCH - std::time::Duration::from_millis(500);
        assert_eq!(DateTime::from(before).to_string(), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn a_leap_second_is_read_and_not_valid_to_write() {
        let t = dt("2016-12-31T23:59:60Z");
        assert_eq!(t.time.second, 60);
        assert!(!t.is_valid());
        assert!(dt("2026-11-19T24:00:00Z").is_valid());
    }

    #[test]
    fn a_zone_on_a_date_or_time_is_named() {
        assert_eq!(Date::from_text("2023-10-05+02:00"), Date::new(2023, 10, 5));
        assert_eq!(Date::dropped_zone("2023-10-05+02:00"), Some("+02:00"));
        assert_eq!(Date::dropped_zone("2023-10-05Z"), Some("Z"));
        assert_eq!(Date::dropped_zone("2023-10-05"), None);
        assert_eq!(Time::from_text("07:00:00Z"), Time::new(7, 0, 0));
        assert_eq!(Time::dropped_zone("07:00:00+00:00"), Some("+00:00"));
        assert_eq!(Time::dropped_zone("07:00:00"), None);
    }

    #[test]
    fn numbers() {
        assert_eq!(f64::from_text("1.5"), Some(1.5));
        assert_eq!(f64::from_text("-INF"), Some(f64::NEG_INFINITY));
        assert_eq!(f64::from_text("inf"), None);
        assert_eq!(f64::from_text("abc"), None);
        assert_eq!(u64::from_text("-1"), None);
        assert_eq!(i64::from_text("+7"), Some(7));
        assert_eq!(Decimal::from_text("12.50").unwrap().as_str(), "12.50");
        assert!(Decimal::from_text("1e3").is_none());
        assert_eq!(bool::from_text("1"), Some(true));
    }

    #[test]
    fn base64_decodes() {
        assert_eq!(base64("aGVsbG8=").as_deref(), Some(&b"hello"[..]));
        assert_eq!(base64("aGVs\nbG8h").as_deref(), Some(&b"hello!"[..]));
        assert_eq!(base64("a*b"), None);
    }
}
