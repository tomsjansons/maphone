# maphOS

The phone system, and the made-up world it is developed in. What it is for and where it goes:
[master plan](../roadmap/masterplan.md). This part: [task 00](../roadmap/00-dev-environment.md).
**How to use it: [docs/maphos.md](../docs/maphos.md).** This page is about how it is built.

Nothing here knows the kernel work in the rest of the repository, and nothing here touches a phone.

## Design
Decided before the first line of code, so that the modules fit together.

### Modules
In `modules/`, one crate each, with a README: what it is for, what it handles, what it does not
handle and who does.

| Module | Core | Shell |
|---|---|---|
| `device-api` | What any phone can do and report, and which order of it is allowed | None |
| `phone-api` | What the phone service shows the screen, and what the screen can ask of it | None |
| `sim-api` | Messages that control the simulator: to the world, to a screen, and their replies | None |
| `wire` | Messages to lines of JSON and back, counting, and when all is quiet | Unix sockets |
| `world` | People, battery, network, time | Socket, real clock |
| `phone` | Calls, texts, devices | Sockets, data folder |
| `phone-world` | `phone` against `world`, only for tests | None. Tests with both programs |
| `ui` | Tree, layout, themes, finding, list of things to draw, drawing into pixels | None |
| `window` | Where the picture lies in the window, and the mouse as a finger | winit and softbuffer: a picture out, mouse and keys in |
| `screen-program` | What all programs with a screen share: an app, its screen, and the commands of `sim` for it | Sockets, pictures in files |
| `test-screen` | Phone state to a tree, taps to requests | Only who it is. The rest is in `screen-program` |
| `screen-world` | | None. Tests with the programs `world`, `phone` and `test-screen` |
| `controls` | The same for the controls | The same |
| `scenario` | Commands as text and back, the next step, comparing, recording | None |
| `sim` | Its own words, which programs should run, all logs as one | Terminal, files, starting and stopping the programs, playing, recording |
| `fuzz` | | Runs the fuzz target of every core |
| `container-test` | | None. Tests that the container keeps its promises, such as Landlock |

`phone`, `test-screen` and `ui` never depend on `world` or `sim-api`, with three exceptions: `ui` describes a screen in the
types of `sim-api`, `screen-program` around `test-screen` answers its screen commands, and the fuzz target and the tests of
`test-screen` give it such commands. What needs `phone` and `world` together is in
`phone-world`, and with the screen in `screen-world`. Nothing above the device layer may know that it is a simulator.

### Shape of a module
- `src/lib.rs` is the core: `#![no_std]`, with `alloc`. No files, network, clock, chance, threads, or maps with
  a random order. `src/main.rs`, or `src/shell.rs` behind the feature `std`, is the shell, and decides nothing.
  With `shell.rs`, `main.rs` only calls it. Then tests of other crates can run the program too.
- A core is `fn step(&mut State, Event) -> Vec<Effect>`, or a pure function.
- It never panics, whatever comes in. What can't be is an error or is ignored, and is logged.
- **Fuzzing:** each core has `pub fn fuzz(data: &[u8])` in `src/fuzzing.rs`, behind the feature `fuzz`. It turns bytes into
  a run of events, and asserts the rules. It is listed once in `modules/fuzz`. Finds become normal tests.

### Programs and sockets
One instance is one folder. Two instances share nothing.

```
<instance>/data/         the phone's own data. Deleting it resets the phone
<instance>/run/          device.sock   world listens, phone connects
                         world.sock    world listens, sim and controls connect
                         phone.sock    phone listens, screens connect
                         screen.sock   test-screen listens, sim connects
                         controls.sock controls listen, sim connects
                         record.sock   sim record listens, sim connects
                         programs.json which programs should run, by sim
                         record.json   who records, by sim record. Taking it away ends the recording
                         lock          held by the one command that may change programs.json
<instance>/log/          <program>.jsonl, one line for each thing that happened
                         <program>.txt, what it printed
```

`world`, `phone`, `test-screen` and `controls` are processes of their own, each given the folder with `--instance`.
Any of them can be killed and started again. Who connects tries again until it works, every 20 ms.

