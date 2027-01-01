//! The video connectors of Linux, as `/sys/class/drm` tells them, and which
//! I2C bus leads to each. Nothing here opens a device: the caller gives the
//! way to one, so a made-up folder and made-up buses can test it.

use std::io;
use std::path::Path;

use crate::outputs::{opened, unusable, Opened, Output};
use crate::profile::{Link, Profile};

pub const DENIED: &str = "no access to /dev/i2c-*: add the user to the group i2c";
pub const NO_DEVICE: &str = "no /dev/i2c-* device: load the module i2c-dev";

/// The way to the bus named `i2c-5`. None where the bus takes no address.
pub type Ask<'a> = dyn FnMut(&str) -> io::Result<Option<Box<dyn Link>>> + 'a;

/// A connector of a video output that leads out of the computer.
struct Connector {
    /// As the kernel names it, without its card: `HDMI-A-1`.
    name: String,
    /// None where the system does not know.
    connected: Option<bool>,
    /// The I2C bus of its control channel, where sysfs says it.
    bus: Option<String>,
}

impl Connector {
    fn id(&self) -> String {
        self.name.to_ascii_lowercase()
    }
}

/// The kinds of connector that lead to no monitor of the owner's: a panel of
/// the computer itself, or nothing at all.
const NOT_EXTERNAL: [&str; 7] = ["eDP", "LVDS", "DSI", "DPI", "SPI", "Virtual", "Writeback"];

fn is_bus(name: &str) -> bool {
    name.strip_prefix("i2c-").is_some_and(|number| number.parse::<u32>().is_ok())
}

/// The buses of a connector: the one its `ddc` link names, else the ones
/// inside its folder, as the AUX channel of a DisplayPort is.
fn buses_of(folder: &Path) -> Vec<String> {
    let link = std::fs::read_link(folder.join("ddc")).ok();
    if let Some(bus) = link.and_then(|to| Some(to.file_name()?.to_str()?.to_string())).filter(|bus| is_bus(bus)) {
        return vec![bus];
    }
    let mut inside: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| is_bus(name))
        .collect();
    inside.sort();
    inside
}

/// The external connectors, by name, and the buses of the other ones.
fn connectors(sys: &Path) -> (Vec<Connector>, Vec<String>) {
    let mut external = Vec::new();
    let mut internal = Vec::new();
    for entry in std::fs::read_dir(sys).into_iter().flatten().filter_map(Result::ok) {
        let folder = entry.file_name().to_string_lossy().into_owned();
        // `card0-HDMI-A-1`; `card0` alone is the card and not a connector.
        let Some((_, name)) = folder.split_once('-').filter(|_| folder.starts_with("card")) else {
            continue;
        };
        let mut buses = buses_of(&entry.path());
        if NOT_EXTERNAL.iter().any(|kind| name.starts_with(kind)) {
            internal.append(&mut buses);
            continue;
        }
        let connected = match std::fs::read_to_string(entry.path().join("status")).unwrap_or_default().trim() {
            "connected" => Some(true),
            "disconnected" => Some(false),
            _ => None,
        };
        external.push(Connector { name: name.to_string(), connected, bus: buses.into_iter().next() });
    }
    external.sort_by(|one, other| one.name.cmp(&other.name));
    (external, internal)
}

/// Each external connector, and each bus with no connector on which a
/// monitor answers. They are in the order in which
/// Automatic tries their buses, so that the first supported one of the list
/// is the one it uses. `buses` are the ones in `/dev`.
pub fn outputs(sys: &Path, buses: &[String], ask: &mut Ask) -> Vec<Output> {
    let (connectors, internal) = connectors(sys);
    // A bus that cannot be opened has no model; the command for it says why.
    let mut model = |bus: &str| ask(bus).ok().flatten().and_then(|mut link| link.model());
    let mut listed: Vec<(Option<String>, Output)> = Vec::new();
    for one in &connectors {
        // With no cable there is nothing to ask.
        let bus = one.bus.as_ref().filter(|bus| buses.contains(bus));
        let model = bus.filter(|_| one.connected != Some(false)).and_then(|bus| model(bus));
        listed.push((one.bus.clone(), Output { id: one.id(), name: one.name.clone(), connected: one.connected, model }));
    }
    for bus in buses {
        if internal.contains(bus) || connectors.iter().any(|one| one.bus.as_ref() == Some(bus)) {
            continue;
        }
        if let Some(model) = model(bus) {
            listed.push((Some(bus.clone()), Output { id: bus.clone(), name: bus.clone(), connected: Some(true), model: Some(model) }));
        }
    }
    listed.sort_by(|(one, _), (other, _)| (one.is_none(), one).cmp(&(other.is_none(), other)));
    listed.into_iter().map(|(_, output)| output).collect()
}

