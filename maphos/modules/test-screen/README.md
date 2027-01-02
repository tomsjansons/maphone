# test-screen

A plain screen for the phone service, so that calls and texts can be seen and tested. It is thrown away in
[01](../../../roadmap/01-interface.md). What stays is around it: [screen-program](../screen-program/README.md) and [ui](../ui/README.md).

```sh
test-screen --instance FOLDER [--size a30|modern|540x1132@150] [--theme light|dark] [--window]
```

## Handles
- **Core:** the phone's snapshot, and the little this screen remembers (the page, what is typed, what was asked), to a tree. Taps, text
  and keys to requests to the phone.
- Pages: home with texts and contacts, dialer, texts with somebody, calls, the call that ended, no connection, off.
- **Program:** the few lines that hand this to `screen-program`.

## Does not handle
- Any decision about calls and texts: [phone](../phone/README.md).
- Sockets, commands of `sim`, pictures: `screen-program`.
- Starting a second call while one is going on, and leaving the page with the calls. The phone could do the first.
- Languages. The words are English, and all of them are in `src/words.rs` or next to their button.

## What tests can look for
Labels are whole: `expect "Call ended"`.

| Where | Labels |
|---|---|
| Top of each page | `09:30`, `4G 75 %` or `No network`, `80 %`, `Charging`. Or `Clock`, `Network`, `Battery`, `Calls`, `Texts` with `starting`, `missing`, `gone` or `unknown`, such as `Calls missing` |
| Something didn't work | `Calling didn't work: no network`, with the button `Dismiss`. One at a time, the newest first |
| Home | `Texts`, `Texts with Dad`, `1 unread text`, `Contacts`, `Text Mum`, `Call Mum`, `Dialer` |
| Dialer | The field `Number`, `0` to `9`, `*`, `#`, `+`, `Delete`, `Text`, `Call`, `Back` |
| A call | The name, the number, then `Calling`, `Ringing there`, `Ringing here`, `Waiting` (behind another call), `Active` or `On hold`, and `00:10` |
| What can be done | `Answer`, `Refuse`, `Hang up`, `Hold`, `Resume`, `Keys`, `Hide keys`, and the keys |
| After it | `Call ended`, the name, `Missed call`, `Hung up here`, `Hung up there`, `Busy`, `No answer`, `Refused`, `No network`, `Failed`, `Line lost` or `Reason unknown`, `00:10`, `Close` |
| Texts with somebody | The field `Message`, `Send`, `Call`, `Back`, each text, and `Received`, `Sending`, `Sent`, `Delivered`, `Failed` with `Send again`, or `Perhaps sent` with the same |
| Phone service gone | `No connection` |

- **If two calls could be meant, the button has the name too:** `Hang up Anna` and `Hang up Mum`. The same for `Answer`, `Refuse` and
  `Resume`. With one that rings and one that is active, it is `Answer`, `Refuse` and `Hang up`.
- If two people have the same name, all but the first have the number too: `Call Mum +99900000002`.
- If several texts failed, the button has the start of the text too: `Send again Labi`.

## Good to know
- **Calls take the whole screen.** What was typed is still there afterwards.
- **Calls keep the phone's order,** so a new one comes below, and no button moves when somebody calls. When a call ends, those below move
  up. So what ends a call is always in the left half, and `Answer`, `Hold`, `Resume` and `Keys` are in the right one: a tap that comes too late
  can still meet another call, but it never answers instead of refusing, or the other way round. Only the keys for tones are on both sides.
- **What the phone would refuse can't be tapped.** `src/can.rs` has the same rules as the phone. If it refuses all the same, it says why.
- **The same isn't asked twice** before the phone has answered, so a double tap sends one text. Tones are the exception.
- **If the phone can't read a request,** the screen says so, and the same can be asked again.
- **A text stays in its field until the phone has stored it.** If the phone service goes away before, the screen says to look whether the
  text was sent.
- The newest text is at the top, as a list in `ui` starts there.
- Off is black. Only the power button asks the phone to turn on, and it refuses while the battery is empty. Then nothing is seen.

## Tests
`cargo test -p test-screen`.

- `tests/pages.rs`: each page from made-up snapshots, by its labels.
- `tests/pictures.rs`: all rules on all pages, in both sizes and themes, and three small stored pictures. To look at everything:
  `PICTURES=<folder> cargo test -p test-screen --test pictures`. To store new ones: `RENEW_PICTURES=1`.
- `tests/fuzzing.rs`: random snapshots and input. `maphos/check fuzz test-screen` for long.
- With the real phone and the made-up world: [screen-world](../screen-world/README.md).
