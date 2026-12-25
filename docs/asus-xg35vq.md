# ASUS ROG Strix XG35VQ

A 35-inch curved panel of 21 to 9 (3440 x 1440), with one DisplayPort and
two HDMI inputs. It shows one picture, and has no KVM. It names itself
`LCDXG35VQ` in its capability string (MCCS 2.2).

The profile is `src/monitors/asus_xg35vq/`.

Every claim here is marked *run* (done on the real monitor, from the Mac,
on 2026-12-25), *read* (from the monitor's own capability string, or from
the maker's program) or *inferred*.

## The maker's program (read, never run)

ASUS DisplayWidget 3.0.7.003, which ASUS offers on this monitor's download
page. It is made by Portrait Displays: a native Windows program with a
page of HTML and JavaScript. The installer was unpacked with 7-Zip. The
page binds each control to a code, and that is where the names of the
maker's codes come from: `evidence/displaywidget.txt` has the address, the
checksum and the whole list.

The program is one for many ASUS models and has no table per model. A code
is in this profile only when the program names it **and** this monitor
lists it. Newer ASUS monitors use some of these codes for other things
(their program, DisplayWidget Center, has another table): nothing here
may be copied to another model.

## The table

Standard codes, with the standard's values:

| Setting | Code | Values | Evidence |
| --- | --- | --- | --- |
| `input` | `60` | `displayport` 0F, `hdmi-1` 11, `hdmi-2` 12 | *read*: listed. *run*, with the owner's yes: written to `displayport` and back to `hdmi-1`; the monitor said each, and kept answering over the HDMI cable while it showed DisplayPort. `hdmi-2` was never written, and which HDMI socket is which is *inferred* |
| `brightness`, `contrast` | `10`, `12` | 0 to 100 | *run*: read |
| `color-preset` | `14` | `6500k` 05, `7500k` 06, `9300k` 08, `user` 0B | *read*: listed. The program calls them warm, normal, cool, user. *run*: read |
| `red-gain`, `green-gain`, `blue-gain` | `16`, `18`, `1A` | 0 to 100 | *run*: read |
| `volume` | `62` | 0 to 100 | *run*: read, and written 50 to 49 and back |
| `mute` | `8D` | `on` 01, `off` 02 | *read*: listed. *run*: read |
| `power` | `D6` | `on` 01, `hard-off` 05 | *read*: listed. *run*: read |

Codes with the names of the maker's program. All *read* (listed by the
monitor, named by the program) and *run* as a read. Two were also
written, once each, to put back what the demo had changed (see `E5`
below): `picture-mode` to `user` and `smart-contrast` to `on`, and each
read back so. The other six were never written:

| Setting | Code | Values | In the program |
| --- | --- | --- | --- |
| `picture-mode` | `DC` | `racing` 11, `rts-rpg` 12, `fps` 13, `moba` 14, `srgb` 0D, `scenery` 0B, `cinema` 03, `user` 0E | GameVisual. The monitor lists exactly these eight |
| `smart-contrast` | `E4` | `off` 0, `on` 1 | ASCR |
| `saturation` | `8A` | 0 to 100 | saturation slider |
| `blue-light-filter` | `E6` | 0 to 4 | five levels, 0 is off |
| `trace-free` | `E2` | 0 to 5 | TraceFree slider. That each step is 20 of the monitor's own menu is *inferred* |
| `power-indicator` | `EA` | `off` 0, `on` 1 | power indicator |
| `key-lock` | `E9` | `off` 0, `on` 1 | key lock; needs `--yes` |
| `power-key-lock` | `EB` | `off` 0, `on` 1 | power key lock; needs `--yes` |

Written so far: `volume`, `input`, `picture-mode` and `smart-contrast`
(the last two to put back what the demo changed, see below). `power` and
the two locks wait for the owner's yes; the others wait for the owner to
compare a write with the monitor's own menu.

## Left out of the table

- **Input value `13`**: listed by the monitor, named by nobody. Written
  once with the owner's yes (*run*): the monitor stayed on `hdmi-1` and
  noted no change.
- **`86`** (scaling) and **`CC`** (menu language): listed with values that
  the standard does not name (`86` 0B, `CC` 30 and 31), and the program
  gives no values for them.
