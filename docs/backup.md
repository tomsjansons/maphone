# Backup commands

Read-only for the phone's flash. mtkclient does load a small helper program into
the phone's RAM, which is gone after a restart. Never run its `w`, `wl`, `wf`,
`wo`, `e`, `es`, `ess` or `da` commands during the backup.

## Once: laptop setup
mtkclient lives in `tools/mtkclient` (commit `f591dcff`, version 2.1.4), its
Python packages in `tools/venv`. To recreate:

```sh
git clone https://github.com/bkerler/mtkclient tools/mtkclient
git -C tools/mtkclient checkout f591dcffa90684ea6e6973c373dd06a8a0a5c640
cd tools/mtkclient
UV_PROJECT_ENVIRONMENT=../venv uv sync --frozen --no-install-project --python /usr/bin/python3.14
```

USB permission, needs sudo. The logged-in user gets access to MediaTek devices:

```sh
echo 'SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", ATTR{idVendor}=="0e8d", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/52-mediatek.rules
sudo udevadm control --reload
```

## Every time: start in the backup folder
mtkclient writes `.state` and `hwparam.json` (contains device IDs) to the current
folder, so always run it from `backup/a30`, which is gitignored.

```sh
mkdir -p backup/a30/critical backup/a30/full && cd backup/a30
mtk() { ../../tools/venv/bin/python ../../tools/mtkclient/mtk.py "$@"; }
```

## 1. Connect, show the partition table, read the critical partitions
Start this first, then plug in the powered-off phone with no buttons held.

```sh
mtk multi "printgpt;r gpt critical/gpt.bin;r boot,recovery,lk,nvram,nvdata,protect1,protect2,proinfo,seccfg critical/boot.bin,critical/recovery.bin,critical/lk.bin,critical/nvram.bin,critical/nvdata.bin,critical/protect1.bin,critical/protect2.bin,critical/proinfo.bin,critical/seccfg.bin;r preloader_a critical/preloader_a.bin --parttype boot1;r preloader_b critical/preloader_b.bin --parttype boot2"
```

Compare the table with [device.md](device.md) before going on.

## 2. Read everything except userdata and cache
Leave the phone plugged in; mtkclient should pick up the same session. This
reads the critical partitions a second time.

```sh
mtk multi "rl full --skip userdata,cache;r preloader_a full/preloader_a.bin --parttype boot1;r preloader_b full/preloader_b.bin --parttype boot2"
```

## 3. Verify

```sh
python3 ../../scripts/verify_backup.py .
```

Needed because mtkclient ignores the checksums the phone sends and can exit
normally after a failed read. Two equal reads rule out a flaky read, not data
that was already damaged on the flash.

## Two states of five partitions
Everything in `backup/a30/full` is from 2026-12-31, before the unlock. `protect1`, `protect2`, `nvdata`,
`seccfg` and `frp` changed after that: by the unlock, and by Android, which ran twice since. Their state
of 2027-01-02 is in `backup/a30/2027-01-02`, with a text file that says what differs. Keep both;
neither replaces the other. All other partitions were still as in `full` on that day, but for `recovery`,
`para` and `system`.

The partition table's second copy is in `full/gpt_second.bin`, read on 2027-01-02. `gpt_backup.bin` is not
it: that is the first copy again.

Both are also in the copy outside the laptop, `devinator-share/maphone`, in the same layout. They were
downloaded again on 2027-01-02 and were the same.

## Ending a session
**Somebody has to be there to pull the cable, so only use mtkclient when the user is.** Leave out `reset`:
when the last command is done, pull the cable and start the phone with the power button.

`reset` doesn't restart this phone. mtkclient then prints "Disconnect usb cable to power off", and means it:
its helper (USB ID `0e8d:2001`) stays, deaf to everything, until the cable is out. A USB reset from the
laptop doesn't help. The phone doesn't charge in there either: in the night to 2027-01-02 it sat in the
helper for nine hours and went from 4.10 V to 3.72 V.

## If it goes wrong
- Restart the phone: unplug it and hold power for 10 seconds or more.
- Lost session: `rm -f .state`, power the phone off, run the command again, plug in.
- Phone starts charging or booting instead: unplug, power off, try again.
- Still no connection: hold Volume Up while plugging in, then try Volume Down.
  That is BROM mode, see [device.md](device.md#download-modes).
