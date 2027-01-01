# wire

Messages as lines of JSON, when all is quiet, and the sockets for all programs.

## Handles
- **Core:** `encode` and `decode`, with at most 1 MiB for a line. `Lines` cuts what comes out of a socket. `Line` is everything a line can be:
  request and answer with a number, report, error, and the plumbing. `quiet` judges two rounds of counts.
- **`chance`:** bytes to choices, for fuzz targets, and seeded bytes to run those in normal tests.
- **Shell**, behind the feature `std`: `Hub` for programs, `Caller` and `Quiet` for `sim`, the folder of an instance, the log.

## Does not handle
- What the messages mean. Each `*-api` crate has a type with `Protocol`, which names its three kinds of message.
- Starting programs, and knowing which should run: `sim`.
- Asking again when no answer comes: whoever asked.

## On the line
```
{"hello":{"program":"phone","link":"phone-812-1","counted":true}}    the first line of who connects
{"request":{"id":1,"body":…}}
{"answer":{"id":1,"body":…}}
{"report":{"body":…}}
{"error":{"id":1,"error":{"not_a_message":"…"}}}                     your line can't be read. Never answered
"ask_counts"  and  {"counts":{…}}                                    every program answers this, on every socket
```
Who doesn't say hello can talk all the same, for example by hand with `socat`. Such a connection doesn't count for quiet.

## A program
```rust
let mut hub = Hub::new("phone");
let device = hub.connect::<DeviceProtocol>("device", &instance.socket("device"), Any::Device)?;
let screens = hub.listen::<PhoneProtocol>(&instance.socket("phone"), Any::Screen)?;
while let Some(event) = hub.next(None) {
    // Hand it to the core, and send everything that comes out. Then ask for the next one.
}
```
- **Coming back to `next` says that the last event is completely handled.** So counting can't be forgotten. Don't keep work for
  later without sending it first.
- **The other end is called by its socket**, here `device`, and not by the program behind it. Only who asks `quiet` knows that:
  `Running::new("world", &["device", "world"])`. Programs that it doesn't list are ignored, also where they are missing.
- `Quiet` says why it gave up as seen in the last complete round. It doesn't wait until others notice that a program was stopped.
- `counts` is answered inside `next`. A program that is stuck doesn't answer, and `sim` can say who.
- A connection that was opened with `connect` comes back by itself, with a new `LinkId`. What was sent and not handled is lost, so ask for
  the whole state again.
- `Opened` means that this end is connected. The other program may not have handled it yet.
- Nobody can block a program: threads read and write, and who takes nothing for 5 seconds or leaves 32 MiB unread is cut off.
- A window has a loop of its own. It sets `on_event` to be woken, and then calls `next` with no time until it gives `None`.
- A path of more than 100 bytes goes through `/proc/self/fd`, as the system allows only 107 for a socket.
- Dropping a `Hub` ends all its connections, also those the program was never told of. Call `flush` before, if something
  must still arrive.
- A socket file left by a killed program is replaced. One in use is an error.

## Tests
`cargo test -p wire`. Tests turn on `std` and `fuzz` by themselves. The fuzz target for `quiet` lets three programs work while they
are asked, and knows what is really on its way. A test checks that it catches wrong rules, such as asking only once.
