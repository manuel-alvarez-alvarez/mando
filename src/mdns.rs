//! The name `mando.local` on the local network, whatever this computer is
//! called: a small answerer of multicast DNS. It answers questions for that
//! one name with the address of this computer that faces the asker, and
//! nothing else: it does not probe, announce or defend the name. Two
//! computers that both serve the page both answer. The addresses come from
//! `addresses.rs`, which follows them while the program runs.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::{Arc, Mutex};

use socket2::{Domain, Protocol, Socket, Type};

/// The name, without `.local`.
pub const NAME: &str = "mando";

const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
pub const PORT: u16 = 5353;
const A: u16 = 1;
#[cfg(test)]
const AAAA: u16 = 28;
const NSEC: u16 = 47;
const ANY: u16 = 255;

/// How long an asker keeps the answer, in seconds. Longer than the two
/// minutes usual for the name of a computer: on a Wi-Fi that loses the
/// packets sent to everyone, each question may go unheard, so the fewer
/// are needed the better. The price: an address that changed is known
/// that much later by a device that does not ask again when it fails.
const KEPT: u32 = 75 * 60;
/// The same for an asker that is no multicast DNS program, which is to
/// keep its answer for a short time.
const KEPT_DIRECT: u32 = 120;
/// In the class of a question: the answer may come to the asker alone.
const TO_ME: u16 = 0x8000;

/// A name at `at` in a packet, in lower case with dots, and where the
/// reading goes on. A name may end in a pointer to an earlier one.
fn name(packet: &[u8], mut at: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut after = None;
    for _ in 0..32 {
        let length = *packet.get(at)? as usize;
        if length == 0 {
            return Some((labels.join("."), after.unwrap_or(at + 1)));
        }
        if length & 0xC0 == 0xC0 {
            after.get_or_insert(at + 2);
            at = (length & 0x3F) << 8 | *packet.get(at + 1)? as usize;
            continue;
        }
        let label = packet.get(at + 1..at + 1 + length)?;
        labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
        at += 1 + length;
    }
    None
}

/// The kinds of record that a packet asks of this name, whether any of
/// those questions takes an answer for the asker alone, and where the
/// questions end. None for what is no question.
fn asked(packet: &[u8]) -> Option<(Vec<u16>, bool, usize)> {
    let word = |at: usize| Some(u16::from_be_bytes([*packet.get(at)?, *packet.get(at + 1)?]));
    // An answer, of this program or of another.
    if word(2)? & 0x8000 != 0 {
        return None;
    }
    let mut kinds = Vec::new();
    let mut to_asker = false;
    let mut at = 12;
    for _ in 0..word(4)? {
        let (asked, next) = name(packet, at)?;
        if asked == format!("{NAME}.local") {
            kinds.push(word(next)?);
            to_asker |= word(next + 2)? & TO_ME != 0;
        }
        at = next + 4;
    }
    (at <= packet.len()).then_some((kinds, to_asker, at))
}

/// The answer: the address, and that the name has no other kind of record,
/// so that who asked for an IPv6 address does not wait for one. `direct`
/// is for an asker that is no multicast DNS program: it gets its own
/// question back with the answer.
fn answer(question: &[u8], kinds: &[u16], end: usize, own: Ipv4Addr, direct: bool) -> Vec<u8> {
    let mut own_name = Vec::new();
    for label in [NAME, "local"] {
        own_name.push(label.len() as u8);
        own_name.extend(label.bytes());
    }
    own_name.push(0);
    // The upper bit of the class: forget what was known of this name before.
    let class: u16 = if direct { 1 } else { 0x8001 };
    let record = |kind: u16, data: &[u8]| {
        let mut record = own_name.clone();
        record.extend(kind.to_be_bytes());
        record.extend(class.to_be_bytes());
        record.extend(if direct { KEPT_DIRECT } else { KEPT }.to_be_bytes());
        record.extend((data.len() as u16).to_be_bytes());
        record.extend(data);
        record
    };
    let address = record(A, &own.octets());
    // "After this name comes this name, and it has an A record alone."
    let only = record(NSEC, &[own_name.as_slice(), &[0, 1, 0x40]].concat());
    let wants_address = kinds.iter().any(|kind| *kind == A || *kind == ANY);
    let (first, second) = if wants_address { (address, only) } else { (only, address) };
    let mut packet = Vec::new();
    packet.extend(if direct { &question[0..2] } else { &[0, 0] });
    packet.extend([0x84, 0x00]);
    for count in [u16::from(direct) * u16::from_be_bytes([question[4], question[5]]), 1, 0, 1] {
        packet.extend(count.to_be_bytes());
    }
    if direct {
        packet.extend(&question[12..end]);
    }
    packet.extend(first);
    packet.extend(second);
    packet
}

/// The address of this computer that a packet to `asker` leaves from.
fn facing(asker: Ipv4Addr, own: &[Ipv4Addr]) -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((asker, 9)).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(local) if own.contains(local.ip()) => Some(*local.ip()),
        _ => own.first().copied(),
    }
}

/// What answers for the name, from its making until the program ends. It
/// answers nothing until `follow` gives it an address.
pub struct Answerer {
    socket: Arc<Socket>,
    own: Arc<Mutex<Vec<Ipv4Addr>>>,
}

