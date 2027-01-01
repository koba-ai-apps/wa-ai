//! 組む時に、組んだ日時（JST）と git の短い番号を exe へ埋め込む（`TACT_BUILD_STAMP`・`TACT_GIT_SHA`）。設定の「アプリ情報」に出す。
//! git が無い・リポジトリの外（配られた原本から組む時）は番号を「不明」にする。`SOURCE_DATE_EPOCH` があればその時刻（同じ入力から同じ exe を組む時用）。
//! 組みの種類（flavor）: 環境変数 `TACT_FLAVOR`（`own`＝自分用・`public`＝公開版）を読み、`cfg(flavor = "...")` を出す。無い・それ以外は組みを止める
//! （値は `src/consts.rs`）。普通は `pc-client/build.sh` が渡す（既定 `own`・公開の写しの印があれば `public`）。
//! アイコン: Windows（MSVC）向けに組む時、`assets/tact.ico`（tact-icon/make-icons.mjs が作る）を Windows のリソース（.res）にして exe へ埋める
//! （エクスプローラー・ショートカット・タスクバーの固定に出る画像）。rc.exe も外の部品も使わず、ここで .res を書く（形は `icon_res`）。
//! 版: 公開のビルド（`public`）だけ `CARGO_PKG_VERSION` を `tact-public/version.properties` の `name=` へ替える（無い・形が違えば組みを止める）。
//! 自分用は `Cargo.toml` の `version`（配るたびに上げる）のままで、このファイルは読まない。

use std::process::Command;

/// 公開のビルドのパッケージ名（配布サーバーの道と、署名する文の1行目）。設定からは替えられない。publish.sh もこの行を読む。
const PUBLIC_PKG: &str = "io.github.kobaaiapps.waai.pc";

/// `version.properties` の `name=` の版（`1.0.0` の形＝各 1〜3 桁の3つ組）。無い・形が違えば None。
fn public_version(text: &str) -> Option<String> {
    let v = property(text, "name")?;
    let parts: Vec<&str> = v.split('.').collect();
    let ok = parts.len() == 3 && parts.iter().all(|p| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    ok.then_some(v)
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok().filter(|o| o.status.success())?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// 1970-01-01 からの日数 → (年, 月, 日)（グレゴリオ暦・Howard Hinnant の方法）。
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn le16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn le32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// .res の1つの資源（種類・名前は数の番号）。形は Microsoft の「.res ファイルの形」（RESOURCEHEADER＋中身・4 バイトの境へ詰め物）。
fn res_entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    le32(out, data.len() as u32);
    le32(out, 32); // 頭の大きさ
    for x in [0xFFFF, kind, 0xFFFF, id] {
        le16(out, x); // 種類・名前（0xFFFF の次が番号）
    }
    le32(out, 0); // DataVersion
    le16(out, 0x1030); // MemoryFlags（MOVEABLE|PURE|DISCARDABLE・rc が書く値）
    le16(out, 0); // 言語（中立）
    le32(out, 0); // Version
    le32(out, 0); // Characteristics
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

/// ICO（PNG 入り・make-icons.mjs の形）→ アイコンの .res。RT_ICON（3）に各画像（番号 1..n）・RT_GROUP_ICON（14）の番号 1 にその一覧を入れる。
/// 番号 1 のグループが exe のアイコンになる（エクスプローラーは先頭のグループを使う）。形が違えば None。
fn icon_res(ico: &[u8]) -> Option<Vec<u8>> {
    let u16_at = |o: usize| ico.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| ico.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u16_at(0)? != 0 || u16_at(2)? != 1 {
        return None;
    }
    let n = u16_at(4)? as usize;
    if n == 0 {
        return None;
    }
    let mut out = Vec::new();
    res_entry(&mut out, 0, 0, &[]); // 先頭の空の資源（.res の印）。種類・名前は 0xFFFF,0 の形
    let mut group = Vec::new();
    le16(&mut group, 0);
    le16(&mut group, 1);
    le16(&mut group, n as u16);
    for i in 0..n {
        let e = 6 + 16 * i;
        let size = u32_at(e + 8)? as usize;
        let off = u32_at(e + 12)? as usize;
        let data = ico.get(off..off.checked_add(size)?)?;
        res_entry(&mut out, 3, i as u16 + 1, data);
        group.extend_from_slice(ico.get(e..e + 8)?); // 幅・高・色数・予備・面・bit
        le32(&mut group, size as u32);
        le16(&mut group, i as u16 + 1);
    }
    res_entry(&mut out, 14, 1, &group);
    Some(out)
}

/// 組みの種類。`TACT_FLAVOR` の値（無ければ None）から決める。無い・知らない値は訳つきの Err（組みを止める）。
fn flavor_from(v: Option<&str>) -> Result<&'static str, String> {
    match v {
        Some("own") => Ok("own"),
        Some("public") => Ok("public"),
        Some(other) => Err(format!("TACT_FLAVOR={other:?} は知らない値です（own か public）")),
        None => Err("TACT_FLAVOR がありません（own か public・普通は pc-client/build.sh が渡します）".to_owned()),
    }
}

/// 各社の AI のロゴ（約束の 11）の画像の表 `logos.rs`（`ui/logo.rs` が include する）。`tact-icon/logos/` の
/// PNG（`<名前>.png`＝色の付いた画像・`<名前>.ink.png`＝本文の色で塗る単色の所）を exe に入れる（公開のビルドにも入れる）。
/// 置き場が無い時は空の表（色の丸と頭文字に落ちる）。
fn write_logos() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let dir = std::path::Path::new(&manifest).join("..").join("..").join("tact-icon").join("logos");
    let mut table = String::from("/// (名前, 色の付いた絵の PNG, 単色の所の PNG)\npub(crate) static ART: &[Art] = &[\n");
    if dir.is_dir() {
        println!("cargo:rerun-if-changed={}", dir.display());
        for name in LOGO_NAMES {
            let art = |file: String| {
                let p = dir.join(file);
                p.is_file().then(|| format!("Some(include_bytes!(r\"{}\"))", p.display())).unwrap_or_else(|| "None".to_owned())
            };
            let (color, ink) = (art(format!("{name}.png")), art(format!("{name}.ink.png")));
            table.push_str(&format!("    (\"{name}\", {color}, {ink}),\n"));
        }
    }
    table.push_str("];\n");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    std::fs::write(std::path::Path::new(&out_dir).join("logos.rs"), table).expect("logos.rs を書けません");
}

