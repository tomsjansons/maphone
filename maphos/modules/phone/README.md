# phone

The phone service. It owns the devices: everything else asks it, and is shown what there is.

## Handles
- **Core:** `Phone::step(event) -> effects`. An event is an answer or a report of a device, a request of a screen, a connection that
  comes or goes, or the word that something is stored.
- Calls in every state, names from the contacts, seconds, a second call that waits.
- Texts: threads, sending, what became of them, and keeping them.
- Devices that are missing, go away, or don't answer.
- The phone turning off and on.
- **Program:** `device.sock`, where it connects, `phone.sock` for screens, `data/`, `log/phone.jsonl`.

## Does not handle
- The devices themselves: whoever listens on `device.sock`. Nothing here knows who that is.
- Layout and words: `ui` and `test-screen`.
- Changing contacts, a list of old calls, deleting texts, and older texts than fit into a snapshot. Not in this task.
- Two ways to write one number, such as with and without `+371`. A name is found only for exactly the same number.

## When something goes wrong
- **No answer:** after 5 seconds of the device's time the phone gives up, or 30 for sending a text. It shows a `Problem`, unless
  the thing was done after all, and asks the device for its whole state. It never guesses.
- **The device said no:** a `Problem` too, and the state is asked for 5 seconds later.
- **The state doesn't come either:** asked again and again, every 5 seconds. After the second time the device counts as `gone`, and its
  calls have ended with the reason `None`. When it speaks again, what it says is shown, also a call that goes on. One that the user
  wanted to end is hung up then.
- **Hanging up** is tried again until the call is over. So the user presses once. A call goes from the screen when it has ended or
  after 15 seconds of silence. If the device answers each time that it can't, the call stays, as it does go on.
- **Something that can't be,** such as two active calls: not believed, and the state is asked for.
- **The device layer is lost:** all devices that were there are `gone`. After connecting again each is asked, and calls come back with their
  seconds.
- **The alarm is lost:** then the phone would never hear that time passes. It is the one thing for which the laptop's clock is
  used: while the alarm isn't confirmed, it is set again each second.

## Off and on
- **Off** when the battery reports 0 % without power, or by `TurnOff`. The screen gets a snapshot with `power: off`, the battery, the
  devices, and nothing else. All calls are hung up, also those that come in later. Texts stay with the device.
- **On** only by `TurnOn`, and not while the battery is empty without power. Charging alone doesn't turn it on. Then the phone
  asks all devices as after a start, and gets the texts that waited.
- The program always starts with the phone on, as if somebody had pressed the button. If the battery is empty, it is off as soon as the
  battery has said so.

## Data
```
data/contacts.json        [{"name": "Mum", "number": "+99900000002"}]   only read, when the phone starts. May be missing
data/texts/<number>.json  one text each
```
- A text is written to `<number>.new`, made safe with `fsync`, and then renamed. So a file is whole or not there.
- **Stored first, then:** sent, confirmed to the screen, or confirmed to the device with `Taken`. What can't be stored is
  tried again every 5 seconds, and isn't sent.
- A text whose sending was cut off by a restart is `unknown`. The phone never sends one twice by itself.
- A file that can't be read is left alone and noted in the log, and the phone starts without it.
- Deleting `data/` while the phone is stopped resets it. Not while it runs, as it still remembers.
- The log holds every event and effect, so also texts and numbers. Fine for made-up people, but not for a real phone.

## For who writes a screen
- `Ok` for an `Ask` means that the phone goes about it, for a text also that it is stored. The rest is in the next snapshots.
- `NotNow` comes at once for what can't work: answering while an own call isn't answered yet, hold and resume while another
  call rings here, a third call. Hang up the other one first.
- To change places between two calls, `Resume` the one on hold.
- The clock is shown to the minute. So an idle phone wakes once a minute, and one with a call each second of each call. Made-up
  time stops as often.

## Tests
`cargo test -p phone`: the core with devices that fail in ways the made-up world doesn't. Everything else, and the program, is tested in
[phone-world](../phone-world/README.md). The fuzz target here sends nonsense that keeps to no rule.
