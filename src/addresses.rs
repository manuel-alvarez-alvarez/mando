//! The addresses of this computer on its networks, followed while the
//! server runs. The network may come up after the program does, and an
//! address may change: a new lease, or a cable in place of the Wi-Fi. The
//! name `mando.local` (`mdns.rs`) and the certificate of the page (`tls.rs`)
//! go with them. The list is read again every few seconds, which needs
//! nothing of the system but the command that gives it.

use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::process::Command;
use std::time::Duration;

use crate::{mdns, tls, Door, NAME};

/// How often the addresses are read.
const EVERY: Duration = Duration::from_secs(5);

/// The IPv4 addresses of this computer, as its system lists them. None
/// when it does not say, which is not the same as having no address.
pub fn listed() -> Option<Vec<Ipv4Addr>> {
    let said = |program: &str, args: &[&str]| Command::new(program).args(args).output().ok().filter(|said| said.status.success());
    let said = said("ip", &["-4", "-o", "addr"]).or_else(|| said("ifconfig", &[]))?;
    let text = String::from_utf8_lossy(&said.stdout);
    let words: Vec<&str> = text.split_whitespace().collect();
    let after = words.windows(2).filter(|pair| pair[0] == "inet").map(|pair| pair[1].split('/').next().unwrap_or_default());
    Some(after.filter_map(|word| word.parse::<Ipv4Addr>().ok()).filter(|address| !address.is_loopback()).collect())
}

/// Keeps the name and the certificate at the addresses that `source` gives.
pub struct Follower<Source> {
    source: Source,
    /// The port of the answerer, and the answerer once it has that port.
    port: u16,
    answerer: Option<mdns::Answerer>,
    door: Door,
    /// With HTTPS: what signs the certificate, and the addresses in the present one.
    certificate: Option<(tls::Signer, Vec<Ipv4Addr>)>,
    /// The last addresses that the system gave.
    own: Vec<Ipv4Addr>,
    said: String,
}