/// The monitor on the chosen output. Its bus is the only one that is opened.
pub fn chosen(sys: &Path, buses: &[String], id: &str, expected: Option<&'static Profile>, ask: &mut Ask) -> io::Result<Opened> {
    let (connectors, internal) = connectors(sys);
    let bus = match connectors.iter().find(|one| one.id() == id) {
        Some(one) if one.connected == Some(false) => return Err(unusable(id, "has no display")),
        Some(one) => one.bus.clone().ok_or_else(|| unusable(id, "has no known control channel"))?,
        // A bus is an output of its own only where no connector leads to it.
        None if is_bus(id) && !internal.iter().any(|bus| bus == id) && !connectors.iter().any(|one| one.bus.as_deref() == Some(id)) => id.to_string(),
        None => return Err(unusable(id, "is not a connector of this computer")),
    };
    if buses.is_empty() {
        return Err(io::Error::other(NO_DEVICE));
    }
    if !buses.contains(&bus) {
        return Err(unusable(id, &format!("has no device /dev/{bus}")));
    }
    match ask(&bus) {
        Ok(Some(link)) => opened(vec![(id.to_string(), link)], expected, Some(id)),
        Ok(None) => Err(unusable(id, "does not answer on its control channel")),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Err(io::Error::other(DENIED)),
        Err(error) => Err(unusable(id, &format!("cannot be opened ({error})"))),
    }
}

