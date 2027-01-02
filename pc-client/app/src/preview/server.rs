//! この PC の中（127.0.0.1）だけで聞く、読むだけの小さな HTTP（GET・HEAD だけ）。プレビューの束を配る。
//!
//! - 道は `/<乱数>/`（外側のページ）・`/<乱数>/f/<名前>`（束の中・外の部品は止める）・`/<乱数>/<別の乱数>/<名前>`（束の中・外の部品を許す）。
//!   乱数は OS の乱数の 128bit。許す方の乱数は外側のページだけが知る＝中の script は自分で許す方へ移れない。
//! - 名前は束の表から引くだけ（ファイルの道に直さない）。
//! - `Host` が自分の口と違えば 403（よその名前でこの口を指す手を止める）。
//! - 会話の API・鍵は、この口に置かない。束は記憶の中だけ。

use super::{Bundle, page};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// 開いてから捨てるまで。
pub const KEEP_FOR: Duration = Duration::from_secs(3600);
/// 控える束の数（越えたら古い物から捨てる）。
pub const KEEP_ITEMS: usize = 8;
/// 頼みの頭の大きさの上限。
pub const HEAD_MAX: usize = 8 * 1024;
/// 同時の接続の上限。
pub const CONN_MAX: usize = 32;
/// 頼みの頭を読み切るまで（少しずつ送られても、合わせてこの時間まで）。
const READ_FOR: Duration = Duration::from_secs(5);
/// 返事を書き切るまで。
const WRITE_FOR: Duration = Duration::from_secs(30);
/// 捨てる物が無いか見る間。
const SWEEP_EVERY: Duration = Duration::from_secs(30);

struct Item {
    token: String,
    /// 外の部品を許す方の道の乱数。
    external: String,
    opened: Instant,
    bundle: Arc<Bundle>,
    words: Arc<page::Words>,
}

struct Shared {
    /// 古い順。
    items: Mutex<Vec<Item>>,
    port: u16,
    stop: AtomicBool,
    active: AtomicUsize,
}

impl Shared {
    fn items(&self) -> MutexGuard<'_, Vec<Item>> {
        self.items.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn sweep(&self, now: Instant) {
        self.items().retain(|i| now.saturating_duration_since(i.opened) < KEEP_FOR);
    }
}

/// 立てた配布サーバー。捨てると聞くのをやめて、束も捨てる。
pub struct Server {
    shared: Arc<Shared>,
    addr: SocketAddr,
    accept: Option<JoinHandle<()>>,
    sweeper: Option<JoinHandle<()>>,
}

/// OS の乱数の 128bit を 16 進の字にする。
fn random_token() -> Option<String> {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 16];
    ring::rand::SystemRandom::new().fill(&mut b).ok()?;
    Some(b.iter().map(|x| format!("{x:02x}")).collect())
}

impl Server {
    /// 127.0.0.1 の空いた口で聞き始める。
    pub fn start() -> std::io::Result<Server> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared { items: Mutex::new(Vec::new()), port: addr.port(), stop: AtomicBool::new(false), active: AtomicUsize::new(0) });
        let s = shared.clone();
        let accept = std::thread::Builder::new().name("preview-accept".into()).spawn(move || accept_loop(&listener, &s))?;
        let s = shared.clone();
        let sweeper = std::thread::Builder::new().name("preview-sweep".into()).spawn(move || {
            while !s.stop.load(Ordering::SeqCst) {
                std::thread::park_timeout(SWEEP_EVERY);
                s.sweep(Instant::now());
            }
        })?;
        Ok(Server { shared, addr, accept: Some(accept), sweeper: Some(sweeper) })
    }

    /// 聞いている住所（127.0.0.1 と口）。
    #[cfg(test)]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// 束を置いて、外側のページの住所を返す。
    pub fn register(&self, bundle: Bundle, words: page::Words) -> Result<String, String> {
        let (Some(token), Some(external)) = (random_token(), random_token()) else { return Err("no random".to_owned()) };
        let url = format!("http://127.0.0.1:{}/{token}/", self.shared.port);
        self.shared.sweep(Instant::now());
        let mut items = self.shared.items();
        while items.len() >= KEEP_ITEMS {
            items.remove(0);
        }
        items.push(Item { token, external, opened: Instant::now(), bundle: Arc::new(bundle), words: Arc::new(words) });
        Ok(url)
    }

    /// `now` の時点で古い物を捨てる（試験）。
    #[cfg(test)]
    pub fn sweep(&self, now: Instant) {
        self.shared.sweep(now);
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // 待っている accept を起こす
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1));
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
        if let Some(t) = self.sweeper.take() {
            t.thread().unpark();
            let _ = t.join();
        }
        self.shared.items().clear();
    }
}

