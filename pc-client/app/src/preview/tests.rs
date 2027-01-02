//! プレビューの試験: 束（zip）の悪い見本・束の説明・配布サーバーの守り（HTTP は本物の口へつないで確かめる・ブラウザは開かない）。

use super::server::{CONN_MAX, HEAD_MAX, KEEP_FOR, KEEP_ITEMS, Server};
use super::zip::{self, ZipError, make};
use super::*;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const HTML: &[u8] = b"<!doctype html><title>mock</title><p>hi</p>";

fn meta(entry: &str, url: &str, ext: u64) -> String {
    serde_json::json!({"v": 1, "title": "見本の画面", "entry": entry, "url": url, "ext": ext, "kind": "artifact"}).to_string()
}

fn sample(ext: u64) -> Vec<u8> {
    let m = meta("index.html", "https://claude.ai/code/artifact/abc", ext);
    make::zip(&[
        make::file("_waai.json", m.as_bytes()),
        make::File { name: b"index.html", data: HTML, deflate: true, said: None },
        make::file("css/a b.css", b"p{color:red}"),
        make::file("\u{753b}\u{50cf}/\u{56f3}.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
    ])
}

// ---------------------------------------------------------------- 束

#[test]
fn a_good_bundle_is_read_with_stored_and_deflated_files() {
    let files: std::collections::HashMap<_, _> = zip::read(&sample(0)).expect("読める束").into_iter().collect();
    assert_eq!(files.len(), 4);
    assert_eq!(files["index.html"], HTML);
    let b = Bundle::open(&sample(2)).expect("開ける束");
    assert_eq!((b.meta.title.as_str(), b.meta.entry.as_str(), b.meta.ext, b.meta.artifact), ("見本の画面", "index.html", 2, true));
    assert_eq!(b.meta.url, "https://claude.ai/code/artifact/abc");
    assert!(!b.files.contains_key(zip::META), "束の説明は配らない");
}

#[test]
fn names_that_leave_the_folder_or_use_odd_letters_throw_the_whole_bundle_away() {
    for bad in ["../x.html", "a/../x", "a/..", "./x", "/etc/passwd", "a//b", "a/", "", "C:/x", "a\\b", "..\\x", "a:b", "a\nb", "a\0b", "a%2fb", "a?b", "a#b", "a<b", "a*b", "a|b", "a\"b", "a;b", "a\u{202e}b", "a\u{ff0f}b", "a\u{2215}b", "\u{ff0e}\u{ff0e}/x"] {
        assert!(!zip::valid_name(bad), "{bad:?}");
        let z = make::zip(&[make::file(bad, b"x")]);
        assert_eq!(zip::read(&z).err(), Some(ZipError::Name), "{bad:?}");
    }
    for good in ["index.html", "a b/c_d.e@f(1)+g,h=i~j-k.js", "日本語/画面ー々.html", "...a", "a..b"] {
        assert!(zip::valid_name(good), "{good:?}");
    }
    // UTF-8 でない名前
    let z = make::zip(&[make::File { name: &[0x82, 0xa0], data: b"x", deflate: false, said: None }]);
    assert_eq!(zip::read(&z).err(), Some(ZipError::Name));
}

#[test]
fn duplicate_names_too_many_files_and_too_big_contents_are_refused() {
    assert_eq!(zip::read(&make::zip(&[make::file("a", b"1"), make::file("a", b"2")])).err(), Some(ZipError::Duplicate));
    let names: Vec<String> = (0..=zip::FILES_MAX).map(|i| format!("f{i}")).collect();
    let many = |n: usize| make::zip(&names[..n].iter().map(|s| make::file(s, b"x")).collect::<Vec<_>>());
    assert_eq!(zip::read(&many(zip::FILES_MAX)).map(|v| v.len()), Ok(zip::FILES_MAX));
    assert_eq!(zip::read(&many(zip::FILES_MAX + 1)).err(), Some(ZipError::TooBig));
    // 説明の 1 本は数えない
    let mut full: Vec<make::File<'_>> = names[..zip::FILES_MAX].iter().map(|s| make::file(s, b"x")).collect();
    full.push(make::file("_waai.json", b"{}"));
    assert_eq!(zip::read(&make::zip(&full)).map(|v| v.len()), Ok(zip::FILES_MAX + 1));
    // 1 つの上限・開いた合計の上限（詰めた束は小さい）
    let one = vec![0u8; zip::FILE_MAX + 1];
    let z = make::zip(&[make::File { name: b"big", data: &one, deflate: true, said: None }]);
    assert!(z.len() < zip::ZIP_MAX);
    assert_eq!(zip::read(&z).err(), Some(ZipError::TooBig));
    let max = vec![0u8; zip::FILE_MAX];
    let packed = |n: &'static str| make::File { name: n.as_bytes(), data: &max, deflate: true, said: None };
    assert_eq!(zip::read(&make::zip(&[packed("a"), packed("b")])).map(|v| v.len()), Ok(2));
    assert_eq!(zip::read(&make::zip(&[packed("a"), packed("b"), packed("c")])).err(), Some(ZipError::TooBig));
    // 束そのものの上限
    let raw = vec![0u8; zip::ZIP_MAX];
    assert_eq!(zip::read(&make::zip(&[make::file("a", &raw)])).err(), Some(ZipError::TooBig));
}

#[test]
fn a_bundle_that_lies_about_the_opened_size_is_stopped_by_counting_the_output() {
    // 頭は「10 バイト」・本当は 8MB を越える（開き切らずに上限で止まる）
    let bomb = vec![0u8; zip::FILE_MAX * 2];
    let z = make::zip(&[make::File { name: b"a", data: &bomb, deflate: true, said: Some(10) }]);
    assert!(z.len() < 100_000);
    assert_eq!(zip::read(&z).err(), Some(ZipError::TooBig));
    // 上限の内でも、頭の数と違えば断る（少なく言う・多く言う・保つ形も）
    for (said, deflate) in [(1, true), (1000, true), (1, false), (1000, false)] {
        let z = make::zip(&[make::File { name: b"a", data: b"hello", deflate, said: Some(said) }]);
        assert_eq!(zip::read(&z).err(), Some(ZipError::Size), "{said} {deflate}");
    }
    // 頭が上限より大きいと言う束
    let z = make::zip(&[make::File { name: b"a", data: b"x", deflate: false, said: Some(u32::MAX) }]);
    assert_eq!(zip::read(&z).err(), Some(ZipError::TooBig));
}

#[test]
fn broken_zip_shapes_are_refused_and_never_panic() {
    let good = sample(0);
    for cut in 0..good.len() {
        let _ = zip::read(&good[..cut]);
    }
    // どの 1 バイトを壊しても落ちない
    for at in 0..good.len() {
        let mut bad = good.clone();
        bad[at] ^= 0xff;
        let _ = Bundle::open(&bad);
    }
    assert_eq!(zip::read(b"").err(), Some(ZipError::Format));
    assert_eq!(zip::read(b"not a zip at all, just words").err(), Some(ZipError::Format));
    let tail = [&good[..], b"x"].concat();
    assert_eq!(zip::read(&tail).err(), Some(ZipError::Format), "後ろの余り");
    let head = [b"x", &good[..]].concat();
    assert_eq!(zip::read(&head).err(), Some(ZipError::Format), "始まりの余り");
    // 暗号の印・知らない詰め方（一覧の 1 本目の見出しを書き換える）
    let cd = good.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let mut locked = good.clone();
    locked[cd + 8] |= 1;
    assert_eq!(zip::read(&locked).err(), Some(ZipError::Format));
    let mut odd = good.clone();
    odd[cd + 10] = 12;
    assert_eq!(zip::read(&odd).err(), Some(ZipError::Method));
    // 一覧と手前の見出しで名前が違う
    let mut swapped = make::zip(&[make::file("abc", b"x")]);
    swapped[30] = b'z';
    assert_eq!(zip::read(&swapped).err(), Some(ZipError::Format));
}

#[test]
fn a_wrong_description_is_refused_and_only_a_claude_address_is_kept() {
    let open = |json: &str| Bundle::open(&make::zip(&[make::file("_waai.json", json.as_bytes()), make::file("index.html", HTML), make::file("a.txt", b"t")]));
    let base = serde_json::json!({"v": 1, "title": "t", "entry": "index.html", "url": "", "ext": 0, "kind": "html"});
    assert!(open(&base.to_string()).is_some_and(|b| !b.meta.artifact && b.meta.url.is_empty()));
    for (key, value) in [
        ("v", serde_json::json!(2)),
        ("v", serde_json::json!("1")),
        ("title", serde_json::json!(3)),
        ("entry", serde_json::json!("missing.html")),
        ("entry", serde_json::json!("a.txt")),
        ("entry", serde_json::json!("../index.html")),
        ("entry", serde_json::json!("_waai.json")),
        ("ext", serde_json::json!(-1)),
        ("ext", serde_json::json!("1")),
        ("kind", serde_json::json!("page")),
    ] {
        let mut m = base.clone();
        m[key] = value.clone();
        assert!(open(&m.to_string()).is_none(), "{key} = {value}");
    }
    assert!(open("not json").is_none() && open("[]").is_none() && open("{}").is_none());
    assert!(open(&format!("{base}{}", " ".repeat(META_MAX))).is_none(), "説明が大きすぎる");
    assert!(Bundle::open(&make::zip(&[make::file("index.html", HTML)])).is_none(), "説明が無い");
    for url in [
        "http://claude.ai/x",
        "https://claude.ai.evil.example/x",
        "https://claude.ai@evil.example.com/",
        "https://evil.example/https://claude.ai/",
        "javascript:alert(1)",
        "https://claude.ai",
        "https://claude.ai/\"onmouseover=\"x",
        "https://claude.ai/a b",
        "https://claude.ai/<script>",
        "https://claude.ai/a\\b",
        "https://claude.ai/あ",
    ] {
        let mut m = base.clone();
        m["url"] = serde_json::json!(url);
        assert_eq!(open(&m.to_string()).map(|b| b.meta.url), Some(String::new()), "{url}");
    }
}

// ---------------------------------------------------------------- 配布サーバー

struct Served {
    server: Server,
    port: u16,
    /// 外側のページの道（`/<乱数>/`）。
    root: String,
}

fn serve(ext: u64) -> Served {
    let server = Server::start().expect("口を開けない");
    let url = server.register(Bundle::open(&sample(ext)).unwrap(), page::Words::now(ext)).unwrap();
    let port = server.addr().port();
    let root = url.strip_prefix(&format!("http://127.0.0.1:{port}")).expect("住所の形").to_owned();
    Served { server, port, root }
}

/// 生の字を送って返事を全部読む。
fn raw(port: u16, request: &[u8]) -> Vec<u8> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("つなげない");
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let _ = s.write_all(request);
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    out
}

