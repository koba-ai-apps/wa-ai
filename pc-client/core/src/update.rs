//! PC 版の更新: 配布サーバーから新しい版を取りに来て、署名を確かめ、exe を入れ替える。形はサーバーの更新（pc-remote/pcr_update.py）と同じ。
//!
//! - 配布サーバー: `<口>/app/<パッケージ名>/latest`（版のカード `version_code`・`version_name`・`sha256`・`size`・`sig`）と `/file`（中身）。素の http（家の網・Tailscale だけの口）。
//! - 本物の確かめ: 組む台の RSA 鍵で「名前・版の番号・版・sha256・大きさ」に付けた署名（PKCS#1 v1.5・SHA-256）を、exe に入れた公開の鍵で確かめる。
//!   署名が合わないカードは使わない・取った中身がカードの大きさと sha256 に合わなければ捨てる。今の版以下は入れない（古い版へ戻さない）。
//! - 入れ替え: 動いている exe は消せないが名前は変えられる＝今の exe を `.old` にして、新しい物を同じ名前で置く（失敗は元へ戻す）。
//!
//! 口・パッケージ名・公開の鍵は呼ぶ側が渡す（ここに決め打ちしない）。

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 中身の大きさの上限（配布サーバーの上限と同じ）。
pub const MAX_SIZE: u64 = 64 * 1024 * 1024;
/// 版のカードの大きさの上限。
const MAX_LATEST: u64 = 64 * 1024;

/// 配り方（口・名前・公開の鍵）。
#[derive(Clone, Debug, Default)]
pub struct Dist {
    pub pkg: String,
    /// `http://住所:口`（先に書いた物から当たる）。
    pub bases: Vec<String>,
    /// (鍵の番号, 公開の鍵の n の大きい順のバイト列)。e は 65537。
    pub keys: Vec<(u32, Vec<u8>)>,
}

impl Dist {
    pub fn usable(&self) -> bool {
        !self.pkg.is_empty() && !self.bases.is_empty() && !self.keys.is_empty()
    }
}

/// 版のカード（形と署名を確かめた物）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub code: u32,
    pub name: String,
    pub sha256: String,
    pub size: u64,
    pub sig: String,
}

/// 新しい版が無い・取れない訳（画面には出さない・記録と `--update-check` だけ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// どの口にも届かない・置かれていない。
    Unreachable(String),
    /// カードの形が違う。
    BadShape,
    /// 署名が合わない（版の字）。
    BadSignature(String),
    /// 今の版以下（配布サーバーの版の字）。
    UpToDate(String),
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Why::Unreachable(e) => write!(f, "cannot reach the distribution server ({e})"),
            Why::BadShape => f.write_str("the version card has a wrong shape"),
            Why::BadSignature(v) => write!(f, "the signature does not match ({v})"),
            Why::UpToDate(v) => write!(f, "no newer version (server has {v})"),
        }
    }
}

/// '' → 9037（大小を整数で比べる・配布サーバーの `version_code` と同じ）。形が違えば None。
pub fn version_code(name: &str) -> Option<u32> {
    let parts: Vec<&str> = name.split('.').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let n = |i: usize| parts.get(i).map_or(Some(0), |p| p.parse::<u32>().ok());
    Some(n(0)? * 1_000_000 + n(1)? * 1000 + n(2)?)
}

/// 署名する文（publish.sh と同じ形・最後に改行）。
pub fn signed_text(pkg: &str, i: &Info) -> String {
    format!("{pkg}\n{}\n{}\n{}\n{}\n", i.code, i.name, i.sha256, i.size)
}

