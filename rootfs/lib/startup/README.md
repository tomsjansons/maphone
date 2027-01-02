# startup
Brings up what is on the flash, in order: the storage, then Alpine. After a crash it leaves out what may have caused it,
so that the phone doesn't restart for ever because of them.

**How it knows:** each start writes its stage into a small part of memory that survives a restart (`/dev/pmsg0`,
read back as `/sys/fs/pstore/pmsg-ramoops-0`). Nothing of this is on the flash, as using that may be what crashes.

| The last start | This one |
|---|---|
| Ended properly, or had settled (5 minutes) | Normal |
| Crashed while the storage was starting | Without storage and Alpine |
| Crashed while Alpine was starting, or in the 20 seconds after | Without Alpine |
| Crashed between that and 5 minutes | Normal. But without both after the third time in a row |
| Crashed within 5 minutes, with Alpine left out | Without storage and Alpine |
| Had left out both, however it ended | Normal |
| Nothing known: the phone was off, or the record is damaged | Normal |
| Ended by a long press on Power, or by heat | Normal. But not twice in a row if it hadn't finished starting |
| Was restarted by somebody before it was through, maybe as it hung | The same |
| The last five all ended before they had settled, for whatever reason | Without storage and Alpine |

A crash is a panic, or a hang that the watchdog ended. The launcher passes on the preloader's reason as `maphone.reset=`
on the kernel's command line. It is a set of flags, see [docs/device.md](../../../docs/device.md#restart-by-hardware). The last
row is there in case the reason is wrong.

A start is through when Alpine's shell has been tried, about 6 seconds after the kernel's start. Restarting the phone by command
after that is always fine, however soon.

Without `/dev/pmsg0` or `pstore` nothing of this works. Then it says so, in `startup`, at login and in `dmesg`.

What crashes may do so only a moment after it was started, and then the blame falls on what came next. So a crash without
Alpine leaves out the storage too. Whatever the cause in these two is, there are at most four crashes in a row
before a start without both, or five ends of any kind.

**Also handles:** leaving Alpine out when Volume Down is held for a moment after the short buzz at start, and stopping
everything in order at a restart. Three short buzzes say that something was left out.

**Does not handle:**
- Crashes that neither the storage nor Alpine causes. Leaving them out doesn't help, so the phone goes on restarting. The same for
  crashes before `/init` runs.
- Crashes later than 5 minutes after a start, however often.
- Finding out what crashed. See `/sys/fs/pstore` for the kernel's last words, if it had any.
- The storage: `rootfs/bin/storage`. Alpine: [alpine](../alpine/README.md).
- The shell. On the serial port it waits for the storage for 10 seconds at most, and over the cable for 10 more for Alpine.

`core.sh` is the pure part. `rootfs/bin/startup` is around it, and `src/held.c` looks at the button.
`scripts/fuzz_shell_cores.py` tests the core, `scripts/test_alpine_emulator.py` everything together.