/// PC 版の更新の配り方 `update_dist.rs`（`src/update.rs` が include する）。署名の公開の鍵（`pc-remote/release_keys.py` の `KEYS`）は両方の組みに焼く。
/// - 自分用（`own`）: 配布サーバー＝`tact-private/defaults.properties` の `update.hosts`・パッケージ名＝`pc.pkg.update`。読めない・足りない時は空（組みは止めず、警告を出す）。
/// - 公開版: パッケージ名＝`PUBLIC_PKG`・配布サーバーは焼かない（実行時にサーバーの入れ先の `site.json` から読む）。鍵が読めなければ組みを止める。
fn write_update_dist(flavor: &str) {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let root = std::path::Path::new(&manifest).join("..").join("..");
    let pubkeys = root.join("pc-remote").join("release_keys.py");
    println!("cargo:rerun-if-changed={}", pubkeys.display());
    let keys = public_keys(&std::fs::read_to_string(&pubkeys).unwrap_or_default());
    let (mut pkg, mut bases) = (PUBLIC_PKG.to_owned(), Vec::new());
    if flavor == "own" {
        let props = root.join("tact-private").join("defaults.properties");
        println!("cargo:rerun-if-changed={}", props.display());
        let text = std::fs::read_to_string(&props).unwrap_or_default();
        pkg = property(&text, "pc.pkg.update").unwrap_or_default();
        bases = property(&text, "update.hosts").map(|v| v.split(',').map(str::trim).filter(|s| s.starts_with("http://")).map(str::to_owned).collect()).unwrap_or_default();
        if pkg.is_empty() || bases.is_empty() || keys.is_empty() {
            println!("cargo:warning=更新の配り方が読めません（tact-private/defaults.properties の pc.pkg.update・update.hosts と pc-remote/release_keys.py）＝この組みは自分で更新しません");
        }
    } else if keys.is_empty() {
        eprintln!("error: 署名の公開の鍵が読めません（pc-remote/release_keys.py の KEYS）");
        std::process::exit(1);
    }
    let table = format!(
        "pub(crate) static DIST_PKG: &str = {pkg:?};\npub(crate) static DIST_BASES: &[&str] = &{bases:?};\npub(crate) static DIST_KEYS: &[(u32, &str)] = &{keys:?};\n"
    );
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    std::fs::write(std::path::Path::new(&out_dir).join("update_dist.rs"), table).expect("update_dist.rs を書けません");
}