struct Got {
    status: String,
    head: String,
    body: Vec<u8>,
}

impl Got {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().filter_map(|l| l.split_once(": ")).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v)
    }
}

fn parse(bytes: &[u8]) -> Got {
    let at = bytes.windows(4).position(|w| w == b"\r\n\r\n").expect("返事の頭が無い");
    let head = String::from_utf8(bytes[..at].to_vec()).unwrap();
    Got { status: head.lines().next().unwrap().trim_start_matches("HTTP/1.1 ").to_owned(), head, body: bytes[at + 4..].to_vec() }
}

fn send(port: u16, method: &str, path: &str, host: &str) -> Got {
    parse(&raw(port, format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes()))
}

fn get(s: &Served, path: &str) -> Got {
    send(s.port, "GET", path, &format!("127.0.0.1:{}", s.port))
}

/// ページの中の `名前="…"` の値。
fn attr<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let from = html.find(&format!(" {name}=\""))? + name.len() + 3;
    html[from..].split('"').next()
}

fn path_of(s: &Served, url: &str) -> String {
    url.strip_prefix(&format!("http://127.0.0.1:{}", s.port)).expect("束の住所").to_owned()
}

#[test]
fn it_listens_on_the_loopback_address_only() {
    let s = serve(0);
    let addr = s.server.addr();
    assert_eq!(addr.ip(), std::net::IpAddr::from([127, 0, 0, 1]));
    assert_ne!(addr.port(), 0);
    let v6: SocketAddr = format!("[::1]:{}", s.port).parse().unwrap();
    assert!(TcpStream::connect_timeout(&v6, Duration::from_millis(500)).is_err(), "IPv6 では聞かない");
}

