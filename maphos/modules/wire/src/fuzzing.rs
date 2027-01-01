//! What must hold for any bytes.
use crate::chance::Bytes;
use crate::*;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

type Any = Line<serde_json::Value, serde_json::Value, serde_json::Value>;

/// Three targets in one: reading lines, cutting them in any place, and the rule for quiet.
pub fn fuzz(data: &[u8]) {
    let mut bytes = Bytes::new(data);
    match bytes.below(3) {
        0 => read(data.get(1..).unwrap_or(&[])),
        1 => cut(&mut bytes),
        _ => programs(&mut bytes),
    }
}

fn read(data: &[u8]) {
    let _ = id_of(data);
    if let Ok(line) = decode::<Any>(data) {
        let again = encode(&line).expect("what was read can be written");
        assert_eq!(decode::<Any>(&again).as_ref(), Ok(&line));
        assert_eq!(
            again.iter().filter(|b| **b == b'\n').count(),
            1,
            "one message is one line"
        );
    }
}

/// However the bytes are cut, the same lines come out.
fn cut(bytes: &mut Bytes<'_>) {
    let step = usize::from(bytes.below(9)) + 1;
    let data = bytes.take(usize::MAX);
    let whole = Lines::new().push(data);
    let mut lines = Lines::new();
    let parts: Vec<_> = data
        .chunks(step)
        .flat_map(|part| lines.push(part))
        .collect();
    assert_eq!(whole, parts);
}

/// Three programs that send to each other at random. Quiet must be told exactly when nothing is on its way.
fn programs(bytes: &mut Bytes<'_>) {
    const NAMES: [&str; 3] = ["a", "b", "c"];
    // sent[from][to] and handled[by][from]
    let mut sent = [[0u64; 3]; 3];
    let mut handled = [[0u64; 3]; 3];
    let mut before: Vec<Counts> = Vec::new();
    while !bytes.is_empty() {
        let (from, to) = (usize::from(bytes.below(3)), usize::from(bytes.below(3)));
        let moved = from != to && (bytes.yes() || handled[to][from] < sent[from][to]);
        if moved && handled[to][from] < sent[from][to] {
            handled[to][from] += 1;
        } else if moved {
            sent[from][to] += 1;
        }
        let now: Vec<Counts> = (0..3)
            .map(|me| Counts {
                program: NAMES[me].to_string(),
                missing: Vec::new(),
                links: (0..3)
                    .filter(|other| *other != me)
                    .map(|other| LinkCounts {
                        link: name(me, other),
                        with: NAMES[other].to_string(),
                        sent: sent[me][other],
                        handled: handled[me][other],
                    })
                    .collect(),
            })
            .collect();
        let idle = (0..3).all(|a| (0..3).all(|b| sent[a][b] == handled[b][a]));
        assert_eq!(
            quiet(&NAMES, &before, &now).is_empty(),
            idle && before == now
        );
        before = now;
    }
}

fn name(a: usize, b: usize) -> String {
    alloc::format!("{}-{}", a.min(b), a.max(b))
}
