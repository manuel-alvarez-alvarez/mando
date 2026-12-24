//! Philips Evnia 49M2C8900: a 49-inch OLED of 32 to 9, four inputs, a second
//! picture in a corner or side by side, and a KVM of two upstream ports.
//! Its control board is TPV's: the private settings are after `E2 A0`.
//! All of it was read from the Philips program and run on the monitor:
//! `docs/philips-49m2c8900.md`.

use std::io;
use std::time::Duration;

use crate::profile::{Keyboard, Layout, Link, Mode, Profile, Screen, Sound};
use crate::settings::{Kind, Setting};

pub mod layout;
pub mod table;

use layout::Arrangement;
use table::{find, AUDIO_SOURCE, INPUT, KVM, PIP_MODE, PIP_PLACE, PIP_SIZE, PIP_SOURCE};

pub static PROFILE: Profile = Profile {
    id: "philips-49m2c8900",
    name: "Philips Evnia 49M2C8900",
    models: &["49M2C8900"],
    settings: table::SETTINGS,
    write: layout::write,
    probe: KVM,
    screen: Some(&Pictures),
    keyboard: Some(&Kvm),
    sound: Some(&Speakers),
    cabling: &[("displayport", Some("usb-up")), ("usb-c", Some("usb-c"))],
};

fn setting(name: &str) -> &'static Setting {
    find(name).expect("in the table")
}

/// The words of a choice of the table.
fn words(name: &str) -> Vec<&'static str> {
    match setting(name).kind {
        Kind::Choice(values) => values.iter().map(|(_, word)| *word).collect(),
        _ => Vec::new(),
    }
}

/// The number of a word of a choice; 0 where the monitor has none (`none`).
fn number(name: &str, word: &str) -> u16 {
    match setting(name).kind {
        Kind::Choice(values) => values.iter().find(|(_, known)| *known == word).map_or(0, |(value, _)| *value),
        _ => 0,
    }
}

struct Pictures;

impl Pictures {
    fn numbers(layout: &Layout) -> Arrangement {
        Arrangement {
            mode: number(PIP_MODE, layout.mode.word()),
            input: number(INPUT, &layout.main),
            source: number(PIP_SOURCE, &layout.second),
            size: number(PIP_SIZE, &layout.size),
            place: number(PIP_PLACE, &layout.place),
        }
    }
}

impl Screen for Pictures {
    fn inputs(&self) -> Vec<&'static str> {
        words(INPUT)
    }
    fn modes(&self) -> Vec<Mode> {
        Mode::ALL.to_vec()
    }
    fn sizes(&self) -> Vec<&'static str> {
        words(PIP_SIZE)
    }
    fn places(&self) -> Vec<&'static str> {
        words(PIP_PLACE)
    }

    fn read(&self, link: &mut dyn Link) -> io::Result<Layout> {
        let now = Arrangement::read(link)?;
        let word = |name: &str, value: u16| setting(name).word(u32::from(value));
        let mode = Mode::of(&word(PIP_MODE, now.mode));
        Ok(Layout {
            mode: mode.ok_or_else(|| io::Error::other(format!("the monitor has a mode this program does not know: {:#x}", now.mode)))?,
            main: word(INPUT, now.input),
            second: word(PIP_SOURCE, now.source),
            size: word(PIP_SIZE, now.size),
            place: word(PIP_PLACE, now.place),
        })
    }

    fn write(&self, link: &mut dyn Link, next: &Layout, now: Option<&Layout>) -> io::Result<()> {
        let next = Self::numbers(next);
        match now {
            Some(now) => next.write(link, &Self::numbers(now)),
            // Another mode than any makes the write a whole one; the input
            // shown before is read, for the second picture never to take the
            // same one.
            None => {
                let has = Arrangement::read(link).unwrap_or(next);
                next.write(link, &Arrangement { mode: u16::MAX, ..has })
            }
        }
    }
}

struct Kvm;

impl Keyboard for Kvm {
    /// `auto` is a value of the KVM and no port.
    fn ports(&self) -> Vec<&'static str> {
        words(KVM).into_iter().filter(|port| *port != "auto").collect()
    }
    fn read(&self, link: &mut dyn Link) -> io::Result<String> {
        link.get(setting(KVM)).map(|(_, current)| setting(KVM).word(u32::from(current)))
    }
    fn write(&self, link: &mut dyn Link, port: &str) -> io::Result<()> {
        let kvm = setting(KVM);
        link.set(kvm, kvm.value(port, || Err(io::Error::other("the KVM takes a word")))?)
    }
    /// Twice the owner saw the keyboard move and the picture stay, with the
    /// picture's commands 100 ms after this one (2026-12-24).
    fn settles(&self) -> Duration {
        Duration::from_millis(600)
    }
}

/// The speakers and the headphone plug play one input: the standard code
/// `E0`, whose four values the monitor lists and the Philips program names.
struct Speakers;

impl Sound for Speakers {
    fn sources(&self) -> Vec<&'static str> {
        words(AUDIO_SOURCE)
    }
    fn read(&self, link: &mut dyn Link) -> io::Result<String> {
        link.get(setting(AUDIO_SOURCE)).map(|(_, current)| setting(AUDIO_SOURCE).word(u32::from(current)))
    }
    fn write(&self, link: &mut dyn Link, input: &str) -> io::Result<()> {
        let source = setting(AUDIO_SOURCE);
        link.set(source, source.value(input, || Err(io::Error::other("the sound takes the name of an input")))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_can_come_from_every_input() {
        let inputs = PROFILE.inputs();
        let sources = Speakers.sources();
        assert!(!inputs.is_empty() && inputs.iter().all(|input| sources.contains(input)), "{inputs:?} {sources:?}");
    }
}