/// `key=value` の行から値（`#` の行は注釈・同じ鍵は後ろが勝つ・サーバーの `parse_properties` と同じ）。
fn property(text: &str, key: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().to_owned())
        .last()
        .filter(|v| !v.is_empty())
}

/// `release_keys.py` の `KEYS = { 1: int("…" "…", 16), … }` → (番号, n の 16 進)。
fn public_keys(py: &str) -> Vec<(u32, String)> {
    let Some((_, table)) = py.split_once("KEYS = {") else { return Vec::new() };
    let mut out = Vec::new();
    let mut rest = table;
    while let Some(at) = rest.find(": int(") {
        let id = rest[..at].rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|d| d.parse::<u32>().ok());
        let body = &rest[at + ": int(".len()..];
        let Some(end) = body.find(", 16)") else { break };
        // 引用符の中だけをつなぐ
        let hex: String = body[..end].split('"').skip(1).step_by(2).collect();
        if let Some(id) = id {
            if !hex.is_empty() && hex.len() % 2 == 0 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                out.push((id, hex));
            }
        }
        rest = &body[end..];
    }
    out
}

/// ロゴを持つ AI の名前（`ui/logo.rs` の表の `key` と同じ）。
const LOGO_NAMES: [&str; 9] = ["claude", "codex", "gemini", "antigravity", "cursor", "qwen", "opencode", "goose", "kimi"];

