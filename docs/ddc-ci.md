# DDC/CI as this program speaks it

DDC/CI is an I2C conversation inside the video cable. The monitor is at
address 0x37. `src/ddc.rs` holds the framing for macOS and Linux.

## Frames

Host to monitor:

```
51, 80|len, payload..., checksum
```

The checksum is the XOR of `6E`, `51` and every byte after `51`.

A reply starts with `6E`; its checksum is the XOR of `50` and the reply's
bytes.

| What | Payload | Reply |
| --- | --- | --- |
| Read a standard code | `01 <code>` | `02 <result> <code> <type> <max hi> <max lo> <cur hi> <cur lo>` |
| Write a standard code | `03 <code> <hi> <lo>` | none |
| Read a TPV private code | `01 E2 A0 <code>` | as a standard reply for code `E2` |
| Write a TPV private code | `03 E2 A0 <code> <hi> <lo>` | none |
| Capability request | `F3 <offset hi> <offset lo>` | `E3 <offset hi> <offset lo> <text...>` |

The capability string comes in pieces: ask again with the offset advanced
by the length of the text received, until a piece is empty. `Ddc::model`
stops as soon as `model(...)` is whole (two pieces on the Philips, about
0.35 s).

## Timing (run on the Philips)

- Wait 60 ms between a write and its read. At 40 ms the replies of two
  commands got mixed.
- Wait 100 ms after a write before the next command.
- A read is tried up to five times, waiting longer each time.
- A maker may need longer pauses after particular commands. On the Philips,
  commands sent 100 ms after a KVM write were ignored; 600 ms works.

## Traps

**A monitor can answer for a code it does not have.** The Philips answers a
read of an unknown private code with the value of the previous answer. A
plausible number proves nothing. `tools/echo-check.sh` reads each code
twice, after two other codes with different values, and marks the ones
whose answer follows the code before it. Run it on every private code
before it enters a table.

**A monitor refuses a write silently** when its own state forbids it (for
example brightness in an HDR picture mode, or a non-HDR picture mode while
the source sends HDR). There is no error; only a read back shows it.

**Two programs on one channel mix their replies.** About one read in six
failed with a server and a command line running together, before the lock
file. Another maker's program talking to the monitor does the same harm,
and no lock of ours stops it.

**One capability read can be garbled** in a fragment or two when the
checksum of each fragment is not checked. The saved capability string of
the Philips is the byte-by-byte majority of three reads.

**The monitor hears an input it does not show.** From USB-C, with the
monitor switched to DisplayPort for 15 s, every read and the write back
worked. From a board on HDMI that was never the shown input, reads and
writes work too. Not tried: longer than 15 s from a Mac, a source whose
display sleeps, a source that sends no picture.

**Linux: the HDMI controller's own I2C bus may refuse 0x37.** On the Radxa
the driver answers `ENOTSUP` for anything but the EDID. See
`platforms.md`.

**`ddcutil` can fail where this program works.** On the Radxa
`ddcutil getvcp 60` gives "DDC Null Response" because of its timing.

## Looking at a monitor by hand (macOS)

```
clang -o ddc tools/ddc-probe.c -framework IOKit -framework CoreFoundation
./ddc caps                    # the capability string
./ddc 10 12 60                # standard codes: max and current
./ddc tpvget E2 A0 15         # one private code
./ddc tpvset E2 A0 15 <value> # a private write: only a value you know
tools/echo-check.sh ./ddc 15 13 4E   # which private codes really answer
```

The probe holds no lock: stop any `mando serve` on that computer first.
