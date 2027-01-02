# phone-world

The phone and the made-up world together. Only tests, no part of any phone.

It is a crate of its own so that [phone](../phone/README.md) doesn't even know for its tests that there is a
[world](../world/README.md).

## Handles
- **`fuzz`:** both cores without sockets. Messages are late, requests go wrong, the disk fails, and either side is killed and started
  again. What is asserted is listed in `src/fuzzing.rs`.
- **`tests/program.rs`:** both programs over sockets. Every path and every end of a call, and the list under "Tests" in
  [the task](../../../roadmap/00-dev-environment.md) as far as it needs no screen. Made-up time only, and nothing sleeps.
- The programs `test-phone` and `test-world`: the same as `phone` and `world`. Cargo tells a test only where the programs of its own
  crate are.

## Does not handle
- Devices that break the rules: `phone`.
- What is on a screen: `test-screen` and `scenario`.

## Tests
`cargo test -p phone-world`. A failed test leaves its folder with the logs in `/tmp`, which goes with the container. To keep it, set
`TMPDIR` to a folder in `build/maphos/`.