fn main() {
    // 組みの種類（cfg(flavor = "own"|"public")）。決まらなければ止める
    println!("cargo:rerun-if-env-changed=TACT_FLAVOR");
    println!("cargo:rustc-check-cfg=cfg(flavor, values(\"own\", \"public\"))");
    let raw = std::env::var("TACT_FLAVOR").ok();
    match flavor_from(raw.as_deref()) {
        Ok(f) => {
            println!("cargo:rustc-cfg=flavor=\"{f}\"");
            // 公開のビルドだけ、画面に出す版（`env!("CARGO_PKG_VERSION")`＝設定の「アプリ情報」）を公開版の版へ替える（このパッケージの組みにだけ効く・Cargo.toml は変えない）。
            // 自分用は何も言わない＝Cargo.toml の version がそのまま版。効いているかは consts.rs の試験が見る。
            if f == "public" {
                let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
                let path = std::path::Path::new(&manifest).join("..").join("..").join("tact-public").join("version.properties");
                println!("cargo:rerun-if-changed={}", path.display());
                let Some(version) = public_version(&std::fs::read_to_string(&path).unwrap_or_default()) else {
                    eprintln!("error: 公開の版が読めません（tact-public/version.properties の name=1.0.0 の形の行）");
                    std::process::exit(1);
                };
                println!("cargo:rustc-env=CARGO_PKG_VERSION={version}");
            }
            write_logos();
            write_update_dist(f);
        }
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
    let epoch = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64));
    let jst = epoch + 9 * 3600;
    let (y, m, d) = civil(jst.div_euclid(86_400));
    let secs = jst.rem_euclid(86_400);
    println!("cargo:rustc-env=TACT_BUILD_STAMP={y}-{m:02}-{d:02} {:02}:{:02}", secs / 3600, secs % 3600 / 60);
    println!("cargo:rustc-env=TACT_GIT_SHA={}", git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_else(|| "不明".to_owned()));
    // コミットしたら組み直す（HEAD と、コミットのたびに伸びる logs/HEAD）
    for p in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", p]) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    // 組む材料（コードの書き換え）でも組み直す＝組んだ日時が古いままにならない（cargo は rerun-if-changed を 1 つでも言うと、言った物だけを見る）
    for p in ["build.rs", "src", "Cargo.toml", "assets"] {
        println!("cargo:rerun-if-changed={p}");
    }
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    // exe のアイコン（Windows の MSVC だけ）。.res を OUT_DIR へ書いて、tact の link に渡す
    let target_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if target_msvc {
        let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
        let ico = std::fs::read(std::path::Path::new(&manifest).join("assets").join("tact.ico")).expect("assets/tact.ico が読めません");
        let res = icon_res(&ico).expect("assets/tact.ico の形が違います（PNG 入りの ICO）");
        let path = std::path::Path::new(&out_dir).join("tact-icon.res");
        std::fs::write(&path, res).expect("tact-icon.res を書けません");
        println!("cargo:rustc-link-arg-bins={}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::{flavor_from, icon_res, property, public_keys, public_version};

    #[test]
    fn distribution_values_are_read_like_the_receiver_reads_them() {
        let text = "# a=注釈\n a = 1 \nb=x=y\na=2\nc=\n";
        assert_eq!(property(text, "a").as_deref(), Some("2"));
        assert_eq!(property(text, "b").as_deref(), Some("x=y"));
        assert_eq!(property(text, "c"), None);
        let py = "E = 65537\nKEYS = {\n    1: int(\n        \"AB12\"\n        \"CD34\", 16),\n    2: int(\n        \"EF\", 16),\n}\n";
        assert_eq!(public_keys(py), [(1, "AB12CD34".to_owned()), (2, "EF".to_owned())]);
        assert!(public_keys("nothing").is_empty());
    }

    #[test]
    fn the_public_version_is_read_from_the_name_line_and_other_shapes_stop_the_build() {
        assert_eq!(public_version("# 版\r\nname=1.0.0\r\ncode=1\r\n").as_deref(), Some("1.0.0"));
        assert_eq!(public_version("name = 12.3.456\n").as_deref(), Some("12.3.456"));
        for bad in ["", "code=1\n", "name=\n", "# name=1.0.0\n", "name=1.0\n", "name=1.0.0.0\n", "name=1.0.a\n", "name=1..0\n", "name=1.0.1000\n", "name=\"1.0.0\"\n", "version=1.0.0\n"] {
            assert_eq!(public_version(bad), None, "{bad:?}");
        }
    }

    /// 1 枚だけの ICO（画像の中身は 3 バイトの偽）→ 空の資源・RT_ICON 1・RT_GROUP_ICON 1 の3つ。数は4バイトの境に揃う
    #[test]
    fn icon_res_layout() {
        let mut ico = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0, 3, 0, 0, 0, 22, 0, 0, 0];
        ico.extend_from_slice(&[7, 8, 9]);
        let r = icon_res(&ico).unwrap();
        assert_eq!(&r[..8], &[0, 0, 0, 0, 32, 0, 0, 0]); // 空の資源（中身 0・頭 32）
        assert_eq!(&r[8..16], &[0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);
        // RT_ICON: 頭 32＋中身 3（詰めて 4）。RT_GROUP_ICON: 頭 32＋中身 6+14（詰めて 20）
        assert_eq!(r.len(), 32 + (32 + 4) + (32 + 20));
        assert_eq!(&r[32..40], &[3, 0, 0, 0, 32, 0, 0, 0]);
        assert_eq!(&r[40..48], &[0xFF, 0xFF, 3, 0, 0xFF, 0xFF, 1, 0]);
        assert_eq!(&r[64..67], &[7, 8, 9]);
        assert_eq!(r.len() % 4, 0);
    }

    #[test]
    fn icon_res_rejects_bad_ico() {
        assert!(icon_res(&[]).is_none());
        assert!(icon_res(&[0, 0, 2, 0, 1, 0]).is_none()); // カーソル
        assert!(icon_res(&[0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0, 3, 0, 0, 0, 22, 0, 0, 0]).is_none()); // 中身が足りない
    }

    #[test]
    fn known_values_pass() {
        assert_eq!(flavor_from(Some("own")), Ok("own"));
        assert_eq!(flavor_from(Some("public")), Ok("public"));
    }

    #[test]
    fn missing_or_unknown_stops_the_build() {
        assert!(flavor_from(None).is_err());
        for bad in ["", "Own", "PUBLIC", " public", "own ", "private", "both"] {
            assert!(flavor_from(Some(bad)).is_err(), "{bad:?}");
        }
    }
}
