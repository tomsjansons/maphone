# fuzz

Throws random inputs at every core, to find what nobody thought of. Run it with `maphos/check`.

## What it handles
- **The list** of all that is fuzzed: `TARGETS` in `src/lib.rs`.
- **The short round**, part of every `maphos/check`. It starts from a fixed seed and tries a fixed number of inputs, so
  the same code always gives the same result.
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
   second. All together should stay near 10.

## How it works
The engine is libFuzzer, through the crate `libfuzzer-sys`. It sees which code an input reaches, and goes on from the inputs
that reached something new. Ordinary Rust can build that. Only the sanitizers would need the unfinished one, and
they look for faults in unsafe code, which we don't have.

There are two programs. `fuzz-engine` is libFuzzer with all targets in it. `fuzz` starts it, one target at a time, and
makes sense of how it ended. When the stack is used up, the system ends the engine before it can save the
input. So the engine writes down each input before trying it, in memory.

There is no pure core. The one part that thinks, making an input smaller, is a pure function in `src/shrink.rs`.

The tests run all this on the examples in `src/examples.rs`. One has a planted bug that opens only to six
certain bytes in a row.

**Licence** of `libfuzzer-sys`: MIT or Apache-2.0, and NCSA for libFuzzer itself. All fit GPL-3.0. It is only a tool and
never goes onto a phone.