/// 同時の接続の数（捨てる時に戻す）。
struct Slot(Arc<Shared>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}

fn accept_loop(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        // 上限を越えた接続は、何も読まずに閉じる
        let slot = (shared.active.fetch_add(1, Ordering::SeqCst) < CONN_MAX).then(|| Slot(shared.clone()));
        let Some(slot) = slot else {
            shared.active.fetch_sub(1, Ordering::SeqCst);
            continue;
        };
        let _ = std::thread::Builder::new().name("preview-conn".into()).spawn(move || serve(stream, &slot.0));
    }
}

/// 返事。
struct Reply {
    status: &'static str,
    kind: &'static str,
    csp: String,
    /// 束の中のファイル。origin を持たない箱からの読み込み（module の script・書体・fetch）を許す頭と、先読みの名前引きを止める頭を足す
    /// （読めるのは道の乱数を知る相手だけ）。外側のページと断りの返事には付けない。
    inner: bool,
    body: Body,
}

enum Body {
    Own(Vec<u8>),
    File(Arc<Bundle>, String),
}

fn refuse(status: &'static str) -> Reply {
    Reply { status, kind: "text/plain; charset=utf-8", csp: "sandbox; default-src 'none'".to_owned(), inner: false, body: Body::Own(status.as_bytes().to_vec()) }
}

/// 頼みの頭（空行まで）を読む。`Err` の中身は返す状態（空なら何も返さず閉じる＝何も送って来なかった接続）。
fn read_head(s: &mut TcpStream) -> Result<Vec<u8>, &'static str> {
    let until = Instant::now() + READ_FOR;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        let stalled = |buf: &Vec<u8>| if buf.is_empty() { "" } else { "408 Request Timeout" };
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || s.set_read_timeout(Some(left)).is_err() {
            return Err(stalled(&buf));
        }
        let n = match s.read(&mut chunk) {
            Ok(0) => return Err(""),
            Ok(n) => n,
            Err(_) => return Err(stalled(&buf)),
        };
        buf.extend_from_slice(&chunk[..n]);
        let end = buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4);
        if end.unwrap_or(buf.len()) > HEAD_MAX {
            return Err("431 Request Header Fields Too Large");
        }
        if let Some(end) = end {
            buf.truncate(end);
            return Ok(buf);
        }
    }
}

/// `%XX` を戻す。区切り（`/`・`\`）と 0 を隠した物・形の違う物は None。
fn decode_path(p: &str) -> Option<String> {
    let mut out = Vec::with_capacity(p.len());
    let mut it = p.bytes();
    while let Some(c) = it.next() {
        if c != b'%' {
            out.push(c);
            continue;
        }
        let hex = |c: u8| (c as char).to_digit(16);
        let b = (hex(it.next()?)? * 16 + hex(it.next()?)?) as u8;
        if b == b'/' || b == b'\\' || b == 0 {
            return None;
        }
        out.push(b);
    }
    String::from_utf8(out).ok()
}

/// 名前を道に入れる形へ（`/` は区切りのまま）。
pub fn encode_path(name: &str) -> String {
    name.bytes()
        .map(|c| if c.is_ascii_alphanumeric() || b"-._~/".contains(&c) { (c as char).to_string() } else { format!("%{c:02X}") })
        .collect()
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        _ => "application/octet-stream",
    }
}

