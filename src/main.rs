//! `mando`: the pictures, the keyboard and the settings of a monitor,
//! from a command or from a page that a local server gives. What a monitor
//! must provide is in `profile.rs`; the monitors it knows are in `monitors/`.

use std::io::{self, Read};
use std::sync::Mutex;

use serde_json::{json, Value};

use profile::{Layout, Link, Mode, Profile};
use settings::{Kind, Part, Setting};

#[cfg(not(windows))]
mod ddc;
mod monitors;
mod profile;
mod settings;
mod computers;
mod dashboard;
mod outputs;
#[cfg(not(windows))]
mod front;
#[cfg(not(windows))]
mod mdns;
#[cfg(not(windows))]
mod tls;
#[cfg(any(target_os = "linux", all(test, unix)))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod drm;
#[cfg(target_os = "linux")]
#[cfg_attr(test, allow(dead_code))]
mod linux;
#[cfg(target_os = "macos")]
#[cfg_attr(test, allow(dead_code))]
mod macos;
#[cfg(windows)]
#[cfg_attr(test, allow(dead_code))]
mod windows;

// The tests have displays of their own, and never reach a real one.
#[cfg(test)]
use outputs::fake as backend;
#[cfg(all(target_os = "linux", not(test)))]
use linux as backend;
#[cfg(all(target_os = "macos", not(test)))]
use macos as backend;
#[cfg(all(windows, not(test)))]
use windows as backend;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows, test)))]
mod backend {
    use super::{io, outputs, Profile};
    pub fn outputs() -> io::Result<Vec<outputs::Output>> {
        Ok(Vec::new())
    }
    pub fn open(_: Option<&'static Profile>, _: Option<&str>) -> io::Result<outputs::Opened> {
        Err(io::Error::other("this system has no backend"))
    }
}

/// The profile of the monitor that was found last, in this run of the
/// program, with the choice of an output it was found under.
static KNOWN: Mutex<Option<(Option<String>, &'static Profile)>> = Mutex::new(None);

/// The profile found last under this choice. Under another choice it is the
/// profile of another display, and says nothing.
fn known(chosen: Option<&str>) -> Option<&'static Profile> {
    let known = KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    known.as_ref().filter(|(under, _)| under.as_deref() == chosen).map(|(_, profile)| *profile)
}

/// The monitor on the chosen output, or the one that is found without a
/// choice, with its profile and its output. The first time the display is
/// asked its model; after that the profile's probe finds it again.
fn open() -> io::Result<outputs::Opened> {
    let chosen = outputs::chosen()?;
    let found = backend::open(known(chosen.as_deref()), chosen.as_deref())?;
    *KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((chosen, found.1));
    Ok(found)
}

/// The profile for what needs no word to the monitor (its table, the
/// computers): the one found last, or the one found now, or with no monitor
/// in reach the first that the program knows. Not to be called with the
/// channel held.
fn profile() -> &'static Profile {
    let kept = outputs::chosen().ok().and_then(|chosen| known(chosen.as_deref()));
    kept.unwrap_or_else(|| {
        let _one = channel();
        open().map_or(monitors::ALL[0], |(_, profile, _)| profile)
    })
}

/// What `mando monitor` says. With a chosen output it speaks of the monitor
/// there or fails: the first profile would pass for that monitor.
fn monitor() -> io::Result<Value> {
    if outputs::chosen()?.is_none() {
        return Ok(describe(profile()));
    }
    let _one = channel();
    Ok(describe(open()?.1))
}

/// The video outputs of this computer, also where no monitor answers.
fn outputs() -> io::Result<Value> {
    let _one = channel();
    let chosen = outputs::chosen()?;
    Ok(outputs::report(backend::outputs()?, chosen.as_deref()))
}

/// Keeps the output for the commands from now on; none is Automatic. With
/// the channel held, so that no command is under way on the other one.
fn choose(wanted: Option<&str>, automatic: &str) -> io::Result<Value> {
    let _one = channel();
    outputs::choose(backend::outputs()?, wanted, automatic)
}

/// The name of the setting of the KVM, for `mando kvm` and `/api/kvm`.
const KVM: &str = "kvm";

/// The ports of the web: an address needs no port with them.
const HTTP: u16 = 80;
const HTTPS: u16 = 443;

/// One command at a time: two on the same channel mix their replies.
static CHANNEL: Mutex<()> = Mutex::new(());

/// The monitor to this program alone until the answer is dropped: one command
/// at a time in this program, and one program at a time on this computer. Two
/// programs at once got each other's replies (run: a page and a command line).
fn channel() -> (std::sync::MutexGuard<'static, ()>, Option<std::fs::File>) {
    let one = CHANNEL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A lock on a file is let go when the file closes, also when the program dies.
    let file = lock_file().filter(|file| file.lock().is_ok());
    (one, file)
}

/// The file whose lock is the monitor's, in the folder of the program in
/// the user's configuration. Not in the folder of temporary files, which
/// on some systems every user writes to: there another user could hold the
/// lock for ever, or put a link in its place for this program to write
/// through. The file is opened as it is, and nothing is written to it.
///
/// The file is for its owner alone (mode 0600), also one that was there:
/// a lock of this kind needs no more than to open the file, for reading
/// too, so a file that others can read is one that others can hold.
fn lock_file() -> Option<std::fs::File> {
    let folder = computers::folder()?;
    computers::ensure_folder(&folder).ok()?;
    lock_in(&folder)
}

fn lock_in(folder: &std::path::Path) -> Option<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(folder.join("mando.lock")).ok()?;
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600)).ok()?;
    Some(file)
}

fn bad(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn setting(profile: &Profile, name: &str) -> io::Result<&'static Setting> {
    profile.find(name).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no setting '{name}': see `mando list`")))
}

/// The maximum and the current value of a setting: the whole value of its
/// code, one byte of it, or two codes joined.
fn read(monitor: &mut dyn Link, setting: &Setting) -> io::Result<(u16, u32)> {
    if matches!(setting.kind, Kind::Action(_) | Kind::Command(_)) {
        return Err(bad(format!("{} is an action: it has no value to read", setting.name)));
    }
    let (maximum, current) = monitor.get(setting)?;
    let current = match setting.part {
        Part::Whole => current,
        Part::Low => current & 0xFF,
        Part::High => current >> 8,
    };
    let upper = match setting.kind {
        Kind::Wide(code) => monitor.get(&Setting { code, ..*setting })?.1,
        _ => 0,
    };
    Ok((maximum, u32::from(upper) << 16 | u32::from(current)))
}

/// What `get` answers: the word of the value, and the bounds of a range.
fn report(monitor: &mut dyn Link, setting: &Setting) -> io::Result<Value> {
    let (maximum, current) = read(monitor, setting)?;
    let mut report = json!({ "name": setting.name, "value": setting.word(current) });
    if let Kind::Range { min, max } = &setting.kind {
        report["min"] = json!(min);
        report["max"] = json!(max.unwrap_or(maximum));
    }
    Ok(report)
}

fn get(name: &str) -> io::Result<Value> {
    let _one = channel();
    let (mut monitor, profile, _) = open()?;
    report(monitor.as_mut(), setting(profile, name)?)
}

/// As many settings as one request may ask for. The channel is held for all
/// of them, and a change that someone makes meanwhile waits that long.
const AT_ONCE: usize = 16;

/// Several settings with the monitor opened once. Finding the monitor costs
/// more than a read, on some systems many times more, so a page that shows
/// ten settings asks for them together.
fn gets(names: &str) -> io::Result<Value> {
    let names: Vec<&str> = names.split(',').filter(|name| !name.is_empty()).collect();
    if names.is_empty() || names.len() > AT_ONCE {
        return Err(bad(format!("between 1 and {AT_ONCE} names, with commas between them")));
    }
    let _one = channel();
    let (mut monitor, profile, _) = open()?;
    // A name that is no setting fails the request before anything is read.
    let settings = names.iter().map(|name| setting(profile, name)).collect::<io::Result<Vec<_>>>()?;
    Ok(json!({ "values": reports(monitor.as_mut(), &settings) }))
}

/// Each setting as `get` answers it. One that the monitor does not answer
/// has an error in place of a value, and the others are read all the same.
fn reports(monitor: &mut dyn Link, settings: &[&Setting]) -> Vec<Value> {
    let one = |setting: &&Setting| report(monitor, setting).unwrap_or_else(|error| json!({ "name": setting.name, "error": error.to_string() }));
    settings.iter().map(one).collect()
}

/// Writes a value. A setting with a warning needs `confirmed`. The answer is
/// the value read back, or nothing where the monitor cannot say it.
fn set(name: &str, word: &str, confirmed: bool) -> io::Result<Value> {
    let _one = channel();
    let (mut monitor, profile, _) = open()?;
    let setting = setting(profile, name)?;
    let value = setting.value(word, || monitor.get(setting).map(|(maximum, _)| maximum))?;
    if let (Some(warning), false) = (setting.warning, confirmed) {
        return Err(bad(format!("{} needs a confirmation: {warning}", setting.name)));
    }
    (profile.write)(monitor.as_mut(), setting, value)?;
    if setting.warning.is_some() || matches!(setting.kind, Kind::Action(_) | Kind::Command(_)) {
        return Ok(json!({ "name": setting.name, "sent": word }));
    }
    // A private setting cannot be read on Windows: what was sent is all there is to say.
    report(monitor.as_mut(), setting).or_else(|_| Ok(json!({ "name": setting.name, "sent": word })))
}

