//! Cutting what comes out of a socket into lines.
use crate::Unreadable;
use alloc::vec::Vec;

/// The longest line, without its line break: 1 MiB.
pub const MAX_LINE: usize = 1024 * 1024;

/// Collects bytes until a line is complete. Keeps at most [`MAX_LINE`] bytes, whatever comes in.
#[derive(Debug, Default)]
pub struct Lines {
    begun: Vec<u8>,
    too_long: bool,
}

impl Lines {
    /// Nothing read yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes what was read, and gives every line that is complete now, without its line break.
    /// A line that is too long comes out as one error, when it ends.
    pub fn push(&mut self, mut bytes: &[u8]) -> Vec<Result<Vec<u8>, Unreadable>> {
        let mut done = Vec::new();
        while let Some(end) = bytes.iter().position(|b| *b == b'\n') {
            self.keep(&bytes[..end]);
            bytes = &bytes[end + 1..];
            let line = core::mem::take(&mut self.begun);
            done.push(if core::mem::take(&mut self.too_long) {
                Err(Unreadable::TooLong)
            } else {
                Ok(line)
            });
        }
        self.keep(bytes);
        done
    }

    fn keep(&mut self, bytes: &[u8]) {
        if self.too_long || self.begun.len() + bytes.len() > MAX_LINE {
            self.too_long = true;
            self.begun = Vec::new();
        } else {
            self.begun.extend_from_slice(bytes);
        }
    }
}
