//! The page over HTTPS, with no one else's help: this computer keeps a
//! certificate authority of its own, and signs a certificate for the names
//! and the addresses it has: at each start, and again when its addresses
//! change. A device that trusts the authority, once, trusts every such
//! certificate; until then its browser warns.
//!
//! The authority's key never leaves this computer. Who has it can pass for
//! any site to the devices that trust the authority: it is written for its
//! owner alone.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::CertifiedKey;
use rcgen::{BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair, KeyUsagePurpose};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Apple's devices refuse a certificate of a site that lasts longer than 825 days.
const SITE_DAYS: u32 = 800;
const AUTHORITY_DAYS: u32 = 3650;

fn other(error: rcgen::Error) -> io::Error {
    io::Error::other(format!("the certificate: {error}"))
}

/// `MANDO_TLS`, or the folder of the program in the user's configuration.
fn folder() -> io::Result<PathBuf> {
    let said = std::env::var_os("MANDO_TLS").filter(|value| !value.is_empty()).map(PathBuf::from);
    said.or_else(crate::computers::folder).ok_or_else(|| io::Error::other("no folder of the user to keep the certificate in"))
}

fn named(name: &str) -> DistinguishedName {
    let mut names = DistinguishedName::new();
    names.push(DnType::CommonName, name);
    names
}

/// The authority of this computer, as two PEM texts: its certificate, which
/// any device may have, and its key. Made the first time it is asked for.
fn authority(folder: &Path, computer: &str) -> io::Result<(String, String)> {
    let (certificate, key) = (folder.join("authority.crt"), folder.join("authority.key"));
    if let (Ok(certificate), Ok(made)) = (std::fs::read_to_string(&certificate), std::fs::read_to_string(&key)) {
        // A key from before the mode was forced, or copied here, may be readable by others.
        #[cfg(unix)]
        std::fs::set_permissions(&key, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        return Ok((certificate, made));
    }
    let pair = KeyPair::generate().map_err(other)?;
    let mut params = CertificateParams::default();
    params.distinguished_name = named(&format!("mando on {computer}"));
    // It signs sites and nothing under it.
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let now = SystemTime::now();
    params.not_before = (now - DAY).into();
    params.not_after = (now + DAY * AUTHORITY_DAYS).into();
    let made = (params.self_signed(&pair).map_err(other)?.pem(), pair.serialize_pem());
    crate::computers::ensure_folder(folder)?;
    {
        use std::io::Write;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&key)?;
        // The mode above is for a new file: one that was there keeps its own.
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        (&file).write_all(made.1.as_bytes())?;
    }
    std::fs::write(&certificate, &made.0)?;
    Ok(made)
}

/// The certificate of the site with the authority's after it, and the key
/// of the site. Each new connection gets the present one.
#[derive(Debug)]
struct Site(RwLock<Arc<CertifiedKey>>);

impl rustls::server::ResolvesServerCert for Site {
    fn resolve(&self, _: rustls::server::ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone())
    }
}

/// What a server over HTTPS needs.
pub struct Identity {
    pub server: Arc<rustls::ServerConfig>,
    /// The authority's certificate alone, as PEM: what a device is given to trust.
    pub authority: String,
    pub signer: Signer,
}

/// Signs the certificates of the site. It holds the authority as it was at
/// the start: a file that is lost later does not make another authority,
/// which no device would trust.
pub struct Signer {
    computer: String,
    issuer: Issuer<'static, KeyPair>,
    above: CertificateDer<'static>,
    site: Arc<Site>,
}

// The library would rather have a provider with post-quantum key
// exchange. That one needs a C toolchain that the board this is built
// on has not; `ring` is already here for the certificates.
#[allow(deprecated)]
fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// A new key, and a certificate of it for these names and addresses.
fn sign(computer: &str, names: Vec<String>, issuer: &Issuer<'static, KeyPair>, above: &CertificateDer<'static>) -> io::Result<Arc<CertifiedKey>> {
    let pair = KeyPair::generate().map_err(other)?;
    let mut params = CertificateParams::new(names).map_err(other)?;
    params.distinguished_name = named(&format!("mando page on {computer}"));
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.use_authority_key_identifier_extension = true;
    let now = SystemTime::now();
    params.not_before = (now - DAY).into();
    params.not_after = (now + DAY * SITE_DAYS).into();
    let site = params.signed_by(&pair, issuer).map_err(other)?;
    let key = PrivateKeyDer::Pkcs8(pair.serialize_der().into());
    let whole = CertifiedKey::from_der(vec![site.der().clone(), above.clone()], key, &provider()).map_err(io::Error::other)?;
    Ok(Arc::new(whole))
}

impl Signer {
    /// From now on the site has a certificate for these names and
    /// addresses. Open connections stay as they are.
    pub fn renew(&self, names: Vec<String>) -> io::Result<()> {
        let site = sign(&self.computer, names, &self.issuer, &self.above)?;
        *self.site.0.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = site;
        Ok(())
    }
}

/// A certificate for these names and addresses, signed by this computer's authority.
pub fn identity(computer: &str, names: Vec<String>) -> io::Result<Identity> {
    identity_in(&folder()?, computer, names)
}

/// The same with the authority of this folder.
pub fn identity_in(folder: &Path, computer: &str, names: Vec<String>) -> io::Result<Identity> {
    let (authority, key) = authority(folder, computer)?;
    let issuer = Issuer::from_ca_cert_pem(&authority, KeyPair::from_pem(&key).map_err(other)?).map_err(other)?;
    let above = CertificateDer::from_pem_slice(authority.as_bytes()).map_err(|error| io::Error::other(format!("the authority's certificate: {error}")))?;
    let site = Arc::new(Site(RwLock::new(sign(computer, names, &issuer, &above)?)));
    // TLS 1.2 and 1.3 with the choices of the library, and no certificate asked of the caller.
    let server = rustls::ServerConfig::builder_with_provider(Arc::new(provider()))
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_no_client_auth()
        .with_cert_resolver(site.clone());
    Ok(Identity { server: Arc::new(server), authority, signer: Signer { computer: computer.to_string(), issuer, above, site } })
}

/// Where the authority's certificate is kept, to tell the owner.
pub fn place() -> Option<PathBuf> {
    folder().ok().map(|folder| folder.join("authority.crt"))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_key_of_the_authority_is_the_owners_alone_also_when_it_was_there() {
        let folder = std::env::temp_dir().join(format!("mando-authority-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let made = authority(&folder, "here").unwrap();
        let key = folder.join("authority.key");
        let mode = || std::fs::metadata(&key).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(), 0o600);
        std::fs::set_permissions(&key, PermissionsExt::from_mode(0o644)).unwrap();
        // The second time nothing is made: the same pair, and the mode put right.
        assert_eq!(authority(&folder, "here").unwrap(), made);
        assert_eq!(mode(), 0o600);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