/// The table, without a word to the monitor.
fn table(profile: &Profile) -> Value {
    let settings: Vec<Value> = profile
        .settings
        .iter()
        .map(|setting| {
            let mut entry = json!({ "name": setting.name, "group": setting.group, "warning": setting.warning });
            match &setting.kind {
                Kind::Range { min, max } => {
                    entry["kind"] = json!("range");
                    entry["min"] = json!(min);
                    entry["max"] = json!(max);
                }
                Kind::Choice(values) => {
                    entry["kind"] = json!("choice");
                    entry["values"] = values.iter().map(|(_, name)| *name).collect();
                }
                Kind::Command(values) => {
                    entry["kind"] = json!("command");
                    entry["values"] = values.iter().map(|(_, name)| *name).collect();
                }
                Kind::Action(_) => entry["kind"] = json!("action"),
                Kind::Info | Kind::Wide(_) => entry["kind"] = json!("info"),
            }
            entry
        })
        .collect();
    json!(settings)
}

/// Every setting of a group, or of all, with its value: one line each.
fn list(group: Option<&str>) -> io::Result<()> {
    let _one = channel();
    let (mut monitor, profile, _) = open()?;
    let chosen: Vec<_> = profile.settings.iter().filter(|setting| group.is_none_or(|group| setting.group == group)).collect();
    if chosen.is_empty() {
        let mut groups: Vec<_> = profile.settings.iter().map(|setting| setting.group).collect();
        groups.dedup();
        return Err(bad(format!("no such group: {}", groups.join(", "))));
    }
    for setting in chosen {
        let read = read(monitor.as_mut(), setting);
        let (value, maximum) = match (&setting.kind, &read) {
            (Kind::Action(_) | Kind::Command(_), _) => ("-".to_string(), 0),
            (_, Ok((maximum, current))) => (setting.word(*current), *maximum),
            (_, Err(_)) => ("?".to_string(), 0),
        };
        let takes = match &setting.kind {
            Kind::Range { min, max } if read.is_ok() || max.is_some() => format!("{min}..{}", max.unwrap_or(maximum)),
            Kind::Range { .. } => "a number".to_string(),
            Kind::Choice(values) | Kind::Command(values) => {
                values.iter().map(|(_, name)| *name).collect::<Vec<_>>().join(" ")
            }
            Kind::Action(_) => "run".to_string(),
            Kind::Info | Kind::Wide(_) => "read only".to_string(),
        };
        let mark = if setting.warning.is_some() { " (needs --yes)" } else { "" };
        println!("{:<8} {:<28} {:<16} {takes}{mark}", setting.group, setting.name, value);
    }
    Ok(())
}

/// What the page's first screen shows: the monitor, its output, the port of the keyboard,
/// and how the screen is divided. Null for what the monitor has not, or did
/// not answer.
fn shown(link: &mut dyn Link, profile: &Profile, output: Option<&str>) -> Value {
    let kvm = profile.keyboard.and_then(|keyboard| keyboard.read(link).ok());
    let layout = profile.screen.and_then(|screen| screen.read(link).ok()).map(|layout| {
        json!({ "mode": layout.mode.word(), "main": layout.main, "second": layout.second, "size": layout.size, "place": layout.place })
    });
    let sound = profile.sound.and_then(|sound| sound.read(link).ok());
    json!({ "monitor": profile.id, "output": output, "kvm": kvm, "sound": sound, "layout": layout })
}

/// The pages that listen for the state: the open ends of their requests to
/// `/api/events`. One thread reads the monitor for all of them (`watch`)
/// and writes to each what changed, so a page does not ask again and again
/// and ten pages cost the monitor what one does.
///
/// Each page has a thread that writes to it and a short queue of what it
/// has still to be told. A page that does not read (a phone asleep, or a
/// caller that means harm) fills its queue and is let go: it holds neither
/// the other pages nor the request that made the change.
static LISTENERS: Mutex<Vec<std::sync::mpsc::SyncSender<String>>> = Mutex::new(Vec::new());
/// The streams that are open, with those that were let go and whose thread
/// still waits on its last write.
static STREAMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// As many streams as are open at a time: each is a thread and a connection.
const MOST_STREAMS: usize = 64;
/// What a page may have waiting before it is taken for gone.
const WAITING: usize = 32;
/// Set to wake the watcher before its time: a page came, or something changed.
static NEWS: (Mutex<bool>, std::sync::Condvar) = (Mutex::new(false), std::sync::Condvar::new());
/// How often the monitor is read while a page listens: a change made at the
/// monitor itself, or by its own rules, shows within this.
const EVERY: std::time::Duration = std::time::Duration::from_secs(10);

fn nudge() {
    *NEWS.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
    NEWS.1.notify_one();
}

/// The event for a setting that a page changed: what the monitor answered,
/// and the page that asked (`by`), which knows it already.
fn changed(answer: &Value, by: &str) -> String {
    let mut told = answer.clone();
    told["by"] = json!(by);
    format!("event: setting\ndata: {told}\n\n")
}

/// Writes a line to every page that listens, and lets go of those that left.
fn tell(line: &str) {
    let mut pages = LISTENERS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    pages.retain(|page| page.try_send(line.to_string()).is_ok());
}

/// Takes the open end of a request as a listener. The answer is written
/// here by hand, since it never ends: the web server's own answers are
/// whole ones.
fn listen(request: tiny_http::Request) {
    use std::sync::atomic::Ordering;
    if STREAMS.fetch_add(1, Ordering::SeqCst) >= MOST_STREAMS {
        STREAMS.fetch_sub(1, Ordering::SeqCst);
        let body = json!({ "error": "too many pages listen already" }).to_string();
        let _ = request.respond(guarded(tiny_http::Response::from_string(body).with_status_code(503), "application/json"));
        return;
    }
    let mut page = request.into_writer();
    let (to_page, lines) = std::sync::mpsc::sync_channel::<String>(WAITING);
    std::thread::spawn(move || {
        // `retry`: how soon a page that lost the stream asks for it again.
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\nretry: 3000\n\n";
        let mut write = |text: &str| page.write_all(text.as_bytes()).and_then(|_| page.flush());
        // Until the page leaves (a write fails) or is let go (no more lines).
        if write(head).is_ok() {
            for line in lines {
                if write(&line).is_err() {
                    break;
                }
            }
        }
        STREAMS.fetch_sub(1, Ordering::SeqCst);
    });
    // The watcher, woken, reads the state and sends it to this page with the others.
    LISTENERS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(to_page);
    nudge();
}

/// Reads the state while a page listens and tells every page: at once when
/// woken, otherwise when it differs from what was told last. With no page
/// listening the monitor is left alone.
fn watch() {
    let mut told = String::new();
    loop {
        let woken = {
            let news = NEWS.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let (mut news, _) = NEWS.1.wait_timeout_while(news, EVERY, |news| !*news).unwrap_or_else(|poisoned| poisoned.into_inner());
            std::mem::take(&mut *news)
        };
        if LISTENERS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_empty() {
            told.clear();
            continue;
        }
        let now = state().unwrap_or_else(|error| json!({ "error": error.to_string() })).to_string();
        // A line that says nothing keeps the stream open, and finds the pages that left.
        let line = if woken || now != told { format!("data: {now}\n\n") } else { ": nothing new\n\n".to_string() };
        told = now;
        tell(&line);
    }
}

fn state() -> io::Result<Value> {
    let _one = channel();
    let (mut link, profile, output) = open()?;
    Ok(shown(link.as_mut(), profile, output.as_deref()))
}

/// What the page needs to know of the monitor before it draws: what it is,
/// and what its screen and its keyboard can do.
fn describe(profile: &Profile) -> Value {
    json!({
        "id": profile.id,
        "name": profile.name,
        "screen": profile.screen.map(|screen| json!({
            "inputs": screen.inputs(),
            "modes": screen.modes().into_iter().map(Mode::word).collect::<Vec<_>>(),
            "sizes": screen.sizes(),
            "places": screen.places(),
        })),
        "keyboard": profile.keyboard.map(|keyboard| json!({ "ports": keyboard.ports() })),
        "sound": profile.sound.map(|sound| json!({ "sources": sound.sources() })),
    })
}

/// The wait before a layout that was written is read back.
const AFTER_LAYOUT: std::time::Duration = std::time::Duration::from_millis(600);

/// Sends the keyboard to a port, where it is on another, and waits for the
/// monitor to hear again.
fn keyboard_to(link: &mut dyn Link, profile: &Profile, port: &str) -> io::Result<()> {
    let keyboard = profile.keyboard.ok_or_else(|| bad(format!("the {} has no USB ports to send", profile.name)))?;
    if keyboard.read(link).ok().as_deref() != Some(port) {
        keyboard.write(link, port)?;
        std::thread::sleep(keyboard.settles());
    }
    Ok(())
}

