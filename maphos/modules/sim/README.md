# sim

The command for the phone that doesn't exist: starts it, tells it what to do, says what is on its screen, plays scenarios and records them.
From the laptop it is `maphos/sim`, which runs this in the container.

```sh
maphos/sim start                                 # the phone and its controls, in two windows. Add --name NAME for more than one
maphos/sim start --headless                      # the same without windows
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
- **`start [--headless] [--size] [--theme] [--clock] [--utc-offset]`, `stop`, `reset`.** `--size` is that of the phone. The contacts of the phone are the people of the world.
- **Everything in the [language of scenarios](../scenario/README.md#the-language):** carries out the steps that `scenario` asks for.
- **`play FILE...`**, up to 4 at the same time.
- **`record FILE`** and `record --stop`.
- **Errors** say what is there instead, and what to do next. They end with 1, and words that can't be understood with 2.

## Does not handle
- What a command means, comparing, and the lines of a recording: `scenario`.
- The container, and building: `maphos/sim`.
- What a window does with mouse and keys: `window` and `screen-program`.
- Names: an instance is its folder.

## Good to know
- **All programs are in this one file.** It starts itself under the name `world`, `phone`, `test-screen` or `controls`. So they always fit together,
  and there is one thing to build.
- **`run/programs.json` says which programs should run**, with the number of each process and when it began. Each `sim` reads it, and looks
  whether all of them still do before every step. If one has ended by itself, the command fails with what it printed and the end of
  its log. What was killed by command or closed by hand isn't in the list.
- **`kill` waits until the others have noticed**, which they show by having no connection to it any more. So the next line of a scenario can
  expect what they show then.
- **`restart` takes the newest build:** `maphos/sim` builds first. This is the quick way to try a change in one program. If the messages
  have changed too, start everything anew.
- **Logs** are from the last `start`. `log/<program>.jsonl` is what happened, and `log/<program>.txt` what the program printed. `log`
  shows both.
- **Time:** without a window it moves only by command. `start --headless --clock real` follows the laptop.
- **Every command** fails if it isn't quiet after 5 seconds, and `start` after 20.
- **`reset`** deletes `data/` and nothing else. If the phone runs it is started again, and the world goes on. It works on a stopped one too.
- **Two commands at once** are fine. Those that start or end programs wait for each other, for 20 seconds at most.
- **A list that can't be read,** such as one from an older version, doesn't stop `start`. If programs still run, `start` and `stop` find them by
  their command line. All other commands say that it is broken.
- **If the disk is full** a program that was just started is ended again, as nobody may run who isn't on the list.
- **Files:** a name alone is a file where you are. In the container only `build/maphos/` can be written. Both the names there and those of the
  laptop are understood, and the answer has that of the laptop.

## Playing
- Only files in `maphos/` and `build/maphos/` can be played, as the container sees no others. The error says so.
- Each file gets a new phone in `/tmp`, without a window, the size of the A30.
- **What fails leaves a folder**, `build/maphos/play/<name of the file>/`, with `log.txt`, `tree.txt`, `tree.json` (with the looks) and
  `screen.png`, all from that moment. It is deleted when the same scenario is played again. A program that is gone can't give its part.
- Pictures that a scenario takes go to the same folder, and stay.

## Recording
- **Whoever records counts for quiet**, like the controls. It is a program with a socket of its own, `record.sock`, and each command of
  `sim` ends only after it was written down. Without that, a tap and a call that come right after each other could be written in the
  wrong order, as they come from two programs.
- **The file is whole at any moment,** as each time a new one takes the place of the old one. So Ctrl-C is fine. Without a terminal use
  `record --stop`. `stop` ends it too. If a recording can't start, there is no file.
- It goes on when a program is killed and started again, and writes that down.
- A call that was going on before can't be brought back, and where the screen was isn't in it. So begin right after `start`.
- **Clicks in the controls** are written down as the commands they cause, such as `call from Anna`. Time that was skipped there becomes
  `time skip 10s`, so the phone hears of it in one go again when it is played.
- With the laptop's clock the time between two things is written too, so a recording of windows can be played without.
- A file that is there is never replaced.

## Windows
- **`start` opens two:** the phone and the [controls](../controls/README.md). All commands work on them too, and what they do is seen there.
- **Closing the phone ends everything**, like `stop`: without its screen it is of no use. **Closing the controls** leaves the phone alone, and
  `restart controls` brings them back. Neither counts as a crash.
- **When the desktop ends**, such as when you log out, that closes the windows, so everything ends too. Only on Wayland: on X11 the library ends the two
  programs with windows itself, and world, phone and container stay until `stop`.
- **F12 is the power button.** `press power` does the same.
- **The clock follows the laptop**, in its time zone: `maphos/sim` passes `--utc-offset`. With `--clock manual` time passes only by command and by
  the controls. When summer time begins while it runs, the phone's clock doesn't notice.
- Without a display `start` fails at once and says so.
- `--headless` starts the controls too, without a window. So scenarios can tap there.

## Tests
`cargo test -p sim`, 3 to 7 seconds. Time is made up in all but two, which record with the real clock. One of them lets 20 ms pass.

- `tests/core.rs`: what needs no program.
- `tests/program.rs`: the command itself: wrong words, a program that died, two at once, what is kept of a failure, and that a recording gives
  the same screen again, also one of taps in both the phone and the controls. It also plays everything in [maphos/scenarios](../../scenarios).
  In `tests/program/`: several commands at once, what is left when something went wrong, and a stand-in for a program that is slow to
  notice or to write down, as the real ones are too quick to show whether `sim` waits for them.
- `tests/laptop.rs`: `maphos/sim` itself, with a small script in place of Podman. Not tested: windows, and what only the real one does.
- `tests/fuzzing.rs`: random words and logs. Longer: `maphos/check fuzz sim`.
