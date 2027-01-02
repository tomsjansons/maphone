# world

The made-up world around the phone: people, battery, network and time. It goes on when the phone is restarted, as the real
one does.

## Handles
- **Core:** `World::step(event) -> effects`. An event is a request of the phone, a command, a tick of the laptop's clock, or a
  connection that comes or goes.
- Calls with every state and reason, texts in both directions, faults, devices that go missing.
- Watchers: after `watch`, a connection is told of every command that was carried out, whoever sent it, and of every change.
- Both clocks: the time since the start, and the time of day.
- `time_skip`: time passes at once, each thing in it at its own moment. Also with the laptop's clock, which then goes on from there.
- A laptop that slept: with its clock, the time it slept passes the same way, within a second after it woke up.
- **Program:** `device.sock` for the phone, `world.sock` for `sim` and the controls, the laptop's clock, `log/world.jsonl`.

## Does not handle
- What the phone makes of it: `phone`. Turning off at 0 % is also up to the phone.
- Going on until a time is reached, and waiting for quiet: `sim`.
- Remembering anything when it is killed. It then starts from the beginning.

## The people
| Who | Number | When you call |
|---|---|---|
| Anna | +99900000001 | Answers after 3 seconds |
| Mum | +99900000002 | Answers after 8 seconds, hangs up 30 seconds later |
| Dad | +99900000003 | Refuses after 4 seconds. His text comes 2 seconds later |
| Jānis | +99900000004 | Is busy, after 2 seconds |
| Work | +99900000005 | Never answers. The network gives up after 60 seconds |
| 112 (made up) | 112 | Answers after 2 seconds. Reaches nobody |
| Any other number | | Fails at once |

Times count from the start of the call, and it rings there after 1 second. Country code 999 belongs to no country, so none of the
numbers is real. When they call, they wait 45 seconds.

## What happens when
- **Network lost:** a call that was answered, or is ringing here, ends with `line_lost`. One that is still going out ends with
  `no_network`. Texts wait, and arrive 1 second after it is back.
- **Device `calls` taken away:** the same, then it is gone.
- **A second call comes in** while one is ringing here: the caller hears that it is busy.
- **Starting a call while one is ringing here:** `not_now`. So when both happen at the same moment, the first one wins.
- **Hold or resume while another call is ringing here:** `not_now`. A real modem would answer that one instead.
- **Texts from the phone** arrive after 2 seconds, or 10 on a slow network, so a later one can be faster. Numbers that nobody
  has, and 112, fail.
  The latest 20 are told with what they say and how far they are, so the controls and `situation` show them.
- **Texts to the phone** by command arrive at once. If it is out of reach, they arrive 1 second after it is back. Those from one
  person keep their order, so a new one waits behind an older one.
- **100 texts** not taken by the phone fill its memory. More have to wait, until 1 second after one was taken. If 100 are waiting,
  a command for another one fails, and the one that Dad sends by himself is lost, which is in the log.
- **Device `time` taken away:** only the time of day is gone. The time since the start and the alarm go on.
- **Battery** changes only by command.

## The program
```
world --instance <folder> [--clock manual|real] [--utc-offset <minutes>]
world --contacts        the people as JSON, to be put into the phone's data as its contacts
```
- `manual` is the default, and always begins on 4 January 2027 at 9:00 in Latvia, so pictures are the same every time.
- `real` begins with the laptop's time. **It doesn't know the time zone**: without `--utc-offset` the clock shows UTC.
- With `real`, a watcher is told of time alone only when a new minute begins.
- The time since the start comes from Linux's `CLOCK_BOOTTIME`, as Rust's own clock stands still while the laptop sleeps. The crate `rustix` asks for
  it, so no `unsafe` of ours. winit needs it too. MIT, or a choice with it.
- The log holds every event and effect, so a run can be followed afterwards.

## Tests
`cargo test -p world`. `tests/world.rs` has every path and reason, and sends each message through `Order` of
[device-api](../device-api/README.md). `tests/program.rs` starts the program. The fuzz target asserts after every step that the order is
allowed, that the same input gives the same output, that a phone that connects now can end every call, and that a text that was
accepted reaches the phone or still waits.
