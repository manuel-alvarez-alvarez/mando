//! The front of the web server: bounds who may connect, how many callers
//! are held at once, how long a caller may take to say its first words, and
//! how long a connection may stay silent or leave an answer unread. With
//! `--https`, TLS is answered here and plain HTTP on either port is sent to
//! `https`.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustls::{ServerConfig, ServerConnection};

use crate::Door;

/// What a port of `front` does with a caller that is admitted.
#[derive(Clone)]
pub enum Mode {
    /// Answers TLS and passes the clear bytes to the server on this port;
    /// plain HTTP on this port is sent to HTTPS.
    Tls(u16, Arc<ServerConfig>),
    /// Sends every plain HTTP request on this port to HTTPS.
    Redirect,
    /// Passes plain HTTP to the server on this port.
    Plain(u16),
}

/// As many callers as are held at a time, on all the ports together: each
/// costs threads, and without a bound a caller that opens connections and
/// says nothing takes them all. The pages of a home are far fewer.
const CALLERS: usize = 128;
static HELD: AtomicUsize = AtomicUsize::new(0);

/// How long a caller may take to say its first words (the handshake of TLS,
/// or a whole request's head and body), how long it may leave an answer
/// unread, and how long a connection may stay silent on both sides between
/// requests before it is let go. An open stream of events hears from the
/// server every 10 seconds, so it stays open while idle connections end.
const PATIENCE: Duration = Duration::from_secs(10);
const STALLED: Duration = Duration::from_secs(30);
const IDLE: Duration = Duration::from_secs(60);

/// Largest request head and body admitted to the server behind: covers every
/// route of this program (up to 16 KiB for lists) and keeps oversized or
/// `tiny_http`-panicking `Content-Length` values from ever reaching it.
const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 16 * 1024;

/// When bytes last moved either way on a connection, from a fixed start.
struct Heard(Instant, AtomicU64);

impl Heard {
    fn now() -> Self {
        Self(Instant::now(), AtomicU64::new(0))
    }

