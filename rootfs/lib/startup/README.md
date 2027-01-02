# startup
Brings up what is on the flash, in order: the storage, then Alpine. After a crash it leaves out what may have caused it,
so that the phone doesn't restart for ever.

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

A crash is a panic, or a hang that the watchdog ended. The launcher passes on the bootloader's reason as `maphone.reset=`
on the kernel's command line.

What crashes may do so only a moment after it was started, and then the blame falls on what came next. So a crash without
Alpine leaves out the storage too. Whatever the cause in these two is, there are at most four crashes in a row
before a start without both.

**Also handles:** leaving Alpine out when Volume Down is held for a moment after the short buzz at start, and stopping
everything in order at a restart. Three short buzzes say that something was left out.

**Does not handle:**
- Crashes before `/init` runs. There is no record of those, and nothing to leave out.
- Finding out what crashed. See `/sys/fs/pstore` for the kernel's last words, if it had any.
- The storage: `rootfs/bin/storage`. Alpine: [alpine](../alpine/README.md).
- The shell. It never waits for any of this for more than 10 seconds.

`core.sh` is the pure part. `rootfs/bin/startup` is around it, and `src/held.c` looks at the button.
`scripts/fuzz_shell_cores.py` tests the core, `scripts/test_alpine_emulator.py` everything together.
