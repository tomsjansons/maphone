# sim-api

Messages that control the simulator. `sim` and the controls send the same ones, so whatever can be clicked can be tested.

## Handles
- `WorldCommand`, on `world.sock`: people call and write, battery, network, both clocks, devices that go missing, requests that
  fail or stay without an answer, and what the other end of a call does.
- `ScreenCommand`, on `screen.sock` and `controls.sock`: the tree with or without looks, a picture, tap, type.
- Replies that say what happened, or why nothing did. Each can be printed as it is.
- `Tree`, `Node` and `Style`: what is on a screen. `ui` fills them.

## Does not handle
- Words of the command line, and waiting for quiet: `sim` and `scenario`.
- Counting: every program answers that, whatever it speaks, so it is part of [wire](../wire/README.md). `Counts` and `LogLine` are only
  passed on from there.
- The log: it is a file for each program, so nobody has to be asked for it. Sort all of them by `real_ms`.

## Good to know
- **Letting time pass takes several commands.** `time_by` goes to the next thing that is due, and the reply has `at` and `target`. As long as
  they differ: wait for quiet, then send `time_to` with the `target`.
- `time_*` moves the time since the start. `set_clock` changes what the clock shows, and no time passes.
- **Faults:** `fails` and `ignored` do nothing. `answer_lost` does it and says nothing, which is the hardest case for a phone.
- A command can come before the world has noticed a phone that connects. Wait for quiet after starting it.
- A screen writes its picture into a file itself. In a line of JSON it could be longer than 1 MiB.
- In a `Style`, `theme` is the name of a colour in the theme. Compare that in tests, not the colour.
- A tree can be 50 elements deep. Deeper JSON can't be read.

It has no fuzz target, as there is nothing here that decides.