    fn touch(&self) {
        self.1.store(self.0.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    fn since(&self) -> Duration {
        let now = self.0.elapsed().as_millis() as u64;
        let last = self.1.load(Ordering::Relaxed);
        Duration::from_millis(now.saturating_sub(last))
    }
}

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

/// Listens on `address` and handles admitted callers according to `mode`.
pub fn open(address: (&str, u16), mode: Mode, door: Door) -> io::Result<()> {
    let listener = TcpListener::bind(address)?;
    let came_to = address.1;
    std::thread::spawn(move || {
        for caller in listener.incoming().flatten() {
            // One caller too many is closed at once.
            let Some(held) = Held::take() else {
                continue;
            };
            let (door, mode) = (door.clone(), mode.clone());
            std::thread::spawn(move || {
                let _ = one(caller, came_to, mode, &door, held);
            });
        }
    });
    Ok(())
}

fn one(caller: TcpStream, came_to: u16, mode: Mode, door: &Door, held: Held) -> io::Result<()> {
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
    match (first[0] == 0x16, mode) {
        (true, Mode::Tls(inner, config)) => pass(caller, inner, config, limit, PATIENCE, IDLE, held),
        (true, Mode::Redirect | Mode::Plain(_)) => Ok(()),
        (false, Mode::Tls(_, _) | Mode::Redirect) => redirect(caller, came_to, door, limit),
        (false, Mode::Plain(inner)) => pass_plain(caller, inner, limit, PATIENCE, IDLE, held),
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

/// Reads from `caller`, giving up once both sides have been quiet for `idle`.
/// Does not reset `heard` itself: only a complete forwarded request or a
/// server write resets it, so dripping partial bytes cannot extend silence.
fn read_idle(mut caller: &TcpStream, piece: &mut [u8], heard: &Heard, idle: Duration) -> io::Result<usize> {
    loop {
        let spent = heard.since();
        if spent >= idle {
            return Err(io::ErrorKind::TimedOut.into());
        }
        caller.set_read_timeout(Some(idle - spent))?;
        match caller.read(piece) {
            Ok(length) => return Ok(length),
            Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            Err(error) => return Err(error),
        }
    }
}

/// Inspects a complete HTTP request head (ending in `\r\n\r\n`) using the
/// same line and `Content-Length` rules as `tiny_http 0.12`, so any head
/// accepted by both has the exact same boundary:
/// - non-ASCII bytes or bare `\r` / `\n` (`400`)
/// - malformed header lines or whitespace in a header name (`400`)
/// - `Transfer-Encoding` (`411`) or `Connection: upgrade` (`400`)
/// - `Content-Length` that is not one run of digits (no commas, no sign) or
///   conflicting repeated `Content-Length` headers (`400`)
/// - `Content-Length` over `MAX_BODY` (`413`)
///
/// Heads that pass here but are refused by `tiny_http` (such as a bad
/// request line or an unknown `Expect`) remain safe because `tiny_http 0.12`
/// closes the connection after answering them (`client.rs:188-223`) and
/// never reads the forwarded bytes as a follow-up request.
fn body_length(head: &[u8]) -> Result<usize, &'static str> {
    if !head.is_ascii() {
        return Err("400 Bad Request");
    }
    let Some(stripped) = head.strip_suffix(b"\r\n\r\n") else {
        return Err("400 Bad Request");
    };
    let text = std::str::from_utf8(stripped).map_err(|_| "400 Bad Request")?;
    let mut lines = text.split("\r\n");
    let Some(first) = lines.next() else {
        return Err("400 Bad Request");
    };
    if first.bytes().any(|byte| byte == b'\r' || byte == b'\n') {
        return Err("400 Bad Request");
    }
    let mut length: Option<usize> = None;
    for line in lines {
        if line.bytes().any(|byte| byte == b'\r' || byte == b'\n') {
            return Err("400 Bad Request");
        }
        let trimmed = line.trim();
        let Some((name, value)) = trimmed.split_once(':') else {
            return Err("400 Bad Request");
        };
        if name.is_empty() || name.bytes().any(|byte| byte.is_ascii_whitespace()) {
            return Err("400 Bad Request");
        }
        let value = value.trim();
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err("411 Length Required");
        }
        if name.eq_ignore_ascii_case("connection") && value.to_ascii_lowercase().contains("upgrade") {
            return Err("400 Bad Request");
        }
        if name.eq_ignore_ascii_case("content-length") {
            if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err("400 Bad Request");
            }
            let parsed = match value.parse::<usize>() {
                Ok(parsed) if parsed <= MAX_BODY => parsed,
                _ => return Err("413 Content Too Large"),
            };
            if length.is_some_and(|prev| prev != parsed) {
                return Err("400 Bad Request");
            }
            length = Some(parsed);
        }
    }
    Ok(length.unwrap_or(0))
}

/// Closes the write side after sending a refusal and drains unread bytes for
/// up to 1 second and 64 KiB so the kernel does not send a TCP RST that could
/// drop the refusal for unread bodies up to 64 KiB. On a pipelined connection
/// (two requests sent before the first answer), refusing the second cuts the
/// earlier answer.
fn drain_after_refusal(caller: &TcpStream) {
    let _ = caller.shutdown(Shutdown::Write);
    let mut hears = Until(caller, Instant::now() + Duration::from_secs(1));
    let mut scratch = [0u8; 4096];
    let mut drained = 0usize;
    while drained < 64 * 1024 {
        match hears.read(&mut scratch) {
            Ok(0) | Err(_) => break,
            Ok(length) => drained += length,
        }
    }
}

fn head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|end| end == b"\r\n\r\n").map(|at| at + 4)
}

fn short_reply(status: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
}