#[test]
fn the_outer_page_has_its_own_script_only_and_frames_the_content_in_a_sandbox() {
    let s = serve(0);
    let token = s.root.trim_matches('/');
    assert!(token.len() == 32 && token.bytes().all(|c| c.is_ascii_hexdigit()), "128bit の乱数: {token}");
    let g = get(&s, &s.root);
    assert_eq!(g.status, "200 OK");
    let html = String::from_utf8(g.body.clone()).unwrap();
    let nonce = attr(&html, "nonce").expect("nonce");
    assert_eq!(nonce.len(), 32);
    let base = format!("http://127.0.0.1:{}{}f/", s.port, s.root);
    assert_eq!(
        g.header("Content-Security-Policy").unwrap(),
        format!("default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; frame-src {base}; base-uri 'none'; form-action 'none'; object-src 'none'; frame-ancestors 'none'")
    );
    assert!(html.contains("sandbox=\"allow-scripts allow-forms\""));
    assert!(!html.contains("allow-same-origin") && !html.contains("allow-popups") && !html.contains("allow-top-navigation") && !html.contains("allow-modals") && !html.contains("allow-downloads"));
    assert_eq!(html.matches("<script").count(), 1);
    assert_eq!(html.matches("sandbox=").count(), 1);
    assert_eq!(attr(&html, "src"), Some(format!("{base}index.html").as_str()));
    assert!(!html.contains("style=\""), "直書きの style は CSP で効かない");
    assert!(html.contains("見本の画面") && html.contains("アーティファクト") && html.contains("claude.ai で開く") && html.contains("href=\"https://claude.ai/code/artifact/abc\""));
    for label in ["スマホ 390", "タブレット 820", "PC 1280", "画面に合わせる", "最初から動かす", "閉じる"] {
        assert!(html.contains(label), "{label}");
    }
    assert!(!html.contains("id=\"allow\""), "外の部品が無ければ許すボタンは出さない");
    // 開くたびに nonce は違う
    let again = String::from_utf8(get(&s, &s.root).body).unwrap();
    assert_ne!(attr(&again, "nonce"), Some(nonce));
}