/// 版のカードの JSON → 形の合った物（署名はまだ見ない）。
pub fn parse_latest(raw: &[u8], pkg: &str) -> Option<Info> {
    let j: serde_json::Value = serde_json::from_slice(raw).ok()?;
    let o = j.as_object()?;
    if o.get("package").is_some_and(|p| !p.is_null() && p.as_str() != Some(pkg)) {
        return None;
    }
    let code = u32::try_from(o.get("version_code")?.as_u64()?).ok()?;
    let name = o.get("version_name")?.as_str()?;
    let sha256 = o.get("sha256")?.as_str()?;
    let size = o.get("size")?.as_u64()?;
    let sig = o.get("sig")?.as_str()?;
    let hex = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    (version_code(name) == Some(code) && code > 0 && hex && size > 0 && size <= MAX_SIZE)
        .then(|| Info { code, name: name.to_owned(), sha256: sha256.to_owned(), size, sig: sig.to_owned() })
}

/// カードの `sig`（`<鍵の番号>:<base64>`）が、持っている鍵でカードの値に合うか。
pub fn check_sig(info: &Info, dist: &Dist) -> bool {
    use base64::Engine;
    let Some((kid, b64)) = info.sig.split_once(':') else { return false };
    let Ok(kid) = kid.parse::<u32>() else { return false };
    let Some((_, n)) = dist.keys.iter().find(|(k, _)| *k == kid) else { return false };
    let Ok(sig) = base64::engine::general_purpose::STANDARD.decode(b64) else { return false };
    let key = ring::signature::RsaPublicKeyComponents { n: n.as_slice(), e: &[1u8, 0, 1][..] };
    key.verify(&ring::signature::RSA_PKCS1_2048_8192_SHA256, signed_text(&dist.pkg, info).as_bytes(), &sig).is_ok()
}

/// `http://住所:口/…` を開いて、200 の中身の読み口と、言われた長さを返す。
fn http_get(url: &str, timeout: Duration) -> std::io::Result<(std::io::BufReader<TcpStream>, Option<u64>)> {
    use std::io::{BufRead, Error};
    let rest = url.strip_prefix("http://").ok_or_else(|| Error::other("only http://"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let addr = host.to_socket_addrs()?.next().ok_or_else(|| Error::other("unknown address"))?;
    let mut s = TcpStream::connect_timeout(&addr, timeout)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    // 1 回で送る（細切れに送らない）
    s.write_all(format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes())?;
    let mut r = std::io::BufReader::new(s);
    let mut head = 0usize;
    let mut line = String::new();
    let mut read_line = |r: &mut std::io::BufReader<TcpStream>, line: &mut String| -> std::io::Result<()> {
        line.clear();
        head += r.by_ref().take(8192).read_line(line)?;
        if head > 32 * 1024 || !line.ends_with('\n') {
            return Err(Error::other("response head too long or cut off"));
        }
        Ok(())
    };
    read_line(&mut r, &mut line)?;
    if line.split_whitespace().nth(1) != Some("200") {
        return Err(Error::other(format!("HTTP {}", line.split_whitespace().nth(1).unwrap_or("?"))));
    }
    let mut len = None;
    loop {
        read_line(&mut r, &mut line)?;
        let l = line.trim();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().ok();
            } else if k.eq_ignore_ascii_case("transfer-encoding") {
                return Err(Error::other("chunked responses are not read"));
            }
        }
    }
    Ok((r, len))
}

/// 配布サーバーを順に見て、今の版（`current`）より新しい、署名の合ったカードと、その口を返す。
pub fn fetch_latest(dist: &Dist, current: u32, timeout: Duration) -> Result<(Info, String), Why> {
    let mut why = "no server".to_owned();
    for base in &dist.bases {
        let url = format!("{}/app/{}/latest", base.trim_end_matches('/'), dist.pkg);
        let raw = http_get(&url, timeout).and_then(|(r, len)| {
            let mut v = Vec::new();
            r.take(len.unwrap_or(MAX_LATEST).min(MAX_LATEST)).read_to_end(&mut v)?;
            Ok(v)
        });
        let raw = match raw {
            Ok(v) => v,
            Err(e) => {
                why = e.to_string();
                continue;
            }
        };
        let info = parse_latest(&raw, &dist.pkg).ok_or(Why::BadShape)?;
        if !check_sig(&info, dist) {
            return Err(Why::BadSignature(info.name));
        }
        if info.code <= current {
            return Err(Why::UpToDate(info.name));
        }
        return Ok((info, base.clone()));
    }
    Err(Why::Unreachable(why))
}

