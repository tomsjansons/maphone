# scenario

The one language for the words after `sim` and the lines of a scenario file. Also how a scenario is played, judged and
recorded. Only a core: it sends nothing and opens no file.

## Handles
- **Text to commands and back.** What was written and read again is the same. Errors name the line, what is wrong, and what is possible. A
  file with several errors gives all of them at once.
- **`expect`:** compares a screen with what it should be, and says what is there instead.
- **`Run`:** is told what came of the last step, and says the next one. Lets time pass without jumping over anything.
- **`Recording`:** what is heard from the world and the screen, when to ask them, and what is in the file in which state. Inside,
  **`Recorder`** turns reports into lines.

## Does not handle
- Files, sockets, the terminal, when it is quiet, showing JSON, keeping what is needed after a failure: `sim`.
- `start`, `stop`, `reset`, `play`, `record` and `shell`. Those are words of `sim` alone.
- The rules for every screen. The screen answers `expect rules` itself, from `ui`.
- What is possible in the world, such as whether somebody has this name: `world` says no, and the run ends with that.

## The language
One command is one line. A comment begins with `#` at the start of a line, or with `#` and a blank behind a command.
Empty lines do nothing.

| Command | Example | |
|---|---|---|
| `call from WHO` | `call from mum` | WHO is a name, a number or `hidden` |
| `text from WHO TEXT` | `text from dad "Kad būsi mājās?"` | |
| `other side [of WHO] answers`, `hangs up` or `loses line` | `other side of mum hangs up` | WHO is needed if there are several calls |
| `battery 0..100` | `battery 3` | |
| `charging on` or `off` | `charging on` | |
| `network none`, `slow` or `good` | `network slow` | |
| `network 2g 0..100`, or `3g`, `4g`, `5g` | `network 4g 15` | Strength in percent |
| `time +LENGTH` | `time +1h30m` | Lets time pass, and stops at each thing that is due until the phone has done what it wants. **For nearly everything.** Units `d h m s ms`. With the real clock it sleeps so long |
| `time skip LENGTH` | `time skip 1h` | All of it at once. The phone hears of everything in it only afterwards. For a phone that has slept, and for going on quickly with the real clock. The controls do this |
| `time HOUR:MINUTE` | `time 14:30` | Sets the clock. No time passes |
| `time DATE TIME [ZONE]` | `time 2027-01-04 09:00:00 +02:00` | The same. Seconds can be left out |
| `device calls`, `texts`, `battery`, `network` or `time`, and `on` or `off` | `device calls off` | As if the phone had none |
| `fault DEVICE_OR_REQUEST fails`, `ignored` or `answer-lost`, and perhaps `N times` | `fault call-start fails 2 times` | Requests are listed below |
| `no faults` | `no faults` | |
| `situation` | `situation` | How everything in the world is |
| `tree [--json] [--style]` | `tree --style` | What is on the screen. With `--style` always JSON |
| `screenshot FILE` | `screenshot now.png` | |
| `tap [ROLE] LABEL` | `tap "Answer"` | The whole label. Fails if that is nothing to tap. The role helps if several things have the label |
| `tap X,Y` | `tap 270,900` | Pixels from the top left. Tapping nothing is fine |
| `type TEXT` | `type "On my way"` | Into the field that has the focus. Tap it first |
| `press KEY` | `press power` | `power`, `enter`, `backspace`, `tab`, `back-tab` or `escape`. Power turns the phone on and off |
| `expect WHAT` | `expect "Answer" height >= 48` | Fails if it isn't so now |
| `wait WHAT [within LENGTH]` | `wait "Call ended" within 30s` | Lets time pass until it is so, for 1 minute at most if not said |
| `kill world`, `phone`, `screen` or `controls` | `kill phone` | Ends a program at once. The others have noticed it afterwards |
| `restart world`, `phone`, `screen` or `controls` | `restart phone` | Starts it again, and kills it first if it still runs. The world begins anew |
| `log` | `log` | |
| `controls ...` | `controls tap "Anna calls"` | `tree`, `screenshot`, `tap`, `type`, `press`, `expect`, `wait` in the window with the controls |

Requests: `calls-state`, `call-start`, `call-answer`, `call-hang-up`, `call-hold`, `call-resume`, `call-tone`, `texts-state`, `text-send`,
`text-taken`, `battery-state`, `network-state`, `time-state`, `wake-at`.

**WHAT**, for `expect` and `wait`:

| | It is so when |
|---|---|
| `"Mum"` | This is a whole label, or what a text field holds, and somebody can see it. Large and small letters matter |
| `not "Mum"` | It isn't, or nobody can see it |
| `button "Answer"`, `not button "Answer"` | The same, but it has to be a button. Possible wherever a label stands |
| `on`, `off` | The screen is lit, or isn't |
| `rules` | The screen breaks none of the rules for every screen |
| `"Answer" enabled`, `disabled`, `focused` | |
| `"Answer" color = theme.accept`, or `!=`, or `#1a7f37` | `color` is what one sees first: the fill, or the text if there is none |
| `background`, `text_color`, `border_color` | The same for only one part |
| `"Answer" height >= 48`, or `=`, `!=`, `<=`, `>`, `<` | In pixels at 100 %, so 48 means 72 pixels on the A30 and 144 on a large screen |
| `width`, `x`, `y`, `font_size`, `font_weight`, `radius`, `border_width`, `opacity` | The same. `opacity` goes to 255 |
| `"Message" value = "On my way"`, or `font`, or `!=` | |

