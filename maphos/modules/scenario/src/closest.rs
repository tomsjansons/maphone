//! What somebody may have meant.
use alloc::string::String;
use alloc::vec::Vec;

/// Longer texts are compared only so far, so that no screen can make this slow.
const COMPARED: usize = 40;

/// Of these, up to `most` that are the most like `wanted`, the best first. Each only once.
pub(crate) fn closest<'a>(
    wanted: &str,
    there_are: impl IntoIterator<Item = &'a str>,
    most: usize,
) -> Vec<&'a str> {
    let wanted = letters(wanted);
    let mut all: Vec<&str> = there_are.into_iter().collect();
    all.sort_unstable();
    all.dedup();
    let mut all: Vec<(usize, &str)> = all
        .into_iter()
        .map(|text| (distance(&wanted, &letters(text)), text))
        .collect();
    all.sort_by_key(|(far, _)| *far);
    all.into_iter().take(most).map(|(_, text)| text).collect()
}

/// The one that is so much like `wanted` that it was surely meant.
pub(crate) fn meant<'a>(
    wanted: &str,
    there_are: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let best = closest(wanted, there_are, 1).pop()?;
    let wanted = letters(wanted);
    // One letter in three, but one is always fine. With more, `exit` would be `wait`, and `visible` would be `disabled`.
    (distance(&wanted, &letters(best)) <= (wanted.len() / 3).clamp(1, 3)).then_some(best)
}

fn letters(text: &str) -> Vec<char> {
    let small: String = text.chars().take(COMPARED).collect();
    small.to_lowercase().chars().take(COMPARED).collect()
}

/// How many letters have to be added, taken away or changed. Nothing if one is a part of the other, apart from a little for
/// what is left over, so that "Call" is nearer to "Call ended" than to "Cat".
fn distance(one: &[char], other: &[char]) -> usize {
    let (short, long) = if one.len() < other.len() {
        (one, other)
    } else {
        (other, one)
    };
    if short.len() > 2 && long.windows(short.len()).any(|part| part == short) {
        return usize::from(long.len() > short.len());
    }
    // A row of the usual table: how far `one` up to here is from `other` up to each place.
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (n, a) in one.iter().enumerate() {
        let mut before = n;
        let mut left = n + 1;
        if let Some(first) = row.first_mut() {
            *first = left;
        }
        for (b, here) in other.iter().zip(row.iter_mut().skip(1)) {
            let change = before + usize::from(a != b);
            before = *here;
            left = change.min(before + 1).min(left + 1);
            *here = left;
        }
    }
    row.last().copied().unwrap_or(0)
}
