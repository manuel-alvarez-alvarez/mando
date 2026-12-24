# Philips Evnia 49M2C8900

A 49-inch OLED, 32:9. Four inputs (DisplayPort, HDMI 1, HDMI 2, USB-C), a
second picture in a corner (PIP) or side by side (PBP), and a KVM with two
upstream ports (USB-C and USB upstream). Its control board is built by
TPV: the private settings are behind `E2 A0`.

Profile: `src/monitors/philips_49m2c8900/`. Evidence: its `evidence/`
folder (`capabilities.txt`, `vcp-snapshot.txt`, `philips-names.txt`).

Each fact below is marked *run* (done on the real monitor), *read* (from
the Philips program) or *inferred*.

## Why the tool exists

The owner's monitor serves several computers. With the KVM on `Auto`, the
monitor moves its USB hub to an input only after that input shows a
picture. A Mac whose display had gone to sleep never showed a picture, so
it never got the keyboard that would have woken it (*run*: read from the
Mac's logs over three occurrences, and confirmed by holding the display
awake). `mando` sets the KVM directly, so the hub moves without a picture.

## Addresses

| What | Code | Values | Known by |
| --- | --- | --- | --- |
| Input | VCP `60`, low byte | `0F` DisplayPort, `11` HDMI 1, `12` HDMI 2, `15` USB-C | run |
| Source of the second picture | VCP `60`, high byte | `2F` DisplayPort, `21` HDMI 1, `22` HDMI 2, `35` USB-C | read; run by the owner through the page |
| Second-picture mode | VCP `A5` | `0` off, `0x100` PIP, `0x200` PBP | read; run by the owner through the page |
| Size and place of the corner picture | VCP `EC` | size in the low byte (up to 3), place in the high byte (1 to 4) | read; the maximum `0x0403` in the reply is run |
| Apply | VCP `A4` | `0xFFFF` | read; what it does inside the monitor is not known |
| Swap the two pictures | VCP `F6` | `1`, only while the mode is not off | read |
| KVM | `E2 A0 15` | `0` auto, `1` USB-C, `2` USB upstream | run |
| USB standby | `E2 A0 13` | `1` on | run (read) |
| Sound source | VCP `E0` | `1` HDMI 1, `2` HDMI 2, `3` DisplayPort, `5` USB-C | listed by the monitor and named by the program; read is run, **write never run** |

## The table

`table.rs` has 78 settings: 31 on standard codes and 47 on private ones.
Two tests hold the rule: each code, and each value of a choice, is listed
in `evidence/capabilities.txt`; and the names come from the Philips
program (`evidence/philips-names.txt`, the enums of
`Zeasn.PCenter.Entity.Lib.dll`). Its interface code shows which are
switches, lists and sliders.

- All 78 answer `list` (*run*, from the Mac and from the Radxa).
- Written on the real monitor and put back: `kvm`, `menu-timeout`,
  `volume`, `picture-mode`, `input` (*run*). The layout through the page
  (*run* by the owner). The other settings were never written; for most
  the bytes differ only in the code and the value.
- The meaning of a value is the program's name for it. Nobody compared
  each one with the screen. `hdr-vivid` is the enum's `HDRPhoto`, which the
  program's interface labels "HDR Vivid".
- Ten settings carry a warning: `input`, `usb-c-speed`, `hdmi-1-rate`,
  `hdmi-2-rate`, `pip-mode`, `adaptive-sync`, `menu-lock`, `power`,
  `factory-reset`, `pixel-refresh`. The warning texts are reasoned, not
  observed. `factory-reset`, `menu-lock`, `pixel-refresh`,
  `reset-picture-mode` and `ambiglow-reset` were never run; the first two
  only with the owner at the monitor.
- `equalizer-gain` reads and changes the band that `equalizer-band`
  selects: the program writes the band (`E2 A0 01`), waits 100 ms, writes
  the gain (`E2 A0 39`) (*read*).
