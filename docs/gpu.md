# The graphics chip

A Mali-400 with two pixel processors. Linux drives it with `lima`, and programs use it
through Mesa. Our image has the driver but not Mesa, which is 170 MB: for now it goes into
the phone's memory for a try, and is gone after a restart. Nothing is written to flash.

## Try it
With the phone running our system and connected, on the laptop (needs `docker`, `zig` and
`tools/venv`, as for [building](build.md)):

```sh
scripts/gpu_test.sh
```

That takes about a minute, more the first time. (With real Docker instead of Podman,
`build/gpu-root` will belong to root.) It gets Mesa and `kmscube` from Alpine, whose `apk` checks the
signatures, and builds `src/gputest.c`. Then open a shell on the phone, with
`nc -t 10.213.77.1 23`:

| | |
|---|---|
| `gpu kmscube -D /dev/dri/card0` | A turning cube on the screen. Any key with Enter, or Ctrl+C, ends it. `-c 600` stops after 600 pictures and shows how many a second it made |
| `gpu gputest` | Draws three pictures into memory and compares every pixel with the right one |
| `gpu gputest 60` | The same over and over for a minute |
| `gpu gputest speed` | As fast as it can, without checking, and how many pictures a second that was |
| `gpu gputest memory` | Fills nearly all free memory with pictures and has the chip read them back. Takes half a minute |

The first line says which driver Mesa uses. It must be `Mali400`. `llvmpipe` would be the
processor drawing; `gputest` stops with an error then.

The screen and the graphics chip are both "cards". The screen is normally `card0`. If
`ls /sys/class/drm` shows `card1-DSI-1`, use `/dev/dri/card1`.

## Watch it
In `/sys/class/devfreq/13010000.gpu`: `cur_freq` is the speed now, `max_freq` limits it.
`/sys/devices/platform/13010000.gpu/power/runtime_status` says `suspended` while the chip is
off.

Facts, measurements and registers: [device.md](device.md#graphics-chip).
