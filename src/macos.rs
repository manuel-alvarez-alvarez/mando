//! Apple silicon: the I2C of an external display, through the private
//! `IOAVService` of IOKit. An Intel Mac has no such service.

use std::ffi::{c_char, c_void};
use std::io;

use crate::ddc::{Bus, Ddc};
use crate::monitors::{nothing, recognize, Found};
use crate::profile::{Link, Profile};

type Ref = *const c_void;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(port: u32, matching: *mut c_void, iterator: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IORegistryEntryCreateCFProperty(entry: u32, key: Ref, allocator: Ref, options: u32) -> Ref;
    fn IOAVServiceCreateWithService(allocator: Ref, service: u32) -> Ref;
    fn IOAVServiceReadI2C(service: Ref, chip: u32, offset: u32, buf: *mut u8, len: u32) -> i32;
    fn IOAVServiceWriteI2C(service: Ref, chip: u32, offset: u32, buf: *const u8, len: u32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFEqual(a: Ref, b: Ref) -> u8;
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

/// The first external display with a profile: the expected one where it is
/// still there.
pub fn open(expected: Option<&'static Profile>) -> io::Result<(Box<dyn Link>, &'static Profile)> {
    let mut unknown = Vec::new();
    let mut iterator = 0u32;
    let mut found = None;
    unsafe {
        let key = CFStringCreateWithCString(std::ptr::null(), c"Location".as_ptr(), UTF8);
        let external = CFStringCreateWithCString(std::ptr::null(), c"External".as_ptr(), UTF8);
        if IOServiceGetMatchingServices(0, IOServiceMatching(c"DCPAVServiceProxy".as_ptr()), &mut iterator) == 0 {
            loop {
                let service = IOIteratorNext(iterator);
                if service == 0 {
                    break;
                }
                let location = IORegistryEntryCreateCFProperty(service, key, std::ptr::null(), 0);
                if found.is_none() && !location.is_null() && CFEqual(location, external) != 0 {
                    let av = IOAVServiceCreateWithService(std::ptr::null(), service);
                    if !av.is_null() {
                        let mut monitor = Ddc(Av(av));
                        match recognize(&mut monitor, expected) {
                            Found::Known(profile) => found = Some((monitor, profile)),
                            Found::Unknown(model) => unknown.push(model),
                            Found::Silent => {}
                        }
                    }
                }
                if !location.is_null() {
                    CFRelease(location);
                }
                IOObjectRelease(service);
            }
            IOObjectRelease(iterator);
        }
        CFRelease(key);
        CFRelease(external);
    }
    match found {
        Some((monitor, profile)) => Ok((Box::new(monitor), profile)),
        None => Err(nothing(&unknown, "no external display answered on its control channel: is the monitor showing this computer?")),
    }
}