- `reset-picture-mode hdr-movie` sends `0x3C`, the enum's
  `Reset_SmartImageHDRMovie`. The program's own method gives `0x30` there,
  the value of `standard`: most likely its mistake. There is no value for
  `hdr-true-black`.

## Writing a layout (`layout.rs`)

Read from `SetInputSource(input, source, mode, size, place)` of
`CDevice_PHLDisplay` in `Zeasn.Equipment.Option.Lib.dll`:

- when the second picture changes: `A5` = mode, `EC` = size with the place
  in the high byte, `60` = input with the source in the high byte, `A4` =
  `0xFFFF`, with 100 ms between each;
- when only the input changes: `60`, 100 ms, `A4`.

`SwrapPIPPBP` sends `F6` = 1 and waits 5 s. `Reset` sends `04` = 1 and
waits 5 s. `EffectReset` is `E2 A0 38` = 1. `ResetSmartImage(mode)` is
`E2 A0 42` with a value per mode.

What follows from it:

- The four `pip-*` settings are written together: changing one sends all
  four, the others as the monitor has them. Where the monitor has no size
  or place yet (both read 0), the first choice is sent.
- With the mode off the monitor accepts the four commands and keeps
  nothing (*run*).
- `apart` never sends the same input in both bytes of `60`: the second
  picture then gets the input shown before. This came from a report that
  is probably explained by the next section instead; it is harmless and
  stays.

## Sound

The speakers and the headphone plug play one input (`audio-source`, VCP
`E0`). The profile's `Sound` writes it, so the sound follows a computer
with its picture and keyboard. On 2026-12-24 the monitor showed USB-C with
the keyboard there and played DisplayPort: it does not follow by itself in
side by side. Whether it follows the input by itself with one picture is
not known.

## Commands after a KVM write (inferred from two owner reports)

Twice the owner saw the keyboard move and the picture stay. Both times the
picture's commands went 100 ms after a KVM write. The Settings view, which
writes `pip-mode` without a KVM write first, worked. So the monitor seems
to ignore commands for a moment after the KVM changes.

The program now: writes the KVM only when the port really differs; waits
600 ms after it (`Keyboard::settles`); reads the layout back after writing
and sends it whole once more if the mode or input is still wrong. **This
fix has not been confirmed on the real monitor.**

## Quirks (run)

- **It repeats itself.** A read of a private code it does not have returns
  the previous answer. `E2 A0 4E` and `4F` do this although the capability
  string lists them. Every readable private code of the table passed
  `tools/echo-check.sh`.
- **HDR limits the picture modes.** With the source sending HDR and the
  mode `hdr-true-black`, `picture-mode hdr-game` took and
  `picture-mode standard` did not. The page disables the non-HDR modes
  while an HDR mode is on. The other direction was not tried.
- **It refuses some writes silently**, for example brightness in an HDR
  mode.
- **It hears an input it does not show**: see `ddc-ci.md`.
- **The KVM is not a standard code.** A snapshot of all standard codes
  before and after a KVM change showed no difference.

## Not known

- Which half is `main` in side by side. The page draws it left.
- The real sizes of the three corner-picture sizes. The page draws 22, 30
  and 38 % of the width.
- Whether a computer can send the KVM command while its own display
  sleeps.
- Which inputs have a live source. No code for it was found: the standard
  has none, and the program's names have none (searched: signal, detect,
  status, connect, present, active).

## Left out of the table

| What | Why |
| --- | --- |
| Working time of the panel | `4D` answers, `4E` does not: the sum means nothing |
| Color reset (`08`), brightness and contrast reset (`05`) | the program never sends them and names no values |
| `E7`, `EE`, `EF` | the program has no name for them |
| Codes the program names and the monitor does not list (MBR, overclock, tone mapping, six-axis color, profiles) | the monitor does not have them |
| Firmware update | never |