/// Divides the screen: any of `mode` (off, pip, pbp), `main`, `second`, `size`
/// and `place`, the rest as the monitor has it, in one go. With `keyboard`,
/// the keyboard first: a picture that comes can be typed into at once.
/// Makes the monitor play the sound of an input, where it can choose and
/// plays another. The pictures and the keyboard are what was asked for:
/// a sound that does not follow is no reason to call the change failed.
fn sound_to(link: &mut dyn Link, profile: &Profile, input: &str) {
    let Some(sound) = profile.sound.filter(|sound| sound.sources().contains(&input)) else {
        return;
    };
    if sound.read(link).ok().as_deref() != Some(input) {
        let _ = sound.write(link, input);
    }
}

/// The input whose sound goes with a change of the screen: the one
/// picture, or of two the one of the computer that gets the keyboard.
/// None where the change says nothing about it.
fn heard(next: &Layout, keyboard: Option<&str>, all: &[computers::Computer]) -> Option<String> {
    if next.mode == Mode::Full {
        return Some(next.main.clone());
    }
    let port = keyboard?;
    let has = |input: &&String| all.iter().any(|one| one.input == **input && one.keyboard.as_deref() == Some(port));
    [&next.main, &next.second].into_iter().find(has).cloned()
}

fn arrange(wanted: &Value) -> io::Result<Value> {
    let said = |field: &str| wanted.get(field).and_then(Value::as_str);
    let _one = channel();
    let (mut link, profile, output) = open()?;
    let link = link.as_mut();
    let screen = profile.screen.ok_or_else(|| bad(format!("this program cannot divide the screen of the {}", profile.name)))?;
    let now = screen.read(link)?;
    let mut next = now.clone();
    if let Some(word) = said("mode") {
        let modes = screen.modes();
        next.mode = Mode::of(word).filter(|mode| modes.contains(mode)).ok_or_else(|| {
            bad(format!("'{word}' is not a mode of this monitor: {}", modes.iter().map(|mode| mode.word()).collect::<Vec<_>>().join(", ")))
        })?;
    }
    for (field, slot, allowed) in [
        ("main", &mut next.main, screen.inputs()),
        ("second", &mut next.second, screen.inputs()),
        ("size", &mut next.size, screen.sizes()),
        ("place", &mut next.place, screen.places()),
    ] {
        if let Some(word) = said(field) {
            if !allowed.contains(&word) {
                return Err(bad(format!("'{word}' is not a value of {field}: {}", allowed.join(", "))));
            }
            *slot = word.to_string();
        }
    }
    if next.mode != Mode::Full && next.main == next.second {
        return Err(bad(format!("{} cannot be both pictures", next.main)));
    }
    if let Some(port) = said("keyboard") {
        keyboard_to(link, profile, port)?;
    }
    if next != now {
        screen.write(link, &next, Some(&now))?;
        // What was sent is read back, and sent whole once more where the
        // monitor did not take it.
        std::thread::sleep(AFTER_LAYOUT);
        let took = |has: &Layout| has.mode == next.mode && has.main == next.main && (next.mode == Mode::Full || has.second == next.second);
        if screen.read(link).is_ok_and(|has| !took(&has)) {
            screen.write(link, &next, None)?;
            std::thread::sleep(AFTER_LAYOUT);
        }
    }
    // The sound goes with the computer, when the request moved a computer:
    // a keyboard, or which picture is the only one. Not on a change of the
    // size or the corner, which would undo a choice made by hand.
    let alone = next.mode == Mode::Full && (now.mode != Mode::Full || now.main != next.main);
    if said("keyboard").is_some() || alone {
        let all = computers::load(computers::file().as_ref(), profile);
        if let Some(input) = heard(&next, said("keyboard"), &all) {
            sound_to(link, profile, &input);
        }
    }
    Ok(shown(link, profile, output.as_deref()))
}

/// Keeps the list of computers, checked, and answers it.
fn keep(list: &Value) -> io::Result<Value> {
    let profile = profile();
    let all = computers::checked(list, profile)?;
    computers::save(computers::file().as_ref(), &all)?;
    Ok(computers::report(&all, profile))
}

/// The list as it is kept, with one computer added (in place of the one of
/// that name) or removed.
fn edited(name: &str, with: Option<(&str, &str)>) -> io::Result<Value> {
    let all = computers::load(computers::file().as_ref(), profile());
    if with.is_none() && !all.iter().any(|one| one.name.eq_ignore_ascii_case(name)) {
        return Err(bad(format!("no computer is named {name}")));
    }
    let mut list: Vec<Value> = all
        .iter()
        .filter(|one| !one.name.eq_ignore_ascii_case(name))
        .map(|one| json!({ "name": one.name, "input": one.input, "keyboard": one.keyboard }))
        .collect();
    if let Some((input, keyboard)) = with {
        list.push(json!({ "name": name, "input": input, "keyboard": keyboard }));
    }
    keep(&json!(list))
}

/// Puts an input in the first picture, by its name or by its computer's. The
/// keyboard first, where it has one: a picture that comes can be typed into
/// at once.
fn switch(name: &str) -> io::Result<()> {
    let all = computers::load(computers::file().as_ref(), profile());
    let computer = computers::find_one(&all, name);
    let input = computer.map_or(name, |one| one.input.as_str());
    let _one = channel();
    let (mut link, profile, _) = open()?;
    let link = link.as_mut();
    let screen = profile.screen.ok_or_else(|| bad(format!("this program cannot change the input of the {}", profile.name)))?;
    if !screen.inputs().contains(&input) {
        let names: Vec<_> = all.iter().map(|one| one.name.as_str()).collect();
        return Err(bad(format!("'{name}' is not an input ({}) nor a computer ({})", screen.inputs().join(", "), names.join(", "))));
    }
    if let Some(port) = computer.and_then(|one| one.keyboard.as_deref()) {
        keyboard_to(link, profile, port)?;
    }
    let now = screen.read(link)?;
    let next = Layout { main: input.to_string(), ..now.clone() };
    screen.write(link, &next, Some(&now))?;
    // The sound of the computer that was asked for, where it is now the one to hear.
    if let Some(input) = heard(&next, computer.and_then(|one| one.keyboard.as_deref()), &all) {
        std::thread::sleep(AFTER_LAYOUT);
        sound_to(link, profile, &input);
    }
    Ok(())
}

fn header<'a>(request: &'a tiny_http::Request, name: &'static str) -> Option<&'a str> {
    request.headers().iter().find(|header| header.field.equiv(name)).map(|header| header.value.as_str())
}

/// The name the page has on the local network, with `.local` after it. The
/// program answers for it itself where it can (`mdns.rs`).
const NAME: &str = "mando";

/// Whom the server is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bind {
    /// This computer alone.
    Host,
    /// Also the local network: callers with a private address.
    Lan,
    /// Every network this computer is on, and any caller.
    All,
}

impl Bind {
    fn of(word: &str) -> Option<Bind> {
        match word {
            "host" => Some(Bind::Host),
            "lan" => Some(Bind::Lan),
            "all" => Some(Bind::All),
            _ => None,
        }
    }
}

/// Who may reach the server.
#[derive(Clone)]
struct Door {
    /// The port of the page: the one of HTTPS where it is on.
    port: u16,
    bind: Bind,
    https: bool,
    /// The name of this computer, where the system gives one.
    name: Option<String>,
}

impl Door {
    /// Whether a name, without a port, is one of this server. A page of
    /// another site can make a browser reach this server only under that
    /// site's own name (DNS rebinding): so no name passes but this
    /// computer's, and beyond this computer any address written as numbers.
    fn named(&self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        if name == "localhost" || name == "127.0.0.1" || name == "[::1]" {
            return true;
        }
        let numbers = name.trim_start_matches('[').trim_end_matches(']').parse::<std::net::IpAddr>().is_ok();
        let own = self.name.iter().map(String::as_str).chain([NAME]).any(|own| name == own || name == format!("{own}.local"));
        self.bind != Bind::Host && (numbers || own)
    }

    /// The name in a `Host` header that came to `port`, if the header fits
    /// that port: a browser leaves out the port that its scheme implies.
    fn name_at<'a>(host: &'a str, port: u16, implied: u16) -> Option<&'a str> {
        let bare = !host.contains("]:") && host.matches(':').count() != 1;
        host.strip_suffix(&format!(":{port}")).or(Some(host).filter(|_| port == implied && bare))
    }

    /// Whether a `Host` header is a name of this server on the port of the page.
    fn knows(&self, host: &str) -> bool {
        Self::name_at(host, self.port, if self.https { HTTPS } else { HTTP }).is_some_and(|name| self.named(name))
    }

    /// Whether a caller may come in: this computer always, a private
    /// address for the local network, anyone for all.
    fn admits(&self, caller: Option<&std::net::SocketAddr>) -> bool {
        use std::net::IpAddr;
        let Some(address) = caller.map(|caller| caller.ip()) else {
            return false;
        };
        // An IPv4 caller on a socket of both families.
        let address = match address {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(address, IpAddr::V4),
            v4 => v4,
        };
        let private = match address {
            IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
            IpAddr::V6(v6) => (v6.segments()[0] & 0xFE00) == 0xFC00 || (v6.segments()[0] & 0xFFC0) == 0xFE80,
        };
        match self.bind {
            Bind::Host => address.is_loopback(),
            Bind::Lan => address.is_loopback() || private,
            Bind::All => true,
        }
    }
}

