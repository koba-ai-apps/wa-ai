//! `tact-import.exe`: サーバーの `pcclient-add` が出した登録の塊（1行の JSON）を標準入力から1行読み、
//! DPAPI で包んで Wa-Ai の置き場（`<置き場>\pcs.json`）へ書く。
//!
//! `tact.exe --import` と同じ事をする普通のコマンドの exe（コンソールの作り）。
//! ウィンドウのアプリ（tact.exe）は SSH の殻（ウィンドウの無い場所）から起こすと標準入力を受け取れず止まったので、
//! 管で直に渡す時はこちらを使う: `ssh <台> "…pc-remote-cmd.exe pcclient-add <名前>" | ssh <PC 版を使う台> tact-import.exe`
//! 画面・記録に鍵を出さない（出すのは PC の id・短い名前・端末の名前・住所の数だけ）。塊の中身は訳にも出さない。
//!
//! 鍵の包みは DPAPI（Windows の仕組み）なので Windows 専用。Windows 以外でも組めるが、一言出して終わる。

#[cfg(windows)]
mod imp {
    use pc_core::store::PcStore;
    use std::io::{BufRead, Read};

    /// 読む行の上限（塊は 500 字ほど・長い入力で止まらない）。
    const MAX_LINE: u64 = 8 * 1024;

    pub fn run() {
        let store = match PcStore::open_default() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("保存先を開けません: {e}");
                std::process::exit(1);
            }
        };
        let mut buf = Vec::new();
        let stdin = std::io::stdin();
        let mut lock = stdin.lock();
        match lock.by_ref().take(MAX_LINE + 1).read_until(b'\n', &mut buf) {
            Ok(0) => {
                eprintln!("標準入力が空です（pcclient-add の出した1行を渡してください）");
                std::process::exit(2);
            }
            Ok(_) => {}
            Err(_) => {
                eprintln!("標準入力を読めません");
                std::process::exit(2);
            }
        }
        if buf.len() as u64 > MAX_LINE {
            eprintln!("入力が長すぎます（登録データは1行です）");
            std::process::exit(1);
        }
        let line = String::from_utf8_lossy(&buf);
        match store.import(line.trim()) {
            Ok(info) => {
                println!("登録しました: {}（{}）端末の名前 {}・アドレス {} 件", info.label, info.host, info.dev, info.addrs.len());
            }
            Err(e) => {
                eprintln!("取り込めませんでした: {e}");
                std::process::exit(1);
            }
        }
    }
}

#[cfg(windows)]
fn main() {
    imp::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("tact-import は Windows 専用です（連携キーの包みに DPAPI を使うため）");
    std::process::exit(1);
}