#[test]
fn the_page_follows_the_language_and_escapes_the_title() {
    let mut bundle = Bundle::open(&sample(1)).unwrap();
    bundle.meta.title = "</title><script>x()</script>\"'&".into();
    bundle.meta.url = String::new();
    let w = pc_core::i18n::with_lang(pc_core::i18n::Lang::En, || page::Words::now(1));
    let html = page::outer_html("n", &bundle.meta, &w, "a", Some("b"));
    assert!(html.contains("&lt;/title&gt;&lt;script&gt;x()&lt;/script&gt;&quot;&#39;&amp;") && !html.contains("<script>x()"));
    assert!(html.contains("lang=\"en\"") && html.contains("External resources blocked (1)") && html.contains("Allow external resources") && html.contains("Restart"));
    assert!(!html.contains("claude.ai"), "住所が無ければボタンは出さない");
}

#[test]
fn the_content_headers_keep_it_in_a_box_before_and_after_external_parts_are_allowed() {
    let s = serve(3);
    let html = String::from_utf8(get(&s, &s.root).body).unwrap();
    assert!(html.contains("外の部品を止めています（3 件）") && html.contains("外の部品を許す"));
    let blocked = path_of(&s, attr(&html, "src").unwrap());
    let allowed = path_of(&s, attr(&html, "data-src").unwrap());
    let b = format!("http://127.0.0.1:{}{}", s.port, blocked.strip_suffix("index.html").unwrap());
    let x = format!("http://127.0.0.1:{}{}", s.port, allowed.strip_suffix("index.html").unwrap());
    let area = x.trim_end_matches('/').rsplit('/').next().unwrap();
    assert!(b.ends_with("/f/") && area.len() == 32 && !x.contains(&format!("{}f/", s.root)), "{b} {x}");

    let g = get(&s, &blocked);
    assert_eq!((g.status.as_str(), g.body.as_slice()), ("200 OK", HTML));
    assert_eq!(
        g.header("Content-Security-Policy").unwrap(),
        format!("sandbox allow-scripts allow-forms; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' {b} blob:; style-src 'unsafe-inline' {b}; img-src data: blob: {b}; font-src data: {b}; media-src data: blob: {b}; connect-src data: blob: {b}; worker-src blob:; frame-src {b}; form-action 'none'; base-uri 'none'; object-src 'none'")
    );
    let g2 = get(&s, &allowed);
    assert_eq!((g2.status.as_str(), g2.body.as_slice()), ("200 OK", HTML));
    assert_eq!(
        g2.header("Content-Security-Policy").unwrap(),
        format!("sandbox allow-scripts allow-forms; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' {x} blob: https:; style-src 'unsafe-inline' {x} https:; img-src data: blob: {x} https:; font-src data: {x} https:; media-src data: blob: {x} https:; connect-src data: blob: {x}; worker-src blob:; frame-src {x}; form-action 'none'; base-uri 'none'; object-src 'none'")
    );
    // 外側のページの枠は、この 2 つの住所だけ（中の script は自分でよそへ移れない）
    let outer = get(&s, &s.root);
    assert!(outer.header("Content-Security-Policy").unwrap().contains(&format!("frame-src {b} {x};")));
    for got in [&g, &g2, &outer] {
        assert_eq!(got.header("X-Content-Type-Options"), Some("nosniff"));
        assert_eq!(got.header("Referrer-Policy"), Some("no-referrer"));
        assert_eq!(got.header("Cache-Control"), Some("no-store"));
        let p = got.header("Permissions-Policy").unwrap();
        for f in ["camera=()", "microphone=()", "geolocation=()", "clipboard-read=()"] {
            assert!(p.contains(f), "{f}");
        }
        assert_eq!(got.header("Set-Cookie"), None);
    }
    for inner in [&g, &g2] {
        assert_eq!((inner.header("Access-Control-Allow-Origin"), inner.header("X-DNS-Prefetch-Control")), (Some("*"), Some("off")));
    }
    assert_eq!((outer.header("Access-Control-Allow-Origin"), outer.header("X-DNS-Prefetch-Control")), (None, None), "外側のページには付けない");
}