- **The resets** `04` (the program's "reset modes"), `05`, `08`, and `B5`,
  `52`, `02`: nobody asked for them.
- **Read-only facts** (`AC`, `AE`, `B6`, `C6`, `C8`, `DF`): not settings.
- What the program names and this monitor does not list (`87`, `E0`, `E1`,
  `E3`, `E7`, `E8`), and the lighting (Aura): no code for it is listed.

## Two pictures: not reachable (*run*, reads only)

The monitor has picture-in-picture and picture-by-picture in its own menu.
On 2026-12-25 the owner changed them there, and every code from `00` to
`FF` was read before and after each step:

| Step in the menu | What changed in the reads |
| --- | --- |
| PIP on (twice) | `52` ("last changed") said `E5` once; `E4` (smart contrast) went from on to off; `02` said "something changed" |
| Source of the small picture, HDMI to DisplayPort | nothing |
| PIP to PBP | `52` said `E5` once; nothing else |
| PIP off | `E4` back to on; nothing else |

`E5` itself read 0 at every step, and the capability string stayed the
same. No code holds the mode, the source, the size or the place.

`E5` answers a read (maximum 1) and is not in the capability string; ASUS'
program for this model does not name it. At the owner's request it was
written once (*run*, owner watching): `E5 = 1` started the monitor's demo
("Splendid Demo", by the owner's words), set the picture mode to
`scenery` and smart contrast to `off`; `E5 = 0` ended the demo and left
those two as they were. Both were then set back (`picture-mode user`,
`smart-contrast on`: the first writes of these two settings, both took),
and all 256 codes read as before. So `E5` is the demo, which the monitor
ends when it shows two pictures; it is not in the table.

ASUS' newer program, DisplayWidget Center (*read*, never run; the Windows
installer of December 2026, sha256 `9093d7ea...175799`), does drive two
pictures on newer models: mode `F4` (`GetPxPMode`, `SetPxPMode`), sources
`F5` and `F6`, size and sound `F7`. Its page reads `F4` first and offers
nothing when the read fails. On this monitor a read of `F4`, `F5`, `F6`
and `F7` answers "unsupported" (*run*), and the capability string lists
none of them: by the maker's own test this monitor has no such control.

The compiled part of the older program was disassembled, and its
monitor-control code (739 functions) decompiled with Ghidra (*read*). It
writes and reads a monitor only through the standard Windows calls for
one code and one value. Its ASUS classes hold the codes `DC`, `C6`, `DF`
and `60`, and a list for saving a GameVisual profile (`10` to `1A`, `87`,
`8A`, `E0` to `E3`, `F2`, `F3`, and a few more): none is for two
pictures. Its display library (`pdiDisplay.dll`) has setting names such
as `PIP_Source` and `PIP_Supported`, with sources like S-Video and
Composite: they belong to an older general product of Portrait Displays,
and nothing uses them here: the names sit in a table of that product's
saved settings (window position, transparency, hotkeys of a second
picture), no code of the library refers to one of them by address, and
the program itself (`DisplayWidget.exe`) names neither the library nor
what it exports, so it does not load it.

Consequence for the profile: `smart-contrast` reads `off` while the
monitor shows two pictures, whatever it was set to.

## What the program does with it (*run*)

- `mando monitor`, `status`, `list` and `get` for all 18 settings, and
  `set` for `volume`, `input`, `picture-mode` and `smart-contrast`.
- The page, in headless Chrome against a test server, reads only: the
  Screen view shows the one picture with its input and the other inputs as
  cards; Settings shows the computers (a name and an input) and the groups
  of settings. No control of the page was used to change a setting or the
  input.
- Its `Screen` is one picture (`OnePicture` in `mod.rs`): the Screen view
  shows the input, and a computer is a name and an input, with no USB
  port. The page showed that in headless Chrome, reads only. No input was
  switched from the page or through `Screen::write` on the real monitor
  yet: the two input writes above went through `mando set input`.

## Not known

- Whether a write of `power` works, and whether the monitor still hears
  its control channel after `hard-off`. (For `input` both are known: see
  the table.)
- What the screen showed during the input switch: the monitor's answers
  were read, and the owner did not say what was seen.
- Which socket the Mac is on. The monitor calls its input `hdmi-1`, and
  writing `hdmi-1` is what it answered to again.
- A write of `hdmi-2`, of `power`, of the two locks, and of the six
  settings named by the program that were only read.
- Linux and Windows with this monitor: never run.