/// The status, the content type and the body of the answer to a request.
fn answer(request: &mut tiny_http::Request, door: &Door) -> (u16, &'static str, String) {
    let json = "application/json";
    let fail = |status: u16, message: String| (status, json, json!({ "error": message }).to_string());
    if !door.admits(request.remote_addr()) {
        return fail(403, "this server is not for this caller: see --bind".into());
    }
    // A page of another site reaches this server only under another name or
    // from another origin: both are refused, so only this page gives commands.
    let Some(host) = header(request, "Host").filter(|host| door.knows(host)).map(str::to_string) else {
        return fail(403, "this server answers only under its own name or address".into());
    };
    // A browser says where a request comes from. A page of another site
    // cannot read an answer, but its request alone would make the monitor
    // be read, or hold a stream of events open.
    if request.url().starts_with("/api/") && foreign(header(request, "Sec-Fetch-Site")) {
        return fail(403, "a request must come from the page of this server".into());
    }
    let post = match request.method() {
        tiny_http::Method::Get => false,
        tiny_http::Method::Post => true,
        _ => return fail(405, "only GET and POST are answered".into()),
    };
    if post {
        let own = header(request, "Origin").is_none_or(|origin| origin.eq_ignore_ascii_case(&format!("{}://{host}", if door.https { "https" } else { "http" })));
        if !own || header(request, "X-Mando").is_none() {
            return fail(403, "a command must come from the page of this server".into());
        }
    }
    let path = request.url().to_string();
    // What was asked wrongly is the caller's fault; the rest is the monitor's silence.
    let failed = |error: io::Error| {
        let status = match error.kind() {
            io::ErrorKind::InvalidInput => 400,
            io::ErrorKind::NotFound => 404,
            _ => 503,
        };
        fail(status, error.to_string())
    };
    let said = |result: io::Result<Value>| match result {
        Ok(value) => (200, json, value.to_string()),
        Err(error) => failed(error),
    };
    let body = |request: &mut tiny_http::Request, limit: u64| {
        if request.body_length().is_some_and(|length| length as u64 > limit) {
            return None;
        }
        let mut body = String::new();
        request.as_reader().take(limit + 1).read_to_string(&mut body).ok()?;
        (body.len() as u64 <= limit).then(|| serde_json::from_str::<Value>(&body).ok()).flatten()
    };
    let field = |body: &Option<Value>, name: &str| body.as_ref()?.get(name)?.as_str().map(str::to_string);
    match (post, path.as_str()) {
        (false, "/") => (200, "text/html; charset=utf-8", include_str!("page.html").to_string()),
        // An experiment: one read through the USB-C controller of the monitor.
        (false, "/usb") => (200, "text/html; charset=utf-8", include_str!("usb.html").to_string()),
        (false, "/api/state") => said(state()),
        // Not answered here: `respond` keeps the request open as a listener.
        (false, "/api/events") => (200, EVENTS, String::new()),
        (false, "/api/settings") => (200, json, table(profile()).to_string()),
        (false, path) if path.starts_with("/api/values?names=") => said(gets(&path["/api/values?names=".len()..])),
        (false, "/api/profile") => (200, json, describe(profile()).to_string()),
        (true, "/api/layout") => match body(request, 1024) {
            Some(wanted) => said(arrange(&wanted)),
            None => fail(400, "the body needs what to change: mode, main, second, size, place, keyboard".into()),
        },
        (true, "/api/kvm") => match field(&body(request, 1024), "mode") {
            Some(mode) => said(set(KVM, &mode, false).and_then(|_| state())),
            None => fail(400, "the body needs a mode".into()),
        },
        (true, "/api/switch") => match field(&body(request, 1024), "input") {
            Some(input) => said(switch(&input).map(|()| json!({ "switched": input }))),
            None => fail(400, "the body needs an input".into()),
        },
        (false, "/api/outputs") => said(outputs()),
        (true, "/api/outputs") => match body(request, 1024).as_ref().and_then(|body| body.get("output")) {
            Some(Value::Null) => said(choose(None, "null")),
            Some(Value::String(id)) => said(choose(Some(id), "null")),
            _ => fail(400, "the body needs an output: its id, or null for Automatic".into()),
        },
        (false, "/api/computers") => (200, json, computers::report(&computers::load(computers::file().as_ref(), profile()), profile()).to_string()),
        (true, "/api/computers") => {
            // A list can be longer than the other bodies.
            match body(request, 16 * 1024).and_then(|body| body.get("computers").cloned()) {
                Some(list) => said(keep(&list)),
                None => fail(400, "the body needs the computers, as a list".into()),
            }
        }
        (false, "/api/dashboard") => (200, json, json!({ "settings": dashboard::load(dashboard::file().as_ref(), profile()) }).to_string()),
        (true, "/api/dashboard") => {
            match body(request, 16 * 1024).and_then(|body| body.get("settings").cloned()) {
                Some(list) => said(dashboard::checked(&list, profile()).and_then(|names| {
                    dashboard::save(dashboard::file().as_ref(), &names)?;
                    Ok(json!({ "settings": names }))
                })),
                None => fail(400, "the body needs the settings, as a list of names".into()),
            }
        }
        (false, path) if path.starts_with("/api/settings/") => said(get(&path["/api/settings/".len()..])),
        (true, path) if path.starts_with("/api/settings/") => {
            let body = body(request, 1024);
            let confirmed = body.as_ref().and_then(|body| body.get("confirmed")).and_then(Value::as_bool) == Some(true);
            // The other pages show the same setting: they are told what it is now.
            let by = header(request, "X-Mando").unwrap_or_default().to_string();
            match field(&body, "value") {
                Some(value) => said(set(&path["/api/settings/".len()..], &value, confirmed).inspect(|answer| tell(&changed(answer, &by)))),
                None => fail(400, "the body needs a value, as text".into()),
            }
        }
        _ => fail(404, "no such page".into()),
    }
}

/// Whether a browser's `Sec-Fetch-Site` says that a request comes from
/// another site. A program that is no browser sends none, and an address
/// typed by hand is `none`.
fn foreign(site: Option<&str>) -> bool {
    site.is_some_and(|site| site != "same-origin" && site != "none")
}

/// What every answer tells the browser: to take the content for what it is
/// said to be, to show the page in no frame of another site (where a click
/// could be led onto a button of it), to load and to call nothing but this
/// server, and to name it to no other site.
const GUARDS: [(&str, &str); 5] = [
    ("X-Content-Type-Options", "nosniff"),
    ("X-Frame-Options", "DENY"),
    ("Referrer-Policy", "no-referrer"),
    ("Cache-Control", "no-cache"),
    (
        "Content-Security-Policy",
        "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
    ),
];

/// An answer of a kind, with the `GUARDS`.
fn guarded<R: Read>(response: tiny_http::Response<R>, kind: &str) -> tiny_http::Response<R> {
    let header = |(field, value): (&str, &str)| tiny_http::Header::from_bytes(field, value).expect("a fixed header");
    GUARDS.into_iter().fold(response.with_header(header(("Content-Type", kind))), |response, guard| response.with_header(header(guard)))
}

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path.split('?').next()? {
        "/icon.svg" | "/favicon.ico" => ("image/svg+xml", include_bytes!("icon.svg")),
        "/icon-192.png" => ("image/png", include_bytes!("icon-192.png")),
        "/icon-512.png" => ("image/png", include_bytes!("icon-512.png")),
        "/apple-touch-icon.png" | "/apple-touch-icon-precomposed.png" => ("image/png", include_bytes!("icon-180.png")),
        "/manifest.webmanifest" => ("application/manifest+json", include_bytes!("manifest.webmanifest")),
        _ => return None,
    })
}

/// What `serve` takes after its name.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    bind: Bind,
    http: u16,
    https: u16,
    /// The page over HTTPS; plain HTTP then only leads to it.
    secure: bool,
}

fn options(said: &[&str]) -> io::Result<Options> {
    let mut options = Options { bind: Bind::Host, http: HTTP, https: HTTPS, secure: false };
    let mut said = said.iter();
    let port = |given: Option<&&str>, option: &str| {
        let given = given.ok_or_else(|| io::Error::other(format!("{option} needs a number")))?;
        given.parse::<u16>().ok().filter(|port| *port != 0).ok_or_else(|| io::Error::other(format!("'{given}' is not a port")))
    };
    while let Some(option) = said.next() {
        match *option {
            "--bind" => {
                let word = said.next().copied().unwrap_or_default();
                options.bind = Bind::of(word).ok_or_else(|| io::Error::other(format!("--bind takes host, lan or all, not '{word}'")))?;
            }
            "--https" => options.secure = true,
            "--http-port" => options.http = port(said.next(), option)?,
            "--https-port" => {
                options.https = port(said.next(), option)?;
                options.secure = true;
            }
            _ => return Err(io::Error::other(USAGE)),
        }
    }
    if options.secure && options.http == options.https {
        return Err(io::Error::other("HTTP and HTTPS need a port each: one port already takes both, and sends plain HTTP on to HTTPS"));
    }
    Ok(options)
}

