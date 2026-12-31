//! `tact.exe --import`: サーバーの `pcclient-add` が出した登録の塊（1行の JSON）を標準入力から1行読み、
//! DPAPI で包んで置き場（`<置き場>\pcs.json`）へ書く。
//! 画面・記録に鍵を出さない（出すのは PC の id・短い名前・端末の名前・住所の数だけ）。塊の中身は訳にも出さない。

use pc_core::store::{PcStore, StoreError};
use std::io::{BufRead, Read, Write};

/// 読む行の上限（塊は 500 字ほど・長い入力で止まらない）。
const MAX_LINE: usize = 8 * 1024;

/// 取り込む。終了の番号（0＝取り込めた・1＝取り込めない・2＝入力が無い）。
pub fn run(input: &mut impl BufRead, store: &PcStore, out: &mut impl Write, err: &mut impl Write) -> i32 {
    let mut line = String::new();
    let mut buf = Vec::new();
    // 上限までだけ読む
    match input.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf) {
        Ok(0) => {
            let _ = writeln!(err, "標準入力が空です（pcclient-add の出した1行を渡してください）");
            return 2;
        }
        Ok(_) => {}
        Err(_) => {
            let _ = writeln!(err, "標準入力を読めません");
            return 2;
        }
    }
    if buf.len() > MAX_LINE {
        let _ = writeln!(err, "入力が長すぎます（登録データは1行です）");
        return 1;
    }
    line.push_str(&String::from_utf8_lossy(&buf));
    match store.import(line.trim()) {
        Ok(info) => {
            let _ = writeln!(out, "登録しました: {}（{}）端末の名前 {}・アドレス {} 件", info.label, info.host, info.dev, info.addrs.len());
            0
        }
        Err(e) => {
            let _ = writeln!(err, "取り込めませんでした: {}", describe(&e));
            1
        }
    }
}

/// 訳（塊の中身は含めない・固定の字）。
fn describe(e: &StoreError) -> String {
    e.to_string()
}

/// 本番: 標準入力から読み、本番の置き場へ書く。ウィンドウの無い exe でも、親の端末があればそこへ出す。
pub fn run_default() -> i32 {
    attach_parent_console();
    let store = match crate::consts::open_pc_store() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("保存先を開けません: {e}");
            return 1;
        }
    };
    let stdin = std::io::stdin();
    run(&mut stdin.lock(), &store, &mut std::io::stdout(), &mut std::io::stderr())
}

/// `tact.exe --store-check`: 登録の件数・連携キーを開けた件数・自動登録が要るかを1行で出す（読むだけ・画面もつなぎも無し・鍵は出さない）。
/// 終わりの番号: 0＝全部開けた（要らない）・1＝要る（登録が無い・開けない物がある）・2＝置き場が読めない。
pub fn check(store: &PcStore, out: &mut impl Write, err: &mut impl Write) -> i32 {
    let list = match store.list() {
        Ok(l) => l,
        Err(e) => {
            let _ = writeln!(err, "store-check: {}", describe(&e));
            return 2;
        }
    };
    let opened = list.iter().filter(|i| store.load(&i.host).is_ok()).count();
    let needed = list.is_empty() || opened < list.len();
    let _ = writeln!(out, "store-check: registered={} opened={opened} enroll_needed={}", list.len(), if needed { "yes" } else { "no" });
    i32::from(needed)
}

/// 本番の置き場を調べる。
pub fn check_default() -> i32 {
    attach_parent_console();
    match crate::consts::open_pc_store() {
        Ok(s) => check(&s, &mut std::io::stdout(), &mut std::io::stderr()),
        Err(e) => {
            eprintln!("store-check: {e}");
            2
        }
    }
}

