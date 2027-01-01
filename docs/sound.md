# Sound

Loudspeaker, earpiece, microphone and headset work through Linux's normal sound system
(ALSA). Our image has one small program for it, `sound`, from `src/sound.c`. Open a shell
on the phone with `nc -t 10.213.77.1 23`:

| | |
|---|---|
| `sound` | Shows all settings |
| `sound set "Master Playback Volume" -10dB` | Changes one. A number, `-10dB`, `on`, `off` or a choice, whatever fits. Gone after a restart |
| `sound play FILE.wav` | 16 bit, one or two channels, 8 to 48 kHz. `-` reads from a pipe |
| `sound tone 1000` | A tone of 1000 Hz. `sound tone 1000 0.5 -30 left` is half a second, quieter, on one side |
| `sound record FILE.wav 5` | Records 5 seconds. `/tmp` is memory, 96 KB a second. At the end, `16000` picks another rate: 8000, 16000, 32000 or 48000 |
| `sound hear 1000` | Listens for a second and says how loud a tone of 1000 Hz is, and everything else. Stores nothing |

To send a file to the phone: `tools/venv/bin/python scripts/push_to_phone.py FILE.wav /tmp/x.wav`.

## Where it plays
- **Loudspeaker**, unless told otherwise.
- **Earpiece:** `sound set "Playback Route" Earpiece`, and `Headphone` to go back.
  ("Headphone" means the headset socket and the loudspeaker. They share an output.)
- **Headset:** plug it in. The loudspeaker goes silent by itself. For its microphone, also
  `sound set "Capture Source" "Headset Mic"`.

Both built-in speakers get left and right mixed.

## Volume
| Setting | Start | Most |
|---|---|---|
| Master Playback Volume | -20 dB | -0.3 dB |
| Headphone Playback Volume: headset and loudspeaker | -5 dB | +3 dB |
| Earpiece Playback Volume | -15 dB | +1 dB |
| Mic Capture Volume | +12 dB | +24 dB |

They add up. The most is what Android uses on this phone, as the driver's author read it from
Android's files and kernel; the exact place wasn't written down. The driver refuses more.

"Digital Loopback Switch" is for tests: it mixes what is played into what is recorded.

**Be careful near the top.**
- The start is 23 dB below the most on the loudspeaker, and already easy to hear.
- **Turn it down before plugging in headphones.** They use the same volume as the
  loudspeaker.
- Android also filters the sound: on this phone it takes away what is below 200 Hz, which
  small speakers can't play but which moves them most. `sound play` does that too, other programs don't.
  Android's limiter for loud passages is missing everywhere.

## With other programs
Programs that use ALSA should work, but only `sound` was tried. Playing is `hw:0,0`, recording is
`hw:0,1`. Each can be used by one program at a time, and both together.

Facts, measurements and registers: [device.md](device.md#sound).
