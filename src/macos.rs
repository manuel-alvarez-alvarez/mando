//! Apple silicon: the I2C of an external display, through the private
//! `IOAVService` of IOKit. An Intel Mac has no such service.

use std::ffi::{c_char, c_void, CStr};
use std::io;

use crate::ddc::{Bus, Ddc};
use crate::outputs::{listed, opened, Display, Opened, Output};
use crate::profile::Profile;

type Ref = *const c_void;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(port: u32, matching: *mut c_void, iterator: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IORegistryEntrySearchCFProperty(entry: u32, plane: *const c_char, key: Ref, allocator: Ref, options: u32) -> Ref;
    fn IOAVServiceCreateWithService(allocator: Ref, service: u32) -> Ref;
    fn IOAVServiceReadI2C(service: Ref, chip: u32, offset: u32, buf: *mut u8, len: u32) -> i32;
    fn IOAVServiceWriteI2C(service: Ref, chip: u32, offset: u32, buf: *const u8, len: u32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFStringGetCString(text: Ref, buf: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFDataGetLength(data: Ref) -> isize;
    fn CFDataGetBytePtr(data: Ref) -> *const u8;
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    fn CFGetTypeID(object: Ref) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFDataGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFRelease(object: Ref);
}

const UTF8: u32 = 0x0800_0100;

struct Av(Ref);

impl Drop for Av {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

impl Bus for Av {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        match unsafe { IOAVServiceWriteI2C(self.0, 0x37, 0x51, data.as_ptr(), data.len() as u32) } {
            0 => Ok(()),
            code => Err(io::Error::other(format!("I2C write failed: {code:#x}"))),
        }
    }
    fn read(&mut self, buf: &mut [u8]) -> io::Result<()> {
        match unsafe { IOAVServiceReadI2C(self.0, 0x37, 0x51, buf.as_mut_ptr(), buf.len() as u32) } {
            0 => Ok(()),
            code => Err(io::Error::other(format!("I2C read failed: {code:#x}"))),
        }
    }
}

/// An object of Core Foundation that is ours to release.
struct Owned(Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

fn key(text: &CStr) -> Owned {
    Owned(unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) })
}

/// The text of a string of Core Foundation; none for anything else.
fn text(object: Ref) -> Option<String> {
    let mut buf = [0u8; 128];
    unsafe {
        if object.is_null() || CFGetTypeID(object) != CFStringGetTypeID() || CFStringGetCString(object, buf.as_mut_ptr().cast(), buf.len() as isize, UTF8) == 0 {
            return None;
        }
    }
    CStr::from_bytes_until_nul(&buf).ok()?.to_str().ok().map(str::to_string)
}

/// An entry of the registry of IOKit. It is only read.
struct Entry(u32);

impl Drop for Entry {
    fn drop(&mut self) {
        unsafe { IOObjectRelease(self.0) };
    }
}

impl Entry {
    fn all(class: &CStr) -> Vec<Entry> {
        let mut iterator = 0u32;
        // The matching dictionary is released by the call.
        if unsafe { IOServiceGetMatchingServices(0, IOServiceMatching(class.as_ptr()), &mut iterator) } != 0 {
            return Vec::new();
        }
        let iterator = Entry(iterator);
        std::iter::from_fn(|| Some(unsafe { IOIteratorNext(iterator.0) }).filter(|entry| *entry != 0).map(Entry)).collect()
    }
    /// A property of this entry, or of the nearest one above that has it.
    fn property(&self, name: &CStr) -> Option<Owned> {
        // kIORegistryIterateRecursively | kIORegistryIterateParents
        let found = unsafe { IORegistryEntrySearchCFProperty(self.0, c"IOService".as_ptr(), key(name).0, std::ptr::null(), 3) };
        (!found.is_null()).then_some(Owned(found))
    }
    fn text(&self, name: &CStr) -> Option<String> {
        text(self.property(name)?.0)
    }
    /// A number that the device tree gives, as four bytes.
    fn number(&self, name: &CStr) -> Option<u32> {
        let data = self.property(name)?;
        unsafe {
            if CFGetTypeID(data.0) != CFDataGetTypeID() || CFDataGetLength(data.0) != 4 {
                return None;
            }
            Some(u32::from_le_bytes(CFDataGetBytePtr(data.0).cast::<[u8; 4]>().read_unaligned()))
        }
    }
}

/// The address of a display controller (`DCPEXT0`) on the crossbar that
/// joins the controllers to the connectors, for example `0.2.0`: its second
/// number is the end of the crossbar, its third the channel there.
fn address(crossbar: &Entry, role: &str) -> Option<(u32, u32)> {
    let mapping = crossbar.property(c"ConnectionMapping")?;
    let (role_key, address_key) = (key(c"role"), key(c"Address"));
    unsafe {
        if CFGetTypeID(mapping.0) != CFArrayGetTypeID() {
            return None;
        }
        for index in 0..CFArrayGetCount(mapping.0) {
            let one = CFArrayGetValueAtIndex(mapping.0, index);
            if CFGetTypeID(one) == CFDictionaryGetTypeID() && text(CFDictionaryGetValue(one, role_key.0)).as_deref() == Some(role) {
                return place(&text(CFDictionaryGetValue(one, address_key.0))?);
            }
        }
    }
    None
}

fn place(address: &str) -> Option<(u32, u32)> {
    let numbers: Vec<u32> = address.split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    match numbers[..] {
        [_, end, channel] => Some((end, channel)),
        _ => None,
    }
}

/// The `id` of a connector, from the kind and the number the registry gives
/// it. A dock can have several displays on one connector, on its later channels.
fn connector(kind: u32, number: u32, channel: u32) -> Option<String> {
    let kind = match kind {
        2 => "usb-c",
        6 => "hdmi",
        _ => return None,
    };
    Some(if channel == 0 { format!("{kind}-{number}") } else { format!("{kind}-{number}-{}", channel + 1) })
}

/// The connector a display is on. None where this Mac does not say it.
fn connector_of(role: &str) -> Option<String> {
    Entry::all(c"AppleDisplayConnectionManager").iter().find_map(|crossbar| {
        let (end, channel) = address(crossbar, role)?;
        let handle = crossbar.number(c"AAPL,phandle")?;
        let port = Entry::all(c"IODPPortService").into_iter().find(|port| port.number(c"dp-switch-parent") == Some(handle) && port.number(c"dp-switch-dfp-endpoint") == Some(end))?;
        connector(port.number(c"port-type")?, port.number(c"port-number")?, channel)
    })
}

/// The external displays, each with its channel, in the order of the system.
/// Nothing is sent to any of them here.
fn displays() -> Vec<Display> {
    let mut displays: Vec<Display> = Vec::new();
    for (index, service) in Entry::all(c"DCPAVServiceProxy").iter().enumerate() {
        if service.text(c"Location").as_deref() != Some("External") {
            continue;
        }
        let av = unsafe { IOAVServiceCreateWithService(std::ptr::null(), service.0) };
        if av.is_null() {
            continue;
        }
        let role = service.text(c"role");
        let number = role.as_deref().and_then(|role| role.strip_prefix("DCPEXT")?.parse::<usize>().ok()).unwrap_or(index);
        let mut id = role.as_deref().and_then(connector_of).unwrap_or_else(|| format!("display-{}", number + 1));
        // Two displays never share an `id`: a command for one could reach the other.
        while displays.iter().any(|(other, _)| *other == id) {
            id.push_str("-2");
        }
        displays.push((id, Box::new(Ddc(Av(av)))));
    }
    displays
}

/// The external displays, each asked its model.
pub fn outputs() -> io::Result<Vec<Output>> {
    Ok(listed(displays()))
}

/// The display on the chosen output, or the first external one with a profile.
pub fn open(expected: Option<&'static Profile>, chosen: Option<&str>) -> io::Result<Opened> {
    opened(displays(), expected, chosen)
}

#[cfg(test)]
mod tests {
    use super::{connector, place};

    #[test]
    fn a_connector_is_named_from_what_the_registry_says() {
        // Read on a MacBook Pro (M4 Max) with the monitor on its third USB-C port.
        assert_eq!(place("0.2.0"), Some((2, 0)));
        assert_eq!(connector(2, 3, 0).as_deref(), Some("usb-c-3"));
        assert_eq!(connector(6, 1, 0).as_deref(), Some("hdmi-1"));
        assert_eq!(connector(2, 3, 1).as_deref(), Some("usb-c-3-2"));
        // What is not known is not guessed.
        assert_eq!(connector(17, 1, 0), None);
        assert_eq!((place("0.2"), place("a.b.c"), place("")), (None, None, None));
    }
}