Roles: `window`, `group`, `label`, `heading`, `button`, `switch`, `slider`, `text_field`, `list`, `list_item`, `image`, `alert`.

**What can't be seen isn't there**, for `expect` and `wait`. The error says "it is in the tree, but can't be seen", and why:
- It is scrolled away or cut off, has no size, or has opacity 0.
- Others cover all of it, together or one alone. Only what is filled and lets nothing through counts. Round corners
  count as if they weren't round.

What is covered in part can be seen. `tap` is different: it finds what is scrolled away, and the screen scrolls there.

**`!=` needs something to compare.** An element without a border has no other colour there, so `border_color != #ffffff` fails with "it has none".

**If several elements have the label:**
- One that nothing lies on comes before the others.
- A text inside a button of the same name means the button.
- If all that are left are so, it passes, and if none is, it fails. If they differ, it fails too, lists them, and asks for the role.
- `tap` leaves it to the screen, which takes the one that can be tapped, and scrolls there. A position in `tap X,Y` is in pixels of the
  screen, as in the tree.

**A name that the theme doesn't have** fails, also with `!=`: "the theme has no colour acept. The closest: theme.accept".

**Texts** are in `"`. Inside, `\"` is a quote, `\\` a backslash, and there are `\n`, `\r`, `\t` and `\u{1f600}`. A text of one word needs no quotes, if it
can't be taken for something else: `expect off` is the screen, `expect "off"` a text.

**In a shell** the quotes are gone before `sim` sees them. So:
```sh
sim text from dad "Kad būsi mājās?"           # as usual
sim expect '"off"'                            # the text, not the screen
sim 'expect "Answer" height >= 48'            # a whole line in one word. Without quotes, > would write into a file
```

An error looks like this:
```
line 3: bttery is no command. Did you mean battery?
  possible: call, text, other, battery, ...
line 7: expect "Answre" -> FAILED: expected "Answre", but nothing is called that. The closest: "Answer", "Hang up"
```

## Playing one
`Run::step(event) -> Turn { told, next }`. Show `told`, do `next`, and hand in what came of it. A single command of `sim` is a run with one line.

| `next` | What to do | The event |
|---|---|---|
| `Quiet` | Wait until all is quiet | `Quiet` |
| `World(command)` | Send it to `world.sock` | `World(reply)` |
| `Screen(window, command)` | Send it to `screen.sock` or `controls.sock` | `Screen(reply)` |
| `Log` | Show the log | `Logged` |
| `Program(deed, program)` | Kill it, and wait until the others have noticed. Or start it | `Program` |
| `Sleep(length)` | Let so much real time pass. Only with the real clock | `Slept` |
| `End(result)` | Stop. An error names the command and the reason | |

If a step can't be done at all, the event is `Trouble(why)`, and the run ends with that. The first event is `Begin`.

- **Quiet** comes before the first command, after each one, and after each stop of the time. Not before `kill` and `restart` at the
  start: the program may have died, and then it can't get quiet.
- **Time** goes from one thing that is due to the next. After 100,000 of them within one command the run fails, so it always comes to
  an end.
- **A reply of the wrong kind** ends the run, such as a battery after `network slow`.
- **`wait`** looks at the screen first, and then after each stop.
- **With the real clock** nobody can move the time. The world says so, and then `time +` sleeps its whole length. `wait` sleeps 100 ms, or a
  600th of its limit if that is longer, waits for quiet and looks again. Its limit counts only the sleeps. This is for trying things in
  a window. Tests use the clock that is moved by hand: it is faster, and the same each time.
- **Nothing after a failure is done.** That is the moment to keep the log, the tree and a picture.

## Recording one
Connect to the world and to the phone's screen, and hand everything that comes into `Recording::step(now, heard)`, with the laptop's clock. It
says whether to send `watch`, or to write `text` into the file. `is_ready` says when both have answered. At the end, `text` with the
time has the last lines.

- **Not the controls:** what is clicked there comes from the world.
- It begins with the battery, the network, the clock and what is missing or broken. Calls that were going on can't be
  brought back. A comment says so.
- **With the real clock** the time between two things becomes a line, such as `time +1s300ms`. A screen doesn't know the time of the world,
  so it is worked out from the laptop's clock. While the world is gone no time passes, as nobody could play that.
- **A tap on something without a label** has to be reported with its position. With an empty label nobody knows where it was, so the recorder
  writes only a comment.
- **Time that was skipped** in the controls becomes `time skip`, as `time +` can end differently. If a request to hang up is lost, the phone
  asks again after 5 seconds with `time +1m`, and only after the whole minute with `time skip 1m`.
- **Programs that are killed and started again** become lines too. The world tells of the phone. If that is killed while the world
  is gone, nobody tells, and it isn't written down.
- Letters that come one after the other become one `type`. The time between them is lost.

## Tests
`cargo test -p scenario`. `tests/common` has the real `world` and a tiny phone, so scenarios are really played there,
the one from the roadmap too. The fuzz target throws in texts, commands, screens, replies and reports. It asserts
that print and read agree, that a run ends and does its commands in order, that only what has a visible pixel is there, and that
a recording lasts as long as what was recorded. Also that nothing in a recording is said to a program that is gone at that moment, however they come
and go.
