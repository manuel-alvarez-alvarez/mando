//! Windows. The standard monitor interface of Windows reads and writes the
//! standard settings, and cannot send a private command of the maker. A
//! private setting goes through the local service of the Philips program
//! (Evnia Precision Center), a SignalR hub on `ws://127.0.0.1:<port>/EvniaHub`,
//! with the command that its own page sends, for example
//! `PHL_SetOSD("EXT_OP_E2A0_15_KVM", value)`. That program must be running,
//! and a private setting cannot be read. Whether the service takes the value
//! of the monitor as it is, for every setting, is not known.
//! Compiled and not yet run on a real machine.

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::ptr::null_mut;
use std::time::Duration;

use serde_json::{json, Value};
use tungstenite::Message;
use windows_sys::Win32::Devices::Display::{
    CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, GetCapabilitiesStringLength, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, SetVCPFeature, PHYSICAL_MONITOR,
};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HANDLE, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

use crate::monitors::{nothing, recognize, Found, ALL};
use crate::outputs::{unusable, Opened, Output};
use crate::profile::{Link, Profile};
use crate::settings::{Code, Setting};

/// The Philips program starts its service on 10010, or on the next free port.
const PORTS: std::ops::RangeInclusive<u16> = 10010..=10019;
/// The end of a SignalR message in the JSON protocol.
const END: char = '\u{1e}';

struct Windows;

fn invoke(target: &str, arguments: Value) -> io::Result<()> {
    for port in PORTS {
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_millis(300)) else {
            continue;
        };
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let Ok((mut socket, _)) = tungstenite::client(format!("ws://127.0.0.1:{port}/EvniaHub"), stream) else {
            continue;
        };
        let send = |socket: &mut tungstenite::WebSocket<TcpStream>, value: Value| {
            socket.send(Message::Text(format!("{value}{END}").into())).map_err(io::Error::other)
        };
        send(&mut socket, json!({"protocol": "json", "version": 1}))?;
        send(&mut socket, json!({"type": 1, "invocationId": "1", "target": target, "arguments": arguments}))?;
        // The answer comes after the handshake reply and any notice of the service.
        for _ in 0..50 {
            let Message::Text(text) = socket.read().map_err(io::Error::other)? else {
                continue;
            };
            for part in text.split(END).filter(|part| !part.is_empty()) {
                let Ok(message) = serde_json::from_str::<Value>(part) else {
                    continue;
                };
                if message["type"] == 3 && message["invocationId"] == "1" {
                    return match message.get("error") {
                        Some(error) => Err(io::Error::other(format!("the Philips service refused: {error}"))),
                        None => Ok(()),
                    };
                }
                if let Some(error) = message.get("error") {
                    return Err(io::Error::other(format!("the Philips service refused: {error}")));
                }
            }
        }
        return Err(io::Error::other("the Philips service did not answer the command"));
    }
    Err(io::Error::other(
        "the service of the Philips program (Evnia Precision Center) is not running on this computer",
    ))
}

unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    (*(list as *mut Vec<HMONITOR>)).push(monitor);
    1
}

/// The first physical monitor for which `action` succeeds.
fn first_monitor<T>(action: impl Fn(HANDLE) -> Option<T>) -> io::Result<T> {
    let mut monitors: Vec<HMONITOR> = Vec::new();
    unsafe {
        EnumDisplayMonitors(null_mut(), std::ptr::null(), Some(collect), &mut monitors as *mut _ as LPARAM);
        for monitor in monitors {
            let mut count = 0u32;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count) == 0 || count == 0 {
                continue;
            }
            let mut physical: Vec<PHYSICAL_MONITOR> = vec![std::mem::zeroed(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(monitor, count, physical.as_mut_ptr()) == 0 {
                continue;
            }
            let result = physical.iter().find_map(|one| action(one.hPhysicalMonitor));
            DestroyPhysicalMonitors(count, physical.as_ptr());
            if let Some(value) = result {
                return Ok(value);
            }
        }
    }
    Err(io::Error::other("no monitor answered on its control channel"))
}

impl Link for Windows {
    fn get(&mut self, setting: &Setting) -> io::Result<(u16, u16)> {
        let Code::Vcp(code) = setting.code else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("Windows cannot read {}: it is a private setting of the maker", setting.name),
            ));
        };
        first_monitor(|handle| {
            let (mut current, mut maximum) = (0u32, 0u32);
            let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(handle, code, null_mut(), &mut current, &mut maximum) };
            (ok != 0).then_some((maximum as u16, current as u16))
        })
    }
    fn set(&mut self, setting: &Setting, value: u16) -> io::Result<()> {
        match setting.code {
            Code::Vcp(code) => {
                first_monitor(|handle| (unsafe { SetVCPFeature(handle, code, value as u32) } != 0).then_some(()))
            }
            Code::Tpv(_) => invoke("PHL_SetOSD", json!([setting.philips, value])),
        }
    }
    /// Windows asks the whole capability string itself, which takes some seconds.
    fn model(&mut self) -> Option<String> {
        first_monitor(|handle| {
            let mut length = 0u32;
            if unsafe { GetCapabilitiesStringLength(handle, &mut length) } == 0 || length == 0 {
                return None;
            }
            let mut said = vec![0u8; length as usize];
            if unsafe { CapabilitiesRequestAndCapabilitiesReply(handle, said.as_mut_ptr(), length) } == 0 {
                return None;
            }
            crate::monitors::model_in(&String::from_utf8_lossy(&said)).map(str::to_string)
        })
        .ok()
    }
}

/// This system does not list its outputs yet.
pub fn outputs() -> io::Result<Vec<Output>> {
    Ok(Vec::new())
}

/// The monitor, and its profile by the model it names. Where Windows cannot
/// read the model, the first profile is taken, as before there were profiles:
/// nothing of this file has run on a real machine.
pub fn open(expected: Option<&'static Profile>, chosen: Option<&str>) -> io::Result<Opened> {
    if let Some(id) = chosen {
        return Err(unusable(id, "cannot be used: mando does not list the outputs of Windows yet"));
    }
    let mut monitor = Windows;
    if let Some(profile) = expected {
        return Ok((Box::new(monitor), profile, None));
    }
    match recognize(&mut monitor, None) {
        Found::Known(profile) => Ok((Box::new(monitor), profile, None)),
        Found::Unknown(model) => Err(nothing(&[model], "")),
        Found::Silent => Ok((Box::new(monitor), ALL[0], None)),
    }
}
