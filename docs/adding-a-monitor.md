# Adding a monitor

A monitor is a **profile**: a folder under `src/monitors/` and one line in
`monitors::ALL`. Nothing else in the program names a model.
`src/monitors/philips_49m2c8900/` is the worked example; read it beside
this guide.

Read `AGENTS.md` rule 1 first. A table is built from evidence, never from
guesses, and never by copying a similar model.

## 1. Collect the evidence

Create `src/monitors/<maker>_<model>/evidence/` and put in it:

1. **`capabilities.txt`**: the monitor's capability string. It lists the
   standard codes the monitor has, and for many of them the allowed values.
   On a Mac: `./ddc caps` with `tools/ddc-probe.c` (read it three times and
   keep the majority, byte by byte: single reads can be garbled). On Linux:
   `ddcutil capabilities`.
2. **`vcp-snapshot.txt`**: the maximum and current value of each listed
   code (`./ddc <codes>`), taken once before anything is changed.
3. **The maker's names** for codes and values, from the maker's own
   control program if one exists. For TPV-built monitors (Philips, AOC) the
   scripts in `tools/vendor-program/` read the program's .NET libraries;
   `docs/philips-49m2c8900.md` tells how it was done. Read the program;
   never run it.

Note the model name exactly as the capability string gives it in
`model(...)`. That word is what selects the profile.

## 2. Decide what goes in the table

A setting may enter the table only if:

- the monitor lists its code in the capability string, and for a choice,
  each value; **and** the maker's program names the code and the values;
- **or** it was run on that monitor with the owner present.

Standard codes (MCCS) with standard meanings, such as brightness `10`,
contrast `12`, volume `62`, input `60`, satisfy the first rule when the
capability string lists them and the values match the standard.

For every private code, check that the monitor really answers for it
(`tools/echo-check.sh`; see `ddc-ci.md`, "Traps").

Leave out, and say so in the monitor's doc: codes with no name, codes the
monitor lists but does not answer, resets nobody named, and anything to do
with firmware.

## 3. Write the profile

```
src/monitors/<maker>_<model>/
  mod.rs      the Profile, and Screen / Keyboard / Sound if the monitor has them
  table.rs    pub static SETTINGS: &[Setting]
  evidence/
```

A minimal profile, for a monitor with settings only:

```rust
use crate::profile::{plain, Profile};

pub mod table;

pub static PROFILE: Profile = Profile {
    id: "maker-model",              // lower case, for addresses and JSON
    name: "Maker Model",            // for people
    models: &["MODEL"],             // as in model(...) of the capability string
    settings: table::SETTINGS,
    write: plain,                   // one write of the code per setting
    probe: "brightness",            // a setting this monitor always answers
    screen: None,
    keyboard: None,
    sound: None,
    cabling: &[],
};
```

Then add it in `src/monitors/mod.rs`:

```rust
pub mod maker_model;
pub static ALL: &[&Profile] = &[&philips_49m2c8900::PROFILE, &maker_model::PROFILE];
```

### The table

Use the helpers of `settings.rs`:

```rust
use crate::settings::{vcp, warn, Kind, Setting, FREE, OFF_ON};

pub static SETTINGS: &[Setting] = &[
    vcp("brightness", "picture", 0x10, "", Kind::Range { min: 0, max: Some(100) }),
    vcp("volume", "sound", 0x62, "", FREE),              // maximum from the monitor's reply
    warn(
        vcp("input", "input", 0x60, "", Kind::Choice(&[(0x0F, "displayport"), (0x11, "hdmi-1")])),
        "the monitor leaves this computer",
    ),
];
```

- `name`: lower-case words with dashes. Reuse the Philips names where the
  meaning is the same (`brightness`, `volume`, `input`, `picture-mode`):
  the page has labels and help for those already.
- `group`: the section of the Settings view. Existing ones: `input`, `pip`,
  `picture`, `color`, `game`, `sound`, `light`, `menu`, `power`, `panel`.
- The fourth argument is the maker's own name for the setting, or `""`.
- `warn(...)` marks a setting that takes the picture away or cannot be
  undone: it then needs `--yes` / `"confirmed": true`.
- `part(setting, Part::Low | Part::High)` for a code whose two bytes are
  two settings.
- A private code of a TPV board is `tpv(name, group, code, maker_name,
  kind)`. Another maker's private commands need a new variant of `Code`
  and its framing in `ddc.rs` (see "Limits").

### Screen (optional)

