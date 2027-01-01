# 03: Permissions, approvals, log and undo

**State:** sketch. **Needs:** [02](02-dialer-and-stock.md). Before any agent.

The idea is in the [master plan](masterplan.md#permissions).

## Done when
A game in Luau may call Anna once a day after you approved it. It can't call anybody else, not
twice, and not by another way, also after its code was changed.

## Parts
- **Rules as data:** who, which action, to whom, in which situation. Allow, ask or refuse.
- **The approval screen** in Rust. It shows the real number and text. Apps and agents can neither draw over it,
  press it nor read it.
- **Ways to approve:** tap and PIN now, voice in [06](06-voice.md). Each rule says which is enough.
- **For a while:** an approval that ends by itself.
- **The log:** every request, the answer and the reason. Nobody but the user can erase it.
- **Undo** for files, settings and apps.
- **The kernel enforces it:** each app and agent is a user of its own, with Landlock, seccomp, and limits
  for memory and processes. Even a program that ignores our rules gets no further.
- **A mark for what came from outside**, and a yes needed after reading it.

## Tests
Write programs that try to get around it: directly to the device layer, through another app, by starting
a process, with a second request while the first is shown, and with a name that looks like Anna's.

## To decide
- How many questions are too many. Count them in every scenario.
- What a rule looks like, so that people can read it too.