/// ウィンドウの無い exe（windows サブシステム）は標準出力が無い＝親の端末へつなぐ（つなげなければ何もしない）。
pub(crate) fn attach_parent_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: 引数は定数・失敗しても何も起きない。
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pc_core::store::KeyWrap;
    use std::io::Cursor;

    /// 試験の包み（鍵を包まず逆さにするだけ・本物の DPAPI は core の試験が確かめる）。
    struct Fake;
    impl KeyWrap for Fake {
        fn wrap(&self, plain: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
            Ok(plain.iter().rev().copied().collect())
        }
        fn unwrap(&self, w: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
            Ok(w.iter().rev().copied().collect())
        }
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("temoto-import-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("pcs.json")
    }

    fn blob() -> String {
        format!(
            r#"{{"v":1,"kind":"pcclient","host":"pc1","label":"自宅","addrs":["192.168.1.22"],"port":18777,"pin":"{}","dev":"pc4","key":"{}"}}"#,
            "ab".repeat(32),
            "cd".repeat(32)
        )
    }

    #[test]
    fn imports_one_line_without_printing_the_key_and_is_idempotent() {
        let path = tmp("ok");
        let store = PcStore::open(path.clone(), Box::new(Fake));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(&mut Cursor::new(format!("{}\n", blob())), &store, &mut out, &mut err);
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        let said = String::from_utf8(out).unwrap();
        assert!(said.contains("pc1") && said.contains("pc4"));
        assert!(!said.contains(&"cd".repeat(32)) && !said.contains(&"ab".repeat(32)), "鍵も値も出さない");
        let file = std::fs::read_to_string(&path).unwrap();
        assert!(!file.contains(&"cd".repeat(32)), "鍵は平文で書かない");
        // 同じ塊をもう一度入れても1件
        let code = run(&mut Cursor::new(blob()), &store, &mut Vec::new(), &mut Vec::new());
        assert_eq!(code, 0);
        assert_eq!(store.list().unwrap().len(), 1);
        assert!(store.load("pc1").is_ok());
    }

    /// 別の文脈で包んだ鍵（開けない）の代わり。
    struct Closed;
    impl KeyWrap for Closed {
        fn wrap(&self, plain: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
            Ok(plain.to_vec())
        }
        fn unwrap(&self, _: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
            Err("closed".into())
        }
    }

    fn checked(store: &PcStore) -> (i32, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = check(store, &mut out, &mut err);
        (code, String::from_utf8([out, err].concat()).unwrap())
    }

    #[test]
    fn store_check_counts_without_writing_or_showing_keys() {
        let path = tmp("check");
        let store = PcStore::open(path.clone(), Box::new(Fake));
        assert_eq!(checked(&store), (1, "store-check: registered=0 opened=0 enroll_needed=yes\n".to_owned()));
        assert!(!path.exists(), "読むだけ");
        store.import(&blob()).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert_eq!(checked(&store), (0, "store-check: registered=1 opened=1 enroll_needed=no\n".to_owned()));
        let closed = PcStore::open(path.clone(), Box::new(Closed));
        assert_eq!(checked(&closed), (1, "store-check: registered=1 opened=0 enroll_needed=yes\n".to_owned()));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::write(&path, "broken").unwrap();
        std::fs::remove_file(path.with_extension("json.bak")).ok();
        let (code, said) = checked(&store);
        assert_eq!(code, 2, "{said}");
    }

    #[test]
    fn bad_input_is_refused_without_echoing_it() {
        let store = PcStore::open(tmp("bad"), Box::new(Fake));
        for input in ["", "\n", "これは塊ではない-秘密っぽい字\n", "{\"v\":2}\n"] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = run(&mut Cursor::new(input), &store, &mut out, &mut err);
            assert_ne!(code, 0, "{input:?}");
            assert!(!String::from_utf8_lossy(&err).contains("秘密っぽい"), "入力の中身を訳に出さない");
            assert!(out.is_empty());
        }
        let long = "x".repeat(MAX_LINE + 10);
        assert_eq!(run(&mut Cursor::new(long), &store, &mut Vec::new(), &mut Vec::new()), 1);
        assert!(store.list().unwrap().is_empty());
    }
}
