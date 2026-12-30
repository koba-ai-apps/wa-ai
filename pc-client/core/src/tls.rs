//! サーバーとの TLS 1.3（rustls・ring）。段P0a の試作（spike-tls）を部品にした物。
//!
//! 認証局は使わない。相手の葉の証明書の DER の SHA-256（サーバーの `cert_pin` と同じ値）を握手の中で定数時間で照らし、
//! 違えば `ConnectError::BadPin`（登録のやり直しの合図・何も送らない）。名前・期限・鎖は見ない（署名の検証は rustls の ring の物）。
//! TLS 1.3 だけ（1.2 は版の一覧に入れない）・SNI は送らない。

use crate::i18n::{t as tr, tf};
use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms, ring};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, OtherError, SignatureScheme, StreamOwned};
use sha2::{Digest, Sha256};

/// つなぐ・握手を終える・最初の行を読む、それぞれの持ち時間（サーバーの AUTH_SEC も 3 秒）。
pub const TIMEOUT: Duration = Duration::from_secs(3);
/// TCP のつなぎの持ち時間（スマホの Link と同じ 2 秒）。
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// 証明書の値（DER の SHA-256）。
pub type Pin = [u8; 32];

/// 証明書の値が違った（登録のやり直しの合図）。rustls の握手の失敗の中に入れて運ぶ。
#[derive(Debug)]
struct BadPin;

impl std::fmt::Display for BadPin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BADPIN")
    }
}

impl std::error::Error for BadPin {}

/// つなぎの失敗の分け方。
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectError {
    /// 証明書の値が違う（PC の証明書を作り直した・偽のサーバー）。
    BadPin,
    /// 網の失敗（つながらない・握手が3秒で終わらない・切れた）。
    Net(String),
    /// TLS の失敗（版が合わない・署名が壊れている等・値の違いではない）。
    Tls(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectError::BadPin => f.write_str(tr("tls.bad_pin")),
            ConnectError::Net(e) => f.write_str(&tf("tls.net", &[("e", e)])),
            ConnectError::Tls(e) => write!(f, "TLS: {e}"),
        }
    }
}

impl std::error::Error for ConnectError {}

/// 定数時間の比べ（差を全部 OR して最後に1回だけ判る）。
pub fn ct_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut d = 0u8;
    for i in 0..32 {
        d |= a[i] ^ b[i];
    }
    d == 0
}

/// 葉の証明書の DER の SHA-256 だけを見る照らし役（名前・期限・鎖は見ない）。
#[derive(Debug)]
pub struct PinVerifier {
    want: Pin,
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let got: Pin = Sha256::digest(end_entity.as_ref()).into();
        if ct_eq(&got, &self.want) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(CertificateError::Other(OtherError(Arc::new(BadPin)))))
        }
    }

    // TLS 1.2 は版の一覧に入れない＝ここへは来ない。来ても署名は ring に任せる。
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// DER の SHA-256。
pub fn pin_of_der(der: &[u8]) -> Pin {
    Sha256::digest(der).into()
}

/// PEM の最初の証明書の値（pc_remote.cert_pin と同じ）。
pub fn pin_of_pem_file(path: &str) -> Result<Pin, String> {
    let der = CertificateDer::from_pem_file(path).map_err(|e| tf("tls.pem", &[("path", path), ("e", &e.to_string())]))?;
    Ok(pin_of_der(der.as_ref()))
}

/// 16進64桁 → 値（keys.json・pair で渡る形・大文字小文字は問わない）。
pub fn parse_pin(s: &str) -> Result<Pin, String> {
    let b = s.trim().as_bytes();
    if b.len() != 64 {
        return Err(tf("tls.pin_len", &[("n", &b.len().to_string())]));
    }
    let nib = |c: u8| match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        b'A'..=b'F' => Ok(c - b'A' + 10),
        _ => Err(tr("tls.pin_hex").to_string()),
    };
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = nib(b[2 * i])? << 4 | nib(b[2 * i + 1])?;
    }
    Ok(out)
}