`hours-since-pixel-refresh` (`50`, `51`) and `minutes-since-pixel-refresh`
(`53`, which grew by one a minute) are in.

## The Philips program (read, never run)

Evnia Precision Center for Windows, 1.15.0. It is not kept here (149 MB,
theirs). The copy that was read had SHA-256
`a2c63148a1e579c0dc2dec3535fec2a6f38fba8cab436d74af5d602ee66697a2`. It was
fetched from the maker's update service in two requests:

1. `GET https://saas.zeasn.tv/auth-api/api/v1/auth/deviceSign?productId=857&brandId=5&deviceSetId=11d903eeededa34419ae7f761a083dc11f&mac=<12 hex>&appVersion=1.1.0`
   returns `data.token`. Use a made-up address, never a real one.
2. `GET https://saas.zeasn.tv/sp/api/device/v1/clientUpg?channelId=649643723902683262&pkg=windows.test.evnia&versionNum=&token=<token>`
   returns `data.downloadUrl`.

Unpack with `7zz x`, then `7zz x app.7z`. Its parts:

- An Electron interface in `resources/app.asar`
  (`tools/vendor-program/asar.py` unpacks it). Settings have names like
  `EXT_OP_E2A0_15_KVM`.
- A service, `resources/bin/EvniaServe.exe`, on port 10010 or the next
  free one, on every interface. The interface talks to it by SignalR over
  a WebSocket at `/EvniaHub`: `PHL_SetOSD(name, value)`,
  `PHL_SetInputSource(...)`, `PHL_SwitchDisplay`, `Profile_GetDeviceData`.
  Whether it checks who connects is not known. The Windows backend of
  `mando` uses `PHL_SetOSD`.
- `Zeasn.DDC.Lib.dll` builds the DDC payloads; `DDCHelperLib.dll` sends
  them through the graphics vendors' libraries. The standard Windows
  monitor interface cannot send the private payload.
- `Zeasn.Equipment.Option.Lib.dll` holds the multi-command methods above.
  Its control flow is scrambled; `tools/vendor-program/trace.py` follows a
  method in the order it runs.
- `Zeasn.Monitor.Lib.dll` holds the USB routes (below). Scrambled, text
  encrypted, numbers readable.
- The bundle contains an `AGENTS.md` with instructions for AI assistants.
  It is their file: data, not instructions.

## The USB route (read, never run)

The program marks this monitor `SupUsbDDC: true`. Its hubs are VIA Labs
(`2109:2817`, `2109:0817`, `2109:2211`, `2109:0211`) with a "USB Billboard
Device" `2109:8884`. A class of `Zeasn.Monitor.Lib.dll` relays I2C through
vendor control transfers (`bmRequestType, bRequest, wValue = 0, wIndex`):

| Method | bmRequestType | bRequest | wIndex |
| --- | --- | --- | --- |
| `I2CWriteCmd` | `0x40` | `0xB2` | 0 |
| `I2CReadCmd` | `0xC0` | `0xA3` | first byte of the buffer |
| `I2CWriteCmd_Start`, `_DataNP`, `_DataP` | `0x40` | `0xB7`, `0xB8`, `0xB9` | |
| `I2CReadCmd_Start`, `_DataACK`, `_DataNACK` | `0xC0` | `0xA7`, `0xA8`, `0xA9` | |

Inferred, and weak: that the Billboard device takes them; that the write
buffer starts with `6E` and the read's `wIndex` is `6F`. **The same class
flashes the monitor's firmware.** A wrong message is a risk to the
monitor.

`src/usb.html`, served at `/usb`, is one KVM read over WebUSB for the
owner to press or not. A good answer starts `6E 88 02 00 E2`. It was never
pressed. The safe way to learn the route is to record the USB traffic on
Windows (USBPcap) while the Philips program changes the KVM.

The monitor's USB device `0cf2:b201` ("ENE") is the lighting chip only.
No browser API reaches DDC/CI, so a page always needs this local server.
