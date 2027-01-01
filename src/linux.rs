//! Linux: the I2C buses of the video outputs, `/dev/i2c-*` (module `i2c-dev`).
//! The user needs read and write access to them, as the group `i2c` gives.
//! Run on a Radxa Zero 3W (Armbian, HDMI) on 2026-12-24, before the list of
//! outputs, which was never run on Linux: see docs/platforms.md.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::Path;

use crate::ddc::{Bus, Ddc};
use crate::drm;
use crate::monitors::{nothing, recognize, Found};
use crate::outputs::{Opened, Output};
use crate::profile::{Link, Profile};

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

const SYS: &str = "/sys/class/drm";

/// The names of the I2C devices, `i2c-5`, in the order Automatic tries them.
fn buses() -> io::Result<Vec<String>> {
    let mut names: Vec<_> = std::fs::read_dir("/dev")?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("i2c-"))
        .collect();
    names.sort();
    Ok(names)
}

/// The device of a bus, set to the address of a monitor's control channel.
/// None where the bus takes no address.
fn device(bus: &str) -> io::Result<Option<Ddc<I2c>>> {
    let file = OpenOptions::new().read(true).write(true).open(Path::new("/dev").join(bus))?;
    if unsafe { libc::ioctl(file.as_raw_fd(), I2C_SLAVE, 0x37 as libc::c_ulong) } < 0 {
        return Ok(None);
    }
    Ok(Some(Ddc(I2c(file))))
}

fn link(bus: &str) -> io::Result<Option<Box<dyn Link>>> {
    Ok(device(bus)?.map(|monitor| Box::new(monitor) as Box<dyn Link>))
}

/// The connectors, and the monitors on a bus with no known connector.
pub fn outputs() -> io::Result<Vec<Output>> {
    Ok(drm::outputs(Path::new(SYS), &buses()?, &mut link))
}

/// The display on the chosen output. Without a choice the first I2C bus with
/// a display that has a profile: the expected one where it is still there. A
/// bus with nothing at 0x37 refuses the write at once, so those are left for
/// last: the tries of a read on each of them took 3 seconds (run).
pub fn open(expected: Option<&'static Profile>, chosen: Option<&str>) -> io::Result<Opened> {
    let names = buses()?;
    if let Some(id) = chosen {
        return drm::chosen(Path::new(SYS), &names, id, expected, &mut link);
    }
    if names.is_empty() {
        return Err(io::Error::other(drm::NO_DEVICE));
    }
    let mut denied = false;
    let mut unknown = Vec::new();
    let mut silent = Vec::new();
    let probe = expected.and_then(|profile| profile.find(profile.probe));
    let found = |monitor: Ddc<I2c>, profile, bus: &str| -> Opened { (Box::new(monitor), profile, Some(drm::id_of(Path::new(SYS), bus))) };
    for bus in names {
        let mut monitor = match device(&bus) {
            Ok(Some(monitor)) => monitor,
            Ok(None) => continue,
            Err(error) => {
                denied |= error.kind() == io::ErrorKind::PermissionDenied;
                continue;
            }
        };
        if probe.is_some_and(|probe| !monitor.takes(probe)) {
            silent.push((bus, monitor));
            continue;
        }
        match recognize(&mut monitor, expected) {
            Found::Known(profile) => return Ok(found(monitor, profile, &bus)),
            Found::Unknown(model) => unknown.push(model),
            Found::Silent => {}
        }
    }
    // A monitor that was busy for that one write.
    for (bus, mut monitor) in silent {
        if let Found::Known(profile) = recognize(&mut monitor, expected) {
            return Ok(found(monitor, profile, &bus));
        }
    }
    if denied && unknown.is_empty() {
        return Err(io::Error::other(drm::DENIED));
    }
    Err(nothing(&unknown, "no display answered on its control channel: is its cable in, and the monitor on?"))
}