One line of JSON is one message, at most 1 MiB. A tree with style can be longer, see
[screen-program](modules/screen-program/README.md#good-to-know). A line that can't be read is logged and answered with
an error. It never ends the program.

### The device layer
- **A request has a number and gets one answer or none.** The phone gives up after a time by the phone's clock.
- **A report** comes unasked. After connecting, the phone asks each device for its whole state, so a restarted phone finds
  a call that is going on. A missing device answers "missing".
- **The device gives calls their numbers**, for both directions.
- **Time:** every answer and report carries `at`, milliseconds since the device started, which never go back. Lengths of calls
  are counted with it. `at` and the alarm belong to the connection, so they are never missing, and the phone can always
  give up waiting. The time of day is a device, separate, and can be set or missing.

### Made-up time
The world owns it. With the clock `manual`, nothing moves until a command says so. With `real` the shell of
`world` passes on the laptop's, in the zone that `maphos/sim` found there. Time that the laptop slept passes too, in one go as with `time skip`. Without a window `manual` is the default, with one `real`.

"Time + 1 hour" must not jump over what happens in between. So the world goes to the next thing
that is due and stops there, `sim` waits until all is quiet, and repeats that until the time is reached. The controls don't know when it is
quiet, so there time is skipped in one go, and the phone hears of everything afterwards, as if it had slept.

### When is it quiet?
A command may cause messages that cause messages. `sim` must look only when the last one has been
handled, and sleeping "long enough" isn't a way to do that.

Each program counts, for each connection between programs, messages sent and messages **completely** handled, which
means that everything caused by them has been sent. Asked with `counts`, it tells them. `sim` asks all programs,
again and again. When two rounds in a row are the same, and everything sent has been handled, it is quiet.
Connections to `sim` itself aren't counted. `sim record` is the exception: it counts like any program, so that a command ends only after it
was written down. Otherwise two things from two programs could change their order.

**Only `sim` knows which programs should be running**, and its list is the whole truth:
- A program on the list that doesn't answer, a missing connection between two of them, or one that only one end knows, is
  not quiet.
- Commands that change the list do so one after the other: each locks `run/lock` and reads the list again. All others read it again
  while they wait.
- Connections to a program that isn't on the list are ignored, whether missing or left over. So it can be quiet after
  the world was killed on purpose.

**A program names the other end by its socket.** The phone is connected to `device`, and never learns that this is `world`.
Who listens knows the name from the first line of who connects. `sim` has for each program the sockets it listens on,
and so finds out who is meant. When a program was stopped, the others may notice it a moment after `sim` finds it quiet:
wait for what they show then. `sim kill` does that by itself: it waits until no other program has a connection to it.

**Quiet doesn't know who waits for the laptop's clock.** There is one such case: the phone, while its requests for the alarm
go wrong. See [phone](modules/phone/README.md#when-something-goes-wrong).

Every command of `sim` ends when it is quiet, or fails after 5 real seconds and says who is busy. `start` has 20.

### What draws
- `winit` for the window and `softbuffer` to show the pixels. Both can stay after the test screen is gone.
- `tiny-skia` draws into pixels on the processor, `cosmic-text` sets the text. The font is a file in the
  repository with a free licence, with Latvian letters. System fonts are never used, so pictures are the same everywhere.
- The screen has the same tree with and without a window. A window only shows the picture.
- `start --headless` runs the controls too, so scenarios can tap in them.

### Container
Programs are built and run in Alpine with its own Rust, for musl. Only `maphos/` and `build/maphos/` are visible
inside, not the rest of the repository: `backup/` may hold dumps with the IMEIs.

## Building and checking
All it needs on the laptop is Podman. Both commands work from any folder, and build the image when it
is missing or `Containerfile` has changed.

```sh
maphos/check                          # format, clippy, all tests, a short round of fuzzing
maphos/check fuzz                     # fuzz each module for 60 seconds
maphos/check fuzz world 600           # one module, for 10 minutes
maphos/check fuzz repeat world FILE   # try one input again. A find prints this line
maphos/check cargo add -p world NAME  # any command of cargo, with the internet and writable source

maphos/sim shell                      # a shell in Alpine
maphos/sim start                      # two windows: the phone and its controls
maphos/sim start --headless --name a  # without windows, in the container `maphos-a`
```

- **Only downloading has the internet.** Building, tests and the simulator run without any. After the first time
  everything works offline.
- **The source can only be read** from inside, because `check` and `sim` are in it and run on the laptop.
- **`maphos/check cargo ...` is the one exception to both:** it has the internet and can write the source. Build scripts of crates
  that it runs have both too. So use it to change `Cargo.toml`, `Cargo.lock` or the formatting, not to build or test.
- **Test programs run at the same time**, up to 4, and so do the targets of the short round. So a test mustn't use a folder or a
  socket that another one could use. Of a program that failed everything is shown, of the others one line.
- **With little memory**, `CARGO_BUILD_JOBS=2 maphos/check` builds with 2 compilers at once and not 4.
- **New module or crate:** run `maphos/check cargo fetch`, and commit `Cargo.lock`. `check` never changes it by itself.
- **Everything made is in `build/maphos/`:** `cargo/` downloads, `target/` programs, `fuzz/` finds, `instances/` the phones,
  `play/` what is left of scenarios that failed. Each
  copy of the repository has its own. Deleting it costs only time, and the data of the phones.
- **Two at a time** is fine, in one copy or in several. Names of running phones are shared by all copies, so `sim`
  refuses a name that another copy uses.
- **Names of files** mean the same inside when you are in `maphos/`, in `build/maphos/`, or at the top of the
  repository. Other places can't be seen from inside. `maphos/check cargo` runs in `maphos/`, unless you are deeper in it.
- **Old images** stay when `Containerfile` changes, at about 740 MB each. `podman images maphos-dev` shows them.

**How `maphos/sim` does it:** it builds our programs, which are all in one file, and starts a container that only waits for its end. In it
it runs `sim --instance FOLDER WORDS...`, without `--name`. `sim start` starts the programs, lets go of the terminal, and ends when all is
quiet. If it fails, the container goes. `sim stop` is asked first, then the container goes too. When somebody closes the phone's window, `sim` ends the container from inside. `play` has a container of its own.
If no phone runs, the words go to `sim` in a container of its own all the same. It says which ones are wrong, or that nothing runs, and carries out `reset`.

## Trying things, and scenarios
```sh
maphos/sim start                      # two windows. Click "Anna calls". F12 is the power button
maphos/sim start --headless           # without. Then: call from mum, tree, tap "Answer", time +10s, screenshot FILE, log, stop
maphos/sim help                       # everything that can be said
maphos/sim restart phone              # builds first. The quick way to try a change
maphos/sim reset                      # the phone forgets everything
maphos/sim record build/maphos/mine.scenario   # writes down what is done from now on. record --stop ends it
maphos/sim play maphos/scenarios/*.scenario
```

**A scenario is a file with one command in each line,** and with `expect` it is a test. Those in `scenarios/` are played by `check`. To
add one, put a file there that begins with a comment about what it shows. Of one that fails, the log, the tree and a picture are kept in
`build/maphos/play/`, and the error names the folder. [The language](modules/scenario/README.md#the-language),
[more about sim](modules/sim/README.md).
