# sim-api

Messages that control the simulator. `sim` and the controls send the same ones, so whatever can be clicked can be tested.

## Handles
- `WorldCommand`, on `world.sock`: people call and write, battery, network, both clocks, devices that go missing, requests that
  fail or stay without an answer, and what the other end of a call does.
- `ScreenCommand`, on `screen.sock` and `controls.sock`: the tree with or without looks, the broken rules, a picture, tap, type,
  keys and the power button.
- `watch`, to both: from then on the connection is told of everything that is done, in order. For `sim record`.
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
- **`time_skip` does it in one command**, for a phone that slept and for the controls, which can't know when it is quiet. The phone hears of everything only at the end.
  It works with both clocks.
- `time_*` moves the time since the start. `set_clock` changes what the clock shows, and no time passes.
- **Recording:** `WorldReport::Did` has the command itself, and `ScreenReport` can be turned into a `ScreenCommand`. Sent again in the
  same order, they do the same. The world tells only commands that were carried out, and none that only ask. With `time_*`,
  several commands with the same `target` are one wait. A screen tells every tap, text and key, by mouse and keys or by command,
  and a tap by its label if only one element has it. It tells nothing else, also not how far something was scrolled.
- Besides that, the world sends a watcher the whole `Situation` after each change.
- A watcher that says in its hello that it doesn't count keeps nobody waiting, even if it never reads. `Caller` does that. The
  controls do count, so that it is quiet only when they show the change.
- **Faults:** `fails` and `ignored` do nothing. `answer_lost` does it and says nothing, which is the hardest case for a phone.
- A command can come before the world has noticed a phone that connects. Wait for quiet after starting it.
- A screen writes its picture into a file itself. In a line of JSON it could be longer than 1 MiB.
- In a `Style`, `theme` is the name of a colour in the theme. Compare that in tests, not the colour. With
  the style, `Tree::theme` has all names there are.
- **Lengths in a tree are pixels of that screen.** `scale` says how many of them a length of 100 gets. So a test can name lengths for
  100 %, and means the same on every screen.
- **`rules`** is answered by the screen, with what `ui` calls violations. They can't be worked out from a tree: it
  doesn't say which text is cut off on purpose.
- A tree that doesn't fit into a line of 1 MiB is answered with `TreeTooLong`. With the style that happens from about 2800 elements on.
- A tree can be 50 elements deep. Deeper JSON can't be read.

It has no fuzz target, as there is nothing here that decides.
