//! The ports of the page over HTTPS. On the port of HTTPS a caller that
//! starts in TLS is answered in TLS here, and what it says is passed on in
//! the clear to the server, which listens on this computer alone. A caller
//! that speaks plain HTTP, on that port or on the port of HTTP, is sent to
//! the same name and path with `https`. So an address typed without the
//! scheme still works.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustls::{ServerConfig, ServerConnection};

use crate::Door;

/// The server behind: its port on this computer, and the TLS it is given.
pub type Inner = (u16, Arc<ServerConfig>);

/// As many callers as are held at a time, on all the ports together: each
/// costs threads, and without a bound a caller that opens connections and
/// says nothing takes them all. The pages of a home are far fewer.
const CALLERS: usize = 128;
static HELD: AtomicUsize = AtomicUsize::new(0);

/// How long a caller may take to say its first words (the handshake of TLS,
/// or the head of a plain request), and how long it may leave an answer
/// unread before it is let go.
const PATIENCE: Duration = Duration::from_secs(10);
const STALLED: Duration = Duration::from_secs(30);

/// One of the `CALLERS`, given back when it is dropped.
struct Held;

impl Held {
    fn take() -> Option<Held> {
        // Counted first, and given back by the drop where it was one too many.
        Some(Held).filter(|_| HELD.fetch_add(1, Ordering::SeqCst) < CALLERS)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        HELD.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Listens on `address`. With `inner`, TLS is answered and its content
/// passed on; without it (the port of plain HTTP), everything is sent to
/// HTTPS.
pub fn open(address: (&str, u16), inner: Option<Inner>, door: Door) -> io::Result<()> {
    let listener = TcpListener::bind(address)?;
    let came_to = address.1;
    std::thread::spawn(move || {
        for caller in listener.incoming().flatten() {
            // One caller too many is closed at once.
            let Some(held) = Held::take() else {
                continue;
            };
            let (door, inner) = (door.clone(), inner.clone());
            std::thread::spawn(move || {
                let _ = one(caller, came_to, inner, &door, held);
            });
        }
    });
    Ok(())
}

fn one(caller: TcpStream, came_to: u16, inner: Option<Inner>, door: &Door, held: Held) -> io::Result<()> {
    // The server behind sees every caller as this computer: who may come in
    // is decided here.
    if !door.admits(caller.peer_addr().ok().as_ref()) {
        return Ok(());
    }
    // One time for the first words, whole: the wait for the first byte is
    // not given again to what follows it.
    let limit = Instant::now() + PATIENCE;
    caller.set_read_timeout(Some(PATIENCE))?;
    caller.set_write_timeout(Some(STALLED))?;
    let mut first = [0u8; 1];
    if caller.peek(&mut first)? == 0 {
        return Ok(());
    }
    // The first byte of a TLS handshake.
    match (first[0] == 0x16, inner) {
        (true, Some((inner, config))) => pass(caller, inner, config, limit, held),
        (true, None) => Ok(()),
        (false, _) => redirect(caller, came_to, door, limit),
    }
}

/// Sends to the caller what the TLS has ready for it. The connection is
/// held for as long: two threads that wrote at once would mix their records.
fn flush(tls: &mut ServerConnection, mut caller: &TcpStream) -> io::Result<()> {
    while tls.wants_write() {
        tls.write_tls(&mut caller)?;
    }
    Ok(())
}

/// A caller until a time: each read waits no longer than what is left of
/// it, and after it there is none. A time for each read alone is not
/// enough: a caller that sends a byte now and then would never run out.
struct Until<'a>(&'a TcpStream, Instant);

impl Read for Until<'_> {
    fn read(&mut self, piece: &mut [u8]) -> io::Result<usize> {
        let left = self.1.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.0.set_read_timeout(Some(left))?;
        self.0.read(piece)
    }
}

