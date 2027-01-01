# 09: Virtual machine

**State:** sketch. **Needs:** [03](03-permissions.md). Before [10](10-on-the-a30.md).

What the container can't show: our own kernel and the whole system from start to end.

## Done when
QEMU starts Linux 7.4 with our system up to the home screen, as on the phone. Power cuts at bad moments leave
it working.

## Parts
- **Our system as an image:** read-only, with a separate place for the user's data.
- **Starting up**, and what happens if a part doesn't start.
- **Updates, and back to the version before.**
- **The sandbox on our kernel.** Its configuration has no Landlock, seccomp or control groups yet.
- **The kernel's own test devices:** screen, touch, sound, battery, and Wi-Fi as on the driver branches.
- **The ARM build**, which is slower to run here. For checking, not for daily work.

There is a basic ARM test already, `scripts/test_kernel_emulator.sh`.