/// The IPv4 addresses of this computer, as its system lists them: each can
/// be the one a device of the network writes.
#[cfg(not(windows))]
fn addresses() -> Vec<String> {
    let listed = |program: &str, args: &[&str]| std::process::Command::new(program).args(args).output().ok().filter(|said| said.status.success());
    let Some(said) = listed("ip", &["-4", "-o", "addr"]).or_else(|| listed("ifconfig", &[])) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&said.stdout).to_string();
    let words: Vec<&str> = text.split_whitespace().collect();
    let after = words.windows(2).filter(|pair| pair[0] == "inet").map(|pair| pair[1].split('/').next().unwrap_or_default());
    after.filter_map(|word| word.parse::<std::net::Ipv4Addr>().ok()).filter(|address| !address.is_loopback()).map(|address| address.to_string()).collect()
}

/// The certificate of the page over HTTPS, and the authority's to give to a device.
#[cfg(not(windows))]
fn secure(door: &Door) -> io::Result<tls::Identity> {
    let computer = door.name.as_deref().unwrap_or("this computer");
    let mut names: Vec<String> = ["localhost", "127.0.0.1", "::1"].map(String::from).into();
    if door.bind != Bind::Host {
        names.extend(door.name.iter().map(String::as_str).chain([NAME]).flat_map(|name| [name.to_string(), format!("{name}.local")]));
        names.extend(addresses());
        names.sort();
        names.dedup();
    }
    tls::identity(computer, names)
}

/// The address to listen on. macOS gives a port under 1024 only to a
/// server on every address: there the door alone keeps the others out.
fn listens_on(bind: Bind, port: u16) -> &'static str {
    if bind == Bind::Host && !(cfg!(target_os = "macos") && port < 1024) {
        "127.0.0.1"
    } else {
        "0.0.0.0"
    }
}

fn serve(options: Options) -> io::Result<()> {
    let Options { bind, http, https, secure: with_https } = options;
    let name = std::process::Command::new("hostname").output().ok();
    let name = name.and_then(|said| String::from_utf8(said.stdout).ok()).map(|name| name.trim().to_ascii_lowercase());
    let name = name.map(|name| name.trim_end_matches(".local").to_string()).filter(|name| !name.is_empty());
    let port = if with_https { https } else { http };
    let door = Door { port, bind, https: with_https, name };
    // A port under 1024 is the system's to give.
    let bound = |port: u16, error: Box<dyn std::error::Error + Send + Sync>| {
        let refused = error.downcast_ref::<io::Error>().is_some_and(|error| error.kind() == io::ErrorKind::PermissionDenied);
        let option = if with_https && port == https { "--https-port" } else { "--http-port" };
        if refused && port < 1024 && cfg!(target_os = "linux") {
            io::Error::other(format!("port {port}: {error}\nLinux keeps the ports under 1024 for the administrator. To open them to every program of this computer, once:\n  echo net.ipv4.ip_unprivileged_port_start=80 | sudo tee /etc/sysctl.d/50-low-ports.conf && sudo sysctl --system\nor choose another: {option} 8080"))
        } else {
            io::Error::other(format!("port {port}: {error}\nIs something else on it? Choose another with {option}"))
        }
    };
    #[cfg(windows)]
    let (server, authority) = match with_https {
        true => return Err(io::Error::other("--https is not on Windows yet")),
        false => (tiny_http::Server::http((listens_on(bind, http), http)).map_err(|error| bound(http, error))?, None::<String>),
    };
    #[cfg(not(windows))]
    let (server, authority) = match with_https {
        true => {
            let tls::Identity { server: certificate, authority } = secure(&door)?;
            // The server itself listens on this computer alone, in the
            // clear; `front` has the two ports: on the one of HTTPS it
            // answers TLS and passes its content on, and on both it sends
            // plain HTTP to HTTPS.
            let server = tiny_http::Server::http(("127.0.0.1", 0)).map_err(|error| bound(https, error))?;
            let inner = server.server_addr().to_ip().map(|inner| inner.port()).ok_or_else(|| io::Error::other("the server has no port"))?;
            front::open((listens_on(bind, https), https), front::Mode::Tls(inner, certificate), door.clone()).map_err(|error| bound(https, Box::new(error)))?;
            front::open((listens_on(bind, http), http), front::Mode::Redirect, door.clone()).map_err(|error| bound(http, Box::new(error)))?;
            (server, Some(authority))
        }
        false => {
            // Plain HTTP goes through `front` too, so it shares the same
            // connection cap, first-words timeout, stalled-answer and idle bounds.
            let server = tiny_http::Server::http(("127.0.0.1", 0)).map_err(|error| bound(http, error))?;
            let inner = server.server_addr().to_ip().map(|inner| inner.port()).ok_or_else(|| io::Error::other("the server has no port"))?;
            front::open((listens_on(bind, http), http), front::Mode::Plain(inner), door.clone()).map_err(|error| bound(http, Box::new(error)))?;
            (server, None)
        }
    };
    let scheme = if with_https { "https" } else { "http" };
    // The port that the scheme implies is not written.
    let at = if port == if with_https { HTTPS } else { HTTP } { String::new() } else { format!(":{port}") };
    println!("the page is at {scheme}://127.0.0.1{at}/");
    if with_https {
        println!("plain HTTP on port {http} leads to it");
    }
    if bind != Bind::Host {
        let who = if bind == Bind::Lan { "anyone on the local network can use it" } else { "anyone who reaches this computer can use it" };
        // The name of the page on the network, answered by this program itself.
        #[cfg(not(windows))]
        let named = mdns::answer_for(addresses().iter().filter_map(|address| address.parse().ok()).collect());
        #[cfg(windows)]
        let named: io::Result<()> = Err(io::Error::other("not on Windows yet"));
        match (named, door.name.as_deref()) {
            (Ok(()), _) => println!("and at {scheme}://{NAME}.local{at}/ or its address: {who}"),
            (Err(error), Some(name)) => println!("and at {scheme}://{name}.local{at}/ or its address: {who} ({NAME}.local is not answered: {error})"),
            (Err(error), None) => println!("and at its address: {who} ({NAME}.local is not answered: {error})"),
        }
    }
    #[cfg(not(windows))]
    if with_https {
        let place = tls::place().map(|place| place.display().to_string()).unwrap_or_default();
        println!("a browser warns until its device trusts this computer's certificate: {scheme}://127.0.0.1{at}/ca.crt, or the file {place}");
    }
    // Several requests at a time. The monitor still takes one command at a
    // time (`channel`), but the page, its files and what needs no monitor do
    // not wait behind a read of it: with one request at a time, every device
    // waited for the reads of all the others.
    std::thread::spawn(watch);
    let server = std::sync::Arc::new(server);
    let workers: Vec<_> = (0..WORKERS)
        .map(|_| {
            let (server, door, authority) = (server.clone(), door.clone(), authority.clone());
            std::thread::spawn(move || {
                while let Ok(request) = server.recv() {
                    respond(request, &door, authority.as_deref());
                }
            })
        })
        .collect();
    for worker in workers {
        let _ = worker.join();
    }
    Ok(())
}

/// Requests answered at the same time. Most wait for the monitor; a few
/// more than the devices of a home leaves some free for the rest.
const WORKERS: usize = 8;

/// The kind of the answer that is a stream of events.
const EVENTS: &str = "text/event-stream";

/// Whether an answered request may have changed the monitor, so the watcher
/// should read it at once: any `POST` that succeeded or failed at the monitor
/// (e.g. a multi-command write that stopped half way with `503`), never a
/// refused `4xx`.
fn wakes_watcher(method: &tiny_http::Method, status: u16) -> bool {
    *method == tiny_http::Method::Post && (status < 400 || status >= 500)
}

fn respond(mut request: tiny_http::Request, door: &Door, authority: Option<&str>) {
    {
        let (status, kind, body) = answer(&mut request, door);
        if wakes_watcher(request.method(), status) {
            // The pages that listen are told what the change made of the monitor.
            nudge();
        }
        if kind == EVENTS {
            return listen(request);
        }
        // The icons and the manifest of the page as an app: files of the program, for whoever may ask the rest.
        let get = *request.method() == tiny_http::Method::Get && status == 404;
        let path = request.url().split('?').next().unwrap_or_default();
        let (status, kind, body) = match (asset(path).filter(|_| get), authority.filter(|_| get && path == "/ca.crt")) {
            (Some((kind, file)), _) => (200, kind, file.to_vec()),
            // What a device needs to trust this server: the authority's certificate, never its key.
            (None, Some(authority)) => (200, "application/x-x509-ca-cert", authority.as_bytes().to_vec()),
            (None, None) => (status, kind, body.into_bytes()),
        };
        let mut response = guarded(tiny_http::Response::from_data(body).with_status_code(status), kind);
        if status == 405 {
            response = response.with_header(tiny_http::Header::from_bytes("Allow", "GET, POST").expect("a fixed header"));
        }
        let _ = request.respond(response);
    }
}

