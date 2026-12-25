//! The monitors this program knows, and which of them a display is.

use crate::profile::{Link, Profile};

pub mod asus_xg35vq;
pub mod philips_49m2c8900;

/// Every profile. A new monitor is a module here and a line in this list.
pub static ALL: &[&Profile] = &[&philips_49m2c8900::PROFILE, &asus_xg35vq::PROFILE];

/// The profile for a model, as a display names itself.
pub fn of_model(model: &str) -> Option<&'static Profile> {
    let model = model.trim();
    ALL.iter().copied().find(|profile| profile.models.iter().any(|known| known.eq_ignore_ascii_case(model)))
}

/// The model in a capability string: `...model(49M2C8900)...`.
pub fn model_in(capabilities: &str) -> Option<&str> {
    let from = capabilities.find("model(")? + "model(".len();
    let to = capabilities[from..].find(')')?;
    Some(capabilities[from..from + to].trim()).filter(|model| !model.is_empty())
}

/// What a display on a link turned out to be.
pub enum Found {
    Known(&'static Profile),
    /// A display that names a model with no profile.
    Unknown(String),
    /// Nothing answered.
    Silent,
}

/// Which monitor a link leads to. With `expected` (the profile of the last
/// time), one read of its probe is enough: so the display is found again
/// among several without the slower question. Otherwise the display is asked
/// its model, a standard question that every monitor with a control channel
/// takes; no command of a maker goes to a display that was not recognized.
pub fn recognize(link: &mut dyn Link, expected: Option<&'static Profile>) -> Found {
    if let Some(profile) = expected {
        if profile.find(profile.probe).is_some_and(|probe| link.get(probe).is_ok()) {
            return Found::Known(profile);
        }
    }
    match link.model() {
        Some(model) => of_model(&model).map_or(Found::Unknown(model), Found::Known),
        None => Found::Silent,
    }
}

/// The text for "no display was recognized", with what was seen instead.
pub fn nothing(unknown: &[String], silent: &str) -> std::io::Error {
    let known: Vec<_> = ALL.iter().map(|profile| profile.name).collect();
    std::io::Error::other(match unknown {
        [] => silent.to_string(),
        models => format!(
            "the display names itself {}, and this program has no profile for it: it knows {}",
            models.join(", "),
            known.join(", ")
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_read_from_the_capability_string_and_finds_its_profile() {
        let said = include_str!("philips_49m2c8900/evidence/capabilities.txt");
        assert_eq!(model_in(said), Some("49M2C8900"));
        assert_eq!(of_model("49m2c8900 ").map(|profile| profile.id), Some("philips-49m2c8900"));
        assert!(of_model("27UL850").is_none());
        let said = include_str!("asus_xg35vq/evidence/capabilities.txt");
        assert_eq!(model_in(said).and_then(of_model).map(|profile| profile.id), Some("asus-xg35vq"));
        // The first two pieces of the answer are enough, and half a name is none.
        assert_eq!(model_in("(prot(monitor)type(lcd)model(49M2C8900)cmds(01 02"), Some("49M2C8900"));
        assert_eq!(model_in("(prot(monitor)type(lcd)model(49M2"), None);
        assert_eq!(model_in("(prot(monitor)type(lcd)"), None);
    }

    #[test]
    fn each_profile_is_whole() {
        for (index, profile) in ALL.iter().enumerate() {
            assert!(ALL[index + 1..].iter().all(|other| other.id != profile.id));
            assert!(!profile.models.is_empty() && profile.find(profile.probe).is_some(), "{}", profile.id);
            let (inputs, ports) = (profile.inputs(), profile.ports());
            for (input, port) in profile.cabling {
                assert!(inputs.contains(input), "{}: {input}", profile.id);
                assert!(port.is_none_or(|port| ports.contains(&port)), "{}: {port:?}", profile.id);
            }
            if let Some(screen) = profile.screen {
                assert!(screen.modes().contains(&crate::profile::Mode::Full) && !inputs.is_empty());
            }
        }
    }
}