/// Source of clear HTTP bytes from a caller (plain TCP or decrypted TLS) and
/// sink for an early refusal sent directly by `front`.
trait Caller {
    /// Appends more clear bytes into `out` (blocking until at least one byte
    /// arrives or the peer closes), bounded by `deadline` when inside a
    /// request or `idle` between requests. Returns `Ok(true)` when the peer
    /// closed its side.
    fn more(&mut self, deadline: Option<Instant>, out: &mut Vec<u8>) -> io::Result<bool>;
    fn refuse(&mut self, status: &str);
}

/// Reads complete HTTP requests from `caller`—each head <= `MAX_HEAD`, each
/// body <= `MAX_BODY`, and each whole request finished within `patience`—and
/// forwards each complete request to `server`. Because `server` receives a
/// request only once its whole body is already here, `tiny_http`'s workers
/// never block on a slow caller and never see an oversized `Content-Length`.
fn forward_requests(
    caller: &mut impl Caller,
    mut server: &TcpStream,
    heard: &Heard,
    first_limit: Option<Instant>,
    patience: Duration,
) -> io::Result<()> {
    let mut buf = Vec::new();
    let mut closed = false;
    let mut first = first_limit;
    loop {
        // Wait for the first byte of the next request: bounded by `first_limit`
        // for an initial plain request, or `idle` between requests.
        while buf.is_empty() {
            if closed {
                return Ok(());
            }
            closed = caller.more(first, &mut buf)?;
        }
        // Once the first byte of a request is here, its whole head and body
        // share one deadline.
        let req_limit = first.take().unwrap_or_else(|| Instant::now() + patience);
        let head_len = loop {
            if let Some(end) = head_end(&buf) {
                if end > MAX_HEAD {
                    caller.refuse("431 Request Header Fields Too Large");
                    return Err(io::ErrorKind::InvalidData.into());
                }
                break end;
            }
            if buf.len() >= MAX_HEAD {
                caller.refuse("431 Request Header Fields Too Large");
                return Err(io::ErrorKind::InvalidData.into());
            }
            if closed {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            closed = caller.more(Some(req_limit), &mut buf)?;
        };
        let body_len = match body_length(&buf[..head_len]) {
            Ok(length) => length,
            Err(status) => {
                caller.refuse(status);
                return Err(io::ErrorKind::InvalidData.into());
            }
        };
        let need = head_len + body_len;
        while buf.len() < need {
            if closed {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            closed = caller.more(Some(req_limit), &mut buf)?;
        }
        server.write_all(&buf[..need])?;
        buf.drain(..need);
        heard.touch();
    }
}

struct TlsCaller<'a> {
    caller: &'a TcpStream,
    tls: &'a Mutex<ServerConnection>,
    heard: &'a Heard,
    idle: Duration,
    /// The handshake may have pulled the first request in with its last words.
    initial: bool,
}

impl TlsCaller<'_> {
    fn drain(&mut self, piece: &[u8], out: &mut Vec<u8>) -> io::Result<bool> {
        let mut tls = self.tls.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut rest = piece;
        loop {
            let state = tls.process_new_packets().map_err(io::Error::other)?;
            let mut clear = vec![0u8; state.plaintext_bytes_to_read()];
            tls.reader().read_exact(&mut clear)?;
            out.extend(clear);
            // After its end the TLS takes nothing more in: what came
            // behind it is left, not offered again and again.
            if rest.is_empty() || state.peer_has_closed() {
                // What the TLS itself has to say back: an alert, new keys.
                flush(&mut tls, self.caller)?;
                return Ok(state.peer_has_closed());
            }
            // Nothing taken is nothing that another turn would take.
            if tls.read_tls(&mut rest)? == 0 {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
    }
}

impl Caller for TlsCaller<'_> {
    fn more(&mut self, deadline: Option<Instant>, out: &mut Vec<u8>) -> io::Result<bool> {
        let before = out.len();
        if self.initial {
            self.initial = false;
            let closed = self.drain(&[], out)?;
            if out.len() > before || closed {
                return Ok(closed);
            }
        }
        let mut piece = [0u8; 16 * 1024];
        loop {
            let length = match deadline {
                Some(limit) => Until(self.caller, limit).read(&mut piece)?,
                None => read_idle(self.caller, &mut piece, self.heard, self.idle)?,
            };
            if length == 0 {
                return Ok(true);
            }
            let closed = self.drain(&piece[..length], out)?;
            if out.len() > before || closed {
                return Ok(closed);
            }
        }
    }

    fn refuse(&mut self, status: &str) {
        let reply = short_reply(status);
        {
            let mut tls = self.tls.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let _ = tls.writer().write_all(reply.as_bytes());
            tls.send_close_notify();
            let _ = flush(&mut tls, self.caller);
        }
        drain_after_refusal(self.caller);
    }
}

struct PlainCaller<'a> {
    caller: &'a TcpStream,
    writing: &'a Mutex<()>,
    heard: &'a Heard,
    idle: Duration,
}

