# Log

## 2026-12-31
- The phone did not appear through the USB hub. It did when connected on another
  port, at 00:22, as `0e8d:201c`.
- Identified it as a Blackview A30 from 2018, not a 15-year-old phone.
- User recalled the PIN and authorised the laptop for adb.
- Collected the inventory in `device-info/`.
- Google account removal failed because Play services kept crashing. Traced to
  damaged files on flash (see [device.md](device.md)).
- Tried to rebuild compiled code for Play services and Gboard with
  `cmd package compile -m verify -f`. Both failed. Force-stopped both apps and
  cleared the crash log. No other changes were made to the phone.
- Decided to leave the Google account in place. The lock only affects Android's
  setup, and the user has the PIN.
- User confirmed there is nothing on the phone worth saving.
