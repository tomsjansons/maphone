# Using the phone that doesn't exist

maphOS runs on the laptop, and a made-up world around it calls, texts and lets time pass. This page is for people and for coding agents. All
output here is real. Only long paths are shortened to `...`.

**Real:** our programs, Alpine with its tools, and the sandbox. **Made up:** calls, texts, battery, network and time. Nothing here can call
anybody, and nothing touches the A30.

**It can't show** how fast the phone is, how long the battery lasts, how touch feels, sound, or anything about our kernel, start-up, sleep
and ARM.

## What you need
- **Podman**, and nothing else. No root. Everything is built and runs in a container.
- **The internet the first time**, and a few minutes for it. It gets Alpine, Rust and the crates. After that all works offline.
- **For the windows** a desktop with Wayland or X11. Everything else works without.

All commands work from any folder. File names count from there too, and need the whole path if you are outside `maphos/`, `build/maphos/` and
the top of the repository. Here everything is run from the top.

## The first start
```
$ maphos/sim start
world, phone, screen and controls run, and all is quiet. Look at it with maphos/sim tree
In the phone's window, F12 is the power button. Close it to end everything, or use maphos/sim stop
```
Two windows open: the phone, and the controls for the world around it.

1. Click **Anna calls** in the controls. The phone rings, and the call is at the top of the controls.
2. Click **Answer** on the phone. The seconds count.
3. Click **Hang up**. It says "Call ended" and who hung up. **Close** goes back.
4. Click **Text Mum** on the phone and send something. It appears in the controls under **Texts from the phone**, and says when it has arrived.
5. **F12** turns the phone off, and on again. Click its window first.

Closing the phone's window ends everything. Closing the controls leaves the phone alone.

## The same by command
This works with windows and without. Without them time stands still until you move it, so it gives the same each time.

```
$ maphos/sim start --headless
world, phone, screen and controls run, and all is quiet. Look at it with maphos/sim tree
$ maphos/sim controls tap "Anna calls"
controls tap "Anna calls" -> tapped "Anna calls" at 144,489
$ maphos/sim tree
screen 540x1132, 150 %
Window at 0,0 540x1132
  Group at 0,0 540x1132
    Group at 24,18 492x26
      Label "09:00" at 24,18 57x26
      Group at 90,31 132x0
      Label "4G 90 %" at 231,18 84x26
      Group at 324,31 132x0
      Label "80 %" at 465,18 51x26
    List at 24,62 492x1052
      Group at 24,62 492x252
        Heading "Anna" at 48,80 444x46
        Label "+99900000001" at 48,138 444x31
        Group at 48,181 444x31
          Label "Ringing here" at 48,181 143x31
        Group at 48,224 444x72
          Button "Refuse" at 48,224 213x72
          Button "Answer" at 279,224 213x72
$ maphos/sim tap "Answer"
tap "Answer" -> tapped "Answer" at 385,260
$ maphos/sim time +10s
time +10s -> time: 2027-01-04 09:00:10
$ maphos/sim expect "00:10"
expect "00:10" -> it is so
$ maphos/sim screenshot build/maphos/call.png
screenshot build/maphos/call.png -> .../build/maphos/call.png: 540x1132
$ maphos/sim tap "Hang up"
tap "Hang up" -> tapped "Hang up" at 154,260
$ maphos/sim expect "Hung up here"
expect "Hung up here" -> it is so
$ maphos/sim press power
press power -> pressed power
$ maphos/sim expect off
expect off -> it is so
$ maphos/sim stop
stopped. The phone's data is still there
```

