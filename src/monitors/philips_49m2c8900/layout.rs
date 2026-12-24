//! The settings that take more than one command: the input, and the second
//! picture in a corner (PIP) or side by side (PBP).
//!
//! The order and the values are the ones of the Philips program
//! (`CDevice_PHLDisplay::SetInputSource` and `SwrapPIPPBP` of
//! `Zeasn.Equipment.Option.Lib.dll`, read with `tools/vendor-program/trace.py`):
//!
//! 1. `A5` = the mode: 0 off, 0x100 PIP, 0x200 PBP;
//! 2. `EC` = the size, with the place in the upper byte;
//! 3. `60` = the input, with the source of the second picture in the upper byte;
//! 4. `A4` = 0xFFFF.
//!
//! 100 ms between each. When only the input changes, the program sends 3 and 4.

use std::io;
use std::thread::sleep;
use std::time::Duration;

use super::table::{find, INPUT, PIP_MODE, PIP_PLACE, PIP_SIZE, PIP_SOURCE, PIP_SWAP};
use crate::profile::Link;
use crate::settings::{Code, Kind, Part, Setting};

/// What the program writes after the input. The standard calls the code a
/// window mask; what the monitor does with it is not known.
const APPLY: Setting = Setting {
    name: "apply",
    group: "",
    code: Code::Vcp(0xA4),
    philips: "OP_A4_WindowMaskControl",
    kind: Kind::Action(0xFFFF),
    part: Part::Whole,
    warning: None,
};

const STEP: Duration = Duration::from_millis(100);

fn table(name: &str) -> &'static Setting {
    find(name).expect("in the table")
}

/// The whole value of the code that a setting is a byte of.
fn whole(monitor: &mut dyn Link, name: &str) -> io::Result<u16> {
    monitor.get(table(name)).map(|(_, current)| current)
}

/// The input and the source of the second picture, then the program's last command.
fn sources(monitor: &mut dyn Link, input: u16, source: u16) -> io::Result<()> {
    monitor.set(table(INPUT), input | source << 8)?;
    sleep(STEP);
    // After a change of the input the monitor may have left this computer.
    let _ = monitor.set(&APPLY, 0xFFFF);
    Ok(())
}

/// How the screen is divided, in the monitor's own numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrangement {
    /// 0 one picture, 0x100 a second one in a corner, 0x200 two side by side.
    pub mode: u16,
    pub input: u16,
    /// The source of the second picture: other numbers than the input's.
    pub source: u16,
    pub size: u16,
    pub place: u16,
}

impl Arrangement {
    pub fn read(monitor: &mut dyn Link) -> io::Result<Self> {
        let mode = whole(monitor, PIP_MODE)?;
        let size_place = whole(monitor, PIP_SIZE)?;
        let sources = whole(monitor, INPUT)?;
        Ok(Arrangement { mode, input: sources & 0xFF, source: sources >> 8, size: size_place & 0xFF, place: size_place >> 8 })
    }

    /// Writes it. The program's page puts its first choice where the monitor
    /// has none. With the mode, the size and the place as they are in `now`,
    /// only the sources go, as when the program changes the input alone.
    pub fn write(mut self, monitor: &mut dyn Link, now: &Arrangement) -> io::Result<()> {
        let first_choice = |name: &str, value: u16| match table(name).kind {
            Kind::Choice(values) if !values.iter().any(|(known, _)| *known == value) => values[0].0,
            _ => value,
        };
        if self.mode != 0 || now.mode != 0 {
            self.size = first_choice(PIP_SIZE, self.size);
            self.place = first_choice(PIP_PLACE, self.place);
            self.source = first_choice(PIP_SOURCE, self.source);
        }
        if (self.mode, self.size, self.place) != (now.mode, now.size, now.place) {
            monitor.set(table(PIP_MODE), self.mode)?;
            sleep(STEP);
            monitor.set(table(PIP_SIZE), self.size | self.place << 8)?;
            sleep(STEP);
        }
        self.source = apart(self.input, self.source, now.input);
        sources(monitor, self.input, self.source)
    }
}

/// The source of the second picture to send with an input. The monitor keeps
/// that source while it shows one picture, and the owner saw it move the
/// keyboard and not the picture when the input asked for was that same one:
/// then the second picture takes the input that was shown before.
fn apart(input: u16, source: u16, before: u16) -> u16 {
    let word = |name: &str, value: u16| match table(name).kind {
        Kind::Choice(values) => values.iter().find(|(known, _)| *known == value).map(|(_, word)| *word),
        _ => None,
    };
    let Kind::Choice(sources) = table(PIP_SOURCE).kind else { return source };
    if source == 0 || word(INPUT, input).is_none() || word(INPUT, input) != word(PIP_SOURCE, source) {
        return source;
    }
    let other = |wanted: Option<&str>| sources.iter().find(|(_, name)| Some(*name) == wanted && wanted != word(INPUT, input)).map(|(value, _)| *value);
    other(word(INPUT, before)).or_else(|| sources.iter().find(|(_, name)| Some(*name) != word(INPUT, input)).map(|(value, _)| *value)).unwrap_or(source)
}

