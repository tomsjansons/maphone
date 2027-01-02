# controls

The window that controls the made-up world: who calls, who texts, how full the battery is. For people who try the phone with a mouse. Plain on
purpose. Everything here can also be said with `maphos/sim`, as both send the same messages.

```sh
maphos/sim start                                 # opens it next to the phone
maphos/sim controls tap "Anna calls"             # the same as a click
controls --instance FOLDER [--size a30|modern|540x1132@150] [--theme light|dark] [--window]
```

## Handles
- **Core:** what the world has told, and the little the controls remember (the text, which kind of fault, what didn't work), to a tree.
  Taps, text and keys to commands for the world.
- **Program:** the few lines that hand this to [screen-program](../screen-program/README.md). Its socket is `controls.sock`, so it can be tapped and
  looked at without a window.

## Does not handle
- What a command does: [world](../world/README.md). If it says no, the reason is shown.
- The phone. It has no connection to it, and doesn't know what is on its screen.
- Killing and starting programs, the log, a strength in percent, calls and texts from numbers that nobody has: `maphos/sim`.

## What is there
| Part | Labels |
|---|---|
| Calls, always at the top | `No calls`. During one: `call 1 with Anna: ringing there`, `Anna answers`, `Anna hangs up`, `Line to Anna lost` |
| Texts from the phone | The latest 20, the newest first: `to Mum, delivered: On my way`. Also `on its way` and `failed`. Without any: `No texts from the phone` |
| People | The field `Text`, `Anna calls`, `Anna texts`, the same for everybody, `A hidden number calls`, `Texts on their way: 0`, `Phones connected: 1` |
| Time | `+1 s`, `+10 s`, `+1 min`, `+10 min`, `+1 hour`, `+1 day`, `Clock -1 hour`, `Clock +1 hour` |
| Battery | `Battery -10`, `Battery -1`, `Battery +1`, `Battery +10`, `Charging` |
| Network | `Network none`, `Network slow`, `Network good` |
| Devices | `Device calls`, and the same for `texts`, `battery`, `network`, `time` |
| Faults | `No faults`. What goes wrong: `Requests fail`, `Requests are ignored`, `Answers are lost`, `Only once`. Then where: `Fault calls`, `Fault call-start` and so on, with the names of the [language](../scenario/README.md#the-language) |
| If something didn't work, always at the bottom | `Nothing went wrong`, or `That didn't work: the phone has no network` |

Short words on a button, such as `-10`, have a longer label, so that no two are the same. Only the whole label counts: `tap "calls"` finds
nothing, and `tap "Device calls"` the switch.

## Good to know
- **Nothing that can be clicked moves by itself.** Calls, texts from the phone, what went wrong and the faults that are set have places that are always there and
  always as large, and can be scrolled. A call keeps its place until it ends, and then the place stays empty until the next one comes. So a double
  click never hits something else. The fuzz target checks that.
- **Time passes all at once** (`time skip`), and the phone hears of everything in it only afterwards, as if it had slept. `sim time +10m` instead
  stops at each thing that is due and waits for the phone. The controls can't do that, as only `sim` knows when all is quiet.
- **With the laptop's clock** the time shown has no seconds. The world tells of each new minute, at most a second late, whether the phone's screen
  is on or not. `Clock +1 hour` asks the world for the time first, and two quick clicks are two hours.
- **What can't be done can't be tapped**, such as texting nothing. The text goes away once somebody has sent it.
- The window begins with 440x900 and can have any size. The page scrolls.

## Tests
`cargo test -p controls`.

- `tests/page.rs`: each button and the command it gives, written as in a scenario, all rules on all sizes and themes, and a small stored
  picture. To look at everything: `PICTURES=<folder>`. To store a new one: `RENEW_PICTURES=1`.
- `tests/fuzzing.rs`: random taps with a real world behind them. What is shown must be how the world is, and nothing that can be tapped may be
  refused without a good reason. All rules of `ui` are checked after each step.
  For long: `maphos/check fuzz controls`.
- With a real phone: `maphos/scenarios/controls-*.scenario`.