/// 道から返事を決める（表から引くだけ）。
fn route(shared: &Shared, path: &str) -> Reply {
    let missing = || refuse("404 Not Found");
    let Some((token, rest)) = path.strip_prefix('/').and_then(|p| p.split_once('/')) else { return missing() };
    shared.sweep(Instant::now());
    let found = shared.items().iter().find(|i| i.token == token).map(|i| (i.external.clone(), i.bundle.clone(), i.words.clone()));
    let Some((external, bundle, words)) = found else { return missing() };
    let root = format!("http://127.0.0.1:{}/{token}/", shared.port);
    let has_external = bundle.meta.ext > 0;
    if rest.is_empty() {
        let Some(nonce) = random_token() else { return refuse("500 Internal Server Error") };
        let entry = encode_path(&bundle.meta.entry);
        let blocked = format!("{root}f/{entry}");
        let allowed = has_external.then(|| format!("{root}{external}/{entry}"));
        let mut frames = format!("{root}f/");
        if has_external {
            frames = format!("{frames} {root}{external}/");
        }
        let html = page::outer_html(&nonce, &bundle.meta, &words, &blocked, allowed.as_deref());
        return Reply { status: "200 OK", kind: "text/html; charset=utf-8", csp: page::outer_csp(&nonce, &frames), inner: false, body: Body::Own(html.into_bytes()) };
    }
    let Some((area, name)) = rest.split_once('/') else { return missing() };
    let open = match area {
        "f" => false,
        a if has_external && a == external => true,
        _ => return missing(),
    };
    if !bundle.files.contains_key(name) {
        return missing();
    }
    Reply { status: "200 OK", kind: content_type(name), csp: page::inner_csp(&format!("{root}{area}/"), open), inner: true, body: Body::File(bundle.clone(), name.to_owned()) }
}

/// 頼みの頭から返事を決める。2 つ目の値は「頭だけ返す」（HEAD）。
fn answer(shared: &Shared, head: &[u8]) -> (Reply, bool) {
    let bad = (refuse("400 Bad Request"), false);
    let Ok(text) = std::str::from_utf8(head) else { return bad };
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(target), Some(version), None) = (first.next(), first.next(), first.next(), first.next()) else { return bad };
    if !version.starts_with("HTTP/1.") {
        return bad;
    }
    let hosts: Vec<&str> = lines.filter_map(|l| l.split_once(':')).filter(|(k, _)| k.eq_ignore_ascii_case("host")).map(|(_, v)| v.trim()).collect();
    if hosts != [format!("127.0.0.1:{}", shared.port)] {
        return (refuse("403 Forbidden"), false);
    }
    if method != "GET" && method != "HEAD" {
        return (refuse("405 Method Not Allowed"), false);
    }
    let path = target.split(['?', '#']).next().unwrap_or("");
    let reply = decode_path(path).map_or_else(|| refuse("404 Not Found"), |p| route(shared, &p));
    (reply, method == "HEAD")
}

fn serve(mut stream: TcpStream, shared: &Shared) {
    let (reply, head_only) = match read_head(&mut stream) {
        Ok(head) => answer(shared, &head),
        Err("") => return,
        Err(status) => (refuse(status), false),
    };
    let body: &[u8] = match &reply.body {
        Body::Own(b) => b,
        Body::File(bundle, name) => bundle.files.get(name).map_or(&[][..], Vec::as_slice),
    };
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Security-Policy: {}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
Cache-Control: no-store\r\nPermissions-Policy: {}\r\nConnection: close\r\n",
        reply.status,
        reply.kind,
        body.len(),
        reply.csp,
        page::PERMISSIONS_POLICY
    );
    if reply.inner {
        head.push_str("Access-Control-Allow-Origin: *\r\nX-DNS-Prefetch-Control: off\r\n");
    }
    if reply.status.starts_with("405") {
        head.push_str("Allow: GET, HEAD\r\n");
    }
    head.push_str("\r\n");
    let until = Instant::now() + WRITE_FOR;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let parts: [&[u8]; 2] = [head.as_bytes(), if head_only { &[] } else { body }];
    for part in parts {
        for chunk in part.chunks(64 * 1024) {
            if Instant::now() > until || stream.write_all(chunk).is_err() {
                return;
            }
        }
    }
    // 読んでいない分（POST の本文など）を残して閉じると、返事が届く前に切れる＝少しだけ読み捨てる
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let mut sink = [0u8; 4096];
    for _ in 0..16 {
        if !matches!(stream.read(&mut sink), Ok(n) if n > 0) {
            break;
        }
    }
}
