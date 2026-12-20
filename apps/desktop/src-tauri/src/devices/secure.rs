//! Companion TLS over the reliable GATT byte stream. A candidate certificate
//! proves key possession before it can be compared in the pairing dialog.
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, Error, SignatureScheme};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Cursor, Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};

pub const CAPABILITY_UUID: &str = "8ab13ae3-cb61-4d17-a3e1-3204e5c6ea45";
pub const TLS_FRAME: u8 = 0xa2;
pub const CAPABILITY_PROBE: u8 = 0xa3;
pub const MAX_PAYLOAD: usize = 16384;
pub const TRUST: u8 = 1;
pub const READY: u8 = 2;
pub const SNAPSHOT: u8 = 3;
pub const REVOKE: u8 = 4;
pub const PET_BEGIN: u8 = 10;
pub const PET_OFFSET: u8 = 11;
pub const PET_CHUNK: u8 = 12;
pub const PET_END: u8 = 13;
pub const PET_RESULT: u8 = 14;
pub const PET_ERROR: u8 = 16;
pub const IDENTITY_CHANGED: &str = "companion identity changed";

#[derive(Debug)]
struct Verify(Option<[u8; 32]>);

#[allow(deprecated)] // ESP-IDF interoperates with the P-256 ring provider.
impl ServerCertVerifier for Verify {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if self.0.is_some_and(|pin| fingerprint(cert) != pin) {
            return Err(Error::General(IDENTITY_CHANGED.into()));
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.3 required".into()))
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            sig,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}

fn fingerprint(cert: &CertificateDer<'_>) -> [u8; 32] {
    Sha256::digest(cert.as_ref()).into()
}

#[derive(Serialize, Deserialize)]
struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
}

