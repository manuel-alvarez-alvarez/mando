//! ASUS ROG Strix XG35VQ: a 35-inch curved panel of 21 to 9 with three
//! inputs, one picture, and no KVM. Only its standard settings are here; what
//! its maker's codes do is not known: `docs/asus-xg35vq.md`.

use crate::profile::{plain, Profile};

pub mod table;

pub static PROFILE: Profile = Profile {
    id: "asus-xg35vq",
    name: "ASUS ROG Strix XG35VQ",
    models: &["LCDXG35VQ"],
    settings: table::SETTINGS,
    write: plain,
    probe: "brightness",
    screen: None,
    keyboard: None,
    sound: None,
    cabling: &[],
};
