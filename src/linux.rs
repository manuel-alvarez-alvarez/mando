//! Linux: the I2C buses of the video outputs, `/dev/i2c-*` (module `i2c-dev`).
//! The user needs read and write access to them, as the group `i2c` gives.
//! Run on a Radxa Zero 3W (Armbian, HDMI) on 2026-12-24: see docs/platforms.md.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;

use crate::ddc::{Bus, Ddc};
use crate::monitors::{nothing, recognize, Found};
use crate::outputs::{unusable, Opened, Output};
use crate::profile::Profile;

/// `I2C_SLAVE` of `linux/i2c-dev.h`: the address of the next reads and writes.
const I2C_SLAVE: libc::c_ulong = 0x0703;

struct I2c(File);

impl Bus for I2c {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        let mut bytes = vec![0x51];
        bytes.extend_from_slice(data);
        self.0.write_all(&bytes)
    }
    fn read(&mut self, buf: &mut [u8]) -> io::Result<()> {
        // One read is one I2C transfer: a short one is a failure, not a part.
        match self.0.read(buf)? {
            n if n == buf.len() => Ok(()),
            n => Err(io::Error::other(format!("I2C read gave {n} of {} bytes", buf.len()))),
        }
    }
}

/// This system does not list its outputs yet.
pub fn outputs() -> io::Result<Vec<Output>> {
    Ok(Vec::new())
}

/// The first I2C bus with a display that has a profile: the expected one
/// where it is still there. A bus with nothing at 0x37 refuses the write at
/// once, so those are left for last: the tries of a read on each of them took
/// 3 seconds (run).
pub fn open(expected: Option<&'static Profile>, chosen: Option<&str>) -> io::Result<Opened> {
    if let Some(id) = chosen {
        return Err(unusable(id, "cannot be used: mando does not list the outputs of Linux yet"));
    }
    let mut names: Vec<_> = std::fs::read_dir("/dev")?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("i2c-")))
        .collect();
    names.sort();
    if names.is_empty() {
        return Err(io::Error::other("no /dev/i2c-* device: load the module i2c-dev"));
    }
    let mut denied = false;
    let mut unknown = Vec::new();
    let mut silent = Vec::new();
    let probe = expected.and_then(|profile| profile.find(profile.probe));
    for path in names {
        let file = match OpenOptions::new().read(true).write(true).open(&path) {
            Ok(file) => file,
            Err(error) => {
                denied |= error.kind() == io::ErrorKind::PermissionDenied;
                continue;
            }
        };
        if unsafe { libc::ioctl(file.as_raw_fd(), I2C_SLAVE, 0x37 as libc::c_ulong) } < 0 {
            continue;
        }
        let mut monitor = Ddc(I2c(file));
        if probe.is_some_and(|probe| !monitor.takes(probe)) {
            silent.push(monitor);
            continue;
        }
        match recognize(&mut monitor, expected) {
            Found::Known(profile) => return Ok((Box::new(monitor), profile, None)),
            Found::Unknown(model) => unknown.push(model),
            Found::Silent => {}
        }
    }
    // A monitor that was busy for that one write.
    for mut monitor in silent {
        if let Found::Known(profile) = recognize(&mut monitor, expected) {
            return Ok((Box::new(monitor), profile, None));
        }
    }
    if denied && unknown.is_empty() {
        return Err(io::Error::other("no access to /dev/i2c-*: add the user to the group i2c"));
    }
    Err(nothing(&unknown, "no display answered on its control channel: is its cable in, and the monitor on?"))
}
