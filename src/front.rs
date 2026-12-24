//! The ports of the page over HTTPS. On the port of HTTPS a caller that
//! starts in TLS is passed on to the server, which listens on this computer
//! alone. A caller that speaks plain HTTP, on that port or on the port of
//! HTTP, is sent to the same name and path with `https`. So an address
//! typed without the scheme still works.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::time::Duration;

use crate::Door;

/// Listens on `address`. With `inner`, the port of the server behind, TLS
/// is passed on; without it (the port of plain HTTP), everything is sent
/// to HTTPS.
pub fn open(address: (&str, u16), inner: Option<u16>, door: Door) -> io::Result<()> {
    let listener = TcpListener::bind(address)?;
    let came_to = address.1;
    std::thread::spawn(move || {
        for caller in listener.incoming().flatten() {
            let door = door.clone();
            std::thread::spawn(move || {
                let _ = one(caller, came_to, inner, &door);
            });
        }
    });
    Ok(())
}

fn one(caller: TcpStream, came_to: u16, inner: Option<u16>, door: &Door) -> io::Result<()> {
    // The server behind sees every caller as this computer: who may come in
    // is decided here.
    if !door.admits(caller.peer_addr().ok().as_ref()) {
        return Ok(());
    }
    caller.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut first = [0u8; 1];
    if caller.peek(&mut first)? == 0 {
        return Ok(());
    }
    // The first byte of a TLS handshake.
    match (first[0] == 0x16, inner) {
        (true, Some(inner)) => pass(caller, inner),
        (true, None) => Ok(()),
        (false, _) => redirect(caller, came_to, door),
    }
}

fn pass(caller: TcpStream, inner: u16) -> io::Result<()> {
    caller.set_read_timeout(None)?;
    let server = TcpStream::connect(("127.0.0.1", inner))?;
    let (mut from_caller, mut to_server) = (caller.try_clone()?, server.try_clone()?);
    std::thread::spawn(move || {
        let _ = io::copy(&mut from_caller, &mut to_server);
        let _ = to_server.shutdown(Shutdown::Write);
    });
    let (mut from_server, mut to_caller) = (server, caller);
    let _ = io::copy(&mut from_server, &mut to_caller);
    to_caller.shutdown(Shutdown::Write)
}

/// Where a plain request that came to the port `came_to` is sent: the same
/// name and path over HTTPS, on its port. Only under a name of this server,
/// so that it sends nobody elsewhere.
pub fn target(head: &str, came_to: u16, door: &Door) -> Option<String> {
    let mut lines = head.lines();
    let path = lines.next()?.split(' ').nth(1).filter(|path| path.starts_with('/') && !path.starts_with("//"))?;
    let host = lines.find_map(|line| {
        let (field, value) = line.split_once(':')?;
        field.eq_ignore_ascii_case("host").then(|| value.trim())
    })?;
    let name = Door::name_at(host, came_to, crate::HTTP).filter(|name| door.named(name))?;
    let at = if door.port == crate::HTTPS { String::new() } else { format!(":{}", door.port) };
    Some(format!("https://{name}{at}{path}"))
}

fn redirect(mut caller: TcpStream, came_to: u16, door: &Door) -> io::Result<()> {
    let mut head = Vec::new();
    let mut piece = [0u8; 1024];
    while !head.windows(4).any(|end| end == b"\r\n\r\n") && head.len() < 8192 {
        match caller.read(&mut piece)? {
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