Implement `profile::Screen` if the monitor can show two inputs at once, or
if you want the Screen view at all (a monitor with one picture can return
`vec![Mode::Full]` from `modes()` and still get input switching by drag).

```rust
pub trait Screen: Sync {
    fn inputs(&self) -> Vec<&'static str>;     // by connector: "displayport", "hdmi-1", "usb-c"
    fn modes(&self) -> Vec<Mode>;              // Full, Corner (pip), Split (pbp)
    fn sizes(&self) -> Vec<&'static str>;      // of the corner picture
    fn places(&self) -> Vec<&'static str>;     // of the corner picture
    fn read(&self, link: &mut dyn Link) -> io::Result<Layout>;
    fn write(&self, link: &mut dyn Link, next: &Layout, now: Option<&Layout>) -> io::Result<()>;
}
```

`read` returns words (`"none"` where the monitor has no value yet).
`write` receives the wanted layout and, when known, the current one, so
that it can send only what differs. The order and pauses of the commands
are the monitor's own: take them from the maker's program, as
`philips_49m2c8900/layout.rs` did, and hold them in a unit test with a
recording `Link`.

### Keyboard (optional)

Implement `profile::Keyboard` if the monitor has a KVM:

```rust
pub trait Keyboard: Sync {
    fn ports(&self) -> Vec<&'static str>;      // upstream ports: "usb-c", "usb-up"
    fn read(&self, link: &mut dyn Link) -> io::Result<String>;   // a port, or a word like "auto"
    fn write(&self, link: &mut dyn Link, port: &str) -> io::Result<()>;
    fn settles(&self) -> Duration;             // how long the monitor ignores commands after a change
}
```

### Sound (optional)

Implement `profile::Sound` if the monitor plays the sound of one input at
a time and lets that be chosen:

```rust
pub trait Sound: Sync {
    fn sources(&self) -> Vec<&'static str>;    // inputs it can play, named as in Screen::inputs
    fn read(&self, link: &mut dyn Link) -> io::Result<String>;
    fn write(&self, link: &mut dyn Link, input: &str) -> io::Result<()>;
}
```

The program then moves the sound with a computer: to the only picture when
the screen goes to one picture, and with two pictures to the one whose
computer gets the keyboard. Nothing else is needed in the profile. A
monitor that always plays the shown input needs no `Sound`.

Fill `cabling` with the usual wiring, as pairs of input and keyboard port.
It becomes "Computer 1", "Computer 2" until the owner names their own.

### A setting that takes several commands

Give the profile its own `write` function instead of `plain`. It receives
every `set`, handles the settings that need a sequence, and calls
`link.set` for the rest. See `layout::write` of the Philips.

## 4. Tests

Copy the two table tests of `philips_49m2c8900/table.rs`:

- every code of the table is listed in `evidence/capabilities.txt`;
- every value of a choice is listed there, where the monitor lists values.

Add a test of `monitors::model_in` on your capability string, and one test
per multi-command write with a recording `Link`.

## 5. Try it on the real monitor

In this order, each step only after the one before worked:

1. `mando monitor`: the profile is found by its model.
2. `mando status`, `mando list`: every setting answers. A setting that
   fails here does not belong in the table.
3. One harmless write and its way back: `mando set volume <n>`.
4. With the owner's yes, in words: an input switch, then the second
   picture, then the keyboard.
5. The page: Settings first, then the Screen view.

Record in the monitor's doc (`docs/<maker>-<model>.md`) what was run, what
was only read, and what was left out and why. Add the monitor to
`docs/status.md` and to the README.

## How a display finds its profile

`monitors::recognize` asks the display the start of its capability string
(payload `F3`) and looks the model up in every profile's `models`,
ignoring case. A display with another model gets no command at all, and
the error names the model: that is the word to put in `models`. One
profile may list several models only if each of them was verified
separately.

## Limits of the interfaces today

- `Code` knows two addressings: standard, and TPV's `E2 A0 <code>`.
  Another maker's private commands need a new variant, its framing in
  `ddc.rs`, and a path in `windows.rs`.
- `Layout` has one main picture and one second picture. A monitor with
  three or four pictures does not fit.
- The page's labels and help (`COPY` in `page.html`) are keyed by setting
  name and were written for the Philips. A new name shows as itself until
  a line is added. Labels for inputs and places are in `INPUT_NAMES` and
  `PLACES`.
- The Windows backend sends private settings through the local service of
  the Philips program. Another maker has no such path there.
- On Linux, with two displays on one computer, the server's quick probe
  read also reaches the other display.
