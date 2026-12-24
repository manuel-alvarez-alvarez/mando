//! The computers on the monitor, as the owner names them: which input is the
//! picture of each, and which USB port of the monitor carries its keyboard.
//! Kept in a file; nothing of it goes to the monitor until a picture moves.

use std::io;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::profile::Profile;

#[derive(Clone, Debug, PartialEq)]
pub struct Computer {
    pub name: String,
    pub input: String,
    /// The KVM value of its keyboard, or none: a picture alone.
    pub keyboard: Option<String>,
}

/// The computers of a first run: the usual cabling of the monitor, with
/// names that say nothing more.
pub fn defaults(profile: &Profile) -> Vec<Computer> {
    let computer = |(index, (input, keyboard)): (usize, &(&str, Option<&str>))| Computer {
        name: format!("Computer {}", index + 1),
        input: input.to_string(),
        keyboard: keyboard.map(str::to_string),
    };
    profile.cabling.iter().enumerate().map(computer).collect()
}

fn bad(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// A list as the page or a file gives it, checked: a name for each, an input
/// of the table that no other has, a port of the table or none.
pub fn checked(given: &Value, profile: &Profile) -> io::Result<Vec<Computer>> {
    let (inputs, ports) = (profile.inputs(), profile.ports());
    let list = given.as_array().ok_or_else(|| bad("the computers are a list".into()))?;
    let mut computers: Vec<Computer> = Vec::new();
    for one in list {
        let word = |field: &str| one.get(field).and_then(Value::as_str).map(str::trim).unwrap_or("");
        let (name, input) = (word("name"), word("input"));
        if name.is_empty() || name.chars().count() > 40 {
            return Err(bad("a computer needs a name, of 40 letters at most".into()));
        }
        if !inputs.contains(&input) {
            return Err(bad(format!("'{input}' is not an input: {}", inputs.join(", "))));
        }
        let keyboard = match word("keyboard") {
            "" | "none" => None,
            port if ports.contains(&port) => Some(port.to_string()),
            port => return Err(bad(format!("'{port}' is not one of: {}, none", ports.join(", ")))),
        };
        if computers.iter().any(|other| other.name.eq_ignore_ascii_case(name)) {
            return Err(bad(format!("two computers are named {name}")));
        }
        // The input says which computer is on screen: one input cannot say two.
        if let Some(other) = computers.iter().find(|other| other.input == input) {
            return Err(bad(format!("{} and {name} are both on {input}", other.name)));
        }
        computers.push(Computer { name: name.to_string(), input: input.to_string(), keyboard });
    }
    Ok(computers)
}

/// The computer of a name, whatever its capitals, or of an input.
pub fn find_one<'a>(computers: &'a [Computer], word: &str) -> Option<&'a Computer> {
    computers.iter().find(|one| one.name.eq_ignore_ascii_case(word)).or_else(|| computers.iter().find(|one| one.input == word))
}

/// The folder of this program in the user's configuration.
pub fn folder() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let folder = if cfg!(windows) {
        var("APPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(folder.join("mando"))
}

/// `MANDO_COMPUTERS`, or `computers.json` in the folder of the program.
pub fn file() -> Option<PathBuf> {
    let said = std::env::var_os("MANDO_COMPUTERS").filter(|value| !value.is_empty()).map(PathBuf::from);
    said.or_else(|| Some(folder()?.join("computers.json")))
}

/// The computers of the file. No file, or one that makes no sense: the defaults.
pub fn load(path: Option<&PathBuf>, profile: &Profile) -> Vec<Computer> {
    let read = || checked(&serde_json::from_str(&std::fs::read_to_string(path?).ok()?).ok()?, profile).ok();
    read().unwrap_or_else(|| defaults(profile))
}

fn listed(computers: &[Computer]) -> Value {
    computers.iter().map(|one| json!({ "name": one.name, "input": one.input, "keyboard": one.keyboard })).collect()
}

pub fn save(path: Option<&PathBuf>, computers: &[Computer]) -> io::Result<()> {
    let path = path.ok_or_else(|| io::Error::other("no folder to keep the computers in"))?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, format!("{:#}\n", listed(computers)))
}

/// What the page and `computers` show: the list, and the words it can take.
pub fn report(computers: &[Computer], profile: &Profile) -> Value {
    json!({ "computers": listed(computers), "inputs": profile.inputs(), "ports": profile.ports() })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILE: &Profile = &crate::monitors::philips_49m2c8900::PROFILE;
    fn checked(given: &Value) -> io::Result<Vec<Computer>> {
        super::checked(given, PROFILE)
    }
    fn load(path: Option<&PathBuf>) -> Vec<Computer> {
        super::load(path, PROFILE)
    }
    fn defaults() -> Vec<Computer> {
        super::defaults(PROFILE)
    }

    #[test]
    fn a_list_needs_names_inputs_of_their_own_and_ports_of_the_table() {
        let good = json!([{ "name": " Mac ", "input": "usb-c", "keyboard": "usb-c" }, { "name": "Radxa", "input": "hdmi-1" }, { "name": "PC", "input": "displayport", "keyboard": "none" }]);
        let computers = checked(&good).unwrap();
        assert_eq!(computers[0], Computer { name: "Mac".into(), input: "usb-c".into(), keyboard: Some("usb-c".into()) });
        assert_eq!((computers[1].keyboard.as_deref(), computers[2].keyboard.as_deref()), (None, None));
        assert_eq!(find_one(&computers, "radxa").map(|one| one.input.as_str()), Some("hdmi-1"));
        assert_eq!(find_one(&computers, "displayport").map(|one| one.name.as_str()), Some("PC"));
        assert!(checked(&json!([])).unwrap().is_empty());
        for wrong in [
            json!([{ "name": "", "input": "usb-c" }]),
            json!([{ "name": "A", "input": "vga" }]),
            json!([{ "name": "A", "input": "usb-c", "keyboard": "auto" }]),
            json!([{ "name": "A", "input": "usb-c" }, { "name": "a", "input": "hdmi-1" }]),
            json!([{ "name": "A", "input": "usb-c" }, { "name": "B", "input": "usb-c" }]),
            json!({ "name": "A" }),
        ] {
            assert!(checked(&wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_file_gives_back_what_was_saved_and_the_defaults_without_it() {
        let path = std::env::temp_dir().join(format!("mando-test-{}/computers.json", std::process::id()));
        assert_eq!(load(Some(&path)), defaults());
        assert_eq!(load(None), defaults());
        let computers = checked(&json!([{ "name": "Mac", "input": "usb-c", "keyboard": "usb-c" }, { "name": "Radxa", "input": "hdmi-1" }])).unwrap();
        save(Some(&path), &computers).unwrap();
        assert_eq!(load(Some(&path)), computers);
        // No computer at all is a choice too; nonsense is not.
        std::fs::write(&path, "[]").unwrap();
        assert!(load(Some(&path)).is_empty());
        std::fs::write(&path, "[{\"name\": \"A\", \"input\": \"vga\"}]").unwrap();
        assert_eq!(load(Some(&path)), defaults());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
