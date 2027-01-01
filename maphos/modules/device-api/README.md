# device-api

What any phone can do, what it can report, and which order of that is allowed. The line between the phone and whatever
is below it: the simulator now, a real modem later.

## Handles
- The requests, answers and reports for calls, texts, battery, network and time. Spoken on `device.sock`.
- Values that can't be wrong: percentages, numbers, tones, times. Reading them from JSON checks them.
- `CallState::may_become` and `may_end_by`: the drawing of a call, as code.
- `Order`: watches a connection and says which rule was broken. For tests and fuzzing of both sides.

## Does not handle
- Sockets and lines: [wire](../wire/README.md).
- Doing any of it: [world](../world/README.md), and later a program for each real device.
- Names, threads of texts, retries, what the user sees: `phone`.

## What a phone has to do
1. After connecting, ask each device for its whole state: `Request::state_of`. Do the same after `Here`.
2. Reports can come before that answer. Each holds the whole new value, so just put it in the place of the old one.
3. A number that isn't known can turn up in a report, when the answer to `start` or `send` was lost. Take the call in, so that
   it can be ended. Ignore the text.
4. Store an incoming text first, then send `Taken`. Until then the device keeps it, and tells it again after the
   next start. The same `id` with the same `started` is the same text.
5. Count with `at`, which is in every answer and report. Use `wake_at` to learn that time has passed: in the simulator
   no other clock knows the made-up time. Don't ask to be woken more often than something on the screen changes, as
   made-up time stops at every alarm. Both belong to the connection and are never missing. The device `time` is only the time
   of day: without it the phone doesn't know what to show, but it still counts and gives up waiting.
6. `hold` and `resume` are `not_now` while another call is ringing here. Answer that one or hang it up first.

A call and its length survive a restart of the phone: the state says since when it is active.

## Checked against real modems
Read on 2027-01-02: the interface files of ModemManager (`Modem.Voice`, `Call`, `Modem.Messaging`, `Sms`) and the
documentation of oFono (`VoiceCallManager`, `VoiceCall`, `MessageManager`, `Message`). Only read. Nothing was
tried with a modem.

### Fits
| Here | ModemManager | oFono |
|---|---|---|
| `start` | `CreateCall`, then `Start` | `Dial` |
| `answer`, nothing active | `Accept` | `Answer` |
| `answer`, one active | `HoldAndAccept` | `HoldAndAnswer` |
| `hang_up` | `Hangup` | `Hangup` |
| `hold`, `resume` | `HoldAndAccept`, which also works without a waiting call | `SwapCalls` |
| `tone` | `SendDtmf` | `SendTones` |
| The states | `DIALING`, `RINGING_OUT`, `RINGING_IN` or `WAITING`, `ACTIVE`, `HELD`, `TERMINATED` | `dialing`, `alerting`, `incoming` or `waiting`, `active`, `held`, `disconnected` |
| All calls after connecting | `ListCalls` | `GetCalls` |
| `send` | `Create`, then `Send` | `SendMessage` |
| `received`, `taken` | `Added`, `Delete` | `IncomingMessage` only |
| Missing, here, gone | The interface comes and goes | The same |

One active call, one on hold, one waiting is the limit of GSM too. oFono calls answering with both an active and a held one
invalid, and so does this: `too_many_calls`.

### Does not fit, and what the program for a real modem has to do
- **Reasons for the end.** The largest gap. ModemManager has one reason for busy and refused together. oFono only says local, remote or
  network, and not always. So `busy`, `refused` and `no_answer` can't always be told apart. What isn't known is `failed`, and the
  phone must not promise more than "the call has ended" for it.
- **Commands mean all calls, not one.** `HoldAndAccept` picks the next call itself: a waiting one goes before a held one. So
  `hold` or `resume` while somebody is waiting would answer them. Both have to be refused with `not_now` then.
- **A held call can't always be ended** while another one waits. GSM doesn't allow it, though most modems have a way. It can take
  ending another call first.
- **Since when a call is active:** oFono has `StartTime`, as a time of day. ModemManager has nothing. The program must note it itself, so
  a call is only found again with its length if that program kept running.
- **Skipped states.** A modem may go from dialing to active without ringing. The program adds the state in between.
- **Delivery of texts.** ModemManager can ask for a report, and shows it as a text of its own, to be matched by its reference.
  oFono can ask for one too, but these pages show no way to see it: its texts only become `sent` or `failed`. So a text can
  stay `on_its_way` for ever, and the screen must not call that an error.
- **Keeping texts until `taken`:** oFono hands a text over once. Its program would have to store them itself.
- **Long requests.** Handing a text to the network can take many seconds, and then the answer does too. Give `send` more time
  than the others.
- **Numbers of calls.** oFono uses names again. The program gives its own numbers.
- **Not in here yet, but real:** calls of several people, passing a call on, call waiting on and off, hiding one's own number, networks
  that allow only emergency calls, a locked SIM card, tones that come in, whether the other side put us on hold. Add them when a
  task needs them.

## Tests
`cargo test -p device-api`. The fuzz target sends random messages through `Order`, and checks that what it lets pass keeps the promises.
