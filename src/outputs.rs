//! The video outputs of this computer, and the one the owner chose for the
//! commands. Without a choice (Automatic) the first output whose display
//! has a profile is used. The choice is read from its file for each command,
//! so one made by another copy of the program holds at once. A backend says
//! which displays there are; which of them is asked what is decided here.

use std::io;
use std::path::PathBuf;

use serde_json::{json, Value};

#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
use crate::monitors::{nothing, recognize, Found};
#[cfg(any(windows, test))]
use crate::monitors::ALL;
use crate::monitors::of_model;
use crate::profile::{Link, Profile};

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    /// Lower-case words with dashes: `usb-c-3`.
    pub id: String,
    pub name: String,
    /// None where the system does not tell.
    pub connected: Option<bool>,
    /// The model the display names, where it answers.
    pub model: Option<String>,
}

/// An open monitor: its channel, its profile, and the `id` of its output
/// where the system names outputs.
pub type Opened = (Box<dyn Link>, &'static Profile, Option<String>);

/// A display that a backend can reach: the `id` of its output, and its channel.
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
pub type Display = (String, Box<dyn Link>);

fn bad(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// The name of an output for a person: `usb-c-3` is "USB-C 3".
pub fn named(id: &str) -> String {
    // A connector of Linux has the name the kernel gives it.
    if ["hdmi-a-", "hdmi-b-", "dp-", "dvi-i-", "dvi-d-", "dvi-a-", "vga-"].iter().any(|start| id.starts_with(start)) {
        return id.to_ascii_uppercase();
    }
    for (start, name) in [("usb-c", "USB-C"), ("hdmi", "HDMI"), ("displayport", "DisplayPort"), ("display", "Display")] {
        if let Some(rest) = id.strip_prefix(start).filter(|rest| rest.is_empty() || rest.starts_with('-')) {
            return format!("{name}{}", rest.replace('-', " "));
        }
    }
    id.to_string()
}

/// `MANDO_OUTPUT`, or `output.json` in the folder of the program.
pub fn file() -> Option<PathBuf> {
    let said = std::env::var_os("MANDO_OUTPUT").filter(|value| !value.is_empty()).map(PathBuf::from);
    said.or_else(|| Some(crate::computers::folder()?.join("output.json")))
}

fn is_id(word: &str) -> bool {
    !word.is_empty() && word.split('-').all(|part| !part.is_empty() && part.chars().all(|one| one.is_ascii_lowercase() || one.is_ascii_digit()))
}

/// The choice of the file. No file is Automatic. A file that makes no sense
/// is an error and not Automatic: the commands would go to another monitor
/// than the one that was chosen.
pub fn chosen() -> io::Result<Option<String>> {
    let Some(path) = file() else {
        return Ok(None);
    };
    let wrong = |what: String| io::Error::other(format!("the file of the chosen video output, {}, {what}: choose again with `mando output <id|auto>`", path.display()));
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(wrong(format!("cannot be read ({error})"))),
    };
    match serde_json::from_str::<Value>(&text).ok().as_ref().and_then(|kept| kept.get("output")) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(id)) if is_id(id) => Ok(Some(id.clone())),
        _ => Err(wrong("makes no sense".into())),
    }
}

fn save(chosen: Option<&str>) -> io::Result<()> {
    let path = file().ok_or_else(|| io::Error::other("no folder to keep the chosen video output in"))?;
    crate::computers::write_atomic(&path, format!("{:#}\n", json!({ "output": chosen })).as_bytes())
}

/// The outputs of the system, and the chosen one also where the system does
/// not report it.
fn with_chosen(mut outputs: Vec<Output>, chosen: Option<&str>) -> Vec<Output> {
    if let Some(id) = chosen.filter(|id| !outputs.iter().any(|one| one.id == *id)) {
        outputs.push(Output { id: id.to_string(), name: named(id), connected: Some(false), model: None });
    }
    outputs
}

fn supported(output: &Output) -> bool {
    output.model.as_deref().is_some_and(|model| of_model(model).is_some())
}

/// What `mando outputs` and `/api/outputs` answer.
pub fn report(outputs: Vec<Output>, chosen: Option<&str>) -> Value {
    let outputs = with_chosen(outputs, chosen);
    let active = outputs.iter().find(|one| supported(one) && chosen.is_none_or(|id| one.id == id)).map(|one| &one.id);
    let listed: Vec<Value> = outputs
        .iter()
        .map(|one| json!({ "id": one.id, "name": one.name, "connected": one.connected, "model": one.model, "supported": supported(one) }))
        .collect();
    json!({ "chosen": chosen, "active": active, "outputs": listed })
}

