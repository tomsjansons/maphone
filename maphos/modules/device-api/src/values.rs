//! Values that can't be wrong: who has one knows that it was checked. Reading them from JSON checks them too.
use alloc::borrow::ToOwned;
use alloc::string::String;
use core::fmt;
use serde::{Deserialize, Serialize};

/// A value that isn't allowed, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotValid(pub(crate) &'static str);

impl fmt::Display for NotValid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl core::error::Error for NotValid {}

/// Milliseconds since the device started. Also used for lengths of time. Nothing here can overflow.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Millis(pub u64);

impl Millis {
    /// So many seconds.
    pub const fn secs(secs: u64) -> Self {
        Self(secs.saturating_mul(1000))
    }

    /// Later by this much.
    pub const fn plus(self, more: Self) -> Self {
        Self(self.0.saturating_add(more.0))
    }

    /// How long ago `earlier` was. Zero if it is still to come.
    pub const fn since(self, earlier: Self) -> Self {
        Self(self.0.saturating_sub(earlier.0))
    }

    /// Whole seconds.
    pub const fn whole_secs(self) -> u64 {
        self.0 / 1000
    }
}

/// From 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Percent(u8);

impl Percent {
    /// Empty.
    pub const ZERO: Self = Self(0);
    /// Full.
    pub const FULL: Self = Self(100);

    /// `None` above 100.
    pub const fn new(value: u8) -> Option<Self> {
        if value <= 100 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// The number.
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Percent {
    type Error = NotValid;
    fn try_from(value: u8) -> Result<Self, NotValid> {
        Self::new(value).ok_or(NotValid("a percentage is at most 100"))
    }
}

impl From<Percent> for u8 {
    fn from(value: Percent) -> Self {
        value.0
    }
}

/// A telephone number: perhaps a `+`, then 1 to 80 of `0-9 * #`. The same rule as in oFono.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PhoneNumber(String);

impl PhoneNumber {
    /// Checks a number. Spaces and dashes are for people: take them out before.
    pub fn new(number: &str) -> Result<Self, NotValid> {
        let digits = number.strip_prefix('+').unwrap_or(number);
        if digits.is_empty() || digits.len() > 80 {
            return Err(NotValid("a number has 1 to 80 digits"));
        }
        if !digits
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'*' | b'#'))
        {
            return Err(NotValid(
                "a number has only digits, * and #, and perhaps a + in front",
            ));
        }
        Ok(Self(number.to_owned()))
    }

    /// The number as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PhoneNumber {
    type Error = NotValid;
    fn try_from(number: String) -> Result<Self, NotValid> {
        Self::new(&number)
    }
}

impl From<PhoneNumber> for String {
    fn from(number: PhoneNumber) -> Self {
        number.0
    }
}

impl fmt::Display for PhoneNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A key tone: one of `0-9 * # A-D`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "char", into = "char")]
pub struct Tone(char);

impl Tone {
    /// `None` if there is no such key.
    pub const fn new(key: char) -> Option<Self> {
        if matches!(key, '0'..='9' | '*' | '#' | 'A'..='D') {
            Some(Self(key))
        } else {
            None
        }
    }

    /// The key.
    pub const fn key(self) -> char {
        self.0
    }
}

impl TryFrom<char> for Tone {
    type Error = NotValid;
    fn try_from(key: char) -> Result<Self, NotValid> {
        Self::new(key).ok_or(NotValid("a tone is one of 0-9 * # A-D"))
    }
}

impl From<Tone> for char {
    fn from(tone: Tone) -> Self {
        tone.0
    }
}

const DAY: i64 = 86_400_000;
/// 1970-01-02. A day of room, so that no time zone leads before 1970.
const FIRST: i64 = DAY;
/// 9999-12-30.
const LAST: i64 = 253_402_128_000_000;
const MAX_OFFSET: i16 = 14 * 60;

/// A moment on the calendar, and how far local time is from UTC there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "RawWallTime", into = "RawWallTime")]
pub struct WallTime {
    utc_ms: i64,
    offset_minutes: i16,
}

#[derive(Serialize, Deserialize)]
struct RawWallTime {
    utc_ms: i64,
    offset_minutes: i16,
}