impl Identity {
    fn generate(name: &str) -> Result<Self, rcgen::Error> {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
        let cert = rcgen::CertificateParams::new(vec![name.into()])?.self_signed(&key)?;
        Ok(Self {
            cert: cert.der().to_vec(),
            key: key.serialize_der(),
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Binding {
    pub device_id: String,
    pub pin: [u8; 32],
    pub paused: bool,
}

#[derive(Clone)]
pub struct DeviceConfirmation {
    pub generation: u64,
    pub code: String,
    pub accepted: bool,
}

#[derive(Default)]
pub struct TrustState {
    pub confirmation: Mutex<Option<DeviceConfirmation>>,
    file: Mutex<()>,
}

impl TrustState {
    fn location(name: &str) -> PathBuf {
        crate::settings::data_dir().join(name)
    }
    pub fn binding(&self) -> Option<Binding> {
        let _lock = self.file.lock().unwrap();
        serde_json::from_slice(&std::fs::read(Self::location("companion-trust.json")).ok()?).ok()
    }
    pub fn store(&self, entry: &Binding) -> io::Result<()> {
        let _lock = self.file.lock().unwrap();
        crate::settings::write_private_json(&Self::location("companion-trust.json"), entry)
    }
    pub fn forget(&self) -> io::Result<()> {
        let _lock = self.file.lock().unwrap();
        match std::fs::remove_file(Self::location("companion-trust.json")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
    fn identity(&self) -> Result<Identity, Box<dyn std::error::Error + Send + Sync>> {
        let _lock = self.file.lock().unwrap();
        fn create() -> Result<Identity, rcgen::Error> {
            Identity::generate("islet-desktop")
        }
        #[cfg(target_os = "macos")]
        if std::env::var_os("ISLET_PET_HOME").is_none() {
            use security_framework::passwords::{get_generic_password, set_generic_password};
            const SERVICE: &str = "Islet Pet Companion";
            const ACCOUNT: &str = "TLS identity";
            return match get_generic_password(SERVICE, ACCOUNT) {
                Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
                Err(error) if error.code() == -25300 => {
                    let id = create()?;
                    set_generic_password(SERVICE, ACCOUNT, &serde_json::to_vec(&id)?)?;
                    Ok(id)
                }
                Err(error) => Err(error.into()),
            };
        }
        let path = Self::location("companion-identity.json");
        match std::fs::read(&path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let id = create()?;
                crate::settings::write_private_json(&path, &id)?;
                Ok(id)
            }
            Err(error) => Err(error.into()),
        }
    }
    #[allow(deprecated)] // Opt in to the ESP-IDF-compatible P-256 provider.
    pub fn connect(&self, pin: Option<[u8; 32]>) -> Result<SecureChannel, String> {
        let identity = self
            .identity()
            .map_err(|_| "无法读取电脑设备身份".to_owned())?;
        SecureChannel::new(identity, pin)
    }
}

pub struct SecureChannel {
    tls: ClientConnection,
    plain: Vec<u8>,
}

impl SecureChannel {
    #[allow(deprecated)]
    fn new(identity: Identity, pin: Option<[u8; 32]>) -> Result<Self, String> {
        let mut config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(|_| "无法配置设备安全通道".to_owned())?
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(Verify(pin)))
                .with_client_auth_cert(
                    vec![identity.cert.into()],
                    PrivatePkcs8KeyDer::from(identity.key).into(),
                )
                .map_err(|_| "电脑设备身份无效".to_owned())?;
        config.alpn_protocols = vec![V4.to_vec(), V3.to_vec()];
        config.resumption = rustls::client::Resumption::disabled();
        let tls = ClientConnection::new(
            Arc::new(config),
            ServerName::try_from("islet-board").unwrap(),
        )
        .map_err(|_| "无法开始设备确认".to_owned())?;
        Ok(SecureChannel {
            tls,
            plain: Vec::new(),
        })
    }
    pub fn enhanced(&self) -> bool {
        matches!(self.tls.alpn_protocol(), Some(V3 | V4))
    }
    pub fn peer(&self) -> Option<([u8; 32], String)> {
        if self.tls.is_handshaking() {
            return None;
        }
        let cert = self.tls.peer_certificates()?.first()?;
        let code = self
            .tls
            .export_keying_material([0u8; 4], b"EXPORTER-Islet-device-confirmation", None)
            .ok()?;
        Some((
            fingerprint(cert),
            format!("{:06}", u32::from_be_bytes(code) % 1_000_000),
        ))
    }
    pub fn receive(&mut self, data: &[u8]) -> io::Result<Vec<(u8, Vec<u8>)>> {
        let mut cursor = Cursor::new(data);
        let mut messages = Vec::new();
        while cursor.position() < data.len() as u64 {
            if self.tls.read_tls(&mut cursor)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.tls.process_new_packets().map_err(io::Error::other)?;
            let mut chunk = [0; MAX_PAYLOAD + 3];
            loop {
                match self.tls.reader().read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => self.plain.extend_from_slice(&chunk[..count]),
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) => return Err(error),
                }
            }
            while self.plain.len() >= 3 {
                let len = u16::from_le_bytes([self.plain[1], self.plain[2]]) as usize;
                if len > MAX_PAYLOAD {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                if self.plain.len() < len + 3 {
                    break;
                }
                let packet: Vec<_> = self.plain.drain(..len + 3).collect();
                messages.push((packet[0], packet[3..].to_vec()));
            }
        }
        Ok(messages)
    }
    pub fn send(&mut self, kind: u8, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > MAX_PAYLOAD || self.tls.is_handshaking() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let len = (bytes.len() as u16).to_le_bytes();
        let mut packet = Vec::with_capacity(bytes.len() + 3);
        packet.extend_from_slice(&[kind, len[0], len[1]]);
        packet.extend_from_slice(bytes);
        self.tls.writer().write_all(&packet)
    }
    pub fn outgoing(&mut self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        while self.tls.wants_write() {
            self.tls.write_tls(&mut out)?;
        }
        Ok(out)
    }
}

pub const TASK_QUERY: u8 = 20;
pub const TASK_RESULT: u8 = 21;
pub const TASK_ACTION: u8 = 22;
pub const TASK_OUTCOME: u8 = 23;
pub const PAUSE: u8 = 24;
pub const HEARTBEAT: u8 = 25;
pub const HOST_QUERY: u8 = 26;
pub const HOST_RESULT: u8 = 27;
const V3: &[u8] = b"islet-companion/3";
const V4: &[u8] = b"islet-companion/4";

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;
    use rustls::{RootCertStore, ServerConfig, ServerConnection};

    fn identity(name: &str) -> Identity {
        Identity::generate(name).unwrap()
    }

    fn server(client: &Identity, board: Identity, protocols: &[&[u8]]) -> ServerConnection {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut roots = RootCertStore::empty();
        roots.add(client.cert.clone().into()).unwrap();
        let client_verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
            Arc::new(roots),
            provider.clone(),
        )
        .build()
        .unwrap();
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_client_cert_verifier(client_verifier)
            .with_single_cert(
                vec![board.cert.into()],
                PrivatePkcs8KeyDer::from(board.key).into(),
            )
            .unwrap();
        config.alpn_protocols = protocols.iter().map(|protocol| protocol.to_vec()).collect();
        ServerConnection::new(Arc::new(config)).unwrap()
    }

    fn exchange(
        client: &mut SecureChannel,
        server: &mut ServerConnection,
    ) -> io::Result<Vec<(u8, Vec<u8>)>> {
        for part in client.outgoing()?.chunks(37) {
            server.read_tls(&mut Cursor::new(part))?;
            server.process_new_packets().map_err(io::Error::other)?;
        }
        let mut wire = Vec::new();
        while server.wants_write() {
            server.write_tls(&mut wire)?;
        }
        let mut messages = Vec::new();
        for part in wire.chunks(53) {
            messages.extend(client.receive(part)?);
        }
        Ok(messages)
    }

    #[test]
    fn fragmented_tls_matches_exporter_and_passes_maximum_message() {
        let desktop = identity("islet-desktop");
        let board = identity("islet-board");
        let pin = Sha256::digest(&board.cert).into();
        let mut server = server(&desktop, board, &[]);
        let mut client = SecureChannel::new(desktop, Some(pin)).unwrap();
        exchange(&mut client, &mut server).unwrap();
        exchange(&mut client, &mut server).unwrap();
        assert!(!client.enhanced());
        assert_eq!(client.tls.alpn_protocol(), None);
        let shared = server
            .export_keying_material([0; 4], b"EXPORTER-Islet-device-confirmation", None)
            .unwrap();
        assert_eq!(
            client.peer(),
            Some((
                pin,
                format!("{:06}", u32::from_be_bytes(shared) % 1_000_000)
            ))
        );
        let payload = vec![42; MAX_PAYLOAD];
        server.writer().write_all(&[TASK_RESULT, 0, 64]).unwrap();
        server.writer().write_all(&payload).unwrap();
        assert_eq!(
            exchange(&mut client, &mut server).unwrap(),
            vec![(TASK_RESULT, payload)]
        );
    }

    #[test]
    fn prefers_v4_and_keeps_v3_eight_host_compatibility() {
        for (protocols, expected) in [(&[V4, V3][..], V4), (&[V3][..], V3)] {
            let desktop = identity("islet-desktop");
            let mut server = server(&desktop, identity("islet-board"), protocols);
            let mut client = SecureChannel::new(desktop, None).unwrap();
            assert!(!client.enhanced());
            exchange(&mut client, &mut server).unwrap();
            exchange(&mut client, &mut server).unwrap();
            assert!(client.enhanced());
            assert_eq!(client.tls.alpn_protocol(), Some(expected));
            assert_eq!(server.alpn_protocol(), Some(expected));
        }
    }

    #[test]
    fn pinned_identity_change_stops_the_handshake() {
        let desktop = identity("islet-desktop");
        let mut server = server(&desktop, identity("islet-board"), &[V4, V3]);
        let mut client = SecureChannel::new(desktop, Some([0; 32])).unwrap();
        let error = exchange(&mut client, &mut server).unwrap_err();
        assert!(
            matches!(error.get_ref().and_then(|err| err.downcast_ref::<Error>()),
            Some(Error::General(message)) if message == IDENTITY_CHANGED)
        );
        assert!(client.peer().is_none());
    }
}
