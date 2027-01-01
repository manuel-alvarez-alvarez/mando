//! Windows. The standard monitor interface of Windows reads and writes the
//! standard settings, and cannot send a private command of the maker. A
//! private setting goes through the local service of the Philips program
//! (Evnia Precision Center), a SignalR hub on `ws://127.0.0.1:<port>/EvniaHub`,
//! with the command that its own page sends, for example
//! `PHL_SetOSD("EXT_OP_E2A0_15_KVM", value)`. That program must be running,
//! and a private setting cannot be read. Whether the service takes the value
//! of the monitor as it is, for every setting, is not known.
//! The outputs are the physical monitors; their names and the choice among
//! them are in `outputs.rs`, where tests reach them.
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
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW};

use crate::outputs::{by_device, listed, opened_or_all, Opened, Output};
use crate::profile::{Link, Profile};
use crate::settings::{Code, Setting};

/// The Philips program starts its service on 10010, or on the next free port.
const PORTS: std::ops::RangeInclusive<u16> = 10010..=10019;
/// The end of a SignalR message in the JSON protocol.
const END: char = '\u{1e}';

/// The channel to some physical monitors: the chosen one alone, or all of them.
struct Windows(Vec<Physical>);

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

/// A handle to one physical monitor, closed when it is dropped.
struct Physical(PHYSICAL_MONITOR);

impl Drop for Physical {
    fn drop(&mut self) {
        unsafe { DestroyPhysicalMonitors(1, &self.0) };
    }
}

/// The physical monitors behind one Windows display.
fn physical(display: HMONITOR) -> Vec<Physical> {
    let mut count = 0u32;
    unsafe {
        if GetNumberOfPhysicalMonitorsFromHMONITOR(display, &mut count) == 0 || count == 0 {
            return Vec::new();
        }
        let mut monitors: Vec<PHYSICAL_MONITOR> = vec![std::mem::zeroed(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(display, count, monitors.as_mut_ptr()) == 0 {
            return Vec::new();
        }
        monitors.into_iter().map(Physical).collect()
    }
}

/// The device name of a Windows display, `\\.\DISPLAY1`; empty where Windows
/// does not give it.
fn device(display: HMONITOR) -> String {
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(display, (&raw mut info).cast()) } == 0 {
        return String::new();
    }
    let length = info.szDevice.iter().position(|one| *one == 0).unwrap_or(info.szDevice.len());
    String::from_utf16_lossy(&info.szDevice[..length])
}

/// The physical monitors, each with the `id` of its output. Nothing is sent to
/// any of them here.
fn monitors() -> Vec<(String, Physical)> {
    let mut displays: Vec<HMONITOR> = Vec::new();
    unsafe {
        EnumDisplayMonitors(null_mut(), std::ptr::null(), Some(collect), &mut displays as *mut _ as LPARAM);
    }
    by_device(displays.into_iter().map(|display| (device(display), physical(display))).collect())
}

fn link(monitors: Vec<Physical>) -> Box<dyn Link> {
    Box::new(Windows(monitors))
}

impl Windows {
    /// The first of these monitors for which `action` succeeds.
    fn first<T>(&self, action: impl Fn(HANDLE) -> Option<T>) -> io::Result<T> {
        self.0.iter().find_map(|one| action(one.0.hPhysicalMonitor)).ok_or_else(|| io::Error::other("no monitor answered on its control channel"))
    }
}

impl Link for Windows {
    fn get(&mut self, setting: &Setting) -> io::Result<(u16, u16)> {
        let Code::Vcp(code) = setting.code else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("Windows cannot read {}: it is a private setting of the maker", setting.name),
            ));
        };
        self.first(|handle| {
            let (mut current, mut maximum) = (0u32, 0u32);
            let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(handle, code, null_mut(), &mut current, &mut maximum) };
            (ok != 0).then_some((maximum as u16, current as u16))
        })
    }
    fn set(&mut self, setting: &Setting, value: u16) -> io::Result<()> {
        match setting.code {
            Code::Vcp(code) => {
                self.first(|handle| (unsafe { SetVCPFeature(handle, code, value as u32) } != 0).then_some(()))
            }
            Code::Tpv(_) => invoke("PHL_SetOSD", json!([setting.philips, value])),
        }
    }
    /// Windows asks the whole capability string itself, which takes some seconds.
    fn model(&mut self) -> Option<String> {
        self.first(|handle| {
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

/// The physical monitors, each asked its model.
pub fn outputs() -> io::Result<Vec<Output>> {
    Ok(listed(monitors().into_iter().map(|(id, one)| (id, link(vec![one]))).collect()))
}

/// The monitor on the chosen output, or without a choice every monitor, each
/// command going to the first that answers. Private settings go to the Philips
/// service, whatever the choice.
pub fn open(expected: Option<&'static Profile>, chosen: Option<&str>) -> io::Result<Opened> {
    opened_or_all(monitors(), link, expected, chosen)
}