/// Writes the mode, the source, the size or the place of the second picture:
/// all four go to the monitor, the other three as it has them now.
fn second_picture(monitor: &mut dyn Link, setting: &Setting, value: u16) -> io::Result<()> {
    let now = Arrangement::read(monitor)?;
    let mut next = now;
    match setting.name {
        PIP_MODE => next.mode = value,
        PIP_SOURCE => next.source = value,
        PIP_SIZE => next.size = value,
        _ => next.place = value,
    }
    // All four commands, also where the monitor has the value already: `now`
    // with another mode than any makes the write a whole one.
    next.write(monitor, &Arrangement { mode: u16::MAX, ..now })
}

/// Writes a value of the table to the monitor, with the commands that the
/// Philips program sends for that setting.
pub fn write(monitor: &mut dyn Link, setting: &Setting, value: u16) -> io::Result<()> {
    match setting.name {
        PIP_MODE | PIP_SOURCE | PIP_SIZE | PIP_PLACE => second_picture(monitor, setting, value),
        INPUT => {
            // The source of the second picture stays; without an answer, none goes.
            let source = whole(monitor, INPUT).map_or(0, |now| apart(value, now >> 8, now & 0xFF));
            sources(monitor, value, source)
        }
        // The program swaps only while there is a second picture.
        PIP_SWAP if whole(monitor, PIP_MODE)? == 0 => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "there is no second picture to swap: pip-mode is off",
        )),
        _ => monitor.set(setting, value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A monitor that answers from a list of codes and keeps what is written.
    struct Fake {
        values: Vec<(Code, u16)>,
        written: Vec<(Code, u16)>,
    }

    impl Link for Fake {
        fn get(&mut self, setting: &Setting) -> io::Result<(u16, u16)> {
            let found = self.values.iter().find(|(code, _)| *code == setting.code);
            found.map(|(_, value)| (0xFFFF, *value)).ok_or_else(|| io::Error::other("no answer"))
        }
        fn set(&mut self, setting: &Setting, value: u16) -> io::Result<()> {
            self.written.push((setting.code, value));
            Ok(())
        }
    }

    /// The monitor as it was read on 2026-12-24: no second picture, USB-C shown,
    /// DisplayPort kept as the source of a second one.
    fn monitor() -> Fake {
        Fake { values: vec![(Code::Vcp(0xA5), 0), (Code::Vcp(0xEC), 0), (Code::Vcp(0x60), 0x2F15)], written: vec![] }
    }

    #[test]
    fn an_arrangement_sends_the_sources_alone_unless_the_division_changes() {
        let mut monitor = monitor();
        let now = Arrangement::read(&mut monitor).unwrap();
        assert_eq!(now, Arrangement { mode: 0, input: 0x15, source: 0x2F, size: 0, place: 0 });
        // Another input for the one picture: the program's two commands.
        Arrangement { input: 0x11, ..now }.write(&mut monitor, &now).unwrap();
        assert_eq!(monitor.written, [(Code::Vcp(0x60), 0x2F11), (Code::Vcp(0xA4), 0xFFFF)]);
        // Side by side, the two the other way round: all four, with the first choices for size and place.
        monitor.written.clear();
        Arrangement { mode: 0x200, input: 0x0F, source: 0x35, ..now }.write(&mut monitor, &now).unwrap();
        assert_eq!(
            monitor.written,
            [(Code::Vcp(0xA5), 0x200), (Code::Vcp(0xEC), 0x0101), (Code::Vcp(0x60), 0x350F), (Code::Vcp(0xA4), 0xFFFF)]
        );
    }

    #[test]
    fn the_input_keeps_the_source_of_the_second_picture_and_ends_with_the_apply() {
        let mut monitor = monitor();
        write(&mut monitor, table(INPUT), 0x11).unwrap();
        assert_eq!(monitor.written, [(Code::Vcp(0x60), 0x2F11), (Code::Vcp(0xA4), 0xFFFF)]);
    }

    #[test]
    fn a_second_picture_goes_out_as_mode_size_sources_and_apply() {
        let mut monitor = monitor();
        write(&mut monitor, table(PIP_MODE), 0x100).unwrap();
        // The size and the place were 0: the first choices, small and upper right.
        assert_eq!(
            monitor.written,
            [(Code::Vcp(0xA5), 0x100), (Code::Vcp(0xEC), 0x0101), (Code::Vcp(0x60), 0x2F15), (Code::Vcp(0xA4), 0xFFFF)]
        );
    }

    #[test]
    fn a_new_source_changes_the_upper_byte_only() {
        let mut monitor = monitor();
        write(&mut monitor, table(PIP_SOURCE), 0x21).unwrap();
        assert_eq!(monitor.written[2], (Code::Vcp(0x60), 0x2115));
    }

    #[test]
    fn a_swap_without_a_second_picture_is_refused_and_sends_nothing() {
        let mut monitor = monitor();
        assert!(write(&mut monitor, table(PIP_SWAP), 1).is_err());
        assert!(monitor.written.is_empty());
    }

    #[test]
    fn the_second_picture_never_keeps_the_input_that_is_asked_for() {
        // Shown: USB-C (0x15), with DisplayPort (0x2F) kept as the second. Asked: DisplayPort (0x0F).
        assert_eq!(apart(0x0F, 0x2F, 0x15), 0x35);
        // Another source stays, and so does none at all.
        assert_eq!(apart(0x0F, 0x21, 0x15), 0x21);
        assert_eq!(apart(0x0F, 0, 0x15), 0);
        // The same input asked again: any other source.
        assert_ne!(apart(0x0F, 0x2F, 0x0F), 0x2F);
    }
}
