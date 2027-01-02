# screen-world

The screen, the phone and the made-up world together, as real programs over sockets. Only tests, no part of any phone.

It is a crate of its own for the same reason as [phone-world](../phone-world/README.md): neither the phone nor its screen know that there
is a [world](../world/README.md), not even in their tests.

## Handles
- `tests/programs.rs`: what somebody sees and taps when Anna calls, texts come and go, the battery is empty, and when one of the three
  programs is killed and started again. Everything by command, as `sim` will do it. Made-up time only, and nothing sleeps.
- The program `screen-world`: all three in one. Which one it is depends on the name it is started under. Cargo tells a test only where
  the programs of its own crate are, and so there is only one to link.

## Does not handle
- Every path of a call: [phone-world](../phone-world/README.md).
- Each page with everything that can be on it: [test-screen](../test-screen/README.md).
- Scenario files: `scenario` and `sim`.

## Tests
`cargo test -p screen-world`. A failed test leaves its folder with the logs in `/tmp`, which goes with the container. To keep it, set
`TMPDIR` to a folder in `build/maphos/`.

It has no fuzz target, as there is no core here.
