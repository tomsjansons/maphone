# fuzz

Throws random inputs at every core, to find what nobody thought of. Run it with `maphos/check`.

## What it handles
- **The list** of all that is fuzzed: `TARGETS` in `src/lib.rs`.
- **The short round**, part of every `maphos/check`. It starts from a fixed seed and tries a fixed number of inputs, so
  the same code always gives the same result. Up to 4 targets run at the same time.
- **Long fuzzing**, with a new seed each time. What it learned is kept in `build/maphos/fuzz/corpus/`, and the next one
  goes on from there.
- **A find:** it says what broke, keeps the input in `build/maphos/fuzz/finds/`, makes it as small as it can, and
  prints the command that repeats it. Finds are panics, a used up stack, more than 5 seconds for one input, and
  more than 1 GB of memory.

## What it does not handle
- What is right and wrong. Each core says that in its own `src/fuzzing.rs`.
- Keeping finds as tests. Whoever repairs the fault adds one to the module that had it.
- Building and starting. `maphos/check` does that, as the engine needs special options.

## Adding a core
1. The core has `pub fn fuzz(data: &[u8])` behind the feature `fuzz`, and panics when a rule is broken.
2. In `Cargo.toml` here: `world = { path = "../world", features = ["fuzz"] }`
3. In `TARGETS`: `Target { name: "world", run: world::fuzz, short_runs: 50_000 }`. Choose the number so that it takes about a
   second. The whole round should stay under 10.

A test fails when a crate has the feature `fuzz` and isn't in `TARGETS`.

## How it works
The engine is libFuzzer, through the crate `libfuzzer-sys`. It sees which code an input reaches, and goes on from the inputs
that reached something new. Ordinary Rust can build that. Only the sanitizers would need the unfinished one, and
they look for faults in unsafe code, which we don't have.

**Numbers it has to guess.** libFuzzer remembers what 32 and 64-bit compares wanted, and tries that. For smaller ones
`-use_value_profile=1` counts being nearer as progress. Measured with 8 seeds and up to a million inputs each:

| What must be right | Without | With |
|---|---|---|
| One 16-bit number | 6 of 8 found, after 4,000 to 570,000 | 8 of 8, after 2,000 to 21,000 |
| Two 16-bit numbers in a row | 0 of 8 | 8 of 8, after 28,000 to 220,000 |
| Three 16-bit numbers in a row | 0 of 8 | 8 of 8, after 140,000 to 540,000 |
| Six bytes in a row, a branch for each | 8 of 8, after 110,000 to 600,000 | 6 of 8, after 170,000 to 810,000 |
| Six bytes at once, without branches between | 0 of 8 | 0 of 8 |

So the last kind stays hidden. Tiny targets also run at about half the speed or less.

**Inputs are long from the start,** up to 4096 bytes, by `-len_control=0`. libFuzzer alone begins with very short ones and lets them grow
only when it finds nothing new, and `-use_value_profile=1` always finds something new. Measured with `phone-world`: after 20,000 inputs they
still had at most 14 bytes, which is too short for a call, a fault and a hang-up. A phone that tries only once to hang up was found in
25 seconds with 0 of 3 seeds before, and with 2 of 3 now. Each input takes longer, so the short round tries fewer, and still reaches about
twice as much of `phone` and `phone-world`. The table above is from before this.

There are two programs. `fuzz-engine` is libFuzzer with all targets in it. `fuzz` starts it, one target at a time, and
makes sense of how it ended. When the stack is used up, the system ends the engine before it can save the
input. So the engine writes down each input before trying it, in memory.

There is no pure core. The one part that thinks, making an input smaller, is a pure function in `src/shrink.rs`.

The tests run all this on the examples in `src/examples.rs`. One has a planted bug that opens only to four
certain bytes in a row. That is enough: by chance alone it would take four billion inputs. With six it took 24 seconds, and the test
needs it twice.

**Licence** of `libfuzzer-sys`: MIT or Apache-2.0, and NCSA for libFuzzer itself. All fit GPL-3.0. It is only a tool and
never goes onto a phone.