#[test]
fn files_are_looked_up_by_name_with_their_types_and_head_has_no_body() {
    let s = serve(0);
    let css = get(&s, &format!("{}f/css/a%20b.css", s.root));
    assert_eq!((css.status.as_str(), css.header("Content-Type"), css.body.as_slice()), ("200 OK", Some("text/css; charset=utf-8"), &b"p{color:red}"[..]));
    let name = server::encode_path("\u{753b}\u{50cf}/\u{56f3}.svg");
    assert!(name.is_ascii());
    assert_eq!(get(&s, &format!("{}f/{name}?v=1", s.root)).header("Content-Type"), Some("image/svg+xml"));
    let head = send(s.port, "HEAD", &format!("{}f/index.html", s.root), &format!("127.0.0.1:{}", s.port));
    assert_eq!((head.status.as_str(), head.header("Content-Length"), head.body.len()), ("200 OK", Some(HTML.len().to_string().as_str()), 0));
}

#[test]
fn a_wrong_host_a_post_a_wrong_token_and_encoded_dots_get_nothing() {
    let s = serve(1);
    let path = format!("{}f/index.html", s.root);
    let ok = format!("127.0.0.1:{}", s.port);
    for host in ["localhost".to_owned(), format!("localhost:{}", s.port), format!("evil.example:{}", s.port), "127.0.0.1".to_owned(), format!("127.0.0.1:{}", s.port ^ 1), format!("[::1]:{}", s.port), String::new()] {
        let g = send(s.port, "GET", &path, &host);
        assert_eq!(g.status, "403 Forbidden", "{host}");
        assert!(!g.body.windows(2).any(|w| w == b"hi"), "{host}");
    }
    assert_eq!(parse(&raw(s.port, format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes())).status, "403 Forbidden", "Host が無い");
    assert_eq!(parse(&raw(s.port, format!("GET {path} HTTP/1.1\r\nHost: {ok}\r\nHost: evil.example\r\n\r\n").as_bytes())).status, "403 Forbidden", "Host が 2 つ");
    for method in ["POST", "PUT", "DELETE", "OPTIONS", "TRACE", "CONNECT", "get"] {
        let g = send(s.port, method, &path, &ok);
        assert_eq!((g.status.as_str(), g.header("Allow")), ("405 Method Not Allowed", Some("GET, HEAD")), "{method}");
    }
    let post = parse(&raw(s.port, format!("POST {path} HTTP/1.1\r\nHost: {ok}\r\nContent-Length: 5\r\n\r\nhello").as_bytes()));
    assert_eq!(post.status, "405 Method Not Allowed");
    let token = s.root.trim_matches('/');
    let flipped = if token.starts_with('0') { '1' } else { '0' };
    let other = format!("{flipped}{}", &token[1..]);
    for p in [
        format!("/{other}/"),
        format!("/{other}/f/index.html"),
        format!("/{}/f/index.html", &token[..31]),
        "/".to_owned(),
        "/index.html".to_owned(),
        "/favicon.ico".to_owned(),
        format!("/{token}"),
        format!("/{token}/index.html"),
        format!("/{token}/f/"),
        format!("/{token}/f"),
        format!("/{token}/x/index.html"),
        format!("/{token}/{other}/index.html"),
        format!("/{token}/f/..%2findex.html"),
        format!("/{token}/f/..%2F..%2Fetc%2Fpasswd"),
        format!("/{token}/f/css%2Fa%20b.css"),
        format!("/{token}/f/..%5cindex.html"),
        format!("/{token}/f/../index.html"),
        format!("/{token}/f/%2e%2e/index.html"),
        format!("/{token}/f/index.html%00"),
        format!("/{token}/f/_waai.json"),
        format!("/{token}/f/INDEX.HTML"),
        format!("/{token}/f/%zz"),
        format!("/{token}/f/%"),
        format!("http://127.0.0.1:{}{path}", s.port),
    ] {
        assert_eq!(send(s.port, "GET", &p, &ok).status, "404 Not Found", "{p}");
    }
    assert_eq!(parse(&raw(s.port, b"garbage\r\n\r\n")).status, "400 Bad Request");
    assert_eq!(parse(&raw(s.port, b"GET / HTTP/1.1 extra\r\n\r\n")).status, "400 Bad Request");
}

