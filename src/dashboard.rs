//! The settings that the owner put on the Screen view of the page, in their
//! order. Kept in a file beside the computers, so that every device that
//! opens the page has the same ones. Nothing of it goes to the monitor.

use std::io;
use std::path::PathBuf;

use serde_json::Value;

use crate::profile::Profile;

/// More than a screen can hold in any useful way.
const MOST: usize = 24;

/// `MANDO_DASHBOARD`, or `dashboard.json` in the folder of the program.
pub fn file() -> Option<PathBuf> {
    let said = std::env::var_os("MANDO_DASHBOARD").filter(|value| !value.is_empty()).map(PathBuf::from);
    said.or_else(|| Some(crate::computers::folder()?.join("dashboard.json")))
}

/// A list that came from outside, as names of settings of this monitor,
/// each once.
pub fn checked(given: &Value, profile: &Profile) -> io::Result<Vec<String>> {
    let bad = |text: String| io::Error::new(io::ErrorKind::InvalidInput, text);
    let list = given.as_array().ok_or_else(|| bad("the settings come as a list of names".into()))?;
    if list.len() > MOST {
        return Err(bad(format!("no more than {MOST} settings fit there")));
    }
    let mut names: Vec<String> = Vec::new();
    for one in list {
        let name = one.as_str().ok_or_else(|| bad("a setting is named by a word".into()))?;
        if profile.find(name).is_none() {
            return Err(bad(format!("the {} has no setting named {name}", profile.name)));
        }
        if !names.iter().any(|known| known == name) {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

/// The names of the file that this monitor has. No file, or one that makes
/// no sense: none.
pub fn load(path: Option<&PathBuf>, profile: &Profile) -> Vec<String> {
    let text = path.and_then(|path| std::fs::read_to_string(path).ok());
    let list: Vec<String> = text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    list.into_iter().filter(|name| profile.find(name).is_some()).take(MOST).collect()
}

pub fn save(path: Option<&PathBuf>, names: &[String]) -> io::Result<()> {
    let path = path.ok_or_else(|| io::Error::other("no folder of the user to keep the settings of the Screen view in"))?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(names)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitors::ALL;
    use serde_json::json;

    #[test]
    fn only_settings_of_the_monitor_are_kept_each_once_and_in_order() {
        let profile = ALL[0];
        assert_eq!(checked(&json!(["volume", "brightness", "volume"]), profile).unwrap(), ["volume", "brightness"]);
        assert!(checked(&json!(["no-such-setting"]), profile).is_err());
        assert!(checked(&json!("volume"), profile).is_err() && checked(&json!([1]), profile).is_err());
        assert!(checked(&json!(vec!["volume"; MOST + 1]), profile).is_err());
        let path = std::env::temp_dir().join(format!("mando-test-dashboard-{}.json", std::process::id()));
        save(Some(&path), &["volume".to_string(), "brightness".to_string()]).unwrap();
        assert_eq!(load(Some(&path), profile), ["volume", "brightness"]);
        std::fs::write(&path, r#"["gone", "volume"]"#).unwrap();
        assert_eq!(load(Some(&path), profile), ["volume"]);
        std::fs::remove_file(&path).unwrap();
        assert!(load(Some(&path), profile).is_empty());
    }
}