impl<Source: Fn() -> Option<Vec<Ipv4Addr>> + Send + 'static> Follower<Source> {
    pub fn new(source: Source, port: u16, door: Door, certificate: Option<(tls::Signer, Vec<Ipv4Addr>)>) -> Self {
        Self { source, port, answerer: None, door, certificate, own: Vec::new(), said: String::new() }
    }

    /// Looks once, so that the server starts with what there is, and then
    /// every few seconds in a thread of its own.
    pub fn start(mut self) {
        self.tell();
        std::thread::spawn(move || loop {
            std::thread::sleep(EVERY);
            self.tell();
        });
    }

    fn tell(&mut self) {
        if let Some(line) = self.look() {
            // Not `println`: it ends the thread when nobody takes the output any more.
            let _ = writeln!(io::stdout(), "{line}");
        }
    }

    /// Reads the addresses, and brings the certificate and the name to them.
    /// Gives a line for the owner when there is something new to say. What
    /// fails is tried again at the next look.
    pub fn look(&mut self) -> Option<String> {
        // Where the system does not say, what it said last holds.
        if let Some(now) = (self.source)() {
            self.own = now;
        }
        // The certificate first: who finds the page by its name then gets the new one.
        let signed = self.sign();
        let named = self.answer();
        let mut line = match named {
            _ if self.own.is_empty() => format!("waiting for an address on the network: until there is one, {NAME}.local is not answered"),
            Ok(()) => format!("{NAME}.local is answered, with {}", self.written()),
            Err(error) => {
                let instead = self.door.name.as_ref().map(|name| format!("{name}.local or ")).unwrap_or_default();
                format!("{NAME}.local is not answered: {error}. It is tried again; until then use {instead}the address")
            }
        };
        if let Err(error) = signed {
            line += &format!("\nthe certificate does not have the address {} yet: {error}", self.written());
        }
        (line != self.said).then(|| {
            self.said.clone_from(&line);
            line
        })
    }

    fn written(&self) -> String {
        self.own.iter().map(Ipv4Addr::to_string).collect::<Vec<_>>().join(", ")
    }

    /// A certificate for the present addresses. Without any the last one
    /// stays: the same address often comes back.
    fn sign(&mut self) -> io::Result<()> {
        if let Some((signer, has)) = self.certificate.as_mut().filter(|(_, has)| !self.own.is_empty() && *has != self.own) {
            signer.renew(crate::site_names(&self.door, &self.own))?;
            has.clone_from(&self.own);
        }
        Ok(())
    }

    fn answer(&mut self) -> io::Result<()> {
        let answerer = match self.answerer.take() {
            Some(answerer) => answerer,
            None => mdns::Answerer::on(self.port)?,
        };
        self.answerer.insert(answerer).follow(&self.own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bind;
    use rustls::pki_types::{pem::PemObject, CertificateDer, ServerName};
    use std::net::UdpSocket;
    use std::sync::{Arc, Mutex};

    /// Addresses that a test gives in place of the system.
    type Given = Arc<Mutex<Option<Vec<Ipv4Addr>>>>;

    fn give(given: &Given, addresses: &[[u8; 4]]) {
        *given.lock().unwrap() = Some(addresses.iter().copied().map(Ipv4Addr::from).collect());
    }

    /// A follower of `given`, and the port where its answerer hears.
    fn follower(given: &Given, certificate: Option<(tls::Signer, Vec<Ipv4Addr>)>) -> (Follower<impl Fn() -> Option<Vec<Ipv4Addr>> + Send + 'static>, u16) {
        // A port that was free a moment ago.
        let port = UdpSocket::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
        let door = Door { port: 443, bind: Bind::Lan, https: true, name: Some("desk".to_string()) };
        let given = given.clone();
        (Follower::new(move || given.lock().unwrap().clone(), port, door, certificate), port)
    }

    /// The address that `mando.local` gets when asked straight at this port.
    fn resolved(port: u16) -> Option<[u8; 4]> {
        let asker = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        asker.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        let question = b"\x12\x34\0\0\0\x01\0\0\0\0\0\0\x05mando\x05local\0\0\x01\0\x01";
        asker.send_to(question, ("127.0.0.1", port)).unwrap();
        let mut reply = [0u8; 512];
        let (length, _) = asker.recv_from(&mut reply).ok()?;
        // After the question: the name (13 bytes), kind, class, time, length, and the address.
        let at = question.len() + 13 + 10;
        reply[..length].get(at..at + 4)?.try_into().ok()
    }

    #[test]
    fn an_address_that_comes_after_the_start_is_answered_and_told() {
        let given = Given::default();
        give(&given, &[]);
        let (mut follower, port) = follower(&given, None);
        let waits = follower.look().unwrap();
        assert!(waits.starts_with("waiting for an address"), "{waits}");
        assert_eq!(resolved(port), None);
        // The same is not told twice.
        assert_eq!(follower.look(), None);
        // The one address that takes multicast on every computer.
        give(&given, &[[127, 0, 0, 1]]);
        assert_eq!(follower.look().unwrap(), "mando.local is answered, with 127.0.0.1");
        assert_eq!(resolved(port), Some([127, 0, 0, 1]));
        // Joined already, which is no failure.
        assert_eq!(follower.look(), None);
        give(&given, &[]);
        assert_eq!(follower.look(), Some(waits));
        assert_eq!(resolved(port), None);
    }

    #[test]
    fn a_changed_address_is_the_one_answered() {
        let given = Given::default();
        give(&given, &[[192, 0, 2, 5]]);
        let (mut follower, port) = follower(&given, None);
        follower.look();
        assert_eq!(resolved(port), Some([192, 0, 2, 5]));
        give(&given, &[[192, 0, 2, 77]]);
        follower.look();
        assert_eq!(resolved(port), Some([192, 0, 2, 77]));
        // A list that could not be read changes nothing.
        *given.lock().unwrap() = None;
        assert_eq!(follower.look(), None);
        assert_eq!(resolved(port), Some([192, 0, 2, 77]));
    }

    /// Whether a device that trusts this authority takes the server under this address.
    fn trusted(server: &Arc<rustls::ServerConfig>, authority: &str, address: &'static str) -> bool {
        let mut roots = rustls::RootCertStore::empty();
        roots.add(CertificateDer::from_pem_slice(authority.as_bytes()).unwrap()).unwrap();
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let client = rustls::ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap();
        let client = Arc::new(client.with_root_certificates(roots).with_no_client_auth());
        let mut client = rustls::ClientConnection::new(client, ServerName::try_from(address).unwrap()).unwrap();
        let mut server = rustls::ServerConnection::new(server.clone()).unwrap();
        while client.is_handshaking() || server.is_handshaking() {
            let mut sent = Vec::new();
            while client.wants_write() {
                client.write_tls(&mut sent).unwrap();
            }
            server.read_tls(&mut sent.as_slice()).unwrap();
            server.process_new_packets().unwrap();
            let mut sent = Vec::new();
            while server.wants_write() {
                server.write_tls(&mut sent).unwrap();
            }
            client.read_tls(&mut sent.as_slice()).unwrap();
            if client.process_new_packets().is_err() {
                return false;
            }
        }
        true
    }

    #[test]
    fn the_certificate_follows_the_address_under_the_same_authority() {
        let folder = std::env::temp_dir().join(format!("mando-follows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let tls::Identity { server, authority, signer } = tls::identity_in(&folder, "desk", vec!["localhost".to_string()]).unwrap();
        let files = || ["authority.crt", "authority.key"].map(|file| std::fs::read(folder.join(file)).unwrap());
        let made = files();
        let given = Given::default();
        give(&given, &[]);
        let (mut follower, _) = follower(&given, Some((signer, Vec::new())));
        follower.look();
        assert!(!trusted(&server, &authority, "192.0.2.5"));
        give(&given, &[[192, 0, 2, 5]]);
        follower.look();
        assert!(trusted(&server, &authority, "192.0.2.5"));
        assert!(trusted(&server, &authority, "mando.local"));
        give(&given, &[[192, 0, 2, 77]]);
        follower.look();
        assert!(trusted(&server, &authority, "192.0.2.77"));
        assert!(!trusted(&server, &authority, "192.0.2.5"));
        assert_eq!(files(), made);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