impl Caller for PlainCaller<'_> {
    fn more(&mut self, deadline: Option<Instant>, out: &mut Vec<u8>) -> io::Result<bool> {
        let mut piece = [0u8; 16 * 1024];
        let length = match deadline {
            Some(limit) => Until(self.caller, limit).read(&mut piece)?,
            None => read_idle(self.caller, &mut piece, self.heard, self.idle)?,
        };
        if length == 0 {
            return Ok(true);
        }
        out.extend_from_slice(&piece[..length]);
        Ok(false)
    }

    fn refuse(&mut self, status: &str) {
        let reply = short_reply(status);
        {
            let _one = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let _ = (&*self.caller).write_all(reply.as_bytes());
        }
        drain_after_refusal(self.caller);
    }
}

/// The TLS of one caller: what it says goes to the server in the clear, and
/// what the server answers goes back in TLS. Each way has a thread, since
/// an answer can come at any time (the stream of events) and so can a
/// request.
fn pass(caller: TcpStream, inner: u16, config: Arc<ServerConfig>, limit: Instant, patience: Duration, idle: Duration, held: Held) -> io::Result<()> {
    let mut tls = ServerConnection::new(config).map_err(io::Error::other)?;
    greet(&mut tls, &caller, limit)?;
    let server = TcpStream::connect(("127.0.0.1", inner))?;
    let tls = Arc::new(Mutex::new(tls));
    let heard = Arc::new(Heard::now());
    let held = Arc::new(held);

    let (from_server, to_caller, answering, active, still) =
        (server.try_clone()?, caller.try_clone()?, tls.clone(), heard.clone(), held.clone());
    std::thread::spawn(move || {
        let _still = still;
        let whole = answers(&from_server, &to_caller, &answering, &active).is_ok();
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

    let mut source = TlsCaller { caller: &caller, tls: &tls, heard: &heard, idle, initial: true };
    let result = forward_requests(&mut source, &server, &heard, None, patience);
    // A caller that has said all may still wait for its answer: only the
    // way to the server ends, and the other thread ends the rest after the
    // answer. A failure ends both ways, and that thread with them.
    let _ = server.shutdown(if result.is_ok() { Shutdown::Write } else { Shutdown::Both });
    let _ = caller.shutdown(Shutdown::Read);
    result
}

/// Plain HTTP of one caller: each request head and body is bounded in size
/// and time before it reaches the server behind, with the same idle and
/// stalled-answer bounds as HTTPS.
fn pass_plain(caller: TcpStream, inner: u16, limit: Instant, patience: Duration, idle: Duration, held: Held) -> io::Result<()> {
    let server = TcpStream::connect(("127.0.0.1", inner))?;
    let heard = Arc::new(Heard::now());
    let writing = Arc::new(Mutex::new(()));
    let held = Arc::new(held);

    let (mut from_server, mut to_caller, active, write_lock, still) =
        (server.try_clone()?, caller.try_clone()?, heard.clone(), writing.clone(), held.clone());
    std::thread::spawn(move || {
        let _still = still;
        let mut piece = [0u8; 16 * 1024];
        while let Ok(length) = from_server.read(&mut piece) {
            if length == 0 {
                break;
            }
            active.touch();
            let _one = write_lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if to_caller.write_all(&piece[..length]).is_err() {
                break;
            }
        }
        let _ = to_caller.shutdown(Shutdown::Both);
        let _ = from_server.shutdown(Shutdown::Both);
    });

    let mut source = PlainCaller { caller: &caller, writing: &writing, heard: &heard, idle };
    let result = forward_requests(&mut source, &server, &heard, Some(limit), patience);
    let _ = server.shutdown(if result.is_ok() { Shutdown::Write } else { Shutdown::Both });
    let _ = caller.shutdown(Shutdown::Read);
    result
}

/// What the server says, to the caller in TLS, until one of them ends.
fn answers(mut server: &TcpStream, caller: &TcpStream, tls: &Mutex<ServerConnection>, heard: &Heard) -> io::Result<()> {
    let mut piece = [0u8; 16 * 1024];
    loop {
        let length = server.read(&mut piece)?;
        if length == 0 {
            return Ok(());
        }
        heard.touch();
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

/// Reads the head of a plain HTTP request, whole by `limit` and bounded to 8 KiB.
fn read_head(caller: &TcpStream, limit: Instant) -> io::Result<Vec<u8>> {
    let mut head = Vec::new();
    let mut piece = [0u8; 1024];
    // The whole head has a time, not each read of it.
    let mut hears = Until(caller, limit);
    while !head.windows(4).any(|end| end == b"\r\n\r\n") && head.len() < 8192 {
        match hears.read(&mut piece)? {
            0 => break,
            length => head.extend(&piece[..length]),
        }
    }
    Ok(head)
}

fn redirect(mut caller: TcpStream, came_to: u16, door: &Door, limit: Instant) -> io::Result<()> {
    let head = read_head(&caller, limit)?;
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

    /// A caller after its handshake with `pass`, in front of a server driven by
    /// `serve`. With the caller comes the word that `pass` returned.
    fn passed_with(idle: Duration, serve: impl FnOnce(TcpStream) + Send + 'static) -> (rustls::ClientConnection, TcpStream, std::sync::mpsc::Receiver<()>) {
        let (server, client) = sides();
        let behind = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let inner = behind.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (asked, _) = behind.accept().unwrap();
            serve(asked);
        });
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let (caller, _) = listener.accept().unwrap();
        let (returned, returns) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = pass(caller, inner, server, Instant::now() + PATIENCE, PATIENCE, idle, Held::take().unwrap());
            let _ = returned.send(());
        });
        let mut tls = rustls::ClientConnection::new(client, "localhost".try_into().unwrap()).unwrap();
        while tls.is_handshaking() {
            tls.complete_io(&mut socket).unwrap();
        }
        (tls, socket, returns)
    }

    fn passed(answer: &'static [u8]) -> (rustls::ClientConnection, TcpStream, std::sync::mpsc::Receiver<()>) {
        passed_with(IDLE, move |mut asked| {
            let _ = asked.read_to_end(&mut Vec::new());
            let _ = asked.write_all(answer);
        })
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
    fn a_silent_connection_after_the_handshake_is_let_go() {
        let began = Instant::now();
        let (_tls, _socket, returns) = passed_with(Duration::from_millis(250), |mut asked| {
            let _ = asked.read_to_end(&mut Vec::new());
        });
        assert!(returns.recv_timeout(Duration::from_secs(2)).is_ok(), "silent caller was held past the idle limit");
        assert!(began.elapsed() >= Duration::from_millis(200));
    }

    #[test]
    fn a_stream_that_hears_from_the_server_stays_open_past_the_idle_limit() {
        let (mut tls, mut socket, _returns) = passed_with(Duration::from_millis(250), |mut asked| {
            for _ in 0..5 {
                std::thread::sleep(Duration::from_millis(100));
                if asked.write_all(b"tick\n").is_err() {
                    break;
                }
            }
        });
        // Caller sends nothing for 500 ms (twice the idle limit) while the server keeps writing.
        let mut got = Vec::new();
        rustls::Stream::new(&mut tls, &mut socket).read_to_end(&mut got).unwrap();
        assert_eq!(got, b"tick\ntick\ntick\ntick\ntick\n");
    }

    #[test]
    fn a_plain_connection_stops_a_dripped_head_and_forwards_a_half_closed_request() {
        // 1. A head dripped past its limit ends at the limit.
        let behind = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let inner = behind.local_addr().unwrap().port();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut drips = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (caller, _) = listener.accept().unwrap();
        std::thread::spawn(move || {
            let _ = drips.write_all(b"GET /");
            while drips.write_all(b"a").is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let began = Instant::now();
        assert!(pass_plain(caller, inner, Instant::now() + Duration::from_millis(300), Duration::from_millis(300), IDLE, Held::take().unwrap()).is_err());
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(250) && took < Duration::from_secs(2), "{took:?}");

        // 2. A half-closed plain request receives the whole answer.
        let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
        let behind = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let inner = behind.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut asked, _) = behind.accept().unwrap();
            let _ = asked.read_to_end(&mut Vec::new());
            let _ = asked.write_all(answer);
        });
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let (caller, _) = listener.accept().unwrap();
        std::thread::spawn(move || {
            let _ = pass_plain(caller, inner, Instant::now() + PATIENCE, PATIENCE, IDLE, Held::take().unwrap());
        });
        client.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        let mut got = Vec::new();
        client.read_to_end(&mut got).unwrap();
        assert_eq!(got, answer);
    }

    #[test]
    fn oversized_heads_bodies_and_chunked_requests_are_refused_before_the_server() {
        let smuggled = "GET / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 18446744073709551615\r\n\r\n";
        let list_cl = format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nContent-Length: {0}, {0}\r\n\r\n{smuggled}",
            smuggled.len()
        );
        let bare_lf = format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nX-Pad: a\nContent-Length: {}\r\n\r\n{smuggled}",
            smuggled.len()
        );
        let upgrade_cl = format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nConnection: upgrade\r\nContent-Length: {}\r\n\r\n{smuggled}",
            smuggled.len()
        );
        let big_body = format!(
            "POST /api/kvm HTTP/1.1\r\nHost: localhost\r\nContent-Length: 50000\r\n\r\n{}",
            "b".repeat(50_000)
        );
        let big_head = format!("GET / HTTP/1.1\r\nHost: localhost\r\nX-Pad: {}\r\n\r\n", "a".repeat(MAX_HEAD + 4096));
        let cases: &[(&[u8], &str)] = &[
            // Huge Content-Length (including > isize::MAX on a GET) must never reach tiny_http.
            (b"GET / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 18446744073709551615\r\n\r\n", "HTTP/1.1 413 "),
            (big_body.as_bytes(), "HTTP/1.1 413 "),
            (b"POST /api/kvm HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n", "HTTP/1.1 411 "),
            (b"POST /api/kvm HTTP/1.1\r\nHost: localhost\r\nContent-Length: +5\r\n\r\n", "HTTP/1.1 400 "),
            (b"POST /api/kvm HTTP/1.1\r\nHost: localhost\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\n", "HTTP/1.1 400 "),
            // Parser-differential smuggling attempts must be refused with 400 and never reach tiny_http.
            (list_cl.as_bytes(), "HTTP/1.1 400 "),
            (bare_lf.as_bytes(), "HTTP/1.1 400 "),
            (upgrade_cl.as_bytes(), "HTTP/1.1 400 "),
            (b"GET / HTTP/1.1\r\nHost: localhost\r\nContent-Length : 5\r\n\r\nhello", "HTTP/1.1 400 "),
            (b"GET / HTTP/1.1\r\nHost: localhost\r\nX-Bad: a\rb\r\n\r\n", "HTTP/1.1 400 "),
            (big_head.as_bytes(), "HTTP/1.1 431 "),
        ];
        for &(raw, expected) in cases {
            let behind = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let inner = behind.local_addr().unwrap().port();
            let (saw_tx, saw_rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let (mut asked, _) = behind.accept().unwrap();
                let mut got = Vec::new();
                let _ = asked.read_to_end(&mut got);
                let _ = saw_tx.send(got.len());
            });
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let (caller, _) = listener.accept().unwrap();
            std::thread::spawn(move || {
                let _ = pass_plain(caller, inner, Instant::now() + PATIENCE, PATIENCE, IDLE, Held::take().unwrap());
            });
            let mut writer = client.try_clone().unwrap();
            let payload = raw.to_vec();
            std::thread::spawn(move || {
                let _ = writer.write_all(&payload);
                let _ = writer.shutdown(Shutdown::Write);
            });
            let mut reply = String::new();
            client.read_to_string(&mut reply).unwrap();
            assert!(reply.starts_with(expected), "expected {expected}, got {reply:?}");
            assert_eq!(saw_rx.recv_timeout(Duration::from_secs(2)).unwrap(), 0, "rejected request reached the server behind");
        }
    }

    #[test]
    fn a_dripped_body_or_second_head_ends_at_patience_without_reaching_the_server() {
        let patience = Duration::from_millis(300);

        // 1. A POST body dripped 1 byte every 50 ms ends at `patience` and sends nothing to the server.
        let behind = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let inner = behind.local_addr().unwrap().port();
        let (saw_tx, saw_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut asked, _) = behind.accept().unwrap();
            let mut got = Vec::new();
            let _ = asked.read_to_end(&mut got);
            let _ = saw_tx.send(got.len());
        });
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut drips = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (caller, _) = listener.accept().unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let began = Instant::now();
        std::thread::spawn(move || {
            let _ = pass_plain(caller, inner, Instant::now() + patience, patience, IDLE, Held::take().unwrap());
            let _ = done_tx.send(());
        });
        std::thread::spawn(move || {
            let _ = drips.write_all(b"POST /api/kvm HTTP/1.1\r\nHost: localhost\r\nContent-Length: 5000\r\n\r\n");
            while drips.write_all(b"a").is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        assert!(done_rx.recv_timeout(Duration::from_secs(2)).is_ok());
        assert!(began.elapsed() >= Duration::from_millis(250));
        assert_eq!(saw_rx.recv_timeout(Duration::from_secs(2)).unwrap(), 0);

        // 2. On a keep-alive connection, a second head dripped 1 byte every 50 ms ends at `patience`.
        let behind = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let inner = behind.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut asked, _) = behind.accept().unwrap();
            let mut first = [0u8; 64];
            let _ = asked.read(&mut first);
            let _ = asked.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            let _ = asked.read_to_end(&mut Vec::new());
        });
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let (caller, _) = listener.accept().unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = pass_plain(caller, inner, Instant::now() + PATIENCE, patience, IDLE, Held::take().unwrap());
            let _ = done_tx.send(());
        });
        client.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut reply = [0u8; 64];
        let _ = client.read(&mut reply).unwrap();
        let began = Instant::now();
        std::thread::spawn(move || {
            let _ = client.write_all(b"GET /");
            while client.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        assert!(done_rx.recv_timeout(Duration::from_secs(2)).is_ok());
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(250) && took < Duration::from_secs(2), "{took:?}");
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