const USAGE: &str = "usage: mando status
       mando list [group]              every setting, its value and what it takes
       mando get <setting>
       mando set <setting> <value> [--yes]
       mando kvm <auto|usb-c|usb-up>
       mando switch <input|computer>   that picture alone, and its keyboard with it
       mando monitor                   which monitor this is, and what its screen can do
       mando outputs                   the video outputs of this computer, and the one in use
       mando output <id|auto>          the output for the commands; auto finds it by itself
       mando computers                 your computers: the input and the keyboard port of each
       mando computer add <name> <input> <usb-c|usb-up|none>
       mando computer remove <name>
       mando serve [--bind host|lan|all] [--https] [--http-port N] [--https-port N]
           --bind host     this computer alone (the default)
           --bind lan      also the local network: no password
           --bind all      every network this computer is on, and any caller: no password
           --https         over HTTPS, with a certificate that this computer makes;
                           plain HTTP then leads to it
           --http-port N   in place of 80
           --https-port N  in place of 443; turns --https on
The page started with your session: install.sh (macOS, Linux) or install.ps1 (Windows), beside the source.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let show = |value: Value| println!("{value}");
    let result = match args.as_slice() {
        ["status"] => state().map(show),
        ["list"] => list(None),
        ["list", group] => list(Some(group)),
        ["get", name] => get(name).map(show),
        ["set", name, value] => set(name, value, false).map(show),
        ["set", name, value, "--yes"] => set(name, value, true).map(show),
        ["kvm", mode] => set(KVM, mode, false).and_then(|_| state()).map(show),
        ["switch", input] => switch(input),
        ["computers"] => Ok(show(computers::report(&computers::load(computers::file().as_ref(), profile()), profile()))),
        ["monitor"] => monitor().map(show),
        ["outputs"] => outputs().map(show),
        ["output", "auto"] => choose(None, "auto").map(show),
        ["output", id] => choose(Some(id), "auto").map(show),
        ["computer", "add", name, input, keyboard] => edited(name, Some((input, keyboard))).map(show),
        ["computer", "remove", name] => edited(name, None).map(show),
        ["serve", said @ ..] => options(said).and_then(serve),
        _ => Err(io::Error::other(USAGE)),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{Bind, Door, Options};

    fn door(bind: Bind, port: u16, https: bool) -> Door {
        Door { port, bind, https, name: Some("radxa-zero3".into()) }
    }

    #[test]
    fn the_port_that_the_scheme_implies_may_be_left_out() {
        let door = door(Bind::Lan, 443, true);
        for host in ["mando.local", "mando.local:443", "192.168.1.144", "localhost", "[::1]", "[::1]:443"] {
            assert!(door.knows(host), "{host}");
        }
        assert!(!door.knows("evil.example") && !door.knows("mando.local:80") && !door.knows("mando.local:8443"));
        // Port 80 is implied by HTTP alone.
        let door = super::tests::door(Bind::Lan, 80, true);
        assert!(door.knows("localhost:80") && !door.knows("localhost"));
        let door = super::tests::door(Bind::Lan, 80, false);
        assert!(door.knows("localhost:80") && door.knows("localhost") && door.knows("mando.local"));
    }

    #[cfg(not(windows))]
    #[test]
    fn plain_http_is_sent_to_https_under_a_name_of_the_server_alone() {
        let target = |head: &str, came_to: u16, https: u16| super::front::target(head, came_to, &door(Bind::Lan, https, true));
        // From the port of plain HTTP to the port of HTTPS.
        assert_eq!(target("GET /api/state HTTP/1.1\r\nhost: mando.local\r\n\r\n", 80, 443).as_deref(), Some("https://mando.local/api/state"));
        assert_eq!(target("GET / HTTP/1.1\r\nHost: 192.168.1.144:80\r\n\r\n", 80, 443).as_deref(), Some("https://192.168.1.144/"));
        assert_eq!(target("GET /#sound HTTP/1.1\r\nHost: mando.local:8080\r\n\r\n", 8080, 8443).as_deref(), Some("https://mando.local:8443/#sound"));
        // Plain HTTP that came to the port of HTTPS itself.
        assert_eq!(target("GET /?x=1 HTTP/1.1\r\nHost: mando.local:8443\r\n\r\n", 8443, 8443).as_deref(), Some("https://mando.local:8443/?x=1"));
        assert_eq!(target("GET / HTTP/1.1\r\nHost: mando.local:443\r\n\r\n", 443, 443).as_deref(), Some("https://mando.local/"));
        // Not under another name, nor a port it did not come to, nor to another place.
        assert_eq!(target("GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n", 80, 443), None);
        assert_eq!(target("GET / HTTP/1.1\r\nHost: mando.local:9000\r\n\r\n", 80, 443), None);
        assert_eq!(target("GET //evil.example HTTP/1.1\r\n\r\n", 80, 443), None);
        assert_eq!(target("GET http://evil.example/ HTTP/1.1\r\nHost: mando.local\r\n\r\n", 80, 443), None);
        // Nor with a path that would end the line of the header it goes into.
        assert_eq!(target("GET /a\rSet-Cookie:x HTTP/1.1\r\nHost: mando.local\r\n\r\n", 80, 443), None);
    }

    #[test]
    fn the_sound_is_written_only_where_the_monitor_plays_another_input() {
        use super::{monitors, sound_to, settings::Setting, Link};
        /// A monitor that plays the sound of one input and counts its writes.
        struct Fake(u16, Vec<u16>);
        impl Link for Fake {
            fn get(&mut self, _: &Setting) -> std::io::Result<(u16, u16)> {
                Ok((0xFFFF, self.0))
            }
            fn set(&mut self, _: &Setting, value: u16) -> std::io::Result<()> {
                self.0 = value;
                self.1.push(value);
                Ok(())
            }
        }
        let profile = monitors::ALL[0];
        // DisplayPort is 3 and USB-C is 5 for the sound of the Philips.
        let mut monitor = Fake(3, Vec::new());
        sound_to(&mut monitor, profile, "displayport");
        assert!(monitor.1.is_empty());
        sound_to(&mut monitor, profile, "usb-c");
        sound_to(&mut monitor, profile, "usb-c");
        assert_eq!(monitor.1, [5]);
        sound_to(&mut monitor, profile, "no-such-input");
        assert_eq!(monitor.1, [5]);
    }

    #[test]
    fn a_page_that_does_not_read_is_let_go_and_holds_no_one() {
        use std::sync::mpsc::sync_channel;
        // Two pages: one reads, the other has room for one line and reads nothing.
        let (reads, read) = sync_channel::<String>(super::WAITING);
        let (stalls, _unread) = sync_channel::<String>(1);
        super::LISTENERS.lock().unwrap().extend([reads, stalls]);
        for line in ["one", "two", "three"] {
            super::tell(line);
        }
        assert_eq!(read.try_iter().collect::<Vec<_>>(), ["one", "two", "three"]);
        assert_eq!(super::LISTENERS.lock().unwrap().len(), 1);
        // And a page that left is forgotten at the next line.
        drop(read);
        super::tell("four");
        assert!(super::LISTENERS.lock().unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn the_lock_file_is_for_its_owner_alone_also_one_that_was_there() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("mando-test-lock-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mode = || std::fs::metadata(folder.join("mando.lock")).unwrap().permissions().mode() & 0o777;
        // One that others can read, as an earlier build left it, with something in it.
        std::fs::write(folder.join("mando.lock"), "kept").unwrap();
        std::fs::set_permissions(folder.join("mando.lock"), std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(super::lock_in(&folder).is_some());
        assert_eq!(mode(), 0o600);
        assert_eq!(std::fs::read_to_string(folder.join("mando.lock")).unwrap(), "kept");
        std::fs::remove_file(folder.join("mando.lock")).unwrap();
        assert!(super::lock_in(&folder).is_some());
        assert_eq!(mode(), 0o600);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_request_of_another_site_is_known_by_what_the_browser_says() {
        use super::foreign;
        assert!(foreign(Some("cross-site")) && foreign(Some("same-site")));
        // The page itself, an address typed by hand, and a program that is no browser.
        assert!(!foreign(Some("same-origin")) && !foreign(Some("none")) && !foreign(None));
    }

    #[test]
    fn every_answer_keeps_the_page_out_of_frames_and_its_content_as_said() {
        let response = super::guarded(tiny_http::Response::from_string("{}"), "application/json");
        let value = |name: &'static str| response.headers().iter().find(|header| header.field.equiv(name)).map(|header| header.value.as_str().to_string());
        assert_eq!(value("Content-Type").as_deref(), Some("application/json"));
        assert_eq!(value("X-Content-Type-Options").as_deref(), Some("nosniff"));
        assert_eq!(value("X-Frame-Options").as_deref(), Some("DENY"));
        assert!(value("Content-Security-Policy").is_some_and(|policy| policy.contains("frame-ancestors 'none'")));
    }

    /// Sends one raw HTTP request to a real `tiny_http` server handled by `respond` and returns the reply.
    fn asked(raw: &[u8]) -> String {
        use std::io::{Read, Write};
        let server = tiny_http::Server::http(("127.0.0.1", 0)).unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let door = door(Bind::Host, port, false);
        let handle = std::thread::spawn(move || {
            let request = server.recv().unwrap();
            super::respond(request, &door, None);
        });
        let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        let text = String::from_utf8_lossy(raw).replace("PORT", &port.to_string());
        client.write_all(text.as_bytes()).unwrap();
        let mut reply = String::new();
        let _ = client.read_to_string(&mut reply);
        drop(client);
        let _ = handle.join();
        reply
    }

    #[test]
    fn only_get_and_post_are_answered() {
        for method in ["OPTIONS", "HEAD", "PUT", "DELETE"] {
            let raw = format!("{method} / HTTP/1.1\r\nHost: 127.0.0.1:PORT\r\nConnection: close\r\n\r\n");
            let reply = asked(raw.as_bytes());
            assert!(reply.starts_with("HTTP/1.1 405 "), "{method}: {reply}");
            assert!(reply.contains("Allow: GET, POST\r\n"), "{method}: {reply}");
        }
    }

    #[test]
    fn a_refused_post_does_not_wake_the_watcher() {
        // Alone: the tests with displays wake it.
        let _desk = Desk::with(&[]);
        *super::NEWS.0.lock().unwrap() = false;
        let reply = asked(b"POST /api/kvm HTTP/1.1\r\nHost: 127.0.0.1:PORT\r\nConnection: close\r\n\r\n");
        assert!(reply.starts_with("HTTP/1.1 403 "), "{reply}");
        assert!(!*super::NEWS.0.lock().unwrap());
    }

    #[test]
    fn a_post_that_fails_at_the_monitor_still_wakes_the_watcher() {
        assert!(!super::wakes_watcher(&tiny_http::Method::Get, 200));
        assert!(!super::wakes_watcher(&tiny_http::Method::Post, 400));
        assert!(!super::wakes_watcher(&tiny_http::Method::Post, 403));
        assert!(super::wakes_watcher(&tiny_http::Method::Post, 200));
        assert!(super::wakes_watcher(&tiny_http::Method::Post, 503));
    }

    #[test]
    fn an_oversized_post_body_is_refused_at_once() {
        use std::io::{Read, Write};
        let server = tiny_http::Server::http(("127.0.0.1", 0)).unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let door = door(Bind::Host, port, false);
        let (done, waited) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let request = server.recv().unwrap();
            super::respond(request, &door, None);
            let _ = done.send(());
        });
        let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.set_read_timeout(Some(std::time::Duration::from_secs(1))).unwrap();
        // Declares a body larger than the limit and sends none of it: the 400 must come back without waiting for body bytes.
        let head = format!(
            "POST /api/kvm HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nX-Mando: test\r\nContent-Length: 50000\r\nConnection: close\r\n\r\n"
        );
        client.write_all(head.as_bytes()).unwrap();
        let mut reply = [0u8; 256];
        let n = client.read(&mut reply).expect("server waited on oversized body");
        let head = String::from_utf8_lossy(&reply[..n]);
        assert!(head.starts_with("HTTP/1.1 400 "), "{head}");
        drop(client);
        assert!(waited.recv_timeout(std::time::Duration::from_secs(1)).is_ok());
    }

    #[test]
    fn a_changed_setting_is_told_as_an_event_of_its_own() {
        let line = super::changed(&serde_json::json!({ "name": "volume", "value": "30", "min": 0, "max": 100 }), "page-7");
        let (kind, rest) = line.split_once('\n').unwrap();
        assert_eq!(kind, "event: setting");
        // One line of data, then the empty line that ends an event.
        let data = rest.strip_prefix("data: ").and_then(|rest| rest.strip_suffix("\n\n")).unwrap();
        assert!(!data.contains('\n'));
        let told: serde_json::Value = serde_json::from_str(data).unwrap();
        assert_eq!(told, serde_json::json!({ "name": "volume", "value": "30", "min": 0, "max": 100, "by": "page-7" }));
    }

    #[test]
    fn settings_read_together_answer_each_for_itself() {
        use super::{monitors, reports, settings::Setting, Link};
        /// A monitor that knows the brightness and stays silent on the rest.
        struct Fake(u32);
        impl Link for Fake {
            fn get(&mut self, setting: &Setting) -> std::io::Result<(u16, u16)> {
                self.0 += 1;
                if setting.name == "brightness" { Ok((100, 40)) } else { Err(std::io::Error::other("no answer")) }
            }
            fn set(&mut self, _: &Setting, _: u16) -> std::io::Result<()> {
                unreachable!("a read writes nothing")
            }
        }
        let profile = monitors::ALL[0];
        let asked = [profile.find("contrast").unwrap(), profile.find("brightness").unwrap()];
        let mut monitor = Fake(0);
        let answers = reports(&mut monitor, &asked);
        // In the order asked; the silent one does not take the other with it.
        assert_eq!(answers[0]["name"], "contrast");
        assert!(answers[0]["error"].is_string() && answers[0].get("value").is_none());
        assert_eq!(answers[1], serde_json::json!({ "name": "brightness", "value": "40", "min": 0, "max": 100 }));
        assert_eq!(monitor.0, 2);
    }

    #[test]
    fn the_sound_goes_with_the_one_picture_or_with_the_keyboard() {
        use super::{computers::Computer, heard, Layout, Mode};
        let computer = |name: &str, input: &str, keyboard: Option<&str>| Computer { name: name.into(), input: input.into(), keyboard: keyboard.map(String::from) };
        let all = [computer("Tower", "displayport", Some("usb-up")), computer("Laptop", "usb-c", Some("usb-c")), computer("Console", "hdmi-1", None)];
        let layout = |mode, main: &str, second: &str| Layout { mode, main: main.into(), second: second.into(), size: "none".into(), place: "none".into() };
        // One picture: its sound, with a keyboard or without.
        assert_eq!(heard(&layout(Mode::Full, "hdmi-1", "usb-c"), None, &all).as_deref(), Some("hdmi-1"));
        assert_eq!(heard(&layout(Mode::Full, "usb-c", "displayport"), Some("usb-c"), &all).as_deref(), Some("usb-c"));
        // Two pictures: the one whose computer gets the keyboard.
        assert_eq!(heard(&layout(Mode::Split, "usb-c", "displayport"), Some("usb-up"), &all).as_deref(), Some("displayport"));
        assert_eq!(heard(&layout(Mode::Corner, "usb-c", "displayport"), Some("usb-c"), &all).as_deref(), Some("usb-c"));
        // Nothing said of the keyboard, or a port of no picture on screen: the sound stays.
        assert_eq!(heard(&layout(Mode::Split, "usb-c", "displayport"), None, &all), None);
        assert_eq!(heard(&layout(Mode::Split, "usb-c", "hdmi-1"), Some("usb-up"), &all), None);
    }

    #[test]
    fn the_options_of_the_server() {
        let options = |said: &[&str]| super::options(said);
        assert_eq!(options(&[]).unwrap(), Options { bind: Bind::Host, http: 80, https: 443, secure: false });
        assert_eq!(options(&["--bind", "lan", "--https"]).unwrap(), Options { bind: Bind::Lan, http: 80, https: 443, secure: true });
        // A port for HTTPS asks for HTTPS.
        assert_eq!(options(&["--https-port", "8443", "--bind", "all", "--http-port", "8080"]).unwrap(), Options { bind: Bind::All, http: 8080, https: 8443, secure: true });
        assert_eq!(options(&["--http-port", "443"]).unwrap().http, 443);
        for wrong in [&["--bind"][..], &["--bind", "wan"], &["--http-port"], &["--http-port", "0"], &["--https", "--http-port", "443"], &["--lan"], &["--port", "80"]] {
            assert!(options(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn only_this_computer_passes_for_the_host() {
        let door = door(Bind::Host, 7737, false);
        assert!(door.knows("127.0.0.1:7737") && door.knows("localhost:7737"));
        assert!(!door.knows("192.168.1.144:7737") && !door.knows("radxa-zero3.local:7737") && !door.knows("mando.local:7737"));
        assert!(!door.knows("127.0.0.1:80") && !door.knows("127.0.0.1"));
        assert!(door.admits(Some(&"127.0.0.1:5000".parse().unwrap())));
        assert!(!door.admits(Some(&"192.168.1.20:5000".parse().unwrap())) && !door.admits(None));
    }

    #[test]
    fn the_local_network_passes_for_the_lan_and_no_other_name_does() {
        let door = door(Bind::Lan, 7737, false);
        for host in ["192.168.1.144:7737", "radxa-zero3.local:7737", "Radxa-Zero3:7737", "[fe80::1]:7737", "localhost:7737", "mando.local:7737", "Mando:7737"] {
            assert!(door.knows(host), "{host}");
        }
        // The name of another site, which its owner can point at this address.
        assert!(!door.knows("evil.example:7737") && !door.knows("192.168.1.144.evil.example:7737"));
        for caller in ["192.168.1.20:5000", "10.0.0.7:5000", "172.20.1.1:5000", "[fe80::2]:5000", "[::ffff:192.168.1.9]:5000", "[::1]:5000"] {
            assert!(door.admits(Some(&caller.parse().unwrap())), "{caller}");
        }
        for caller in ["8.8.8.8:5000", "172.32.0.1:5000", "[2001:db8::1]:5000"] {
            assert!(!door.admits(Some(&caller.parse().unwrap())), "{caller}");
        }
    }

    #[test]
    fn anyone_passes_for_all_and_still_under_no_other_name() {
        let door = door(Bind::All, 80, false);
        for caller in ["8.8.8.8:5000", "192.168.1.20:5000", "[2001:db8::1]:5000", "127.0.0.1:5000"] {
            assert!(door.admits(Some(&caller.parse().unwrap())), "{caller}");
        }
        assert!(door.knows("203.0.113.7") && door.knows("mando.local") && !door.knows("evil.example"));
    }

    use super::outputs::fake::{Desk, PHILIPS};

    fn got(path: &str) -> (u16, serde_json::Value) {
        said(&asked(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:PORT\r\nConnection: close\r\n\r\n").as_bytes()))
    }
    fn posted(path: &str, body: &str) -> (u16, serde_json::Value) {
        said(&asked(format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:PORT\r\nX-Mando: test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()))
    }
    fn said(reply: &str) -> (u16, serde_json::Value) {
        let (head, body) = reply.split_once("\r\n\r\n").unwrap();
        (head.split(' ').nth(1).unwrap().parse().unwrap(), serde_json::from_str(body).unwrap())
    }
    /// The output that a command reaches, as the state names it.
    fn in_use() -> serde_json::Value {
        got("/api/state").1["output"].clone()
    }

    #[test]
    fn without_a_choice_the_first_supported_display_is_used_each_time() {
        let desk = Desk::with(&[("hdmi-1", Some("OTHER")), ("usb-c-3", Some(PHILIPS)), ("usb-c-1", Some(PHILIPS))]);
        // Also the second time, when the profile is known and a probe would do.
        assert_eq!((in_use(), in_use()), ("usb-c-3".into(), "usb-c-3".into()));
        assert!(desk.asked().iter().all(|(id, what)| id == "usb-c-3" || (id == "hdmi-1" && *what == "model")));
    }

    #[test]
    fn the_list_has_each_display_and_asks_it_only_its_model() {
        let desk = Desk::with(&[("hdmi-1", Some("OTHER")), ("usb-c-3", Some(PHILIPS)), ("usb-c-1", None)]);
        let (status, list) = got("/api/outputs");
        assert_eq!(status, 200);
        assert_eq!(
            list,
            serde_json::json!({ "chosen": null, "active": "usb-c-3", "outputs": [
                { "id": "hdmi-1", "name": "HDMI 1", "connected": true, "model": "OTHER", "supported": false },
                { "id": "usb-c-3", "name": "USB-C 3", "connected": true, "model": PHILIPS, "supported": true },
                { "id": "usb-c-1", "name": "USB-C 1", "connected": true, "model": null, "supported": false },
            ] })
        );
        assert_eq!(desk.asked(), ["hdmi-1", "usb-c-3", "usb-c-1"].map(|id| (id.to_string(), "model")));
    }

    #[test]
    fn the_list_comes_also_when_no_monitor_answers() {
        let desk = Desk::with(&[("usb-c-3", None)]);
        let (status, list) = got("/api/outputs");
        assert_eq!((status, &list["active"], &list["outputs"][0]["id"]), (200, &serde_json::Value::Null, &"usb-c-3".into()));
        desk.now(&[]);
        assert_eq!(got("/api/outputs"), (200, serde_json::json!({ "chosen": null, "active": null, "outputs": [] })));
    }

    #[test]
    fn a_choice_holds_for_the_next_command_until_automatic_again() {
        let desk = Desk::with(&[("usb-c-3", Some(PHILIPS)), ("usb-c-1", Some(PHILIPS))]);
        assert_eq!(in_use(), "usb-c-3");
        let (status, list) = posted("/api/outputs", r#"{"output": "usb-c-1"}"#);
        assert_eq!((status, &list["chosen"], &list["active"]), (200, &"usb-c-1".into(), &"usb-c-1".into()));
        assert_eq!(got("/api/outputs").1, list);
        desk.asked();
        assert_eq!(in_use(), "usb-c-1");
        // The display is asked its model anew: what was known was of the other one.
        assert_eq!(desk.asked()[0], ("usb-c-1".to_string(), "model"));
        // Nothing of the choice is in memory alone: a server that starts again has it.
        *super::KNOWN.lock().unwrap() = None;
        assert_eq!(in_use(), "usb-c-1");
        let (status, list) = posted("/api/outputs", r#"{"output": null}"#);
        assert_eq!((status, &list["chosen"], &list["active"]), (200, &serde_json::Value::Null, &"usb-c-3".into()));
        assert_eq!(in_use(), "usb-c-3");
    }

    #[test]
    fn an_output_that_is_not_listed_is_refused_and_the_choice_stays() {
        let _desk = Desk::with(&[("usb-c-3", Some(PHILIPS)), ("usb-c-1", Some(PHILIPS))]);
        posted("/api/outputs", r#"{"output": "usb-c-1"}"#);
        for wrong in [r#"{"output": "hdmi-9"}"#, r#"{"output": 3}"#, "{}", "nonsense"] {
            assert_eq!(posted("/api/outputs", wrong).0, 400, "{wrong}");
        }
        // The error offers what this caller can send: over HTTP Automatic is null, and "auto" is no output.
        let (status, answer) = posted("/api/outputs", r#"{"output": "auto"}"#);
        assert_eq!((status, &answer["error"]), (400, &"'auto' is not a video output of this computer: usb-c-3, usb-c-1, null".into()));
        assert_eq!(in_use(), "usb-c-1");
    }

    #[test]
    fn a_choice_that_another_program_writes_holds_without_a_restart() {
        let desk = Desk::with(&[("usb-c-3", Some(PHILIPS)), ("usb-c-1", Some(PHILIPS))]);
        assert_eq!(in_use(), "usb-c-3");
        std::fs::write(desk.folder.join("output.json"), r#"{"output": "usb-c-1"}"#).unwrap();
        assert_eq!(in_use(), "usb-c-1");
    }

    #[test]
    fn a_chosen_output_that_does_not_answer_fails_by_name_and_no_other_display_is_asked() {
        let desk = Desk::with(&[("usb-c-3", Some(PHILIPS)), ("usb-c-1", Some(PHILIPS))]);
        posted("/api/outputs", r#"{"output": "usb-c-1"}"#);
        assert_eq!(in_use(), "usb-c-1");
        for gone in [&[("usb-c-3", Some(PHILIPS)), ("usb-c-1", None)][..], &[("usb-c-3", Some(PHILIPS))], &[("usb-c-3", Some(PHILIPS)), ("usb-c-1", Some("OTHER"))]] {
            desk.now(gone);
            // A model is asked only where nothing is known of the display.
            *super::KNOWN.lock().unwrap() = None;
            let answers = [
                got("/api/state"),
                got("/api/settings/brightness"),
                got("/api/values?names=brightness"),
                posted("/api/settings/brightness", r#"{"value": "50"}"#),
                posted("/api/kvm", r#"{"mode": "usb-c"}"#),
                posted("/api/layout", r#"{"mode": "off"}"#),
                posted("/api/switch", r#"{"input": "usb-c"}"#),
            ];
            for (status, answer) in answers {
                assert_eq!(status, 503, "{answer}");
                assert!(answer["error"].as_str().unwrap().contains("USB-C 1"), "{answer}");
            }
            assert!(super::monitor().unwrap_err().to_string().contains("USB-C 1"));
            assert!(super::list(None).unwrap_err().to_string().contains("USB-C 1"));
            assert!(desk.asked().iter().all(|(id, what)| id == "usb-c-1" && *what == "model"));
        }
        // It stays in the list, and Automatic can be chosen again.
        desk.now(&[("usb-c-3", Some(PHILIPS))]);
        let list = got("/api/outputs").1;
        assert_eq!((&list["chosen"], &list["active"]), (&"usb-c-1".into(), &serde_json::Value::Null));
        assert_eq!(list["outputs"][1], serde_json::json!({ "id": "usb-c-1", "name": "USB-C 1", "connected": false, "model": null, "supported": false }));
        assert_eq!(posted("/api/outputs", r#"{"output": null}"#).1["outputs"].as_array().unwrap().len(), 1);
        assert_eq!(in_use(), "usb-c-3");
    }

    #[test]
    fn a_choice_file_that_makes_no_sense_is_named_and_can_be_replaced() {
        let desk = Desk::with(&[("usb-c-3", Some(PHILIPS))]);
        let file = desk.folder.join("output.json");
        std::fs::create_dir_all(&desk.folder).unwrap();
        for nonsense in ["", "nonsense", "[]", "{}", r#"{"output": 3}"#, r#"{"output": "USB C"}"#] {
            std::fs::write(&file, nonsense).unwrap();
            for path in ["/api/state", "/api/outputs"] {
                let (status, answer) = got(path);
                assert_eq!(status, 503, "{nonsense}");
                assert!(answer["error"].as_str().unwrap().contains(file.to_str().unwrap()), "{answer}");
            }
        }
        assert!(desk.asked().is_empty());
        assert_eq!(posted("/api/outputs", r#"{"output": "usb-c-3"}"#).0, 200);
        assert_eq!(in_use(), "usb-c-3");
    }
}
