#!/usr/bin/env python3
"""Save part of the phone's RAM after a restart, then restart it cleanly.

Usage: tools/venv/bin/python scripts/read_ram.py ADDRESS LENGTH FILE
The phone must be restarting, or be plugged in powered off. RAM keeps its
contents through a restart, so this shows what a crashed kernel wrote.

The preloader refuses to read normal RAM, so this loads mtkclient's helper, as the
backup did. The helper itself occupies RAM from 0x80000000 up. No flash writes.
"""
import logging
import os
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools/mtkclient"))

from mtkclient.Library.DA.mtk_da_handler import DaHandler  # noqa: E402
from mtkclient.Library.mtk_class import Mtk  # noqa: E402
from mtkclient.Library.Partitions.gpt import GptSettings  # noqa: E402
from mtkclient.config.mtk_config import MtkConfig  # noqa: E402

WATCHDOG = 0x10007000


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    address, length, target = int(sys.argv[1], 0), int(sys.argv[2], 0), Path(sys.argv[3]).resolve()
    with tempfile.TemporaryDirectory() as folder:  # mtkclient drops device IDs here
        os.chdir(folder)
        config = MtkConfig(loglevel=logging.WARNING)
        config.gpt_settings = GptSettings("0", "0", "0")
        config.gpt_file = None
        config.stock, config.reconnect, config.uartloglevel, config.logchannel = False, True, 2, "UART"
        config.write_preloader_to_file = config.generatekeys = config.readsocid = False
        config.enforcecrash = config.skipwdt = False
        phone = Mtk(config=config, loglevel=logging.WARNING)
        config.set_peek(phone.daloader.peek)
        handler = DaHandler(phone, logging.WARNING)
        phone = handler.connect(phone, ".")
        phone = handler.configure_da(phone) if phone else None
        if not phone:
            sys.exit("could not load the helper")
        data = b""
        while len(data) < length:
            data += phone.daloader.peek(address + len(data), min(4096, length - len(data)), registers=False)
        target.write_bytes(data)
        print(f"saved {len(data)} bytes from {address:#x}")
        phone.daloader.da.write_reg32(WATCHDOG, 0x22000014)
        try:
            phone.daloader.da.write_reg32(WATCHDOG + 0x14, 0x1209)
        except Exception:
            pass  # it restarts before it can answer
        os.chdir("/")


if __name__ == "__main__":
    main()
