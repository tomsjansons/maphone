# sim

The command for the phone that doesn't exist: starts it, tells it what to do, says what is on its screen, plays scenarios and records them.
From the laptop it is `maphos/sim`, which runs this in the container.

```sh
maphos/sim start --headless                      # the world, the phone and its screen. Add --name NAME for more than one
maphos/sim call from mum
maphos/sim tree                                  # what is on the screen
maphos/sim tap "Answer"
maphos/sim time +10s
maphos/sim screenshot build/maphos/now.png
maphos/sim stop
maphos/sim play maphos/scenarios/*.scenario      # needs nothing started
maphos/sim help                                  # everything that can be said
```

## Handles
- **Core:** the words that only `sim` has, the list of programs that should run, when a killed one was noticed, and all logs as one.
- **`start --headless [--size] [--theme] [--clock]`, `stop`, `reset`.** The contacts of the phone are the people of the world.
- **Everything in the [language of scenarios](../scenario/README.md#the-language):** carries out the steps that `scenario` asks for.
- **`play FILE...`**, up to 4 at the same time.
- **`record FILE`** and `record --stop`.
- **Errors** say what is there instead, and what to do next. They end with 1, and words that can't be understood with 2.

## Does not handle
- What a command means, comparing, and the lines of a recording: `scenario`.
- The container, and building: `maphos/sim`.
- **Windows.** Not yet. `start` without `--headless` ends with that, in `windows()` in `src/shell/live.rs`. See below.
- Names: an instance is its folder.

## Good to know
- **All programs are in this one file.** It starts itself under the name `world`, `phone` or `test-screen`. So they always fit together,
  and there is one thing to build.
- **`run/programs.json` says which programs should run**, with the number of each process and when it began. Each `sim` reads it, and looks
  whether all of them still do before every step. If one has ended by itself, the command fails with what it printed and the end of
  its log. What was killed by command isn't in the list.
- **`kill` waits until the others have noticed**, which they show by having no connection to it any more. So the next line of a scenario can
  expect what they show then.
- **`restart` takes the newest build:** `maphos/sim` builds first. This is the quick way to try a change in one program. If the messages
  have changed too, start everything anew.
- **Logs** are from the last `start`. `log/<program>.jsonl` is what happened, and `log/<program>.txt` what the program printed. `log`
  shows both.
- **Time:** without a window it moves only by command. `start --headless --clock real` follows the laptop, and shows UTC.
- **Every command** fails if it isn't quiet after 5 seconds, and `start` after 20.
- **`reset`** deletes `data/` and nothing else. If the phone runs it is started again, and the world goes on.
- **Files:** a name alone is a file where you are. In the container only `build/maphos/` can be written. Both the names there and those of the
  laptop are understood, and the answer has that of the laptop.

## Playing
- Each file gets a new phone in `/tmp`, without a window, the size of the A30.
- **What fails leaves a folder**, `build/maphos/play/<name of the file>/`, with `log.txt`, `tree.txt`, `tree.json` (with the looks) and
  `screen.png`, all from that moment. It is deleted when the same scenario is played again. A program that is gone can't give its part.
- Pictures that a scenario takes go to the same folder, and stay.

## Recording
- **Whoever records counts for quiet**, like the controls will. It is a program with a socket of its own, `record.sock`, and each command of
  `sim` ends only after it was written down. Without that, a tap and a call that come right after each other could be written in the
  wrong order, as they come from two programs.
- **The file is whole at any moment.** So Ctrl-C is fine. Without a terminal use `record --stop`. `stop` ends it too.
- It goes on when a program is killed and started again, and writes that down.
- A call that was going on before can't be brought back, and where the screen was isn't in it. So begin right after `start`.
- A file that is there is never replaced.

## For whoever adds the windows
- **Starting:** `windows()` is the place. The window is the program `screen` with a loop of its own, so it takes the place of `test-screen`
  in `src/main.rs`. It gets `--size` and `--theme`. The list then only needs to know which of the two to start: `Options::headless`.
- **Controls** are one more `Program` in `scenario`, with the name `controls` and the socket `controls`. Add them to `name` and `sockets` in
  `src/programs.rs`, and to `start` only with windows. Then quiet, `kill`, `restart` and the log work for them too. Commands that
  begin with `controls` end in `Live::run`, at `Window::Controls`.
- **The clock is `real` with windows**, unless `--clock` says something else. The world needs `--utc-offset` then, or it shows UTC. Nobody
  passes that yet.
- **A window that is closed** looks like a program that has ended by itself. Say so, or end the instance.
- **Recording** sees taps in windows already, as `screen-program` reports them. With the real clock the times between them are written too.

## Tests
`cargo test -p sim`, about 2 seconds.

- `tests/core.rs`: what needs no program.
- `tests/program.rs`: the command itself: wrong words, a program that died, two at once, what is kept of a failure, and that a recording gives
  the same screen again. It also plays everything in [maphos/scenarios](../../scenarios).
- `tests/fuzzing.rs`: random words and logs. Longer: `maphos/check fuzz sim`.
