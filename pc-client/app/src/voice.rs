//! 声で入力（Windows の音声入力＝Win+H）を呼ぶ。自前の音声認識は作らない（OS の標準の「声で打つ機能」を呼ぶだけ）。
//! 入力欄にフォーカスを置いてから、キーボードの Win+H を送る（`SendInput`）。押せるのは Windows だけ。

use pc_core::i18n::t as tr;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_H, VK_LWIN};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// この環境で声の入力を呼べるか（Windows だけ）。
pub fn available() -> bool {
    cfg!(windows)
}

/// 送るキーの並び（Win を押す・H を押す・H を離す・Win を離す）。試験が確かめる。
pub fn win_h_sequence() -> [(u16, bool); 4] {
    [(VK_LWIN.0, false), (VK_H.0, false), (VK_H.0, true), (VK_LWIN.0, true)]
}

fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } },
    }
}

/// いま前のウィンドウが Wa-Ai か（別のウィンドウへ Win+H を送ると、別のアプリで音声入力が開いてしまう）。
fn tact_is_foreground() -> bool {
    // SAFETY: 引数も借りる物も無い呼び出し（前のウィンドウが無ければ 0 が返る）。
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid != 0 && pid == GetCurrentProcessId()
    }
}

/// Windows の音声入力（Win+H）を呼ぶ。Wa-Ai が前のウィンドウの時だけ送る。送れたのが一部だけなら、押しっぱなしの Win を離す 1 つを送ってから訳を返す。
pub fn open_dictation() -> Result<(), String> {
    if !tact_is_foreground() {
        return Err(tr("voice.need_front").to_owned());
    }
    let inputs: Vec<INPUT> = win_h_sequence().iter().map(|(vk, up)| key(*vk, *up)).collect();
    // SAFETY: 渡すのはこの関数の中で生きている INPUT の並び（大きさは INPUT の大きさ）。
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        return Ok(());
    }
    if sent > 0 {
        // 一部だけ届いた＝Win（や H）が押されたまま残るかもしれない＝Win を離す 1 つを送る（H を離す分は Win を離せば足りる）
        let release = [key(VK_LWIN.0, true)];
        // SAFETY: 同上。
        unsafe { SendInput(&release, std::mem::size_of::<INPUT>() as i32) };
    }
    Err(tr("voice.failed").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_win_down_h_down_h_up_win_up() {
        let s = win_h_sequence();
        assert_eq!(s.iter().map(|(_, up)| *up).collect::<Vec<_>>(), [false, false, true, true]);
        assert_eq!((s[0].0, s[1].0, s[2].0, s[3].0), (0x5B, 0x48, 0x48, 0x5B), "VK_LWIN=0x5B・H=0x48");
        assert!(available());
    }
}