impl Write for Until<'_> {
    fn write(&mut self, piece: &[u8]) -> io::Result<usize> {
        self.0.write(piece)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// The handshake of TLS, whole by `limit` or not at all.
fn greet(tls: &mut ServerConnection, caller: &TcpStream, limit: Instant) -> io::Result<()> {
    let mut caller = Until(caller, limit);
    while tls.is_handshaking() {
        tls.complete_io(&mut caller)?;
    }
    Ok(())
}

/// The TLS of one caller: what it says goes to the server in the clear, and
/// what the server answers goes back in TLS. Each way has a thread, since
/// an answer can come at any time (the stream of events) and so can a
/// request.
fn pass(caller: TcpStream, inner: u16, config: Arc<ServerConfig>, limit: Instant, held: Held) -> io::Result<()> {
    let mut tls = ServerConnection::new(config).map_err(io::Error::other)?;
    greet(&mut tls, &caller, limit)?;
    // A page that listens says nothing for as long as it is open.
    caller.set_read_timeout(None)?;
    let server = TcpStream::connect(("127.0.0.1", inner))?;
    let tls = Arc::new(Mutex::new(tls));
    let held = Arc::new(held);

    let (from_server, to_caller, answering, still) = (server.try_clone()?, caller.try_clone()?, tls.clone(), held.clone());
    std::thread::spawn(move || {
        let _still = still;
        let whole = answers(&from_server, &to_caller, &answering).is_ok();
        let mut tls = answering.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // Not after a failure: a caller that stopped reading would be
        // waited for once more, for as long again.
        if whole {
            tls.send_close_notify();
            let _ = flush(&mut tls, &to_caller);
        }
        // Both ends, so that the other thread, which waits on a read, ends too.
        let _ = to_caller.shutdown(Shutdown::Both);
        let _ = from_server.shutdown(Shutdown::Both);
    });

    let result = asks(&caller, &server, &tls);
    // A caller that has said all may still wait for its answer: only the
    // way to the server ends, and the other thread ends the rest after the
    // answer. A failure ends both ways, and that thread with them.
    let _ = server.shutdown(if result.is_ok() { Shutdown::Write } else { Shutdown::Both });
    let _ = caller.shutdown(Shutdown::Read);
    result
}

/// What the server says, to the caller in TLS, until one of them ends.
fn answers(mut server: &TcpStream, caller: &TcpStream, tls: &Mutex<ServerConnection>) -> io::Result<()> {
    let mut piece = [0u8; 16 * 1024];
    loop {
        let length = server.read(&mut piece)?;
        if length == 0 {
            return Ok(());
        }
        let mut tls = tls.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut rest = &piece[..length];
        // The TLS keeps only so much unsent: it is sent as it fills.
        while !rest.is_empty() {
            let took = tls.writer().write(rest)?;
            rest = &rest[took..];
            flush(&mut tls, caller)?;
        }
    }
}

/// What the caller says in TLS, to the server in the clear, until one of them ends.
fn asks(mut caller: &TcpStream, mut server: &TcpStream, tls: &Mutex<ServerConnection>) -> io::Result<()> {
    let mut piece = [0u8; 16 * 1024];
    // Nothing read yet, but the handshake may have taken the first request in with its last words.
    let mut length = 0;
    loop {
        let mut said = Vec::new();
        let closed = {
            let mut tls = tls.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut rest = &piece[..length];
            loop {
                let state = tls.process_new_packets().map_err(io::Error::other)?;
                let mut clear = vec![0u8; state.plaintext_bytes_to_read()];
                tls.reader().read_exact(&mut clear)?;
                said.extend(clear);
                // After its end the TLS takes nothing more in: what came
                // behind it is left, not offered again and again.
                if rest.is_empty() || state.peer_has_closed() {
                    // What the TLS itself has to say back: an alert, new keys.
                    flush(&mut tls, caller)?;
                    break state.peer_has_closed();
                }
                // Nothing taken is nothing that another turn would take.
                if tls.read_tls(&mut rest)? == 0 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            }
        };
        // Written with the TLS let go: a server that is slow to read does
        // not hold the answers it is writing.
        server.write_all(&said)?;
        if closed {
            return Ok(());
        }
        // Read without the TLS held: the answers go on meanwhile.
        length = caller.read(&mut piece)?;
        if length == 0 {
            return Ok(());
        }
    }
}

/// Where a plain request that came to the port `came_to` is sent: the same
/// name and path over HTTPS, on its port. Only under a name of this server,
/// so that it sends nobody elsewhere.
pub fn target(head: &str, came_to: u16, door: &Door) -> Option<String> {
    let mut lines = head.lines();
    // The path goes into a header of the answer: nothing in it may end a line there.
    let plain = |path: &&str| path.starts_with('/') && !path.starts_with("//") && !path.chars().any(char::is_control);
    let path = lines.next()?.split(' ').nth(1).filter(plain)?;
    let host = lines.find_map(|line| {
        let (field, value) = line.split_once(':')?;
        field.eq_ignore_ascii_case("host").then(|| value.trim())
    })?;
    let name = Door::name_at(host, came_to, crate::HTTP).filter(|name| door.named(name))?;
    let at = if door.port == crate::HTTPS { String::new() } else { format!(":{}", door.port) };
    Some(format!("https://{name}{at}{path}"))
}

fn redirect(mut caller: TcpStream, came_to: u16, door: &Door, limit: Instant) -> io::Result<()> {
    let mut head = Vec::new();
    let mut piece = [0u8; 1024];
    // The whole head has a time, not each read of it.
    let mut hears = Until(&caller, limit);
    while !head.windows(4).any(|end| end == b"\r\n\r\n") && head.len() < 8192 {
        match hears.read(&mut piece)? {
            0 => break,
            length => head.extend(&piece[..length]),
        }
    }
    // Not for good: the owner may serve plain HTTP again one day.
    let reply = match target(&String::from_utf8_lossy(&head), came_to, door) {
        Some(to) => format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        None => "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
    };
    caller.write_all(reply.as_bytes())?;
    caller.shutdown(Shutdown::Write)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server's TLS under a certificate made here, and a caller's that trusts it.
    fn sides() -> (Arc<ServerConfig>, Arc<rustls::ClientConfig>) {
        let made = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let server = ServerConfig::builder_with_provider(provider.clone()).with_safe_default_protocol_versions().unwrap();
        let server = server.with_no_client_auth().with_single_cert(vec![made.cert.der().clone()], key).unwrap();
        let mut trusted = rustls::RootCertStore::empty();
        trusted.add(made.cert.der().clone()).unwrap();
        let client = rustls::ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap();
        (Arc::new(server), Arc::new(client.with_root_certificates(trusted).with_no_client_auth()))
    }

    /// A caller after its handshake with `pass`, in front of a server that
    /// reads all that is asked and then answers `answer`. With the caller
    /// comes the word that `pass` returned.
    fn passed(answer: &'static [u8]) -> (rustls::ClientConnection, TcpStream, std::sync::mpsc::Receiver<()>) {
        let (server, client) = sides();
        let behind = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let inner = behind.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut asked, _) = behind.accept().unwrap();
            let _ = asked.read_to_end(&mut Vec::new());
            let _ = asked.write_all(answer);
        });
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let (caller, _) = listener.accept().unwrap();
        let (returned, returns) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = pass(caller, inner, server, Instant::now() + PATIENCE, Held::take().unwrap());
            let _ = returned.send(());
        });
        let mut tls = rustls::ClientConnection::new(client, "localhost".try_into().unwrap()).unwrap();
        while tls.is_handshaking() {
            tls.complete_io(&mut socket).unwrap();
        }
        (tls, socket, returns)
    }

    /// What the TLS has to send, as one piece.
    fn flight(tls: &mut rustls::ClientConnection) -> Vec<u8> {
        let mut records = Vec::new();
        while tls.wants_write() {
            tls.write_tls(&mut records).unwrap();
        }
        records
    }

    #[test]
    fn a_caller_that_ends_its_side_with_its_request_still_gets_the_answer() {
        let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
        let (mut tls, mut socket, _returns) = passed(answer);
        tls.writer().write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
        tls.send_close_notify();
        socket.write_all(&flight(&mut tls)).unwrap();
        let mut got = Vec::new();
        rustls::Stream::new(&mut tls, &mut socket).read_to_end(&mut got).unwrap();
        assert_eq!(got, answer);
    }

    #[test]
    fn bytes_after_the_end_of_the_tls_do_not_hold_the_connection() {
        let (mut tls, mut socket, returns) = passed(b"");
        tls.send_close_notify();
        let mut records = flight(&mut tls);
        // More than the TLS takes in at a time, in the same piece as its end.
        records.extend([0u8; 10_000]);
        socket.write_all(&records).unwrap();
        drop(socket);
        assert!(returns.recv_timeout(Duration::from_secs(5)).is_ok(), "the caller is still held");
    }

    #[test]
    fn a_handshake_sent_a_byte_at_a_time_ends_at_the_limit() {
        let (config, _) = sides();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut drips = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (caller, _) = listener.accept().unwrap();
        // The head of a record of 16000 bytes, then a byte of it every 50 ms:
        // each read gets something well within any time of its own.
        std::thread::spawn(move || {
            let _ = drips.write_all(&[0x16, 0x03, 0x01, 0x3e, 0x80]);
            while drips.write_all(&[0]).is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let mut tls = ServerConnection::new(config).unwrap();
        let began = Instant::now();
        let ended = greet(&mut tls, &caller, Instant::now() + Duration::from_millis(500));
        assert!(ended.is_err() && tls.is_handshaking());
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(450) && took < Duration::from_secs(3), "{took:?}");
    }
}