/// 値の固定の設定（TLS 1.3 だけ・SNI なし・クライアント証明書なし）。
pub fn client_config(pin: Pin) -> Arc<ClientConfig> {
    // ring 版の既定は 0.23.48 から非推奨（量子耐性の鍵交換が無いだけ・TLS 1.3 の x25519/P-256 は使える）。サーバーは Python の ssl なので足りる。
    #[allow(deprecated)]
    let provider: Arc<CryptoProvider> = Arc::new(ring::default_provider());
    let verifier = Arc::new(PinVerifier { want: pin, algs: provider.signature_verification_algorithms });
    let mut cfg = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .expect("TLS 1.3 は ring の既定に入っている")
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    cfg.enable_sni = false; // 名前は送らない（サーバーは名前を見ない）
    cfg.resumption = rustls::client::Resumption::disabled(); // 再開（握手を省く）は使わない＝毎回握手の中で値を照らす
    Arc::new(cfg)
}

/// 握手の失敗が BADPIN か（io::Error の中の rustls::Error の中の BadPin をたどる）。
pub fn is_badpin(e: &io::Error) -> bool {
    let Some(inner) = e.get_ref() else { return false };
    match inner.downcast_ref::<rustls::Error>() {
        Some(rustls::Error::InvalidCertificate(CertificateError::Other(o))) => o.0.downcast_ref::<BadPin>().is_some(),
        _ => false,
    }
}

fn timed_out(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

/// つないだ TLS の流れ（読み書きは同じスレッドで）。
pub type Stream = StreamOwned<ClientConnection, TcpStream>;

/// つなぐ → TLS 1.3 の握手（`handshake` までに終える）。アプリの字は1バイトも書かない（TLS の握手の部品だけ）。
pub fn connect(addr: SocketAddr, cfg: &Arc<ClientConfig>, connect: Duration, handshake: Duration) -> Result<Stream, ConnectError> {
    let sock = TcpStream::connect_timeout(&addr, connect).map_err(|e| ConnectError::Net(tf("tls.no_connect", &[("e", &e.to_string())])))?;
    let _ = sock.set_nodelay(true);
    // 値は照らすが名前は見ない＝入れ物として IP を渡す
    let name = ServerName::IpAddress(addr.ip().into());
    let mut conn = ClientConnection::new(cfg.clone(), name).map_err(|e| ConnectError::Tls(e.to_string()))?;
    let mut sock = sock;
    let end = Instant::now() + handshake;
    while conn.is_handshaking() {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ConnectError::Net(tf("tls.handshake_slow", &[("secs", &handshake.as_secs().to_string())])));
        }
        let _ = sock.set_read_timeout(Some(left));
        let _ = sock.set_write_timeout(Some(left));
        match conn.complete_io(&mut sock) {
            Ok(_) => {}
            Err(e) if timed_out(&e) => continue,
            Err(e) if is_badpin(&e) => return Err(ConnectError::BadPin),
            Err(e) if e.get_ref().is_some_and(|i| i.is::<rustls::Error>()) => return Err(ConnectError::Tls(e.to_string())),
            Err(e) => return Err(ConnectError::Net(tf("tls.handshake_fail", &[("e", &e.to_string())]))),
        }
    }
    // 握手の残り時間の値を持ち越さない（書きの持ち時間は握手と同じ長さ・読みの待ちは使う側が決める）
    let _ = sock.set_read_timeout(None);
    let _ = sock.set_write_timeout(Some(handshake));
    Ok(StreamOwned::new(conn, sock))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ct_eq_works() {
        let a = [7u8; 32];
        let mut b = a;
        assert!(ct_eq(&a, &b));
        b[31] ^= 1;
        assert!(!ct_eq(&a, &b));
        b = a;
        b[0] ^= 0x80;
        assert!(!ct_eq(&a, &b));
    }

    #[test]
    fn parse_pin_forms() {
        let hex = "5994c8a09da1b7273820f2fa89b06c42e2fc9755a147fad7b7a18937a9d5e263";
        let p = parse_pin(hex).unwrap();
        assert_eq!(p[0], 0x59);
        assert_eq!(p[31], 0x63);
        assert_eq!(parse_pin(&hex.to_uppercase()).unwrap(), p, "大文字でも同じ");
        assert_eq!(parse_pin(&format!(" {hex}\n")).unwrap(), p, "前後の空白は除く");
        assert!(parse_pin("abc").is_err());
        assert!(parse_pin(&format!("g{}", &hex[1..])).is_err());
    }

    /// M5: 毎回握手の中で値を照らす約束＝セッションの再開（握手を省く）を使わない。
    #[test]
    fn config_disables_resumption() {
        let d = format!("{:?}", client_config([0u8; 32]).resumption);
        assert!(d.contains("NoClientSessionStorage"), "再開が生きている: {d}");
    }

    #[test]
    fn config_has_no_sni() {
        assert!(!client_config([0u8; 32]).enable_sni);
    }
}
