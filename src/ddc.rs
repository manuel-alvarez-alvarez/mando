//! The commands of the monitor on its video control channel (DDC/CI).
//!
//! A private setting of the maker (TPV) has a code after `E2 A0`. The bytes
//! come from the Philips program for Windows and were checked on a 49M2C8900
//! with the KVM, code `15`: a read is `01 E2 A0 15`, a write is
//! `03 E2 A0 15 <value high> <value low>`, and the reply has the form of a
//! standard reply for the code `E2`.

use std::io;
use std::thread::sleep;
use std::time::Duration;

use crate::profile::Link;
use crate::settings::{Code, Setting};

/// One I2C link to a monitor, at the DDC address 0x37.
pub trait Bus {
    /// Sends the bytes that follow the source address 0x51.
    fn write(&mut self, data: &[u8]) -> io::Result<()>;
    /// Reads a reply into `buf`, from its first byte 0x6E.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<()>;
}

/// The two bytes that open a private command of the maker.
const TPV: [u8; 2] = [0xE2, 0xA0];
/// The monitor needs 40 ms to prepare a reply (DDC/CI 1.1); 60 ms was
/// reliable on the 49M2C8900, 40 ms mixed replies up.
const REPLY_WAIT: Duration = Duration::from_millis(60);
/// A write needs 50 ms before the next command (DDC/CI 1.1).
const WRITE_WAIT: Duration = Duration::from_millis(100);

/// The payload that reads a code, and the code that its reply names.
pub fn read_payload(code: Code) -> (Vec<u8>, u8) {
    match code {
        Code::Vcp(code) => (vec![0x01, code], code),
        Code::Tpv(code) => (vec![0x01, TPV[0], TPV[1], code], TPV[0]),
    }
}

/// The payload that writes a value to a code.
pub fn write_payload(code: Code, value: u16) -> Vec<u8> {
    let [high, low] = value.to_be_bytes();
    match code {
        Code::Vcp(code) => vec![0x03, code, high, low],
        Code::Tpv(code) => vec![0x03, TPV[0], TPV[1], code, high, low],
    }
}

/// The length byte, the payload and the checksum of a command.
pub fn frame(payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x80 | payload.len() as u8];
    bytes.extend_from_slice(payload);
    let sum = bytes.iter().fold(0x6E ^ 0x51, |a, b| a ^ b);
    bytes.push(sum);
    bytes
}

/// The maximum and the current value of a reply for `code`.
pub fn parse_reply(buf: &[u8], code: u8) -> Option<(u16, u16)> {
    if buf.len() < 11 || buf[..4] != [0x6E, 0x88, 0x02, 0x00] || buf[4] != code {
        return None;
    }
    if buf[..10].iter().fold(0x50, |a, b| a ^ b) != buf[10] {
        return None;
    }
    Some((u16::from_be_bytes([buf[6], buf[7]]), u16::from_be_bytes([buf[8], buf[9]])))
}

/// The text in one piece of the capability string, the reply to a request at
/// `offset`: `6E`, the length, `E3`, the offset, the text, the checksum.
pub fn parse_capabilities(buf: &[u8], offset: u16) -> Option<&[u8]> {
    let length = usize::from(*buf.get(1)? & 0x7F);
    if buf[0] != 0x6E || buf[1] & 0x80 == 0 || length < 3 || buf.len() < length + 3 {
        return None;
    }
    if buf[2] != 0xE3 || buf[3..5] != offset.to_be_bytes() {
        return None;
    }
    if buf[..length + 2].iter().fold(0x50, |a, b| a ^ b) != buf[length + 2] {
        return None;
    }
    Some(&buf[5..length + 2])
}

pub struct Ddc<B: Bus>(pub B);

#[cfg(target_os = "linux")]
impl<B: Bus> Ddc<B> {
    /// Whether anything on the bus takes a read command at all. Its reply, if
    /// any, is read and dropped, so that it is not taken for the next one.
    pub fn takes(&mut self, setting: &Setting) -> bool {
        let taken = self.0.write(&frame(&read_payload(setting.code).0)).is_ok();
        sleep(REPLY_WAIT);
        let _ = self.0.read(&mut [0u8; 11]);
        sleep(WRITE_WAIT);
        taken
    }
}

impl<B: Bus> Link for Ddc<B> {
    fn get(&mut self, setting: &Setting) -> io::Result<(u16, u16)> {
        let (payload, code) = read_payload(setting.code);
        // Five tries: a reply to an earlier command can still be in the monitor.
        // Each try waits longer: another program that talks to the monitor
        // (run: a second copy of this one) takes its replies for a while.
        for attempt in 0..5u32 {
            let mut reply = [0u8; 11];
            if self.0.write(&frame(&payload)).is_ok() {
                sleep(REPLY_WAIT);
                if self.0.read(&mut reply).is_ok() {
                    if let Some(values) = parse_reply(&reply, code) {
                        return Ok(values);
                    }
                }
            }
            sleep(WRITE_WAIT * (1 << attempt));
        }
        Err(io::Error::other(format!("the monitor did not answer for {}", setting.name)))
    }

