//! Lengths of time and times of day, as text and back.
use alloc::format;
use alloc::string::String;
use core::fmt;
use device_api::{DateTime, Millis, WallTime};
use sim_api::SetClock;

const UNITS: [(&str, u64); 5] = [
    ("d", 86_400_000),
    ("h", 3_600_000),
    ("m", 60_000),
    ("s", 1000),
    ("ms", 1),
];

/// `1h30m`, without a sign.
pub(crate) fn read_span(text: &str) -> Result<Millis, String> {
    let wrong = || format!("{text} is no length of time, such as 10s, 1h30m or 250ms");
    let mut rest = text;
    let mut sum: u64 = 0;
    while !rest.is_empty() {
        let end = rest.find(|c: char| !c.is_ascii_digit()).ok_or_else(wrong)?;
        let (number, after) = rest.split_at(end);
        let end = after
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(after.len());
        let (unit, after) = after.split_at(end);
        let (_, size) = UNITS
            .iter()
            .find(|(name, _)| *name == unit)
            .ok_or_else(wrong)?;
        let number: u64 = number.parse().map_err(|_| wrong())?;
        sum = number
            .checked_mul(*size)
            .and_then(|more| sum.checked_add(more))
            .ok_or_else(wrong)?;
        rest = after;
    }
    if text.is_empty() {
        return Err(wrong());
    }
    Ok(Millis(sum))
}

pub(crate) struct Span(pub Millis);

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut left = self.0.0;
        if left == 0 {
            return f.write_str("0s");
        }
        for (unit, size) in UNITS {
            if left >= size {
                write!(f, "{}{unit}", left / size)?;
                left %= size;
            }
        }
        Ok(())
    }
}

/// `14:30`, or `2027-01-04` and `14:30:20`, or the same and `+02:00`.
pub(crate) fn read_clock(words: &[&str]) -> Result<SetClock, String> {
    match words {
        [time] => match read_time(time)? {
            (hour, minute, None) => Ok(SetClock::TimeOfDay { hour, minute }),
            _ => Err(format!(
                "{time} has seconds. They need a date in front, such as 2027-01-04 {time}"
            )),
        },
        [date, time] => match read_local(date, time)? {
            (local, 0) => Ok(SetClock::Local(local)),
            _ => Err("milliseconds need a time zone behind them, such as +02:00".into()),
        },
        [date, time, zone] => {
            let (local, ms) = read_local(date, time)?;
            let offset = read_zone(zone)?;
            let exact = WallTime::from_local(local, offset)
                .and_then(|whole| WallTime::new(whole.utc_ms() + i64::from(ms), offset));
            exact
                .map(SetClock::Exactly)
                .map_err(|why| format!("{why}: {date} {time} {zone}"))
        }
        _ => Err("the time is missing".into()),
    }
}

fn read_local(date: &str, time: &str) -> Result<(DateTime, u16), String> {
    let wrong = || format!("{date} is no date, such as 2027-01-04");
    let mut parts = date.split('-');
    let mut next = |digits| number(parts.next(), digits).ok_or_else(wrong);
    let (year, month, day) = (next(4)?, next(2)?, next(2)?);
    if parts.next().is_some() {
        return Err(wrong());
    }
    let (hour, minute, second) = read_time(time)?;
    let (second, ms) = second.unwrap_or((0, 0));
    // Each has two digits only.
    let small = |n: u16| u8::try_from(n).unwrap_or(u8::MAX);
    let local = DateTime {
        year,
        month: small(month),
        day: small(day),
        hour,
        minute,
        second,
    };
    // Which zone it will be isn't known here. Any will do to see that the day exists.
    [0, 14 * 60, -14 * 60]
        .iter()
        .any(|offset| WallTime::from_local(local, *offset).is_ok())
        .then_some((local, ms))
        .ok_or_else(|| format!("there is no such day: {date}"))
}

type Seconds = Option<(u8, u16)>;

/// `14:30`, `14:30:20` or `14:30:20.250`.
fn read_time(text: &str) -> Result<(u8, u8, Seconds), String> {
    let wrong = || format!("{text} is no time of day, such as 14:30");
    let (whole, ms) = match text.split_once('.') {
        Some((whole, ms)) => (whole, Some(number(Some(ms), 3).ok_or_else(wrong)?)),
        None => (text, None),
    };
    let mut parts = whole.split(':');
    let mut next = |below: u8| match parts.next() {
        None => Ok(None),
        part => number(part, 2)
            .and_then(|n| u8::try_from(n).ok())
            .filter(|n| *n < below)
            .map(Some)
            .ok_or_else(wrong),
    };
    let (hour, minute, second) = (next(24)?, next(60)?, next(60)?);
    let (Some(hour), Some(minute), None) = (hour, minute, parts.next()) else {
        return Err(wrong());
    };
    match (second, ms) {
        (None, Some(_)) => Err(wrong()),
        (second, ms) => Ok((hour, minute, second.map(|second| (second, ms.unwrap_or(0))))),
    }
}

/// `+02:00`, in minutes.
fn read_zone(text: &str) -> Result<i16, String> {
    let wrong = || format!("{text} is no time zone, such as +02:00");
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').ok_or_else(wrong)?),
    };
    let (hours, minutes) = rest.split_once(':').ok_or_else(wrong)?;
    let part = |text, below| number(Some(text), 2).filter(|n| *n < below);
    let (hours, minutes) = part(hours, 24).zip(part(minutes, 60)).ok_or_else(wrong)?;
    i16::try_from(hours * 60 + minutes)
        .map(|minutes| sign * minutes)
        .map_err(|_| wrong())
}

/// A number of precisely so many digits. At most 4.
fn number(text: Option<&str>, digits: usize) -> Option<u16> {
    text.filter(|text| text.len() == digits && text.bytes().all(|b| b.is_ascii_digit()))?
        .parse()
        .ok()
}

pub(crate) struct Clock<'a>(pub &'a SetClock);

impl fmt::Display for Clock<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let local = |f: &mut fmt::Formatter<'_>, t: DateTime| {
            write!(f, "{:04}-{:02}-{:02} ", t.year, t.month, t.day)?;
            write!(f, "{:02}:{:02}:{:02}", t.hour, t.minute, t.second)
        };
        match self.0 {
            SetClock::TimeOfDay { hour, minute } => write!(f, "{hour:02}:{minute:02}"),
            SetClock::Local(time) => local(f, *time),
            SetClock::Exactly(time) => {
                local(f, time.local())?;
                let ms = time.utc_ms().rem_euclid(1000);
                if ms > 0 {
                    write!(f, ".{ms:03}")?;
                }
                let offset = time.offset_minutes();
                let sign = if offset < 0 { '-' } else { '+' };
                let offset = offset.unsigned_abs();
                write!(f, " {sign}{:02}:{:02}", offset / 60, offset % 60)
            }
        }
    }
}
