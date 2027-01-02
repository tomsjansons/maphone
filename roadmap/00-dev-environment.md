# 00: Development environment

**State:** built on 2027-01-02. Done once a person has clicked through the two windows. **Needs:** nothing, only the laptop. How to use it: [docs/maphos.md](../docs/maphos.md).

**Still open:**
- No person has tried it with a real mouse and keyboard yet. Clicks were tested by command, and the windows only opened.
- The device layer was checked only against the documentation of ModemManager and oFono, not with a modem.

A phone in a window. It runs the real Alpine and our real programs, and only the devices are made
up. The first device to work is the telephone: somebody who doesn't exist calls you.

## Done when
One command opens two windows, the phone and its controls. A click on "Anna calls" makes the phone ring. You
answer, see the seconds count, and hang up.

Then somebody tells a coding agent: "mum calls, and while it rings dad texts and the battery is dying". The agent
plays that with commands, looks at the screen, and keeps it as a test.

## What is real and what is made up

| Part | |
|---|---|
| Our programs, and the rules between them | Real, the same code as on the phone |
| Alpine: shell, tools, users, files | Real, in a container |
| The sandbox | Real. Needs Landlock, which worked in a test |
| Screen, touch | A window and the mouse |
| Sound | The laptop's. Not in this task |
| Calls, texts, battery, network, sensors, time | Made up |
| Kernel | The laptop's |

**It can't show** how fast the phone is, how long the battery lasts, how touch feels, or anything about our own
kernel, start-up, sleep and ARM. Those need [09](09-virtual-machine.md) and [10](10-on-the-a30.md).

## Parts

```
  laptop
  ┌───────────── container: Alpine ─────────────┐
  │  screen ─── phone service ─── device layer  │
  │                                    │        │
  │            made-up world ──────────┘        │
  │              │         │                    │
  └──────────────┼─────────┼────────────────────┘
          controls window  command `sim`
```

| Part | Job |
|---|---|
| **Device layer** | A Rust interface: what any phone can do, and what it can report |
| **Phone service** | Owns the devices. Everything else asks it. Later also permissions and the log |
| **Screen** | Draws the phone. In this task only a plain test screen in Rust: clock, battery, network, and the call. The real one is [01](01-interface.md) |
| **Made-up world** | A program of its own that holds the people, the battery, the network and the time. It goes on when the phone service is restarted, as the real world does |
| **Controls and `sim`** | Both send the same messages. So whatever can be clicked can be tested |

They talk in lines of JSON over a local socket.

