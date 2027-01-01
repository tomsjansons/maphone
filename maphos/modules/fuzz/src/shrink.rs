//! Makes an input smaller that breaks something.

/// Leaves out larger and then smaller pieces, as long as `fails` says that the rest still fails.
/// Asks at most `tries` times.
pub fn shrink(input: &[u8], mut tries: u32, mut fails: impl FnMut(&[u8]) -> bool) -> Vec<u8> {
    let mut best = input.to_vec();
    let mut piece = best.len().div_ceil(2);
    while piece > 0 {
        let mut shorter = false;
        let mut start = 0;
        while start < best.len() {
            if tries == 0 {
                return best;
            }
            tries -= 1;
            let end = (start + piece).min(best.len());
            let without = [&best[..start], &best[end..]].concat();
            if fails(&without) {
                best = without;
                shorter = true;
            } else {
                start = end;
            }
        }
        // With a byte gone, another may have become useless. So single ones are tried again.
        if piece > 1 || !shorter {
            piece /= 2;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::shrink;

    #[test]
    fn only_what_is_needed_stays() {
        let needs_a_before_b = |input: &[u8]| {
            let a = input.iter().position(|byte| *byte == b'a');
            a.is_some_and(|a| input[a..].contains(&b'b'))
        };
        let small = shrink(b"xxbxaxxxxaxxbxxx", 1000, needs_a_before_b);
        assert_eq!(small, b"ab");
    }

    #[test]
    fn stops_after_the_tries() {
        let mut asked = 0;
        let small = shrink(&[7; 4096], 5, |_| {
            asked += 1;
            false
        });
        assert_eq!((small.len(), asked), (4096, 5));
    }

    #[test]
    fn can_end_up_empty() {
        assert_eq!(shrink(b"abc", 1000, |_| true), b"");
        assert_eq!(shrink(b"", 1000, |_| true), b"");
    }
}