/// Keeps a choice (none for Automatic), where it is one of the outputs, and
/// answers the list with it. `automatic` is the caller's word for Automatic,
/// for the error that says what can be chosen.
pub fn choose(outputs: Vec<Output>, wanted: Option<&str>, automatic: &str) -> io::Result<Value> {
    if let Some(id) = wanted {
        // A file that makes no sense holds no choice, and must not keep the owner from a new one.
        let all = with_chosen(outputs.clone(), chosen().ok().flatten().as_deref());
        if !all.iter().any(|one| one.id == id) {
            let ids: Vec<_> = all.iter().map(|one| one.id.as_str()).chain([automatic]).collect();
            return Err(bad(format!("'{id}' is not a video output of this computer: {}", ids.join(", "))));
        }
    }
    save(wanted)?;
    Ok(report(outputs, wanted))
}

/// The error for a chosen output that cannot be used, with its name.
pub fn unusable(id: &str, why: &str) -> io::Error {
    io::Error::other(format!("the chosen video output {} ({id}) {why}; `mando output auto` returns to Automatic", named(id)))
}

/// Each display as an output. It is asked its model and nothing else: it can
/// be a monitor that this program does not know.
#[cfg(any(target_os = "macos", windows, test))]
pub fn listed(displays: Vec<Display>) -> Vec<Output> {
    displays.into_iter().map(|(id, mut link)| Output { name: named(&id), id, connected: Some(true), model: link.model() }).collect()
}

/// The monitor for the commands: the display on the chosen output and no
/// other, or without a choice the first one with a profile.
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
pub fn opened(mut displays: Vec<Display>, expected: Option<&'static Profile>, chosen: Option<&str>) -> io::Result<Opened> {
    if let Some(id) = chosen {
        displays.retain(|(one, _)| one == id);
        let Some((_, mut link)) = displays.pop() else {
            return Err(unusable(id, "has no display"));
        };
        return match recognize(link.as_mut(), expected) {
            Found::Known(profile) => Ok((link, profile, Some(id.to_string()))),
            Found::Unknown(model) => Err(unusable(id, &format!("cannot be used: {}", nothing(&[model], "")))),
            Found::Silent => Err(unusable(id, "does not answer on its control channel")),
        };
    }
    // Among several displays each is asked its model. The quicker probe is a
    // command of one maker, and a display that is not the monitor could answer it.
    let expected = expected.filter(|_| displays.len() == 1);
    let mut unknown = Vec::new();
    for (id, mut link) in displays {
        match recognize(link.as_mut(), expected) {
            Found::Known(profile) => return Ok((link, profile, Some(id))),
            Found::Unknown(model) => unknown.push(model),
            Found::Silent => {}
        }
    }
    Err(nothing(&unknown, "no external display answered on its control channel: is the monitor showing this computer?"))
}

/// The physical monitors of Windows, each with the `id` of its output, in the
/// order of the system. `displays` has the device name of each Windows display
/// (`\\.\DISPLAY1`) and the monitors behind it: the first one is `display-1`,
/// the next `display-1-2`. A name without a number counts as 0.
#[cfg(any(windows, test))]
pub fn by_device<T>(displays: Vec<(String, Vec<T>)>) -> Vec<(String, T)> {
    let mut all: Vec<(String, T)> = Vec::new();
    for (device, monitors) in displays {
        let number: String = device.split_once("DISPLAY").map_or("", |(_, rest)| rest).chars().take_while(char::is_ascii_digit).collect();
        let number = if number.is_empty() { "0" } else { &number };
        for monitor in monitors {
            // Two monitors never share an `id`: a command for one could reach the other.
            let mut id = format!("display-{number}");
            let mut next = 2;
            while all.iter().any(|(other, _)| *other == id) {
                id = format!("display-{number}-{next}");
                next += 1;
            }
            all.push((id, monitor));
        }
    }
    all
}