impl Answerer {
    /// Listens on this port (`PORT`, but in a test) in a thread of its own.
    /// The system's own answerer shares the port.
    pub fn on(port: u16) -> io::Result<Self> {
        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        socket.set_reuse_address(true)?;
        #[cfg(unix)]
        socket.set_reuse_port(true)?;
        socket.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port).into())?;
        let hears: UdpSocket = socket.try_clone()?.into();
        let (socket, own) = (Arc::new(socket), Arc::new(Mutex::new(Vec::new())));
        let (sends, known) = (socket.clone(), own.clone());
        std::thread::spawn(move || hear(&hears, &sends, &known));
        Ok(Self { socket, own })
    }

    /// Answers with these addresses from now on, and hears the questions of
    /// their networks. To be called again and again, also with the same
    /// addresses: a network card that went and came back has to be joined
    /// anew, and one that refused may take it later. An error when no
    /// network takes multicast.
    pub fn follow(&self, now: &[Ipv4Addr]) -> io::Result<()> {
        let before = std::mem::replace(&mut *self.own.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), now.to_vec());
        if before != now {
            // All of them, not only those that are gone: a card with two
            // addresses is joined under one of them, and would be lost with it.
            for address in &before {
                let _ = self.socket.leave_multicast_v4(&GROUP, address);
            }
        }
        // A card that is joined already says that the address is in use.
        let heard = |joined: io::Result<()>| joined.map_or_else(|error| error.kind() == io::ErrorKind::AddrInUse, |()| true);
        match now.iter().filter(|address| heard(self.socket.join_multicast_v4(&GROUP, address))).count() {
            0 => Err(io::Error::other("no network takes multicast")),
            _ => Ok(()),
        }
    }
}

/// Answers the questions that come to `hears`, with the addresses known
/// when each comes.
fn hear(hears: &UdpSocket, socket: &Socket, known: &Mutex<Vec<Ipv4Addr>>) {
    let mut packet = [0u8; 1500];
    loop {
        let Ok((length, SocketAddr::V4(from))) = hears.recv_from(&mut packet) else {
            continue;
        };
        let question = &packet[..length];
        let Some((kinds, to_asker, end)) = asked(question).filter(|(kinds, _, _)| !kinds.is_empty()) else {
            continue;
        };
        let own = known.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let Some(address) = facing(*from.ip(), &own) else {
            continue;
        };
        let direct = from.port() != PORT;
        // An answer to the asker alone goes to the address the question
        // names as its own, which anyone can write: only to one of a
        // local network, so that this program sends nothing to a
        // stranger for another.
        let local = from.ip().is_private() || from.ip().is_link_local() || from.ip().is_loopback();
        if direct && !local {
            continue;
        }
        let reply = answer(question, &kinds, end, address, direct);
        if direct {
            let _ = hears.send_to(&reply, from);
            continue;
        }
        // To the asker alone when it takes that: a Wi-Fi sends such a
        // packet again until it arrives, and a packet to everyone once.
        // To everyone as well, as before, for the others that keep it.
        if to_asker && local {
            let _ = hears.send_to(&reply, from);
        }
        if socket.set_multicast_if_v4(&address).is_ok() {
            let _ = hears.send_to(&reply, (GROUP, PORT));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A question for the A and the AAAA record, the second name as a
    /// pointer to the first: what Apple's systems send.
    fn question(name: &[u8]) -> Vec<u8> {
        let mut packet = vec![0x12, 0x34, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
        packet.extend(name);
        packet.extend([0, 1, 0, 1, 0xC0, 12, 0, 28, 0, 1]);
        packet
    }

    #[test]
    fn a_question_for_the_name_is_heard_in_any_case_and_no_other() {
        let ours = question(b"\x05Mando\x05local\x00");
        assert_eq!(asked(&ours), Some((vec![A, AAAA], false, ours.len())));
        assert_eq!(asked(&question(b"\x06mando2\x05local\x00")).unwrap().0, Vec::<u16>::new());
        let mut reply = ours.clone();
        reply[2] = 0x84;
        assert_eq!(asked(&reply), None);
        assert_eq!(asked(&ours[..15]), None);
    }

    #[test]
    fn a_question_says_when_its_answer_may_come_to_the_asker_alone() {
        let mut ours = question(b"\x05mando\x05local\x00");
        // The upper bit of the class of the second question, the one for AAAA.
        let class = ours.len() - 2;
        ours[class] |= 0x80;
        assert_eq!(asked(&ours), Some((vec![A, AAAA], true, ours.len())));
        // That bit on a question for another name is not ours to heed.
        let mut other = vec![0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
        other.extend(b"\x05mando\x05local\x00\x00\x01\x00\x01\x05other\x05local\x00\x00\x01\x80\x01");
        assert_eq!(asked(&other), Some((vec![A], false, other.len())));
    }

    #[test]
    fn the_answer_gives_the_address_first_to_who_asked_for_it() {
        let ours = question(b"\x05mando\x05local\x00");
        let own = Ipv4Addr::new(192, 168, 1, 144);
        let shared = answer(&ours, &[A, AAAA], ours.len(), own, false);
        // No id, an answer with authority, no question, one answer, one more.
        assert_eq!(shared[..12], [0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 1]);
        assert_eq!(shared[12..25], *b"\x05mando\x05local\x00");
        // Kept for 75 minutes (0x1194 seconds) by a multicast DNS program.
        assert_eq!(shared[25..37], [0, 1, 0x80, 1, 0, 0, 0x11, 0x94, 0, 4, 192, 168]);
        let only_six = answer(&ours, &[AAAA], ours.len(), own, false);
        assert_eq!(only_six[25..27], [0, 47]);
        let direct = answer(&ours, &[A], ours.len(), own, true);
        assert_eq!(direct[..6], [0x12, 0x34, 0x84, 0, 0, 2]);
        assert_eq!(direct[12..ours.len()], ours[12..]);
        // And for two minutes by any other asker, with no order to forget.
        assert_eq!(direct[ours.len() + 13..ours.len() + 21], [0, 1, 0, 1, 0, 0, 0, 120]);
    }
}
