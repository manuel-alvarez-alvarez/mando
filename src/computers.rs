//! The computers on the monitor, as the owner names them: which input is the
//! picture of each, and which USB port of the monitor carries its keyboard.
//! Kept in a file; nothing of it goes to the monitor until a picture moves.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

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

/// Creates `folder` and any missing parents; on Unix, folders created by
/// this program are for its owner alone (mode 0700).
pub fn ensure_folder(folder: &Path) -> io::Result<()> {
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(folder)
}

static SAVING: Mutex<()> = Mutex::new(());

/// Removes leftover `.{name}.tmp-*` siblings older than `cutoff` from a
/// previous run that was killed before `rename`.
fn sweep_temps(folder: &Path, name: &str, cutoff: std::time::Duration) {
    let prefix = format!(".{name}.tmp-");
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        if !file_name.starts_with(&prefix) {
            continue;
        }
        let old = entry.metadata().ok().and_then(|meta| meta.modified().ok()).and_then(|time| time.elapsed().ok()).is_some_and(|age| age >= cutoff);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Writes `content` to `path` via a sibling temporary file and rename,
/// serialized inside this process so concurrent saves cannot interleave and
/// a half-written file never replaces the kept one. An existing symbolic link
/// is followed so its target is updated rather than replacing the link.
pub fn write_atomic(path: &Path, content: &[u8]) -> io::Result<()> {
    let _one = SAVING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let target = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::canonicalize(path).unwrap_or_else(|_| {
            std::fs::read_link(path)
                .map(|dest| path.parent().map_or(dest.clone(), |dir| dir.join(dest)))
                .unwrap_or_else(|_| path.to_path_buf())
        }),
        _ => path.to_path_buf(),
    };
    let folder = target.parent().filter(|parent| !parent.as_os_str().is_empty());
    let name = target.file_name().and_then(|name| name.to_str()).unwrap_or("config");
    if let Some(folder) = folder {
        ensure_folder(folder)?;
        sweep_temps(folder, name, std::time::Duration::from_secs(3600));
    }
    let temp = target.with_file_name(format!(".{name}.tmp-{}", std::process::id()));
    let _ = std::fs::remove_file(&temp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let write = || -> io::Result<()> {
        let mut file = options.open(&temp)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, &target)
    };
    let result = write();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

pub fn save(path: Option<&PathBuf>, computers: &[Computer]) -> io::Result<()> {
    let path = path.ok_or_else(|| io::Error::other("no folder to keep the computers in"))?;
    write_atomic(path, format!("{:#}\n", listed(computers)).as_bytes())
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

    #[cfg(unix)]
    #[test]
    fn saved_config_creates_a_private_folder_and_file_without_leaving_temps() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("mando-test-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("computers.json");
        save(Some(&path), &defaults()).unwrap();
        let dir_mode = std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777;
        let file_mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);
        let entries: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(entries, [std::ffi::OsStr::new("computers.json")]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn saved_config_follows_an_existing_symlink() {
        let folder = std::env::temp_dir().join(format!("mando-test-symlink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let target = folder.join("real.json");
        let link = folder.join("computers.json");
        std::fs::write(&target, "[]").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        save(Some(&link), &defaults()).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(load(Some(&target)), defaults());
        // Old leftover temp files from a killed run are cleaned up; fresh ones are left alone.
        let fresh = folder.join(".real.json.tmp-99999");
        std::fs::write(&fresh, "partial").unwrap();
        sweep_temps(&folder, "real.json", std::time::Duration::from_secs(3600));
        assert!(fresh.exists());
        sweep_temps(&folder, "real.json", std::time::Duration::ZERO);
        assert!(!fresh.exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
