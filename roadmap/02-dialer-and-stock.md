# 02: Dialer, and back to stock

**State:** sketch. **Needs:** [01](01-interface.md).

The telephone as a Luau app that anyone can change, and a way back that always works.

## Done when
You change the dialer and break it. Anna calls, and you can still answer. One step brings the original back.

## Parts
- **Apps:** dialer, call screen, contacts, messages.
- **Stock apps are read-only.** A change is a copy that lies on top. Going back removes the copy, and keeps it in the
  history.
- **Every change is kept**, with who made it and when.
- **Stock takes over** if a changed app crashes again and again, or doesn't show a call in time.
- **Safe start:** hold a button while starting, and only stock apps run.
- **In Rust, not replaceable:** the emergency screen and going back to stock.

## Tests
A dialer that crashes, one that hangs, one that shows nothing, one that hides the answer button, and one
that uses up all memory. Each time, while somebody calls.

## To decide
- How to notice a dialer that runs but is useless. Maybe a button outside the app that is always there
  during a call.
- Whether contacts are files, a database, or both.
