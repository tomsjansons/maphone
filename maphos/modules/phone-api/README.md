# phone-api

What the phone service shows a screen, and what a screen can ask of it. Spoken on `phone.sock`.

## Handles
- `Snapshot`: everything a screen shows, complete each time. A screen remembers nothing, and can start at any moment.
- `Ask`: everything a user can do.
- The few words both sides need: who somebody is, whether a call was missed.

## Does not handle
- Any decision, such as when the phone turns off or which texts are left out: `phone`.
- Layout, colours, language: `ui` and `test-screen`.
- Where the contacts come from. `Contact` can also be read from the JSON of the world's people.

## Good to know
- The answer to an `Ask` only says whether the phone goes about it. What came of it is in the next snapshots: a changed call, a
  text that `failed`, or a `Problem`.
- Call lengths are in whole seconds, worked out by the phone. A screen needs no clock.
- A device can be `missing` from the start or `gone` after it was here. The value is `None` in both cases, and `devices` says which.
- `unknown` for a text is not `failed`: the device never answered. Sending it again could deliver it twice, so that is
  for the user to decide.
- A snapshot has to fit into a line of 1 MiB. `MAX_MESSAGES`, `MAX_THREADS` and `MAX_CONTACTS` are for that. The phone keeps to them.

It has no fuzz target, as there is nothing here that decides. Whether the messages survive a line is tested.
