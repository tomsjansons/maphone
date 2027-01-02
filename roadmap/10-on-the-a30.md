# 10: On the A30

**State:** sketch. **Needs:** [09](09-virtual-machine.md), and from
[the driver queue](../docs/drivers.md): Wi-Fi (13), storage (18), and the finger test for touch (6).

## Done when
The system from [04](04-agent.md) runs on the phone over Wi-Fi, and everything is still there after a
restart.

## Parts
- **The device layer for the A30:** screen, touch, buttons, sound, battery, sensors, Wi-Fi, sleep. No calls: nobody
  has started on the modem.
- **Wi-Fi networks:** a service of maphOS that remembers networks, their passwords and the settings of each, and
  picks one. The layer below only scans, connects and reports, and forgets everything at a restart.
- **Power levels:** maphOS chooses among prepared ones. The layer below only protects the hardware.
- **Kernel options:** Landlock, seccomp, control groups, and what Alpine needs.
- **The system on `userdata`.** This is item 22 of the driver queue.
- **Speed and memory:** how smooth is the interface, how long does speech take, how much is left of 2 GB.
- **Battery:** a day with normal use.
- **The browser**, if [07](07-browser.md) found one that runs there.

## Ask about the driver queue
Item 21, a terminal and keyboard on the screen, would mostly be thrown away once this runs. Drop it, or keep it tiny.

The rules in [CLAUDE.md](../CLAUDE.md) about writing to the phone's storage stay as they are.