/// ファイルがカードの大きさと sha256 に合うか。
pub fn verify_file(path: &Path, info: &Info) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n = 0u64;
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(k) => {
                n += k as u64;
                if n > info.size {
                    return false;
                }
                h.update(&buf[..k]);
            }
            Err(_) => return false,
        }
    }
    n == info.size && hex(&h.finalize()) == info.sha256
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `exe` の隣の、前に取って置く名前・入れ替えた前の名前。
pub fn staged_path(exe: &Path) -> PathBuf {
    with_suffix(exe, ".new")
}

pub fn old_path(exe: &Path) -> PathBuf {
    with_suffix(exe, ".old")
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// 中身を `exe` の隣（`<exe>.new`）へ取り、大きさと sha256 を確かめて置く。前に取って確かめた物があれば取り直さない。
pub fn download(dist: &Dist, info: &Info, base: &str, exe: &Path, timeout: Duration) -> std::io::Result<PathBuf> {
    use std::io::Error;
    let dest = staged_path(exe);
    if verify_file(&dest, info) {
        return Ok(dest);
    }
    let part = with_suffix(exe, ".part");
    let got = (|| {
        let url = format!("{}/app/{}/file", base.trim_end_matches('/'), dist.pkg);
        let (r, _) = http_get(&url, timeout)?;
        let mut f = std::fs::File::create(&part)?;
        std::io::copy(&mut r.take(info.size + 1), &mut f)?;
        f.sync_all()?;
        drop(f);
        if !verify_file(&part, info) {
            return Err(Error::other("size or sha256 differs from the version card"));
        }
        std::fs::rename(&part, &dest)
    })();
    if got.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    got.map(|()| dest)
}

/// 動いている `exe` を `.old` にして、確かめ直した `new` を同じ名前に置く。失敗したら元へ戻す。
pub fn swap(exe: &Path, new: &Path, info: &Info) -> std::io::Result<()> {
    if !verify_file(new, info) {
        return Err(std::io::Error::other("the new file changed after download"));
    }
    let old = old_path(exe);
    if old.exists() {
        std::fs::remove_file(&old)?;
    }
    std::fs::rename(exe, &old)?;
    if let Err(e) = std::fs::rename(new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(e);
    }
    Ok(())
}

/// 新しい版を見つけた時にする事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// 聞かずに入れ替える。
    Install,
    /// 知らせて、押されたら入れ替える。
    Ask,
}

/// 「起動の時」の長さの上限。これだけたっても版のカードを取れなければ終える（使っている最中に聞かずに閉じない）。
pub const START_WINDOW: Duration = Duration::from_secs(10 * 60);

/// (この回の確かめが「起動の時」か, 次の回もそうか)。起動の時＝起動してから `START_WINDOW` の内で最初に版のカードを取れた回まで。
/// 届かない間（網がまだつながっていない等）は次の回へ持ち越す。
/// `failed` はこの回の失敗の訳（カードを取れて新しければ None）・`since_start` は起動からこの回のカードの答えが出るまで。
pub fn still_at_start(at_start: bool, failed: Option<&Why>, since_start: Duration) -> (bool, bool) {
    let now = at_start && since_start < START_WINDOW;
    (now, now && matches!(failed, Some(Why::Unreachable(_))))
}

