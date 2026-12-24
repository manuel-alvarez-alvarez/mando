//! What a model of monitor must provide for this program to drive it.
//!
//! Three things, and the program above them knows no monitor by name:
//!
//! - a table of its settings (`settings`), and how one is written where a
//!   plain write of its code is not enough (`write`);
//! - how its screen is divided and which input is in each part (`Screen`):
//!   this is what the first view of the page draws and changes;
//! - where its USB ports go (`Keyboard`), if it has a KVM;
//! - which input its speakers and headphone plug play (`Sound`), if that
//!   can be chosen.
//!
//! The last three are optional: without them the page has the settings alone.
//! A profile is found for a display by the model that the display itself
//! names (`monitors::recognize`). To add a monitor: `docs/adding-a-monitor.md`.

use std::io;
use std::time::Duration;

use crate::settings::Setting;

/// The control channel of one display. A backend of a system gives it; it
/// knows nothing of what the codes mean.
pub trait Link {
    /// The maximum and the current value of a setting's code.
    fn get(&mut self, setting: &Setting) -> io::Result<(u16, u16)>;
    fn set(&mut self, setting: &Setting, value: u16) -> io::Result<()>;
    /// The model, as the display names itself in its capability string
    /// (`model(...)`). None where it does not say, or the link cannot ask.
    fn model(&mut self) -> Option<String> {
        None
    }
}

/// How the screen is divided. The words are the ones of the page and of
/// `POST /api/layout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// One picture.
    Full,
    /// A second picture, small, in a corner.
    Corner,
    /// Two pictures side by side.
    Split,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Full, Mode::Corner, Mode::Split];

    pub fn word(self) -> &'static str {
        match self {
            Mode::Full => "off",
            Mode::Corner => "pip",
            Mode::Split => "pbp",
        }
    }

    pub fn of(word: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|mode| mode.word() == word)
    }
}

/// What is on the screen, in words: the names of the profile's inputs, sizes
/// and places. `none` where the monitor has no value yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub mode: Mode,
    pub main: String,
    /// The input of the second picture. A monitor may keep one while it
    /// shows one picture alone.
    pub second: String,
    pub size: String,
    pub place: String,
}

/// The pictures of a monitor: what the Screen view needs.
pub trait Screen: Sync {
    /// The inputs, by the names of the connectors.
    fn inputs(&self) -> Vec<&'static str>;
    /// The divisions it can do. `Full` is always one.
    fn modes(&self) -> Vec<Mode>;
    /// The sizes and the places of the small picture, for `Corner`.
    fn sizes(&self) -> Vec<&'static str>;
    fn places(&self) -> Vec<&'static str>;
    fn read(&self, link: &mut dyn Link) -> io::Result<Layout>;
    /// Makes the screen as `next`. With `now` (what was just read), only what
    /// differs needs to go; without it, everything.
    fn write(&self, link: &mut dyn Link, next: &Layout, now: Option<&Layout>) -> io::Result<()>;
}

/// The USB ports of a monitor with a KVM: which computer has the keyboard.
pub trait Keyboard: Sync {
    /// The upstream ports a keyboard can be sent to.
    fn ports(&self) -> Vec<&'static str>;
    /// The port it is on now: one of `ports`, or another word of the monitor
    /// (as `auto`, where it follows the input by itself).
    fn read(&self, link: &mut dyn Link) -> io::Result<String>;
    fn write(&self, link: &mut dyn Link, port: &str) -> io::Result<()>;
    /// How long the monitor is deaf to the next command after a change.
    fn settles(&self) -> Duration;
}

/// The sound of a monitor that plays one input's sound at a time: it goes
/// with a computer when the pictures are changed, as the keyboard does.
pub trait Sound: Sync {
    /// The inputs whose sound it can play, by the names of `Screen::inputs`.
    fn sources(&self) -> Vec<&'static str>;
    /// The input it plays now, or another word of the monitor.
    fn read(&self, link: &mut dyn Link) -> io::Result<String>;
    fn write(&self, link: &mut dyn Link, input: &str) -> io::Result<()>;
}

pub struct Profile {
    /// A name for files and addresses: lower case, no spaces.
    pub id: &'static str,
    pub name: &'static str,
    /// The models this profile is for, as their capability strings name them.
    pub models: &'static [&'static str],
    pub settings: &'static [Setting],
    /// Writes a setting. For most it is `link.set`; a profile gives its own
    /// where a setting takes several commands.
    pub write: fn(&mut dyn Link, &Setting, u16) -> io::Result<()>,
    /// A setting that this monitor answers, to find the display again among
    /// several once its model is known: quicker than asking the model.
    pub probe: &'static str,
    pub screen: Option<&'static dyn Screen>,
    pub keyboard: Option<&'static dyn Keyboard>,
    pub sound: Option<&'static dyn Sound>,
    /// The computers of a first run, before the owner names his own: an input
    /// and the port of its keyboard.
    pub cabling: &'static [(&'static str, Option<&'static str>)],
}

impl Profile {
    pub fn find(&self, name: &str) -> Option<&'static Setting> {
        self.settings.iter().find(|setting| setting.name == name)
    }

    pub fn inputs(&self) -> Vec<&'static str> {
        self.screen.map(|screen| screen.inputs()).unwrap_or_default()
    }

    pub fn ports(&self) -> Vec<&'static str> {
        self.keyboard.map(|keyboard| keyboard.ports()).unwrap_or_default()
    }
}

/// A plain write of the setting's code: the `write` of a profile with no
/// setting of several commands.
#[allow(dead_code)]
pub fn plain(link: &mut dyn Link, setting: &Setting, value: u16) -> io::Result<()> {
    link.set(setting, value)
}