### Modules
In `maphos/`, apart from the kernel work. Each has a README, a pure core and a thin shell, as the
[master plan](masterplan.md#how-we-write-code) wants.

| Module | Its core | Its shell |
|---|---|---|
| `device-api` | The requests, the reports, and which order of them is allowed | None. Only definitions |
| `wire` | Messages to lines of JSON and back | Reading and writing the socket |
| `world` | People, battery, network and time: a command or a tick goes in, reports come out | Socket, real clock |
| `phone` | The state of calls, texts and devices | Sockets, starting and stopping |
| `test-screen` | State to a tree and a list of things to draw, taps to requests | Window, mouse |
| `controls` | The same for the controls | Window, mouse |
| `scenario` | Reads a script, decides the next step, compares what it expects | Files, sockets |
| `sim` | Words of the command line to messages | Terminal, starting the container |

## The device layer
One level above the kernel: "start a call to this number", not "write these bytes to the modem". It starts
small, and grows when a task needs more.

| Device | The phone can ask | The phone is told |
|---|---|---|
| Calls | start, answer, hang up, hold, send a tone | a call comes in, or changes its state |
| Texts | send | received, delivered, failed |
| Battery | level, charging | either changes |
| Network | kind, strength | either changes |
| Time | now, wake me at | the clock was set |

Rules:
- Every request can fail or never be answered. The simulator does both on demand.
- Every device can be missing. The A30 has no working modem for now, and the phone must still start.
- Nothing above this layer may know whether it is the simulator. A test build that checks for it
  counts as a fault.

## A call

```
  out:  starting ─> ringing there ─> active <─> on hold
  in:   ringing here ──────────────> active <─> on hold
  from every state ─> ended, with a reason
```

Reasons: hung up here, hung up there, busy, no answer, refused, no network, failed, line lost.

At most one call is active. A second one that comes in waits, and answering it puts the first on hold.

**The made-up people:**

| Who | What happens when you call |
|---|---|
| Anna | Answers after 3 seconds |
| Mum | Answers after 8 seconds, hangs up after 30 |
| Dad | Refuses the call, and sends a text instead |
| Jānis | Is busy |
| Work | Never answers |
| A number nobody has | Fails at once |
| 112 | Answers. Clearly marked as made up. Here for the emergency screen in [02](02-dialer-and-stock.md) |

The simulator has no way to reach a real telephone network, so none of this can call anybody.

## The command `sim`
For people, scripts and coding agents alike. Everything can be done without a window.

```sh
sim start --headless      # several can run next to each other, each with a name
sim call from mum
sim text from dad "Kad būsi mājās?"
sim battery 3
sim network none          # or slow, good
sim time +1h
sim device calls off      # as if the phone had no modem

sim tree                  # what is on the screen, as text or JSON. --style adds the looks
sim screenshot now.png
sim tap "Answer"          # by its label, or by position
sim type "On my way"
sim wait "Call ended"     # by the made-up clock, with a limit
sim log                   # what happened so far
```

**A scenario is a file of the same commands**, and with `expect` it is a test:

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

- `sim record` writes down what somebody clicks, as such a file.
- A failed test keeps the log, the tree and a picture of that moment.
- Every command says what happened, and ends with an error if it didn't work. An agent must not
  have to guess.

## Testing the screen
**There is no ready-made one for us.** Tools such as Playwright or Appium belong to browsers, Android and iOS. Our
screen is our own, so we have the tree, the input and the clock in our hands already, and need little.

The model is `egui_kittest` from the Rust library egui: find an element by its label, tap it, let everything settle,
and look again. It builds on **AccessKit**, a description of what is on a screen, made for screen readers.

**AccessKit isn't enough for looks.** It has fields for background and text colour, font, size and place, but none for
borders, rounded corners, spacing, shadows or what lies on top of what. So there are three things to look at, all from the
same screen:

| | Answers | Comes from |
|---|---|---|
| **Meaning** | Is there a button "Answer", and can it be pressed? | AccessKit's format, proposed. Also for agents and screen readers |
| **Style** | Is it blue? How large, where, in which font? Does it cover something? | Our own tree, after layout and themes are worked out |
| **Picture** | Does it really look right? | The finished drawing |

```
expect "Answer"
expect "Answer" enabled
expect "Answer" color = theme.accept
expect "Answer" height >= 48
```

- **Compare with the theme, not with a number**, where possible. Then a new shade of green breaks no test, but a wrong
  button does.
- **Some rules hold for every screen** and are checked by themselves: text can be told from its background, buttons are
  large enough for a finger, no text is cut off, nothing lies outside the screen.
- `sim tree` shows the meaning, `sim tree --style` the rest.
- Try `kittest`, the test library on top of AccessKit, before writing our own for the first kind.

| Kind of test | Finds | How many |
|---|---|---|
| Cores, by fuzzing | States that nobody thought of | Most |
| Meaning: tap, and read what is there | Wrong behaviour | Many |
| Style: read colour, size and place | A wrong state, unreadable or cut off text | Some |
| Picture compared with a stored one | Wrong looks | Few. They break with every change of the design |

Pictures in tests are drawn by the processor alone, as graphics chips differ in details.

## Steps
1. **The container.** `maphos/sim` starts Alpine with the repository inside. Alpine's version and processor type
   are pinned: on the laptop, fetching the ARM image once replaced the normal one under the
   same name. Only the repository and the phone's own data folder are visible from inside, not the home folder.
2. **Building and checking.** Rust builds inside the container, so programs get Alpine's C library. One command runs all
   tests and a short round of fuzzing. Downloads and build results are kept between runs.
3. **`device-api`, `wire` and `world`**, with battery, network and time. Then `sim` for them.
4. **`phone`**, connected to the world.
5. **Calls**, by command only, with tests for every state and reason above.
6. **`test-screen` without a window:** tree, picture, tap. Then `scenario`.
7. **The windows:** the same screen for the eyes, and the controls. Two sizes: 540x1132 as on the A30, and a modern one.
8. **Texts.**
9. **A page on how to use it**, for people and for coding agents. Also how to reset the phone: delete its data folder.

## Tests
- Every path in the drawing above, and every reason for the end of a call.
- Two calls at once. A call that comes in at the moment you start one.
- The network is lost during a call.
- The phone service is killed during a call and started again: it finds the call and shows it.
- The world is killed: the phone says that the devices are gone, and goes on when they are back.
- No modem at all: the phone starts, and calling says why it can't.
- The scenario above with mum, dad and the battery.
- **Fuzzing:** random calls, texts, losses and taps in any order. Never a crash, never two active calls, never a
  call that can't be ended. The same input twice gives the same output. Whatever it finds becomes a normal test.
- The tests need no window, use nothing but made-up time, and run at the same time without
  disturbing each other. All of them in under a minute. Long fuzzing is run apart from them.

## What came out differently
- **More modules.** What the phone shows a screen (`phone-api`) and the commands of the simulator (`sim-api`) are modules of their own, and so are
  drawing (`ui`), windows (`window`) and what both screens share (`screen-program`). Some hold only tests. All of them:
  [maphos/README.md](../maphos/README.md#modules).
- **The container sees less:** only `maphos/` and `build/maphos/`, as `backup/` may hold dumps.
- **Neither AccessKit's format nor kittest is used,** only AccessKit's roles. [Why](../maphos/modules/ui/README.md#why-not-accesskit-and-kittest-themselves).
- **The device layer has more:** resuming a call, the whole state of each device, and telling the modem that a text is stored.
- **A call can end for an unknown reason.** The world has only those above. But when it was away, the phone can't know which it was.
- **Time passes in two ways.** `time +` stops at each thing that is due. The controls and `time skip` don't.
- **`sim` knows more:** `wait`, `kill`, `restart`, `press`, `fault`, `other side`, `expect rules`, and a tap in the controls.
- **A few tests use real time,** together about two seconds: those about the laptop's clock, and the one about a lost alarm, which the phone notices only
  with a real clock.

## Not in this task
Luau, apps, a real design, permissions, agents, voice, the sound of a call, sandboxing our own programs.

## To decide when starting
- **What draws the window.** The test screen is thrown away in 01, but the window should come from a library that can
  stay.

## Risks
- The device layer could fit only the simulator. Check it against what real modems offer, through
  ModemManager or oFono, before calling the calls part done.
- A container isn't a strong wall: programs in it reach the desktop's windows. Fine for our own
  code. Don't test other people's extensions with it.
