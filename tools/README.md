# Tools

Nothing here is part of the program. They are for examining a monitor or
a maker's program before writing a profile, and for the owner's board.

## Raw DDC from a Mac

`ddc-probe.c`: a small probe for Apple silicon.

```
clang -o ddc ddc-probe.c -framework IOKit -framework CoreFoundation
./ddc caps                     # capability string (read it three times; single reads can be garbled)
./ddc 10 12 60                 # standard codes: result, type, max, current
./ddc tpvget E2 A0 15          # a TPV private code
./ddc tpvset E2 A0 15 <value>  # a private write: only a value that is known
```

`echo-check.sh <probe> <codes...>`: reads each private code twice, after
two other codes with different values, and marks the ones whose answer
follows the code before it. A monitor can answer for a code it does not
have; this finds them.

The probe holds no lock. Stop any `mando serve` on that computer first.

## Reading a maker's .NET program (`vendor-program/`)

Used on Philips' Evnia Precision Center; they should work on other
programs of the same family (TPV: Philips, AOC). Never run the program
itself. They need `pip install dnfile dncil`.

| Script | What it prints |
| --- | --- |
| `asar.py <app.asar> <out>` | unpacks the Electron interface |
| `enums.py <dll>` | every enum with its values: the names of codes and values |
| `types.py <dll> [pattern]` | the types and the numbers of their methods |
| `codes.py <dll>` | which codes each method asks for |
| `il.py <dll> <method name>` | a method's instructions, found by name |
| `dis.py <dll> <method number> [--raw]` | a method by its number, without the scrambler's noise; `--raw` as it is stored |
| `trace.py <dll> <method number>` | a scrambled method in the order it runs |
| `callers.py <dll> <import>` | who calls a system function, with the numbers passed |

## The Radxa board (`radxa/`)

- `hdmi-ddc-i2c5.dts`: the device-tree overlay that makes DDC/CI work on
  the HDMI port of a Radxa Zero 3W. See `docs/platforms.md`.
- `rock5bp-hdmi-ddc-gpio.dts`: the same for the HDMI0 port of a Radxa
  ROCK 5B+. It needs more steps than the overlay: see `docs/platforms.md`.
- `armbian-headless.sh /dev/diskN`: prepares a fresh Armbian SD card for a
  first boot without a screen, from a Mac. It asks for passwords itself.