/// The `id` of the output on a bus: its connector, or else the bus.
pub fn id_of(sys: &Path, bus: &str) -> String {
    let (mut connectors, _) = connectors(sys);
    // Of two connectors on one bus, the one with the cable.
    connectors.sort_by_key(|one| one.connected == Some(false));
    connectors.iter().find(|one| one.bus.as_deref() == Some(bus)).map_or_else(|| bus.to_string(), Connector::id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outputs::report;
    use crate::settings::Setting;
    use std::path::PathBuf;

    const PHILIPS: &str = "49M2C8900";

    struct Fake(Option<&'static str>);

    impl Link for Fake {
        fn get(&mut self, _: &Setting) -> io::Result<(u16, u16)> {
            self.0.map(|_| (100, 1)).ok_or_else(|| io::Error::other("no answer"))
        }
        fn set(&mut self, _: &Setting, _: u16) -> io::Result<()> {
            panic!("nothing is written here")
        }
        fn model(&mut self) -> Option<String> {
            self.0.map(String::from)
        }
    }

    /// A made-up `/sys/class/drm`.
    struct Sys(PathBuf);

    impl Sys {
        fn new(name: &str) -> Sys {
            let folder = std::env::temp_dir().join(format!("mando-test-drm-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(folder.join("card0")).unwrap();
            std::fs::create_dir_all(folder.join("renderD128")).unwrap();
            std::fs::write(folder.join("version"), "drm 1.1.0\n").unwrap();
            Sys(folder)
        }
        fn connector(&self, folder: &str, status: &str) -> PathBuf {
            let path = self.0.join(folder);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("status"), format!("{status}\n")).unwrap();
            path
        }
        /// A connector that leads to its bus by a `ddc` link.
        fn linked(&self, folder: &str, status: &str, bus: &str) {
            let path = self.connector(folder, status);
            std::os::unix::fs::symlink(format!("../../../{bus}"), path.join("ddc")).unwrap();
        }
        /// A connector with the folder of its bus inside, as a DisplayPort has.
        fn holding(&self, folder: &str, status: &str, bus: &str) {
            std::fs::create_dir_all(self.connector(folder, status).join(bus)).unwrap();
        }
    }

    impl Drop for Sys {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn buses(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    /// Buses with these monitors; no model is a bus that answers nothing.
    fn wired<'a>(monitors: &'a [(&'a str, &'static str)], asked: &'a mut Vec<String>) -> impl FnMut(&str) -> io::Result<Option<Box<dyn Link>>> + 'a {
        move |bus| {
            asked.push(bus.to_string());
            Ok(Some(Box::new(Fake(monitors.iter().find(|(one, _)| *one == bus).map(|(_, model)| *model)))))
        }
    }

    fn denied(_: &str) -> io::Result<Option<Box<dyn Link>>> {
        Err(io::ErrorKind::PermissionDenied.into())
    }

    fn output(id: &str, name: &str, connected: Option<bool>, model: Option<&str>) -> Output {
        Output { id: id.into(), name: name.into(), connected, model: model.map(String::from) }
    }

    #[test]
    fn each_external_connector_is_listed_with_its_monitor_and_one_without_a_cable_is_asked_nothing() {
        let sys = Sys::new("list");
        sys.linked("card0-HDMI-A-1", "connected", "i2c-3");
        sys.linked("card0-HDMI-A-2", "disconnected", "i2c-4");
        sys.holding("card1-DP-2", "connected", "i2c-7");
        sys.connector("card1-DP-3", "unknown");
        let mut asked = Vec::new();
        let listed = outputs(&sys.0, &buses(&["i2c-3", "i2c-4", "i2c-7"]), &mut wired(&[("i2c-3", PHILIPS), ("i2c-4", PHILIPS)], &mut asked));
        assert_eq!(
            listed,
            [
                output("hdmi-a-1", "HDMI-A-1", Some(true), Some(PHILIPS)),
                output("hdmi-a-2", "HDMI-A-2", Some(false), None),
                output("dp-2", "DP-2", Some(true), None),
                output("dp-3", "DP-3", None, None),
            ]
        );
        asked.sort();
        assert_eq!(asked, ["i2c-3", "i2c-7"]);
    }

    #[test]
    fn internal_panels_and_virtual_connectors_are_not_listed_nor_are_their_buses_asked() {
        let sys = Sys::new("internal");
        for (number, name) in ["eDP-1", "LVDS-1", "DSI-1", "DPI-1", "Virtual-1", "Writeback-1", "SPI-1"].iter().enumerate() {
            sys.linked(&format!("card0-{name}"), "connected", &format!("i2c-{number}"));
        }
        let mut asked = Vec::new();
        let listed = outputs(&sys.0, &buses(&["i2c-0", "i2c-1", "i2c-2"]), &mut wired(&[("i2c-0", PHILIPS)], &mut asked));
        assert_eq!((listed, asked), (vec![], vec![]));
    }

    #[test]
    fn a_bus_with_no_connector_is_listed_only_when_a_monitor_answers_on_it() {
        let sys = Sys::new("loose");
        // As the Radxa may be: the connector does not say its bus (inferred).
        sys.connector("card0-HDMI-A-1", "connected");
        let listed = outputs(&sys.0, &buses(&["i2c-2", "i2c-5"]), &mut wired(&[("i2c-5", PHILIPS)], &mut Vec::new()));
        assert_eq!(listed, [output("i2c-5", "i2c-5", Some(true), Some(PHILIPS)), output("hdmi-a-1", "HDMI-A-1", Some(true), None)]);
    }

    #[test]
    fn the_active_output_of_the_list_is_the_first_bus_that_automatic_tries() {
        let sys = Sys::new("order");
        sys.linked("card0-DP-1", "connected", "i2c-2");
        sys.linked("card0-HDMI-A-1", "connected", "i2c-10");
        // Automatic tries the buses in the order of their names: i2c-10 first.
        let listed = outputs(&sys.0, &buses(&["i2c-10", "i2c-2"]), &mut wired(&[("i2c-2", PHILIPS), ("i2c-10", PHILIPS)], &mut Vec::new()));
        assert_eq!(report(listed, None)["active"], "hdmi-a-1");
    }

    #[test]
    fn the_connectors_stay_in_the_list_without_permission_and_without_devices() {
        let sys = Sys::new("denied");
        sys.linked("card0-HDMI-A-1", "connected", "i2c-3");
        let one = [output("hdmi-a-1", "HDMI-A-1", Some(true), None)];
        assert_eq!(outputs(&sys.0, &buses(&["i2c-3"]), &mut denied), one);
        assert_eq!(outputs(&sys.0, &[], &mut denied), one);
    }

    #[test]
    fn a_chosen_connector_opens_its_own_bus_only() {
        let sys = Sys::new("chosen");
        sys.linked("card0-HDMI-A-1", "connected", "i2c-3");
        sys.holding("card0-DP-2", "connected", "i2c-7");
        let all = buses(&["i2c-3", "i2c-7", "i2c-9"]);
        for (id, bus) in [("hdmi-a-1", "i2c-3"), ("dp-2", "i2c-7"), ("i2c-9", "i2c-9")] {
            let mut asked = Vec::new();
            let (_, profile, output) = chosen(&sys.0, &all, id, None, &mut wired(&[(bus, PHILIPS)], &mut asked)).unwrap();
            assert_eq!((profile.models.contains(&PHILIPS), output.as_deref(), asked), (true, Some(id), vec![bus.to_string()]));
        }
    }

    #[test]
    fn a_chosen_output_that_cannot_be_used_says_why_and_no_other_bus_is_opened() {
        let sys = Sys::new("unusable");
        sys.linked("card0-HDMI-A-1", "disconnected", "i2c-3");
        sys.connector("card0-HDMI-A-2", "connected");
        sys.linked("card0-DP-1", "connected", "i2c-4");
        sys.linked("card0-eDP-1", "connected", "i2c-1");
        let all = buses(&["i2c-1", "i2c-3", "i2c-4", "i2c-5"]);
        for (id, why) in [
            ("hdmi-a-1", "HDMI-A-1 (hdmi-a-1) has no display"),
            ("hdmi-a-2", "HDMI-A-2 (hdmi-a-2) has no known control channel"),
            ("dp-9", "DP-9 (dp-9) is not a connector of this computer"),
            ("i2c-1", "i2c-1 (i2c-1) is not a connector of this computer"),
            ("i2c-4", "i2c-4 (i2c-4) is not a connector of this computer"),
            ("i2c-8", "i2c-8 (i2c-8) has no device /dev/i2c-8"),
        ] {
            let mut asked = Vec::new();
            let error = chosen(&sys.0, &all, id, None, &mut wired(&[("i2c-5", PHILIPS)], &mut asked)).err().unwrap();
            assert!(error.to_string().contains(why), "{error}");
            assert_eq!(asked, Vec::<String>::new(), "{id}");
        }
        let mut asked = Vec::new();
        let error = chosen(&sys.0, &all, "dp-1", None, &mut wired(&[("i2c-5", PHILIPS)], &mut asked)).err().unwrap();
        assert!(error.to_string().contains("DP-1 (dp-1) does not answer"), "{error}");
        assert_eq!(asked, ["i2c-4"]);
    }

    #[test]
    fn a_chosen_connector_without_permission_or_devices_gives_the_error_of_automatic() {
        let sys = Sys::new("chosen-denied");
        sys.linked("card0-HDMI-A-1", "connected", "i2c-3");
        let error = |all: &[&str]| chosen(&sys.0, &buses(all), "hdmi-a-1", None, &mut denied).err().unwrap().to_string();
        assert_eq!(error(&["i2c-3"]), "no access to /dev/i2c-*: add the user to the group i2c");
        assert_eq!(error(&[]), "no /dev/i2c-* device: load the module i2c-dev");
    }

    #[test]
    fn the_monitor_of_automatic_is_named_by_its_connector_and_else_by_its_bus() {
        let sys = Sys::new("id");
        sys.linked("card0-HDMI-A-1", "connected", "i2c-3");
        sys.linked("card0-eDP-1", "connected", "i2c-1");
        assert_eq!(["i2c-3", "i2c-1", "i2c-5"].map(|bus| id_of(&sys.0, bus)), ["hdmi-a-1", "i2c-1", "i2c-5"]);
    }
}
