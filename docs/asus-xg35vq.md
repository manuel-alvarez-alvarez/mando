# ASUS ROG Strix XG35VQ

A 35-inch curved panel of 21 to 9 (3440 x 1440), with one DisplayPort and
two HDMI inputs. It shows one picture, and has no KVM. It names itself
`LCDXG35VQ` in its capability string (MCCS 2.2).

The profile is `src/monitors/asus_xg35vq/`. It holds standard settings
alone: no program of the maker was read, so none of its own codes has a
name.

Every claim here is marked *run* (done on the real monitor, from the Mac,
on 2026-12-25), *read* (from the monitor's own capability string) or
*inferred*.

## The table

| Setting | Code | Values | Evidence |
| --- | --- | --- | --- |
| `input` | `60` | `displayport` 0F, `hdmi-1` 11, `hdmi-2` 12 | *read*: listed. The names are the standard's. Reading it gave `hdmi-1` (*run*); it was never written, and which HDMI socket is which is *inferred* |
| `brightness` | `10` | 0 to 100 | *run*: read |
| `contrast` | `12` | 0 to 100 | *run*: read |
| `color-preset` | `14` | `6500k` 05, `7500k` 06, `9300k` 08, `user` 0B | *read*: listed, names of the standard. *run*: read |
| `red-gain`, `green-gain`, `blue-gain` | `16`, `18`, `1A` | 0 to 100 | *run*: read |
| `volume` | `62` | 0 to 100 | *run*: read, and written 50 to 49 and back |
| `mute` | `8D` | `on` 01, `off` 02 | *read*: listed. *run*: read |
| `power` | `D6` | `on` 01, `hard-off` 05 | *read*: listed. *run*: read; never written |

`volume` is the only setting that was written. `input` and `power` take
the picture away and wait for the owner's yes.

## Left out of the table

- **The maker's codes** `E2` (values 00 to 05), `E4` (00, 01), `E6` (00 to
  04), `E9`, `EA`, `EB` (00, 01 each). The monitor lists them and answers
  a read for each (`evidence/vcp-snapshot.txt`); nobody has named them.
  They enter the table when the maker's own program names them, or after a
  run with the owner present. A test holds every code of the table below
  `E0`.
- **Input value `13`**: listed by the monitor, and not a value of the
  standard.
- **`DC`** (display mode), **`86`** (scaling), **`CC`** (menu language):
  listed with values that the standard does not name (`DC` 0B to 14, `86`
  0B, `CC` 30 and 31), so the rest of each list is not trusted either.
- **The resets** `04`, `05`, `08`, and `8A`, `B5`, `52`, `02`: nobody
  asked for them.
- **Read-only facts** (`AC`, `AE`, `B6`, `C6`, `C8`, `DF`): not settings.

## What the program does with it (*run*)

- `mando monitor`, `status`, `list`, `get`, and `set volume`.
- The page, in headless Chrome against a test server: the Screen view says
  that it cannot move this monitor's pictures and offers Quick settings;
  Settings shows the five groups. No control of the page was used to
  change a setting.
- It has no `Screen`, so no input is switched by dragging, and the
  computers list is empty. `Screen` with one picture would give that
  (`adding-a-monitor.md`); it waits for a first input switch with the
  owner.

## Not known

- Whether a write of `input` or `power` works, and whether the monitor
  still hears its control channel after either.
- Which cable carried the picture during these runs. The monitor said
  `hdmi-1`.
- Linux and Windows with this monitor: never run.
