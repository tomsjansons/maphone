//! Help for fuzzing: bytes to choices, and seeded bytes for normal tests. Pure: the bytes are handed in.
use alloc::vec::Vec;

/// Turns the bytes of a fuzzer into choices. When they run out it gives zeros, and [`Bytes::is_empty`] tells.
#[derive(Clone, Debug)]
pub struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    /// Starts at the first byte.
    pub fn new(data: &'a [u8]) -> Self {
        Self(data)
    }

    /// Whether all are used up. A run should end then.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The next byte.
    pub fn byte(&mut self) -> u8 {
        let Some((first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        *first
    }

    /// The next eight bytes as a number.
    pub fn number(&mut self) -> u64 {
        (0..8).fold(0, |n, _| (n << 8) | u64::from(self.byte()))
    }

    /// A number below `n`, or 0 if `n` is 0.
    pub fn below(&mut self, n: u8) -> u8 {
        self.byte().checked_rem(n).unwrap_or(0)
    }

    /// Yes or no.
    pub fn yes(&mut self) -> bool {
        self.byte() & 1 == 1
    }

    /// One of these. `None` only if there are none.
    pub fn pick<'b, T>(&mut self, from: &'b [T]) -> Option<&'b T> {
        let n = usize::from(self.byte()).checked_rem(from.len())?;
        from.get(n)
    }

    /// Up to `n` of the next bytes.
    pub fn take(&mut self, n: usize) -> &'a [u8] {
        let (taken, rest) = self.0.split_at(n.min(self.0.len()));
        self.0 = rest;
        taken
    }
}

/// Runs `target` with `runs` inputs of up to `longest` bytes. Always the same ones, so a failure comes again.
pub fn seeded(runs: u64, longest: usize, mut target: impl FnMut(&[u8])) {
    let mut data = Vec::new();
    for run in 0..runs {
        let mut state = run;
        let length = usize::try_from(next(&mut state))
            .unwrap_or(0)
            .checked_rem(longest + 1)
            .unwrap_or(0);
        data.clear();
        while data.len() < length {
            data.extend_from_slice(&next(&mut state).to_le_bytes());
        }
        data.truncate(length);
        target(&data);
    }
}

/// SplitMix64, public domain.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
