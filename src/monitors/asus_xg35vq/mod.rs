//! ASUS ROG Strix XG35VQ: a 35-inch curved panel of 21 to 9 with three
//! inputs and no KVM. Its settings are here, the maker's own by the names
//! of ASUS' program, and its screen as one picture whose input can be
//! chosen. The monitor can show two pictures, and nothing of that is
//! within reach of a computer: `docs/asus-xg35vq.md`.

use std::io;

use crate::profile::{plain, Layout, Link, Mode, Profile, Screen};
use crate::settings::{Kind, Setting};

pub mod table;

pub static PROFILE: Profile = Profile {
    id: "asus-xg35vq",
    name: "ASUS ROG Strix XG35VQ",
    models: &["LCDXG35VQ"],
    settings: table::SETTINGS,
    write: plain,
    probe: "brightness",
    screen: Some(&OnePicture),
    keyboard: None,
    sound: None,
    cabling: &[],
};

fn input() -> &'static Setting {
    PROFILE.find("input").expect("in the table")
}

/// The whole screen, from one input. With two pictures chosen in the
/// monitor's own menu, this is still the input of the large one.
struct OnePicture;

impl Screen for OnePicture {
    fn inputs(&self) -> Vec<&'static str> {
        match input().kind {
            Kind::Choice(values) => values.iter().map(|(_, word)| *word).collect(),
            _ => Vec::new(),
        }
    }
    fn modes(&self) -> Vec<Mode> {
        vec![Mode::Full]
    }
    fn sizes(&self) -> Vec<&'static str> {
        Vec::new()
    }
    fn places(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn read(&self, link: &mut dyn Link) -> io::Result<Layout> {
        let (_, value) = link.get(input())?;
        let none = || "none".to_string();
        Ok(Layout { mode: Mode::Full, main: input().word(u32::from(value)), second: none(), size: none(), place: none() })
    }

    fn write(&self, link: &mut dyn Link, next: &Layout, now: Option<&Layout>) -> io::Result<()> {
        if now.is_some_and(|now| now.main == next.main) {
            return Ok(());
        }
        let value = input().value(&next.main, || Err(io::Error::other("the inputs are a list")))?;
        link.set(input(), value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Code;

    /// A monitor that shows one input and keeps what is written.
    struct Fake {
        shown: u16,
        written: Vec<(Code, u16)>,
    }

    impl Link for Fake {
        fn get(&mut self, _: &Setting) -> io::Result<(u16, u16)> {
            Ok((20, self.shown))
        }
        fn set(&mut self, setting: &Setting, value: u16) -> io::Result<()> {
            self.written.push((setting.code, value));
            Ok(())
        }
    }

    #[test]
    fn one_picture_and_its_input_is_one_write() {
        let mut monitor = Fake { shown: 0x11, written: vec![] };
        let now = OnePicture.read(&mut monitor).unwrap();
        assert_eq!((now.mode, now.main.as_str(), now.second.as_str()), (Mode::Full, "hdmi-1", "none"));
        // The same input: nothing goes to the monitor.
        OnePicture.write(&mut monitor, &now, Some(&now)).unwrap();
        assert!(monitor.written.is_empty());
        let next = Layout { main: "displayport".to_string(), ..now.clone() };
        OnePicture.write(&mut monitor, &next, Some(&now)).unwrap();
        // Without what is shown now, the input is written whatever it is.
        OnePicture.write(&mut monitor, &now, None).unwrap();
        assert_eq!(monitor.written, vec![(Code::Vcp(0x60), 0x0F), (Code::Vcp(0x60), 0x11)]);
        // An input that the table does not name is refused before any write.
        assert!(OnePicture.write(&mut monitor, &Layout { main: "usb-c".to_string(), ..now }, None).is_err());
        assert_eq!(monitor.written.len(), 2);
    }
}
