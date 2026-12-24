//! What a setting of a monitor is: its name, where it lives on the control
//! channel, and the values it takes. The table of a model is with its profile
//! (`monitors/<model>/table.rs`).

/// Where a setting lives on the control channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Code {
    /// A standard code (MCCS): read `01 <code>`, write `03 <code> <high> <low>`.
    Vcp(u8),
    /// A private code of the maker (TPV): read `01 E2 A0 <code>`, write
    /// `03 E2 A0 <code> <high> <low>`.
    Tpv(u8),
}

pub type Values = &'static [(u16, &'static str)];

/// Which bytes of the code's value are the setting. Two codes hold two
/// settings each: `60` the input and the source of the second picture, `EC`
/// the size and the place of the small picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Whole,
    Low,
    High,
}

#[derive(Clone, Copy)]
pub enum Kind {
    /// A number from `min` to `max`; without `max`, to the maximum of the monitor's reply.
    Range { min: u16, max: Option<u16> },
    /// One of the named values.
    Choice(Values),
    /// Something the monitor does when this value is written. It has no state to read.
    Action(u16),
    /// Something the monitor does to the one of these that is written.
    Command(Values),
    /// A number that can only be read.
    Info,
    /// A number that can only be read, with its upper 16 bits in a second code.
    Wide(Code),
}

#[derive(Clone, Copy)]
pub struct Setting {
    pub name: &'static str,
    pub group: &'static str,
    pub code: Code,
    /// The name in the maker's own program, where it has one. The Windows
    /// service of the Philips program takes a private setting by this name.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub philips: &'static str,
    pub kind: Kind,
    pub part: Part,
    /// Why a change needs the owner's word first: it takes the picture away,
    /// for a moment or for good, or it cannot be stopped.
    pub warning: Option<&'static str>,
}

pub const OFF_ON: Values = &[(0, "off"), (1, "on")];
pub const FREE: Kind = Kind::Range { min: 0, max: None };

pub const fn levels(max: u16) -> Kind {
    Kind::Range { min: 0, max: Some(max) }
}

pub const fn vcp(
    name: &'static str,
    group: &'static str,
    code: u8,
    philips: &'static str,
    kind: Kind,
) -> Setting {
    Setting { name, group, code: Code::Vcp(code), philips, kind, part: Part::Whole, warning: None }
}

pub const fn tpv(
    name: &'static str,
    group: &'static str,
    code: u8,
    philips: &'static str,
    kind: Kind,
) -> Setting {
    Setting { name, group, code: Code::Tpv(code), philips, kind, part: Part::Whole, warning: None }
}

pub const fn warn(setting: Setting, warning: &'static str) -> Setting {
    Setting { warning: Some(warning), ..setting }
}

pub const fn part(setting: Setting, part: Part) -> Setting {
    Setting { part, ..setting }
}

impl Setting {
    /// The word for a value read from the monitor.
    pub fn word(&self, value: u32) -> String {
        match &self.kind {
            Kind::Choice(values) => match values.iter().find(|(number, _)| u32::from(*number) == value) {
                Some((_, name)) => (*name).to_string(),
                // Never set: so are the size and the place of a second picture that was never on.
                None if value == 0 => "none".to_string(),
                // The monitor has a value that its capability list does not name.
                None => format!("unknown-{value:#04x}"),
            },
            _ => value.to_string(),
        }
    }

    /// The value to write for a word. `maximum` is the one of the monitor's
    /// reply, which bounds a range that the table leaves open.
    pub fn value(&self, word: &str, maximum: impl FnOnce() -> std::io::Result<u16>) -> std::io::Result<u16> {
        let bad = |message: String| std::io::Error::new(std::io::ErrorKind::InvalidInput, message);
        match &self.kind {
            Kind::Choice(values) | Kind::Command(values) => values.iter().find(|(_, name)| *name == word).map(|(value, _)| *value).ok_or_else(
                || {
                    let names: Vec<_> = values.iter().map(|(_, name)| *name).collect();
                    bad(format!("'{word}' is not a value of {}: {}", self.name, names.join(", ")))
                },
            ),
            Kind::Range { min, max } => {
                let number: u16 =
                    word.parse().map_err(|_| bad(format!("{} takes a number, not '{word}'", self.name)))?;
                let max = match max {
                    Some(max) => *max,
                    None => maximum()?,
                };
                if number < *min || number > max {
                    return Err(bad(format!("{} goes from {min} to {max}", self.name)));
                }
                Ok(number)
            }
            Kind::Action(value) if word == "run" => Ok(*value),
            Kind::Action(_) => Err(bad(format!("{} is an action: its only value is 'run'", self.name))),
            Kind::Info | Kind::Wide(_) => Err(bad(format!("{} can only be read", self.name))),
        }
    }
}