/// 1 回の確かめ: カードを見て、新しければ本体を取って確かめる。返りは (カード, 置いた道, この回が「起動の時」か)。
/// `at_start` は次の回の「起動の時」へ書き換える。`since_start` は起動からの長さ（カードの後と本体の後に聞く）。
/// 起動の時にカードは取れて本体の取得だけ失敗した時は、ウィンドウの内なら次の回へ持ち越す。取得が長引いてウィンドウを過ぎた回は、起動の時にしない。
pub fn check_once(dist: &Dist, current: u32, exe: &Path, timeout: Duration, at_start: &mut bool, since_start: impl Fn() -> Duration) -> Result<(Info, PathBuf, bool), String> {
    let got = fetch_latest(dist, current, timeout);
    let (first, next) = still_at_start(*at_start, got.as_ref().err(), since_start());
    *at_start = next;
    let (info, base) = got.map_err(|w| w.to_string())?;
    let path = download(dist, &info, &base, exe, timeout);
    let within = first && since_start() < START_WINDOW;
    match path {
        Ok(path) => Ok((info, path, within)),
        Err(e) => {
            *at_start = within;
            Err(format!("download failed ({e})"))
        }
    }
}

/// 聞かずに入れるのは、設定が入で、起動の時の確かめで、その版をまだ自動で試していない時だけ
/// （入れても版が上がらなかった時に、開き直しを繰り返さない）。
pub fn decide(auto: bool, at_start: bool, tried: Option<u32>, code: u32) -> Decision {
    if auto && at_start && tried.is_none_or(|t| code > t) { Decision::Install } else { Decision::Ask }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    // 試験だけの鍵（作って署名した後、秘密の鍵は捨てた）の公開の n と、下の中身の署名
    const N_HEX: &str = "B4BB324C648F59F9609910986412C84CDB81876184566804402C1F5FEBB49105D7A670AC3A62F5C9AFAA511BB6C838AAD141F7AE09BCA3010477E2F30ECC69E675BECDEF6EDD217415E1E9F14E6396B9B63DF7EDEC99164B4178C0488BB13AF6D355D5D70D185989938CD469F41448C286EC236D16829FB3EC8B4E037DB36B7BFF9E7ECEB959A84AD28A1ED71897C997AB4F2E259168AACDC40856C3C54E319EB22CE17081570DAD0D58B0F0388356F5F9CC7D89FAD9BD5A4278B614076889F990082D599E6AB855F01848B0E4D93F278226D6E855F8D5D80271F7EC65F2E09D3BC22BC3FB911BA2E67190293C354EB238433499582DCDF845A0FD054112190E360DB697E290264982B7CE9577B70160A542B7A24D533E8C5F0C7FF26C9E4DE35031632AB8EC152003F87ED5A2BAFEEEFF7A2B6BEAD07E6B619E2DBEC5FB2C14490F771D98E29D51752516A9E4050D38489707B67940AA03BA6D034EA159A3FE021A2743F1BDCAEEC3C94772ACF9CA51CD3DFA53A67B6E4FADD639A99A888E77";
    const SIG: &str = "1:bVfbLynnMa8IF/0PXUrHBQdUe+c/KxCbrEHG9Jxo/axrGixqtgW56QWaUbujJFc4F/fQDo13EdZw6Kl6mBE1gkATpSorZSre8+zYCNNVbg2KvSYuWvUhAKcJgTQ89p/hW1E9s2P6dAF66edm4q86GwrVFGOeX7ZJ5/Ze2GIC9eVuKw+bYXZ2DsjiY/q0uDfwn7GIDb4VTH7csX4cYXudnFuxep5t7N7MMNqnHGlukcOTcUPniXsDTCtZRlnfzPsrLcu1uNMuJHSRGRGsDNYS6/H5U1m/QpKoJPlHRUbcIKFLtpVDBmcaBygc6I+lKQEuF3Nmq6ZPoz76zGlVTZGeh/UfeNWLLj8gkc9NVdPggfwUU9HLAV7Xmw73AzQci3JtkUXl/hUo+OAEhS8lXXGoWd5fARf5yMf8uTFY19IRu/p+Bk7XlqsABOP767GzOWnk7d8z7MmP392ohz2Zxcj04ZoYlOceNBqFpIvkspzZNlbhugXtHnYVUIfZxgocAIIL";
    const SHA: &str = "583f05a5df25d4bdf341f1c8a469559856a1130f4e7a4359d9bc4bac55119cff";
    const BODY: &[u8] = b"MZ fake tact exe for the update test\n";
    const PKG: &str = "test.tact.pc";

    fn dist(base: &str) -> Dist {
        let n = (0..N_HEX.len()).step_by(2).map(|i| u8::from_str_radix(&N_HEX[i..i + 2], 16).unwrap()).collect();
        Dist { pkg: PKG.into(), bases: vec![base.into()], keys: vec![(1, n)] }
    }

    fn latest_json(code: u32, name: &str, sig: &str) -> String {
        format!(r#"{{"version_code":{code},"version_name":"{name}","sha256":"{SHA}","size":{},"sig":"{sig}","package":"{PKG}"}}"#, BODY.len())
    }

    /// 偽の配布サーバー: `latest` と `file` を返す（`n` 回の頼みまで）。
    fn serve(latest: String, file: Vec<u8>, n: usize) -> String {
        serve_for(PKG, latest, file, n)
    }

    fn serve_for(pkg: &str, latest: String, file: Vec<u8>, n: usize) -> String {
        let (card, body_path) = (format!("GET /app/{pkg}/latest "), format!("GET /app/{pkg}/file "));
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming().take(n) {
                let mut s = s.unwrap();
                // 頭の終わり（空行）まで読む
                let mut got = Vec::new();
                let mut buf = [0u8; 512];
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf) {
                        Ok(k) if k > 0 => got.extend_from_slice(&buf[..k]),
                        _ => break,
                    }
                }
                let req = String::from_utf8_lossy(&got).into_owned();
                let body: Option<&[u8]> = if req.starts_with(&card) {
                    Some(latest.as_bytes())
                } else if req.starts_with(&body_path) {
                    Some(&file)
                } else {
                    None
                };
                match body {
                    Some(b) => {
                        let _ = write!(s, "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n", b.len());
                        let _ = s.write_all(b);
                    }
                    None => {
                        let _ = write!(s, "HTTP/1.0 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                    }
                }
            }
        });
        base
    }

    const T: Duration = Duration::from_secs(5);

    #[test]
    fn version_codes_compare_as_numbers_and_reject_other_shapes() {
        assert_eq!(version_code("0.9.37"), Some(9037));
        assert_eq!(version_code("1.11"), Some(1_011_000));
        assert!(version_code("0.10.0") > version_code("0.9.99"));
        for bad in ["", "1", "1.2.3.4", "1.a", "1..2", "1.1234", "-1.2", " 1.2"] {
            assert_eq!(version_code(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_signature_must_match_every_field_and_the_key_number() {
        let d = dist("http://127.0.0.1:1");
        let good = parse_latest(latest_json(9_009_009, "9.9.9", SIG).as_bytes(), PKG).unwrap();
        assert!(check_sig(&good, &d));
        for bad in [
            Info { code: 9_009_010, name: "9.9.10".into(), ..good.clone() },
            Info { size: good.size + 1, ..good.clone() },
            Info { sha256: "0".repeat(64), ..good.clone() },
            Info { sig: good.sig.replacen("1:", "2:", 1), ..good.clone() },
            Info { sig: "1:AAAA".into(), ..good.clone() },
        ] {
            assert!(!check_sig(&bad, &d), "{bad:?}");
        }
        // 別の名前（サーバーのカード）の署名は通らない
        assert!(!check_sig(&good, &Dist { pkg: "test.other".into(), ..d }));
    }

    #[test]
    fn a_card_with_the_wrong_shape_is_refused() {
        assert!(parse_latest(b"not json", PKG).is_none());
        assert!(parse_latest(latest_json(9, "9.9.9", SIG).as_bytes(), PKG).is_none(), "版の字と番号が合わない");
        assert!(parse_latest(latest_json(9_009_009, "9.9.9", SIG).as_bytes(), "test.other").is_none(), "別のアプリの札");
    }

    #[test]
    fn a_newer_signed_version_is_fetched_downloaded_and_swapped_in() {
        let base = serve(latest_json(9_009_009, "9.9.9", SIG), BODY.to_vec(), 2);
        let d = dist(&base);
        let (info, from) = fetch_latest(&d, 9037, T).unwrap();
        assert_eq!((info.name.as_str(), from.as_str()), ("9.9.9", base.as_str()));
        let dir = std::env::temp_dir().join(format!("tact-update-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("tact.exe");
        std::fs::write(&exe, b"old").unwrap();
        let new = download(&d, &info, &from, &exe, T).unwrap();
        assert_eq!(std::fs::read(&new).unwrap(), BODY);
        swap(&exe, &new, &info).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), BODY);
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"old");
        // 置いた後に中身が替わった物は入れない（元の exe も、戻す用の前の exe もそのまま）
        std::fs::write(staged_path(&exe), b"tampered").unwrap();
        assert!(swap(&exe, &staged_path(&exe), &info).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), BODY);
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"old");
        // 前の exe は次の入れ替えの時に上書きする
        std::fs::write(&exe, b"current").unwrap();
        std::fs::write(staged_path(&exe), BODY).unwrap();
        swap(&exe, &staged_path(&exe), &info).unwrap();
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"current");
        for p in [exe.clone(), old_path(&exe), staged_path(&exe)] {
            let _ = std::fs::remove_file(p);
        }
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn old_bad_or_missing_versions_are_not_installed() {
        let ok = latest_json(9_009_009, "9.9.9", SIG);
        let d = dist(&serve(ok.clone(), Vec::new(), 1));
        assert_eq!(fetch_latest(&d, 9_009_009, T), Err(Why::UpToDate("9.9.9".into())));
        let d = dist(&serve(latest_json(9_009_009, "9.9.9", "1:AAAA"), Vec::new(), 1));
        assert_eq!(fetch_latest(&d, 9037, T), Err(Why::BadSignature("9.9.9".into())));
        // 1 つ目の口が 404 なら次の口へ
        let empty = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://{}", empty.local_addr().unwrap());
        drop(empty);
        let good = serve(ok.clone(), Vec::new(), 1);
        let d = Dist { bases: vec![dead.clone(), good.clone()], ..dist(&good) };
        assert_eq!(fetch_latest(&d, 9037, T).map(|(_, b)| b), Ok(good));
        assert!(matches!(fetch_latest(&dist(&dead), 9037, T), Err(Why::Unreachable(_))));
        // 中身がカードと違えば、取った物は残さない
        let base = serve(ok, b"something else".to_vec(), 2);
        let d = dist(&base);
        let (info, from) = fetch_latest(&d, 9037, T).unwrap();
        let exe = std::env::temp_dir().join(format!("tact-update-bad-{}.exe", std::process::id()));
        assert!(download(&d, &info, &from, &exe, T).is_err());
        assert!(!staged_path(&exe).exists() && !with_suffix(&exe, ".part").exists());
    }

    // 公開版の PC 版の名前のカード: 試験だけの鍵で、PC 版の名前とサーバーの名前の2つに署名した（秘密の鍵は捨てた）
    const PUB_PKG: &str = "io.github.kobaaiapps.waai.pc";
    const PUB_N_HEX: &str = "C87B29628036EE16A90D0E48D2FE552F952DC0167596354AB4581B2A8FEE40FCADC4925D4467ED132A0BF9B73B98FBFA320AF5A8D82C9A1B29359198256BC3ED5ED1F01C70C74C016104CA82100C203CE3C6C5D5C6A5D1B49462683FC5ED0437F53D2F825A666D9425A1E759A49FFA80D7FD0C8DE571F477ED9EAECD70874893D2C010BA6FC65B5434E4786397E8E8DE110274CEB550015584144E00FE78635470007D4864718AE5D1B5F688146695B1E0582391B35B95783703C37A14689BFD63A19EB6AE2089C7EF6D94A83D6541831E3C0B9E13DFA0432D27BF4FBCEA315B8147D554E25C24B14DBC190A78FD71F405191AC0F36F922C8D39922F56BF077D";
    const PUB_SIG: &str = "1:J6d4YhWZxNYOft9hqB7SaBPHzYrfYgm81jcQzJ4kFXEZvSH1GnNxHirl5BIemHA7hMBFEMtxldMDbG6PDha+0CO8hgbyzdpEhfh7QkLdPCtaGug+lbbu0s7KUPCZjlVaYfag6hiR6MNGWqfyYvz4CUSOV30UcYP5SSDbRRZ8KYVXC8UdAgTLZ5/bEhZ6KLxB/OxkLwuXEyb/XJW/G8/WDPDyvQrdSEu69rkhZW4F+JN/AumSAIUNu/4GnvDNzRMrmsCf9kBXExQ1qQriuXksL0DjOxnbkzQskLs6ESdphPoqYj1xx8Gd5boiFVUeugDEDRhnScq2TmrmFAC3tA+CuA==";
    const PUB_SIG_OF_RECEIVER: &str = "1:nEv7LozOVYxIxyCQJzxkH0Mo7BZLmuj0Gfh9462OcpjBEioqQO9acY60vCPc0SHla5G6JT84rJiNA79MaxGzza0xeMZp/aP8ucMPVRK16Rlrxzu2klEHvvL1/nsy/omKHo7D/D7CP6hTBuzH7RHKCzETwHrLTyDj/7EBHBfS8FgeiDo7pGYSmdy+jSzidxyV0pa/VDYGf0IYENZ7h5V1AXTDhlLIkqMYq17qj1pyeogkjxH8bAL4g/isyG7G7Ug8CShnEoWBeRfxPWb/JPM8XoRRXvz8SBy184/Q/NCssar3SC16rw1ZSNeVFCn0fsqI621RYHdEv+adUtd1huHjTg==";

    #[test]
    fn under_the_public_name_other_signatures_packages_and_not_newer_versions_are_refused() {
        let n = (0..PUB_N_HEX.len()).step_by(2).map(|i| u8::from_str_radix(&PUB_N_HEX[i..i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let card = |sig: &str, pkg: &str| format!(r#"{{"version_code":9009009,"version_name":"9.9.9","sha256":"{SHA}","size":{},"sig":"{sig}","package":"{pkg}"}}"#, BODY.len());
        let ask = |latest: String, current: u32| {
            let base = serve_for(PUB_PKG, latest, Vec::new(), 1);
            let d = Dist { pkg: PUB_PKG.into(), bases: vec![base], keys: vec![(1, n.clone())] };
            fetch_latest(&d, current, T).map(|(i, _)| i.name)
        };
        let good = card(PUB_SIG, PUB_PKG);
        assert_eq!(ask(good.clone(), 1_000_000), Ok("9.9.9".into()));
        assert_eq!(ask(good.clone(), 9_009_009), Err(Why::UpToDate("9.9.9".into())), "同じ版");
        assert_eq!(ask(good, 9_009_010), Err(Why::UpToDate("9.9.9".into())), "古い版");
        // 署名違い（別の鍵の署名・サーバーの名前に付けた署名）
        assert_eq!(ask(card(SIG, PUB_PKG), 1_000_000), Err(Why::BadSignature("9.9.9".into())));
        assert_eq!(ask(card(PUB_SIG_OF_RECEIVER, PUB_PKG), 1_000_000), Err(Why::BadSignature("9.9.9".into())));
        // 別のパッケージ名のカード
        assert_eq!(ask(card(PUB_SIG_OF_RECEIVER, "io.github.kobaaiapps.waai.pcremote"), 1_000_000), Err(Why::BadShape));
    }

    #[test]
    fn only_the_start_up_check_installs_without_asking_and_only_once_per_version() {
        assert_eq!(decide(true, true, None, 9038), Decision::Install);
        assert_eq!(decide(true, true, Some(9037), 9038), Decision::Install);
        assert_eq!(decide(true, true, Some(9038), 9038), Decision::Ask, "一度試した版は繰り返さない");
        assert_eq!(decide(true, false, None, 9038), Decision::Ask, "動いている途中は聞く");
        assert_eq!(decide(false, true, None, 9038), Decision::Ask, "設定が切なら聞く");
    }

    #[test]
    fn start_up_lasts_until_the_version_card_is_first_fetched_but_at_most_ten_minutes() {
        let unreachable = Why::Unreachable("no route".into());
        let soon = Duration::from_secs(5);
        let just_inside = START_WINDOW - Duration::from_secs(1);
        // 取れない: 10 分の内は起動の時のまま
        assert_eq!(still_at_start(true, Some(&unreachable), soon), (true, true));
        assert_eq!(still_at_start(true, Some(&unreachable), just_inside), (true, true));
        // 取れた: この回は起動の時・次からは違う
        assert_eq!(still_at_start(true, None, just_inside), (true, false), "新しい版の札を取れた");
        for got in [Why::UpToDate("0.9.37".into()), Why::BadShape, Why::BadSignature("9.9.9".into())] {
            assert_eq!(still_at_start(true, Some(&got), soon), (true, false), "札は取れた: {got:?}");
        }
        // 10 分から後は、取れても取れなくても起動の時ではない
        for late in [START_WINDOW, START_WINDOW + Duration::from_secs(1)] {
            assert_eq!(still_at_start(true, None, late), (false, false));
            assert_eq!(still_at_start(true, Some(&unreachable), late), (false, false));
        }
        assert_eq!(still_at_start(false, Some(&unreachable), soon), (false, false), "一度下ろしたら戻さない");
    }

    #[test]
    fn at_start_up_a_failed_download_is_retried_and_a_slow_one_does_not_install() {
        let card = latest_json(9_009_009, "9.9.9", SIG);
        let exe = std::env::temp_dir().join(format!("tact-update-once-{}.exe", std::process::id()));
        let _ = std::fs::remove_file(staged_path(&exe));
        let soon = || Duration::from_secs(5);
        // カードを取る時はウィンドウの内・本体の後はウィンドウの外
        let slow = |calls: &std::cell::Cell<u32>| {
            calls.set(calls.get() + 1);
            if calls.get() == 1 { Duration::from_secs(5) } else { START_WINDOW }
        };
        // 本体が取れない（中身がカードと違う）: ウィンドウの内なら起動の時のまま・ウィンドウを過ぎたら終える
        let mut at_start = true;
        let d = dist(&serve(card.clone(), b"something else".to_vec(), 2));
        let got = check_once(&d, 9037, &exe, T, &mut at_start, soon);
        assert!(got.as_ref().is_err_and(|e| e.starts_with("download failed")), "{got:?}");
        assert!(at_start);
        let d = dist(&serve(card.clone(), b"something else".to_vec(), 2));
        let calls = std::cell::Cell::new(0);
        assert!(check_once(&d, 9037, &exe, T, &mut at_start, || slow(&calls)).is_err());
        assert!(!at_start);
        // 本体が取れた: 長引いてウィンドウを過ぎた回は起動の時にしない・ウィンドウの内なら起動の時
        let d = dist(&serve(card.clone(), BODY.to_vec(), 2));
        let mut at_start = true;
        let calls = std::cell::Cell::new(0);
        let (_, path, first) = check_once(&d, 9037, &exe, T, &mut at_start, || slow(&calls)).unwrap();
        assert!(!first && !at_start);
        std::fs::remove_file(path).unwrap();
        let d = dist(&serve(card, BODY.to_vec(), 2));
        let mut at_start = true;
        let (_, path, first) = check_once(&d, 9037, &exe, T, &mut at_start, soon).unwrap();
        assert!(first && !at_start);
        std::fs::remove_file(path).unwrap();
    }
}