/// The monitor for the commands on Windows; `link` makes one channel of the
/// monitors it is given. A chosen output is its one monitor, asked its model
/// each time: Windows can give its number to another one. Automatic is the
/// channel to all of them, and where none names a model the first profile is
/// taken, as before there were profiles.
#[cfg(any(windows, test))]
pub fn opened_or_all<T>(monitors: Vec<(String, T)>, link: impl Fn(Vec<T>) -> Box<dyn Link>, expected: Option<&'static Profile>, chosen: Option<&str>) -> io::Result<Opened> {
    if chosen.is_some() {
        return opened(monitors.into_iter().map(|(id, one)| (id, link(vec![one]))).collect(), None, chosen);
    }
    let mut all = link(monitors.into_iter().map(|(_, one)| one).collect());
    if let Some(profile) = expected {
        return Ok((all, profile, None));
    }
    match recognize(all.as_mut(), None) {
        Found::Known(profile) => Ok((all, profile, None)),
        Found::Unknown(model) => Err(nothing(&[model], "")),
        Found::Silent => Ok((all, ALL[0], None)),
    }
}

/// The displays of the tests, in place of the ones of the system: what each
/// says of itself, and what it was asked.
#[cfg(test)]
pub mod fake {
    use super::*;
    use crate::settings::Setting;
    use std::sync::{Mutex, MutexGuard};

    pub const PHILIPS: &str = "49M2C8900";