impl TryFrom<RawWallTime> for WallTime {
    type Error = NotValid;
    fn try_from(raw: RawWallTime) -> Result<Self, NotValid> {
        Self::new(raw.utc_ms, raw.offset_minutes)
    }
}

impl From<WallTime> for RawWallTime {
    fn from(time: WallTime) -> Self {
        Self {
            utc_ms: time.utc_ms,
            offset_minutes: time.offset_minutes,
        }
    }
}

impl WallTime {
    /// Milliseconds since 1970 in UTC, and the minutes that local time is ahead, such as 120 for Latvia in winter.
    pub fn new(utc_ms: i64, offset_minutes: i16) -> Result<Self, NotValid> {
        if !(FIRST..=LAST).contains(&utc_ms) {
            return Err(NotValid("the year must be from 1970 to 9999"));
        }
        if !(-MAX_OFFSET..=MAX_OFFSET).contains(&offset_minutes) {
            return Err(NotValid("local time is at most 14 hours from UTC"));
        }
        Ok(Self {
            utc_ms,
            offset_minutes,
        })
    }

    /// From what a clock on the wall shows.
    pub fn from_local(local: DateTime, offset_minutes: i16) -> Result<Self, NotValid> {
        let days = days_from_date(local)?;
        if local.hour > 23 || local.minute > 59 || local.second > 59 {
            return Err(NotValid("there is no such time of day"));
        }
        let secs =
            i64::from(local.hour) * 3600 + i64::from(local.minute) * 60 + i64::from(local.second);
        Self::new(
            days * DAY + secs * 1000 - i64::from(offset_minutes) * 60_000,
            offset_minutes,
        )
    }

    /// Milliseconds since 1970 in UTC.
    pub const fn utc_ms(self) -> i64 {
        self.utc_ms
    }

    /// The minutes that local time is ahead of UTC.
    pub const fn offset_minutes(self) -> i16 {
        self.offset_minutes
    }

    /// Later by this much. Stops at the end of the year 9999.
    pub fn plus(self, more: Millis) -> Self {
        let more = i64::try_from(more.0).unwrap_or(i64::MAX);
        Self {
            utc_ms: self.utc_ms.saturating_add(more).min(LAST),
            ..self
        }
    }

    /// What a clock on the wall shows.
    pub fn local(self) -> DateTime {
        let ms = self.utc_ms + i64::from(self.offset_minutes) * 60_000;
        let (year, month, day) = date_from_days(ms.div_euclid(DAY));
        let secs = ms.rem_euclid(DAY) / 1000;
        // Each is small because of the remainder before it.
        let small = |n: i64| u8::try_from(n).unwrap_or(0);
        DateTime {
            year,
            month,
            day,
            hour: small(secs / 3600),
            minute: small(secs / 60 % 60),
            second: small(secs % 60),
        }
    }
}

/// What a calendar and a clock on the wall show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DateTime {
    /// Such as 2027.
    pub year: u16,
    /// From 1.
    pub month: u8,
    /// From 1.
    pub day: u8,
    /// From 0 to 23.
    pub hour: u8,
    /// From 0 to 59.
    pub minute: u8,
    /// From 0 to 59.
    pub second: u8,
}

impl DateTime {
    /// 1 is Monday, 7 is Sunday. `None` if there is no such day.
    pub fn weekday(self) -> Option<u8> {
        // 1970-01-01 was a Thursday.
        let days = days_from_date(self).ok()?;
        u8::try_from((days + 3).rem_euclid(7) + 1).ok()
    }
}

/// Days since 1970. After Howard Hinnant, "chrono-Compatible Low-Level Date Algorithms", public domain.
fn days_from_date(date: DateTime) -> Result<i64, NotValid> {
    let (y, m, d) = (
        i64::from(date.year),
        i64::from(date.month),
        i64::from(date.day),
    );
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let year_of_era = y.rem_euclid(400);
    let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    // A day that doesn't exist, such as 30 February, comes back as another one.
    if date_from_days(days) == (date.year, date.month, date.day) {
        Ok(days)
    } else {
        Err(NotValid("there is no such day"))
    }
}

fn date_from_days(days: i64) -> (u16, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (
        u16::try_from(year).unwrap_or(0),
        u8::try_from(month).unwrap_or(0),
        u8::try_from(day).unwrap_or(0),
    )
}