#[test]
fn external_parts_are_not_offered_when_there_are_none() {
    let s = serve(0);
    let html = String::from_utf8(get(&s, &s.root).body).unwrap();
    assert_eq!(attr(&html, "data-src"), None);
    assert_eq!(get(&s, &format!("{}00000000000000000000000000000000/index.html", s.root)).status, "404 Not Found");
}

#[test]
fn a_head_that_is_too_long_or_never_ends_is_dropped() {
    let s = serve(0);
    let ok = format!("127.0.0.1:{}", s.port);
    let long = format!("GET {} HTTP/1.1\r\nHost: {ok}\r\nX: {}\r\n\r\n", s.root, "a".repeat(HEAD_MAX));
    let got = raw(s.port, long.as_bytes());
    assert!(got.is_empty() || parse(&got).status.starts_with("431"), "読まずに閉じると返事が届かない事もある");
    let endless = vec![b'a'; HEAD_MAX * 4];
    let got = raw(s.port, &endless);
    assert!(got.is_empty() || parse(&got).status.starts_with("431"));
    // 途中で止まる頼みは時間で切る
    let start = Instant::now();
    let got = raw(s.port, b"GET / HT");
    assert!(start.elapsed() < Duration::from_secs(15));
    assert!(got.is_empty() || parse(&got).status.starts_with("408"));
}