    fn set(&mut self, setting: &Setting, value: u16) -> io::Result<()> {
        self.0.write(&frame(&write_payload(setting.code, value)))?;
        sleep(WRITE_WAIT);
        Ok(())
    }

    /// The start of the capability string, piece by piece, until the model
    /// is whole. The request is the standard one (`F3` and an offset), the
    /// one that read the Philips profile's `evidence/capabilities.txt`. A bus that refuses the
    /// write has no display: no second try there.
    fn model(&mut self) -> Option<String> {
        let mut said = Vec::new();
        let mut misses = 0;
        // The model is among the first words: 5 pieces of 32 bytes at most.
        while said.len() < 160 && misses < 4 {
            let [high, low] = (said.len() as u16).to_be_bytes();
            let mut reply = [0u8; 38];
            if self.0.write(&frame(&[0xF3, high, low])).is_err() {
                return None;
            }
            sleep(REPLY_WAIT);
            let piece = self.0.read(&mut reply).ok().and_then(|()| parse_capabilities(&reply, said.len() as u16));
            sleep(WRITE_WAIT);
            match piece {
                // An empty piece is the end of the string.
                Some([]) => break,
                Some(piece) => said.extend_from_slice(piece),
                None => misses += 1,
            }
            if let Some(model) = crate::monitors::model_in(&String::from_utf8_lossy(&said)) {
                return Some(model.to_string());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_of_a_kvm_read_has_its_checksum() {
        // 6E^51 = 3F; 3F^84 = BB; ^01 = BA; ^E2 = 58; ^A0 = F8; ^15 = ED.
        assert_eq!(frame(&[0x01, 0xE2, 0xA0, 0x15]), [0x84, 0x01, 0xE2, 0xA0, 0x15, 0xED]);
    }

    #[test]
    fn the_kvm_commands_are_the_ones_run_on_the_monitor() {
        let kvm = crate::monitors::philips_49m2c8900::table::find(crate::monitors::philips_49m2c8900::table::KVM).unwrap();
        assert_eq!(read_payload(kvm.code), (vec![0x01, 0xE2, 0xA0, 0x15], 0xE2));
        assert_eq!(write_payload(kvm.code, 2), [0x03, 0xE2, 0xA0, 0x15, 0x00, 0x02]);
        assert_eq!(write_payload(Code::Vcp(0x60), 0x0F), [0x03, 0x60, 0x00, 0x0F]);
    }

    #[test]
    fn a_reply_recorded_from_the_monitor_gives_its_value() {
        let reply = [0x6E, 0x88, 0x02, 0x00, 0xE2, 0x01, 0x00, 0x02, 0x00, 0x01, 0x54];
        assert_eq!(parse_reply(&reply, 0xE2), Some((2, 1)));
    }

    #[test]
    fn a_reply_for_another_code_or_with_a_bad_checksum_is_refused() {
        let reply = [0x6E, 0x88, 0x02, 0x00, 0xE2, 0x01, 0x00, 0x02, 0x00, 0x01, 0x54];
        assert_eq!(parse_reply(&reply, 0x60), None);
        let mut bad = reply;
        bad[9] = 0x02;
        assert_eq!(parse_reply(&bad, 0xE2), None);
    }

    #[test]
    fn a_piece_of_the_capability_string_gives_its_text() {
        // The request at offset 0, and a reply made by the rule: 3 bytes of
        // header and "(prot" under the checksum.
        assert_eq!(frame(&[0xF3, 0x00, 0x00]), [0x83, 0xF3, 0x00, 0x00, 0x4F]);
        let mut reply = vec![0x6E, 0x80 | 8, 0xE3, 0x00, 0x00];
        reply.extend_from_slice(b"(prot");
        reply.push(reply.iter().fold(0x50, |a, b| a ^ b));
        reply.resize(38, 0);
        assert_eq!(parse_capabilities(&reply, 0), Some(&b"(prot"[..]));
        // A piece for another offset, and one with a bad checksum, are refused.
        assert_eq!(parse_capabilities(&reply, 32), None);
        reply[6] ^= 1;
        assert_eq!(parse_capabilities(&reply, 0), None);
        // The end: a reply with no text.
        let mut end = vec![0x6E, 0x83, 0xE3, 0x00, 0x20];
        end.push(end.iter().fold(0x50, |a, b| a ^ b));
        assert_eq!(parse_capabilities(&end, 32), Some(&b""[..]));
    }
}