`maphos/sim call from anna` does the same as the click. `maphos/sim help` lists everything, and so does
[the language](../maphos/modules/scenario/README.md#the-language).

## Scenarios
A scenario is a file with one command in each line. With `expect` it is a test.

### Write one
"Mum calls, and while it rings dad texts and the battery is dying." As a file, `build/maphos/mine.scenario`:

```
# mum calls, dad texts, the battery is dying
battery 3
call from mum
text from dad "Kad būsi mājās?"
expect "Mum"
expect "Answer"
tap "Answer"
time +10s
expect "00:10"
battery 0
expect off
```

To find out what to expect, do it once by command and look at `tree`. Or look up
[the labels of the phone](../maphos/modules/test-screen/README.md#what-tests-can-look-for).

### Play it
Nothing has to be started. Each scenario gets a new phone: Monday, 4 January 2027, 9:00, battery 80 %, good network.

```
$ maphos/sim play build/maphos/mine.scenario
ok      build/maphos/mine.scenario
1 passed, 0 failed
```

**To keep it as a test,** put it into `maphos/scenarios/`. It has to begin with a comment that says what it shows. `maphos/check` plays all that
are there. This one is there already, as `mum-dad-battery.scenario`.

### When it fails
The same with `expect "00:20"` in place of `"00:10"`:

```
$ maphos/sim play build/maphos/mine.scenario
FAILED  build/maphos/mine.scenario
  line 9: expect "00:20" -> FAILED: expected "00:20", but nothing is called that. The closest: "00:10", "09:00", "3 %", "Hold", "Keys"
  kept in .../build/maphos/play/mine: log.txt, tree.txt, tree.json, screen.png
0 passed, 1 failed
```

The folder holds that moment. `tree.txt` says what was on the screen, `tree.json` also how it looked, `screen.png` shows it. `log.txt` has
everything that all programs did, the newest last:

```
$ tail -n 3 build/maphos/play/mine/log.txt
    10.000 phone       effect {"ask":{"id":25,"request":{"wake_at":{"at":11000}}}}
    10.000 phone       event {"answered":{"body":{"at":10000,"result":{"Ok":"done"}},"id":25}}
           test-screen command {"tree":{"style":true}}
```

The number is made-up time in seconds. If that isn't enough, start a phone with `--headless`, and say the lines one by one, with `tree` and `log`
in between.

### Record one
Start a phone, and then the recorder in another terminal, or behind `&`. What is clicked in both windows is written down, and so are commands.

```
$ maphos/sim start --headless --name rec
world, phone, screen and controls run, and all is quiet. Look at it with maphos/sim tree --name rec
$ maphos/sim record build/maphos/mine-too.scenario --name rec &
recording into .../build/maphos/mine-too.scenario. End it with Ctrl-C or maphos/sim record --stop --name rec
$ maphos/sim battery 3 --name rec
battery 3 -> battery: 3%
$ maphos/sim controls tap "Mum calls" --name rec
controls tap "Mum calls" -> tapped "Mum calls" at 144,573
$ maphos/sim tap "Answer" --name rec
tap "Answer" -> tapped "Answer" at 385,260
$ maphos/sim controls tap "+1 min" --name rec
controls tap "+1 min" -> tapped "+1 min" at 144,964
$ maphos/sim record --stop --name rec
.../build/maphos/mine-too.scenario is finished
the recording is finished
$ cat build/maphos/mine-too.scenario
# How it was at the beginning:
battery 80
charging off
network 4g 90
time 2027-01-04 09:00:00 +02:00
# What happened:
battery 3
call from Mum
tap "Answer"
time skip 1m
$ maphos/sim play build/maphos/mine-too.scenario
ok      build/maphos/mine-too.scenario
1 passed, 0 failed
```

Then add the `expect` lines. Begin right after `start`, as calls that are going on already can't be written down.

## Rules to know, above all for agents
- **Time is made up.** With `--headless` it stands still. Never `sleep`: `time +10s` lets it pass, `wait "Call ended"` lets it pass until that is
  there. With windows the laptop's clock counts, and both really wait.
- **`time +1h` or `time skip 1h`?** With `+` the phone can do something at each moment in between. With `skip` it hears of everything
  afterwards, as if it had slept. Take `+` if you aren't sure.
- **Each command ends when all is quiet,** so the next one sees what came of it. There is no need to wait or to look twice.
- **A tap in the controls says only that the button was pressed.** If the world refuses what it does, such as a second caller while one rings, that is in the
  notice at the bottom: `controls expect "Nothing went wrong"`. A command such as `call from mum` fails by itself, and says why.
- **`expect` sees only what is on the screen.** What is scrolled away fails, and the page of the controls is long. `tap` scrolls there by itself.
- **Labels are whole,** and large and small letters count. `tap "Hang"` finds nothing. The error names what is there:
  `nothing is called "Hang", only "Hang up", "Hold", "Keys"`.
- **The end of a command:** 0 it worked, 1 it didn't or isn't so, 2 the words are wrong.
- **Files must be in `maphos/` or `build/maphos/`.** Only those can be seen from inside, and only `build/maphos/` can be written.
- **Give your phone a name,** such as `--name agent`, in each command. Then you don't disturb the one that somebody has open. Stop it when you are
  done. `play` doesn't need that.
- **What only needs looking at needs no window:** `tree` and `screenshot` say it all. `expect rules` finds text that is cut off or can't be read,
  and buttons that are too small.
- **Changed a program?** `restart phone` builds it and starts it again, and the call goes on. If the messages between programs have changed,
  `stop` and `start`.

## Resetting the phone
All that the phone remembers is in `build/maphos/instances/<name>/data/`. The name is `phone` if you gave none. This deletes that folder, also
while the phone runs, and puts the contacts back:

```
$ maphos/sim reset
the phone has forgotten everything but its contacts
```

Deleting the folder yourself does the same. Stop the phone before, as it remembers everything while it runs.

## Checks
```
$ maphos/check
== Formatting
== Clippy
== Building the fuzzer
== Tests
fuzz: fuzz: 3 passed, 0.0 s
...
sim: program: 25 passed, 6.5 s
wire: wire: 1 passed, 4.2 s
== Fuzzing, the short round
wire: 5000 inputs, 443 places in the code reached, 1.1 s
...
== All good
```

On the laptop this takes 30 seconds when little has changed, 20 of them for the tests. The first time it takes about 5 minutes.

Fuzzing for longer, here one module for 60 seconds:

```
$ maphos/check fuzz world 60
== Building the fuzzer
world: fuzzing for 60 seconds, seed 69823327
world: 32977 inputs, 2861 places in the code reached, 61.0 s
```
A find is kept in `build/maphos/fuzz/finds/`, and the last line is the command that repeats it. More in [fuzz](../maphos/modules/fuzz/README.md).

## What goes wrong most
| It says | Do this |
|---|---|
| `nothing runs here. Start it with maphos/sim start --headless` | That, and with the same `--name` |
| `rec is running already. End it with: maphos/sim stop --name rec` | That, or take another name |
| `maphos-other belongs to another copy of the repository` | Names are shared by all copies. Take another `--name` |
| `can't read .../docs/plan.md: No such file or directory ... Only files in .../maphos/ and .../build/maphos/ can be seen from here` | Put the file there |
| `no Wayland or X11 found, so no window can be shown` | `start --headless` |
| `expected "Hung up hre", but nothing is called that. The closest: "Hung up here", ...` | Use the whole label. `tree` shows all |
| `"tpa" is no command`, and what is possible | `maphos/sim help` |
| `phone has ended by itself`, with what it printed and the end of its log | A fault in our code. The message and `maphos/sim log` say where. `restart phone` goes on |
| `not quiet after 5 s: phone doesn't answer` | That program is busy or stuck. `maphos/sim log` says what it did last |
| `podman is missing` | Install it with your package manager |

On X11, when the desktop ends while the windows are open, the container stays. `maphos/sim stop` ends it.

## More
- [maphos/README.md](../maphos/README.md): how it is built, and why
- [sim](../maphos/modules/sim/README.md), [controls](../maphos/modules/controls/README.md), [scenario](../maphos/modules/scenario/README.md): each in detail
- [roadmap/00-dev-environment.md](../roadmap/00-dev-environment.md): what it was meant to be, and what came out differently