#[test]
fn only_a_limited_number_of_connections_are_taken_at_once() {
    let s = serve(0);
    let idle: Vec<TcpStream> = (0..CONN_MAX).map(|_| TcpStream::connect(("127.0.0.1", s.port)).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(500));
    let request = format!("GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", s.root, s.port);
    let start = Instant::now();
    assert!(raw(s.port, request.as_bytes()).is_empty(), "上限を越えた接続は返事なしで閉じる");
    assert!(start.elapsed() < Duration::from_secs(4));
    drop(idle);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(get(&s, &s.root).status, "200 OK", "空けば受ける");
}

#[test]
fn old_and_surplus_bundles_are_thrown_away_and_answer_404() {
    let s = serve(0);
    assert_eq!(get(&s, &s.root).status, "200 OK");
    s.server.sweep(Instant::now() + KEEP_FOR - Duration::from_secs(5));
    assert_eq!(get(&s, &s.root).status, "200 OK");
    s.server.sweep(Instant::now() + KEEP_FOR);
    assert_eq!(get(&s, &s.root).status, "404 Not Found", "1 時間たった物");
    assert_eq!(get(&s, &format!("{}f/index.html", s.root)).status, "404 Not Found");
    // 8 個を越えたら古い物から
    let url = |_: usize| s.server.register(Bundle::open(&sample(0)).unwrap(), page::Words::now(0)).unwrap();
    let all: Vec<String> = (0..KEEP_ITEMS + 1).map(url).collect();
    assert_eq!(KEEP_ITEMS, 8);
    assert_eq!(get(&s, &path_of(&s, &all[0])).status, "404 Not Found");
    for u in &all[1..] {
        assert_eq!(get(&s, &path_of(&s, u)).status, "200 OK");
    }
    // 閉じれば聞かない
    let port = s.port;
    drop(s);
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err());
}

#[test]
fn opening_hands_the_browser_a_local_address_and_a_bad_bundle_opens_nothing() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let rec = seen.clone();
    let mut previews = Previews::with_opener(Arc::new(move |u| {
        rec.lock().unwrap().push(u.to_owned());
        Ok(())
    }));
    let (text, ok) = previews.open("r.html", b"not a zip");
    assert!(!ok && text.contains("プレビューを開けませんでした"), "{text}");
    assert!(seen.lock().unwrap().is_empty() && previews.server.is_none(), "悪い束では口も開かない");
    let (text, ok) = previews.open("r.html", &sample(0));
    assert!(ok && text.contains("開きました"), "{text}");
    let url = seen.lock().unwrap()[0].clone();
    assert!(url.starts_with("http://127.0.0.1:") && url.ends_with('/'), "{url}");
    let failing = Previews { open_url: Arc::new(|_| Err("no browser".to_owned())), ..previews }.open("r.html", &sample(0));
    assert!(!failing.1 && failing.0.contains("no browser"));
}

/// 実際のブラウザで見るための入口（試験だけ）: `TACT_PREVIEW_ZIP` の束を `TACT_PREVIEW_SECS` 秒（無ければ 300）配り、住所を出す。
/// `cargo test -p app --lib -- --ignored --nocapture serve_a_bundle_for_a_browser`
#[test]
#[ignore = "人がブラウザで見る時だけ"]
fn serve_a_bundle_for_a_browser() {
    let path = std::env::var_os("TACT_PREVIEW_ZIP").expect("TACT_PREVIEW_ZIP に束（zip）の道を入れる");
    let secs = std::env::var("TACT_PREVIEW_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(300u64);
    let bytes = std::fs::read(&path).expect("束を読めない");
    let mut previews = Previews::with_opener(Arc::new(|u| {
        println!("PREVIEW_URL {u}");
        let _ = std::io::stdout().flush();
        Ok(())
    }));
    let (text, ok) = previews.open("preview", &bytes);
    assert!(ok, "{text}");
    std::thread::sleep(Duration::from_secs(secs.min(KEEP_FOR.as_secs())));
}