    static DISPLAYS: Mutex<Vec<(&'static str, Option<&'static str>)>> = Mutex::new(Vec::new());
    static ASKED: Mutex<Vec<(String, &'static str)>> = Mutex::new(Vec::new());
    static ONE: Mutex<()> = Mutex::new(());

    struct Fake(String, Option<&'static str>);

    impl Fake {
        fn asked(&self, what: &'static str) {
            ASKED.lock().unwrap().push((self.0.clone(), what));
        }
    }

    impl Link for Fake {
        // Any display that is on answers a read, as the worst of them would.
        fn get(&mut self, _: &Setting) -> io::Result<(u16, u16)> {
            self.asked("get");
            self.1.map(|_| (100, 1)).ok_or_else(|| io::Error::other("no answer"))
        }
        fn set(&mut self, _: &Setting, _: u16) -> io::Result<()> {
            self.asked("set");
            self.1.map(|_| ()).ok_or_else(|| io::Error::other("no answer"))
        }
        fn model(&mut self) -> Option<String> {
            self.asked("model");
            self.1.map(String::from)
        }
    }

    fn displays() -> Vec<Display> {
        DISPLAYS.lock().unwrap().iter().map(|(id, model)| (id.to_string(), Box::new(Fake(id.to_string(), *model)) as Box<dyn Link>)).collect()
    }
    pub fn outputs() -> io::Result<Vec<Output>> {
        Ok(listed(displays()))
    }
    pub fn open(expected: Option<&'static Profile>, chosen: Option<&str>) -> io::Result<Opened> {
        opened(displays(), expected, chosen)
    }

    /// A desk with displays and a folder of its own, for one test at a time.
    pub struct Desk {
        pub folder: PathBuf,
        _one: MutexGuard<'static, ()>,
    }

    impl Desk {
        /// Each display by its output and its model; no model is one that does not answer.
        pub fn with(displays: &[(&'static str, Option<&'static str>)]) -> Desk {
            let one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let folder = std::env::temp_dir().join(format!("mando-test-desk-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            for name in ["HOME", "XDG_CONFIG_HOME", "APPDATA"] {
                std::env::set_var(name, &folder);
            }
            std::env::set_var("MANDO_OUTPUT", folder.join("output.json"));
            let desk = Desk { folder, _one: one };
            desk.now(displays);
            desk
        }
        pub fn now(&self, displays: &[(&'static str, Option<&'static str>)]) {
            *DISPLAYS.lock().unwrap() = displays.to_vec();
            ASKED.lock().unwrap().clear();
        }
        /// What the displays were asked since the last time.
        pub fn asked(&self) -> Vec<(String, &'static str)> {
            std::mem::take(&mut ASKED.lock().unwrap())
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            DISPLAYS.lock().unwrap().clear();
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Setting;

    #[test]
    fn an_output_is_named_by_its_connector() {
        for (id, name) in [("usb-c-3", "USB-C 3"), ("hdmi-1", "HDMI 1"), ("usb-c-3-2", "USB-C 3 2"), ("display-1", "Display 1"), ("displayport-2", "DisplayPort 2"), ("hdmi-a-1", "HDMI-A-1"), ("dp-2", "DP-2"), ("i2c-5", "i2c-5"), ("hdmix", "hdmix")] {
            assert_eq!(named(id), name);
        }
    }

    use fake::PHILIPS;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<&'static str>>>;

    /// A physical monitor of Windows: its name for the log, and its model.
    type Physical = (&'static str, Option<&'static str>);

    /// A link to several of them, which asks each in turn, as the one of
    /// Windows does. Each answers a read, also one that names no model.
    struct Several(Vec<Physical>, Log);

    impl Link for Several {
        fn get(&mut self, _: &Setting) -> io::Result<(u16, u16)> {
            let (name, _) = self.0.first().ok_or_else(|| io::Error::other("no monitor"))?;
            self.1.borrow_mut().push(name);
            Ok((100, 1))
        }
        fn set(&mut self, setting: &Setting, _: u16) -> io::Result<()> {
            self.get(setting).map(|_| ())
        }
        fn model(&mut self) -> Option<String> {
            self.0.iter().find_map(|(name, model)| {
                self.1.borrow_mut().push(name);
                model.map(String::from)
            })
        }
    }

    /// Two Windows displays, the first with two monitors behind it.
    fn desk() -> Vec<(String, Physical)> {
        by_device(vec![
            (r"\\.\DISPLAY1".into(), vec![("first", None), ("second", Some(PHILIPS))]),
            (r"\\.\DISPLAY12".into(), vec![("third", Some("27UL850"))]),
        ])
    }

    fn open_on(monitors: Vec<(String, Physical)>, expected: Option<&'static Profile>, chosen: Option<&str>) -> (io::Result<Opened>, Log) {
        let log = Log::default();
        let kept = log.clone();
        (opened_or_all(monitors, move |several| Box::new(Several(several, kept.clone())) as Box<dyn Link>, expected, chosen), log)
    }

    #[test]
    fn each_physical_monitor_is_an_output_named_by_its_windows_display() {
        let ids: Vec<_> = desk().into_iter().map(|(id, (name, _))| (id, name)).collect();
        assert_eq!(ids, [("display-1".into(), "first"), ("display-1-2".into(), "second"), ("display-12".into(), "third")]);
    }

    #[test]
    fn a_monitor_of_a_display_without_a_number_still_has_an_id_of_its_own() {
        let monitors = by_device(vec![(String::new(), vec![1, 2]), ("WinDisc".into(), vec![3])]);
        assert_eq!(monitors, [("display-0".into(), 1), ("display-0-2".into(), 2), ("display-0-3".into(), 3)]);
    }

    #[test]
    fn a_chosen_monitor_gets_the_reads_and_writes_and_no_other_does() {
        let (opened, log) = open_on(desk(), None, Some("display-1-2"));
        let (mut link, profile, output) = opened.unwrap();
        let standard = profile.find("brightness").unwrap();
        link.get(standard).unwrap();
        link.set(standard, 1).unwrap();
        assert_eq!((output.as_deref(), of_model(PHILIPS).map(|one| one.id)), (Some("display-1-2"), Some(profile.id)));
        assert_eq!(*log.borrow(), ["second", "second", "second"]);
    }

    #[test]
    fn a_chosen_output_that_is_absent_or_names_no_model_fails_by_name() {
        // Also with the profile of the last time: Windows can give a number to another monitor.
        for (chosen, name, asked) in [("display-3", "Display 3", vec![]), ("display-1", "Display 1", vec!["first"])] {
            let (opened, log) = open_on(desk(), of_model(PHILIPS), Some(chosen));
            let error = opened.err().expect(chosen).to_string();
            assert!(error.contains(&format!("{name} ({chosen})")), "{error}");
            assert_eq!(*log.borrow(), asked);
        }
    }

    #[test]
    fn automatic_asks_all_monitors_and_takes_one_that_names_no_model() {
        let (opened, log) = open_on(desk(), None, None);
        let (_, _, output) = opened.unwrap();
        assert_eq!((output, log.borrow().clone()), (None, vec!["first", "second"]));
        let (opened, _) = open_on(by_device(vec![(r"\\.\DISPLAY1".into(), vec![("mute", None)])]), None, None);
        assert_eq!(opened.unwrap().1.id, crate::monitors::ALL[0].id);
        let (opened, _) = open_on(by_device(vec![(r"\\.\DISPLAY1".into(), vec![("other", Some("27UL850"))])]), None, None);
        assert!(opened.err().unwrap().to_string().contains("27UL850"));
    }
}
