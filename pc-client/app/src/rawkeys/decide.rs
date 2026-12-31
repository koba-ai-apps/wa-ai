//! フックの判断（純粋な関数・待たない・確保しない・錠を取らない）: 1 つのキーの事象 → 手元へ通すか・相手へ何を送るか。
//!
//! - 押しを呑んだキーの離しは呑み、手元へ通した押しの離しは通す（手元で「押したまま」にしない・相手でも残さない）。
//! - 押しを見ていないキーの離し（操作を始める前から押していた物など）は通す。始める時に手元で押していた物は、相手へ打たない。
//! - 素通しの間にくり返しで手元へ通る押しは、その時点で手元の物にする（相手では離す・離しは手元へ通る）。そのうち Ctrl・Shift は
//!   「押し直す」印を残し、手がまだ押していれば、次に呑むキー・マウスの押しの前に相手へ押し直す。
//! - 抜けるキー Ctrl+Alt+Q は、Q を押した時に Ctrl と Alt が押されていれば効く（先に Q を押すと効かない）。
//! - 全画面の間の Ctrl+Alt+Enter は全画面を終了する（操作は続ける）: Enter は送らず、相手に押した修飾は離す（Alt を Ctrl より先に＝
//!   相手のメニューが開かない）。手元で押したままの修飾の離しは黙って呑む。
//! - 半角/全角・英数・かな（`scan::is_ime_toggle`）は、押し 1 回を打ち 1 回にする。配列は押しごとに「前の仮想キーの離し＋別の仮想キーの押し」を
//!   言い、手を離した時の離しは来ないので、長押しのくり返しは押しの時刻だけで見分ける。くり返しとするのは、前の押しから `IME_HUMAN_MS`
//!   （人には押せない速さ）以内の物と、連なり（最初のくり返しかくり返しの後）の中でキーボードの間隔の前後（`ime_repeat_window`）の物。
//!   最初のくり返し（キーボードの最初の間の前後 `FIRST_SLACK`）に当たる押しは `Ev::TapMaybe`（送る側が少し待つ）にして、次のくり返しが
//!   来れば `Ev::TapCancel` で取り消す＝1 回の長押しは 1 回。
//! - Alt+半角/全角（漢字・0x19）はふつうのキー。離しは半角/全角の仮想キーで来る事も、来ない事もある: どの仮想キーの離しでも押した覚えを
//!   離し、来なければ Alt を離した時に離す。
//! - 出す物は固定の長さの配列（`Out`）。打ったキーは `Debug` に出さない。

use super::scan::{self, ALT, CTRL, F4, LCTRL, LSHIFT, RCTRL, RSHIFT, SHIFT, TAB, ESC, VK_PACKET, WIN, index};

const VK_Q: u32 = 0x51;
const VK_RETURN: u32 = 0x0D;
const VK_V: u32 = 0x56;
const VK_DELETE: u32 = 0x2E;
const VK_SNAPSHOT: u32 = 0x2C;
/// Alt+半角/全角（漢字）の仮想キーと、半角/全角の物理キーの番号。
const VK_KANJI: u32 = 0x19;
const SC_HANKAKU: u16 = 0x29;
/// 物理の L（サーバーが Win との組を打たない番号）。
const SC_L: u16 = 0x26;

/// 手元の修飾のうち、操作を始める時にもう押されている物（`Decider::reset` の印の並び）。Ctrl と Shift だけを相手へ合わせる
/// （Alt と Win は合わせない＝離した時に相手のメニューが開く）。
pub const SYNC: [u16; 4] = [LCTRL, RCTRL, LSHIFT, RSHIFT];
/// `SYNC` の仮想キー（同じ並び）。
const SYNC_VK: [u32; 4] = [0xA2, 0xA3, 0xA0, 0xA1];

/// 相手へ送る物（拾った順のまま）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ev {
    Down(u16),
    Up(u16),
    /// 長押しのくり返し（送りが溜まっている間は捨てる）。
    Repeat(u16),
    /// 押して離す（IME のキー）。
    Tap(u16),
    /// 長押しの最初のくり返しかもしれない打ち: 送る側は少し待ち、`TapCancel` が続けば捨て、ほかの事象が続くか時間が来れば打つ。
    TapMaybe(u16),
    /// 直前の `TapMaybe` は長押しのくり返しだった（打ち終えていれば何もしない）。
    TapCancel,
    /// Unicode の字（画面のキーボードなど）。
    Char(u16),
    /// Ctrl+Alt+Q: 押したままを離して、操作をやめる。
    Exit,
    /// Ctrl+Shift+V: 手元の字を貼り付ける。
    Paste,
    /// 全画面の間の Ctrl+Alt+Enter: 全画面を終了する（相手へは送らない）。
    LeaveFull,
    /// 押したままを全部離す（Ctrl+Alt+Del の画面へ行く時）。
    ReleaseAll,
    /// 落ちた道の Alt+F4（送らない・手元のウィンドウも閉じない）。
    AltF4,
    /// マウスのボタン・ホイール（事象の時刻）。画面の回がこの操作を送るまで、後のキーは待つ。
    Mouse(u32),
    /// 呑まないマウスの押し・ホイールの前: 送りの側で離した修飾を押し直す。
    Lifted,
}

impl Ev {
    /// 打ったキーは出さない（種類だけ）。
    fn kind(self) -> &'static str {
        match self {
            Ev::Down(_) => "Down",
            Ev::Up(_) => "Up",
            Ev::Repeat(_) => "Repeat",
            Ev::Tap(_) => "Tap",
            Ev::TapMaybe(_) => "TapMaybe",
            Ev::TapCancel => "TapCancel",
            Ev::Char(_) => "Char",
            Ev::Exit => "Exit",
            Ev::Paste => "Paste",
            Ev::LeaveFull => "LeaveFull",
            Ev::ReleaseAll => "ReleaseAll",
            Ev::AltF4 => "AltF4",
            Ev::Mouse(_) => "Mouse",
            Ev::Lifted => "Lifted",
        }
    }
}

impl std::fmt::Debug for Ev {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.kind())
    }
}

/// フック・ウィンドウの手続きが言うキーの事象。
#[derive(Clone, Copy, Default)]
pub struct Raw {
    pub vk: u32,
    pub scan: u32,
    pub extended: bool,
    pub up: bool,
    /// OS が「Alt が押されている」と言っている（始める前から押していた Alt も分かる）。
    pub alt_down: bool,
    /// 事象の時刻（ms・`GetMessageTime` と同じ数え方）。
    pub time: u32,
    /// サーバーが入れた物（`winmsg::RECEIVER_MARK`）: 相手へ送らず手元へ通す。
    pub own: bool,
}

/// 「人には押せない速さ」: 前の押しからこれ以内は、いつでも長押しのくり返し（ms）。
const IME_HUMAN_MS: u32 = 60;
/// くり返しの間隔の前後の幅の下限（ms・重い時の時刻の揺れ）。幅は間隔の 1/5（ハードの速さは設定から 2 割ずれうる）と、これの大きい方。
const IME_JITTER_MS: u32 = 42;
/// 長押しの最初のくり返しとみなす幅: キーボードの最初の間（`repeat_ms` − 100）の前後（ms）。
const FIRST_SLACK: u32 = 40;

/// 直前の IME のキーの押し。
#[derive(Clone, Copy)]
struct Ime {
    sc: u16,
    at: u32,
    /// 長押しの連なりの中（最初のくり返しかもしれない押しか、くり返し）。
    run: bool,
    /// この押しは `TapMaybe`（次のくり返しが来れば取り消す）。`follow`＝それが来る間の上限。
    pending: bool,
    follow: u32,
}

/// 判断の時の設定。
#[derive(Clone, Copy)]
pub struct Opts {
    /// Win・Alt+Tab を相手へ送る（false＝手元の Windows のまま）。
    pub send_win: bool,
    /// 長押しのくり返しが始まるまで（最初の間＋余り 100）。
    pub repeat_ms: u32,
    /// くり返しの間隔。
    pub repeat_every: u32,
    /// 落ちた道（ウィンドウの手続き）: Alt+F4 は送らず、手元のウィンドウも閉じない。
    pub fallback: bool,
    /// 「押し直す」印の Ctrl・Shift のうち、今も手元で押されている物（`Decider::again_held`）。
    pub still: u8,
    /// 相手の画面を映すウィンドウが全画面（Ctrl+Alt+Enter で終了できる）。
    pub full: bool,
}

/// 連なりの中で、前の押しからこの間（下, 上）の IME のキーはくり返し。キーボードの間隔の前後（送る側は上より少し長く `TapMaybe` を待つ）。
pub fn ime_repeat_window(repeat_every: u32) -> (u32, u32) {
    let slack = (repeat_every / 5).max(IME_JITTER_MS);
    (repeat_every.saturating_sub(slack), repeat_every.saturating_add(slack).max(IME_HUMAN_MS))
}

const OUT_MAX: usize = 12;

/// 出す物（固定の長さ）。
#[derive(Clone, Copy)]
pub struct Out {
    list: [Ev; OUT_MAX],
    len: usize,
}

impl Out {
    const EMPTY: Out = Out { list: [Ev::ReleaseAll; OUT_MAX], len: 0 };

    fn push(&mut self, e: Ev) {
        if self.len < OUT_MAX {
            self.list[self.len] = e;
            self.len += 1;
        }
    }

    pub fn as_slice(&self) -> &[Ev] {
        &self.list[..self.len]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

#[derive(Clone, Copy, Default)]
struct Bits([u64; 9]);

impl Bits {
    fn has(&self, sc: u16) -> bool {
        let i = index(sc);
        self.0[i / 64] & (1 << (i % 64)) != 0
    }

    fn set(&mut self, sc: u16) {
        let i = index(sc);
        self.0[i / 64] |= 1 << (i % 64);
    }

    /// 消して、あったか。
    fn take(&mut self, sc: u16) -> bool {
        let had = self.has(sc);
        let i = index(sc);
        self.0[i / 64] &= !(1 << (i % 64));
        had
    }
}

/// 仮想キー（0〜255）の集まり（手元で押されている物）。
pub type VkSet = [u64; 4];

pub fn vk_has(set: &VkSet, vk: u32) -> bool {
    vk < 256 && set[vk as usize / 64] & (1 << (vk % 64)) != 0
}

pub fn vk_set(set: &mut VkSet, vk: u32) {
    if vk < 256 {
        set[vk as usize / 64] |= 1 << (vk % 64);
    }
}

fn vk_take(set: &mut VkSet, vk: u32) -> bool {
    let had = vk_has(set, vk);
    if had {
        set[vk as usize / 64] &= !(1 << (vk % 64));
    }
    had
}

/// 手元で押されている物 → 相手へ合わせる修飾（`SYNC` の番号の印）。
pub fn sync_mods(held: &VkSet) -> u8 {
    SYNC_VK.iter().enumerate().fold(0, |m, (i, vk)| if vk_has(held, *vk) { m | 1 << i } else { m })
}

/// 手元で押されている物 → 始める前から手元の物（相手へは打たない）。Ctrl・Shift は `sync_mods` の担当。マウスのボタン・左右を言わない修飾・
/// 字を入れる仮のキーは数えない。日本語入力のキー（離しが来ない物は押されたままに見える事がある）は、離しを手元へ通すためだけに数える
/// （`Decider::seen`・押しは相手へ打つ）。
pub fn pre_keys(held: &VkSet) -> VkSet {
    let mut out = [0; 4];
    for vk in 7..255u32 {
        let skip = matches!(vk, 0x10..=0x12 | 0xA0..=0xA3) || vk == VK_PACKET;
        if !skip && vk_has(held, vk) {
            vk_set(&mut out, vk);
        }
    }
    out
}

/// 仮想キーで場所が決まる修飾（左右の Alt・Win）。
const PRE_MODS: [(u32, u16); 4] = [(0xA4, scan::LALT), (0xA5, scan::RALT), (0x5B, scan::LWIN), (0x5C, scan::RWIN)];

/// 落ちた道へ移る時に、フックが見た「手で押している」修飾の印の並び（抜けるキーの判断にだけ使う）。
pub const HAND: [u16; 6] = [LCTRL, RCTRL, LSHIFT, RSHIFT, scan::LALT, scan::RALT];

/// フックの覚え（1 本のスレッドだけが持つ）。
#[derive(Clone, Copy)]
pub struct Decider {
    /// どの操作の回の覚えか（`Shared` の番号と違えば作り直す）。
    pub epoch: u32,
    /// 押しを呑んで相手へ送ったキー。
    down: Bits,
    /// 押しを手元へ通したキー。
    passed: Bits,
    /// 始める前から手元で押していて、相手にも合わせた修飾（離しは相手へ送って手元へも通す）。
    synced: Bits,
    /// 呑んだ押しで、相手には「離した」と言ってある物（離しは黙って呑む）。
    muted: Bits,
    /// くり返しで手元へ移した Ctrl・Shift（手はまだ押している）: 次に呑むキー・マウスの押しの前に相手へ押し直す。離しで消える。
    again: Bits,
    /// 1 回打ちにした IME のキー（離しが来れば黙って呑む）。
    ime: Bits,
    /// 手元へ通した IME のキー（離しは手元へ通す。離しの来ないキーがあるので `passed` には入れない）。
    ime_local: Bits,
    /// 始める前から手元で押していた物（仮想キー・最初の事象で `passed` へ移す）。
    pre: VkSet,
    /// フックが手で押していると見た修飾（落ちた道へ移った時だけ・抜けるキーの判断にだけ使う）。
    ghost: Bits,
    /// 直前の IME のキーの押し（長押しのくり返しを見分ける）。
    ime_last: Option<Ime>,
    /// 番号 0x29 を Alt+半角/全角（0x19）で押して、まだ離しを見ていない。
    kanji: bool,
    /// Win を押している間に L を打った（相手には送らない・Win を離す前に Ctrl を 1 回はさむ）。
    spoil: bool,
    /// 抜けるキーを見た（この回の後の事象は全部手元へ）。
    exited: bool,
}

impl Default for Decider {
    fn default() -> Self {
        Self::new()
    }
}

impl Decider {
    pub const fn new() -> Decider {
        let none = Bits([0; 9]);
        Decider { epoch: 0, down: none, passed: none, synced: none, muted: none, again: none, ime: none, ime_local: none, pre: [0; 4], ghost: none, ime_last: None, kanji: false, spoil: false, exited: false }
    }

    /// 操作の回の始め。`synced`＝始める前から押している修飾（`SYNC` の番号の印）・`pre`＝始める前から手元で押している物（`pre_keys`）・
    /// `hand`＝落ちた道へ移る時にフックが見ていた修飾（`HAND` の番号の印）。
    pub fn reset(&mut self, epoch: u32, synced: u8, pre: &VkSet, hand: u8) {
        *self = Decider::new();
        self.epoch = epoch;
        for (i, sc) in SYNC.iter().enumerate() {
            if synced & (1 << i) != 0 {
                self.synced.set(*sc);
            }
        }
        for (i, sc) in HAND.iter().enumerate() {
            if hand & (1 << i) != 0 {
                self.ghost.set(*sc);
            }
        }
        self.pre = *pre;
        for (vk, sc) in PRE_MODS {
            if vk_take(&mut self.pre, vk) {
                self.passed.set(sc);
            }
        }
    }

    /// 「押し直す」印の Ctrl・Shift のうち、今も手元で押されている物（`SYNC` の番号の印）。`is_down`＝その仮想キーが押されているか。
    /// 印の物は手元も押しを知っているので、この問い合わせで分かる（呑んだキーは手が押していても「いない」と出るので、聞かない）。
    pub fn again_held(&self, is_down: impl Fn(u32) -> bool) -> u8 {
        SYNC.iter().zip(SYNC_VK).enumerate().fold(0, |m, (i, (sc, vk))| if self.again.has(*sc) && is_down(vk) { m | 1 << i } else { m })
    }

    /// 呑まないマウスの押し・ホイールの前の押し直し（`still`＝`again_held`）。
    pub fn before_mouse(&mut self, still: u8) -> Out {
        let mut out = Out::EMPTY;
        if !self.exited {
            self.press_again(still, &mut out);
        }
        out
    }

    /// `still` の物を相手へ押し直す。手元も知っている（`passed` に残す＝離しは手元へも通る）。
    fn press_again(&mut self, still: u8, out: &mut Out) {
        for (i, sc) in SYNC.iter().enumerate() {
            if still & (1 << i) != 0 && self.again.take(*sc) {
                self.down.set(*sc);
                out.push(Ev::Down(*sc));
            }
        }
    }

    /// 送りの側が覚えを全部捨てた（送りのスレッドが長く回らなかった＝離しを見落とした事がある）: 呑んだ押しは忘れる（次の押しは新しい押し）。
    /// 手元も知っている Ctrl・Shift は手元の物にして「押し直す」印を付ける（手がまだ押していれば押し直す）。
    pub fn forget_sent(&mut self) {
        for sc in CTRL.iter().chain(&SHIFT) {
            if self.synced.has(*sc) || (self.passed.has(*sc) && (self.down.has(*sc) || self.muted.has(*sc))) {
                self.again.set(*sc);
            }
        }
        for sc in CTRL.iter().chain(&SHIFT).chain(&ALT) {
            if self.synced.take(*sc) {
                self.passed.set(*sc);
            }
        }
        let none = Bits([0; 9]);
        (self.down, self.muted, self.ime, self.spoil) = (none, none, none, false);
    }

    fn held(&self, sc: u16) -> bool {
        self.down.has(sc) || self.passed.has(sc) || self.synced.has(sc) || self.muted.has(sc)
    }

    fn any(&self, set: &[u16]) -> bool {
        set.iter().any(|sc| self.held(*sc))
    }

    fn modifiers(&self, raw: Raw) -> (bool, bool, bool, bool) {
        (self.any(&CTRL), self.any(&ALT) || raw.alt_down, self.any(&SHIFT), self.any(&WIN))
    }

    /// 抜けるキー（Ctrl と Alt を押して Q）。
    fn is_exit(&self, raw: Raw) -> bool {
        let (ctrl, alt, ..) = self.modifiers(raw);
        let ghost = |set: &[u16]| set.iter().any(|sc| self.ghost.has(*sc));
        !raw.up && raw.vk == VK_Q && (ctrl || ghost(&CTRL)) && (alt || ghost(&ALT))
    }

    /// 1 つの事象。返り値＝（手元へ渡さないか, 相手へ送る物）。
    pub fn key(&mut self, raw: Raw, opts: Opts) -> (bool, Out) {
        let mut out = Out::EMPTY;
        let swallow = self.decide(raw, opts, &mut out);
        (swallow, out)
    }

    /// 番号が分かった事象の前の片付け: 始める前から押していた物は手元の物にする・手で押している覚えは新しい事象で置き換える。
    fn seen(&mut self, vk: u32, sc: u16) {
        if vk_take(&mut self.pre, vk) {
            // 日本語入力のキーは離しを手元へ通すだけ（押しは相手へ打つ）
            if scan::is_ime_toggle(vk) {
                self.ime_local.set(sc);
            } else {
                self.passed.set(sc);
            }
        }
        self.ghost.take(sc);
        if vk == VK_KANJI {
            self.kanji = true;
        }
    }

    fn decide(&mut self, raw: Raw, opts: Opts, out: &mut Out) -> bool {
        if self.exited {
            return false;
        }
        if raw.vk == VK_PACKET {
            // 字を入れる道具の Unicode の字: ウィンドウの手続きの道では手元のまま
            if opts.fallback {
                return false;
            }
            // 離しはいつも手元へ（字は押しで入る・離しだけが手元に届いても何も起きない）
            if raw.up {
                return false;
            }
            out.push(Ev::Char(raw.scan as u16));
            return true;
        }
        if raw.vk == 0xFF || scan::is_local_media(raw.vk) {
            return false;
        }
        let Some(sc) = scan::normalize(raw.vk, raw.scan, raw.extended) else {
            // 偽のキー（0x100 以上）の押しは呑んで捨てる。番号の無いキーは手元へ。離しはいつも手元へ（押しを見ていない事があるので）
            if raw.up {
                self.altgr_up(raw, out);
                return false;
            }
            return raw.scan > 0xFF;
        };
        self.seen(raw.vk, sc);
        // 落ちた道の PrintScreen は離しだけが来る: 1 回打ち
        if opts.fallback && raw.up && raw.vk == VK_SNAPSHOT && !self.held(sc) {
            self.press_muted_again(opts.still, out);
            out.push(Ev::Tap(sc));
            return true;
        }
        if raw.up {
            return self.release(sc, scan::is_ime_toggle(raw.vk), out);
        }
        // 抜けるキーは、手元の物になっている Q でも効く（始める前から押していた扱いの Q の覚えが古くても抜けられる）
        if self.is_exit(raw) && !(self.down.has(sc) || self.synced.has(sc) || self.muted.has(sc)) {
            self.exited = true;
            out.push(Ev::Exit);
            return !self.passed.has(sc);
        }
        if self.passed.has(sc) {
            return false;
        }
        if scan::is_ime_toggle(raw.vk) {
            return self.ime_key(sc, raw.time, opts, out);
        }
        // Alt+半角/全角の長押しの途中で Alt を離すと、くり返しが半角/全角の仮想キーになる: 続けて打たない
        self.ime_last = (raw.vk == VK_KANJI).then_some(Ime { sc, at: raw.time, run: true, pending: false, follow: 0 });
        // 同じ番号の IME の打ちの覚え（離しの来ない形は残る）は、ふつうのキー（Alt+半角/全角）の押しには数えない
        if self.ime.take(sc) {
            self.down.take(sc);
        }
        let repeat = self.down.has(sc) || self.synced.has(sc) || self.muted.has(sc);
        let (ctrl, alt, shift, win) = self.modifiers(raw);
        // Ctrl+Alt+Del は Windows が必ず取る: 先に相手の押したままを離す
        if (sc == 0xE053 || (sc == 0x53 && raw.vk == VK_DELETE)) && ctrl && alt {
            out.push(Ev::ReleaseAll);
            for sc in CTRL.iter().chain(&ALT).chain(&SHIFT) {
                if self.down.take(*sc) | self.synced.take(*sc) {
                    self.passed.set(*sc);
                }
            }
            self.down.take(sc);
            self.muted.take(sc);
            self.passed.set(sc);
            // Windows の画面へ行く: この後の離しは見えない事がある
            self.again = Bits([0; 9]);
            return false;
        }
        if opts.full && raw.vk == VK_RETURN && ctrl && alt {
            if !repeat {
                self.leave_full(out);
                self.muted.set(sc);
            }
            return true;
        }
        // Win+L は相手のサーバーが打たない: L は送らず、Win だけが残る形で Ctrl をはさむ（スタートが開かない）
        if opts.send_win && sc == SC_L && !repeat && (self.down.has(WIN[0]) || self.down.has(WIN[1])) {
            self.muted.set(sc);
            self.spoil = true;
            return true;
        }
        if raw.vk == VK_V && ctrl && shift && !alt && !win {
            if !repeat {
                self.mute_for_paste(out);
                self.muted.set(sc);
            }
            return true;
        }
        if opts.fallback && sc == F4 && alt && !ctrl && !self.down.has(sc) {
            out.push(Ev::AltF4);
            self.muted.set(sc);
            return true;
        }
        if !opts.send_win {
            if scan::is_win(sc) || self.passed.has(WIN[0]) || self.passed.has(WIN[1]) {
                self.to_local(sc, false, out);
                return false;
            }
            if scan::is_alt(sc) {
                // 手元の Windows も Alt を知らないと Alt+Tab ができない: 相手へも送り、手元へも通す
                if !repeat {
                    self.synced.set(sc);
                    out.push(Ev::Down(sc));
                } else if self.down.take(sc) {
                    // 呑んでいた Alt のくり返しが手元へ通る: 両方が知っている形にする
                    self.synced.set(sc);
                }
                return false;
            }
            if (sc == TAB || sc == ESC) && alt && !ctrl {
                for alt_sc in ALT {
                    if self.synced.take(alt_sc) {
                        self.passed.set(alt_sc);
                        self.push_forced_up(alt_sc, out);
                    }
                }
                self.to_local(sc, false, out);
                return false;
            }
        }
        if self.down.has(sc) {
            self.press_again(opts.still, out);
            out.push(Ev::Repeat(sc));
            return true;
        }
        if self.synced.has(sc) {
            return false;
        }
        if self.muted.has(sc) {
            return true;
        }
        self.press_muted_again(opts.still, out);
        self.down.set(sc);
        out.push(Ev::Down(sc));
        true
    }

    /// 相手へ「離す」を言う。Win を離す前に、相手のスタートが開かない細工が要るなら Ctrl を 1 回はさむ。
    fn push_up(&mut self, sc: u16, out: &mut Out) {
        if scan::is_win(sc) && std::mem::take(&mut self.spoil) && !CTRL.iter().any(|c| self.down.has(*c) || self.synced.has(*c)) {
            out.push(Ev::Down(LCTRL));
            out.push(Ev::Up(LCTRL));
        }
        out.push(Ev::Up(sc));
    }

    /// 手で離していないのに相手で離す: Alt だけ・Win だけの押し離し（相手のメニュー・スタートが開く）にしないよう、Ctrl を 1 回はさむ。
    fn push_forced_up(&mut self, sc: u16, out: &mut Out) {
        if scan::is_alt(sc) || scan::is_win(sc) {
            if !CTRL.iter().any(|c| self.down.has(*c) || self.synced.has(*c)) {
                out.push(Ev::Down(LCTRL));
                out.push(Ev::Up(LCTRL));
            }
            self.spoil = false;
            out.push(Ev::Up(sc));
        } else {
            self.push_up(sc, out);
        }
    }

    /// 呑んでいた覚えから外し、相手に押していれば離す。
    fn drop_remote(&mut self, sc: u16, out: &mut Out) {
        let tapped = self.ime.take(sc);
        let sent = (self.down.take(sc) && !tapped) | self.synced.take(sc);
        self.muted.take(sc);
        if sent {
            self.push_forced_up(sc, out);
        }
    }

    /// 押しを手元へ通す: 呑んでいた覚えから外し、相手に押していれば離し、手元の物にする（離しは手元へ通る）。
    fn to_local(&mut self, sc: u16, ime: bool, out: &mut Out) {
        // 呑んでいた Ctrl・Shift のくり返し＝手はまだ押している: 後で相手へ押し直す
        if (scan::is_ctrl(sc) || scan::is_shift(sc)) && (self.down.has(sc) || self.synced.has(sc) || self.muted.has(sc)) {
            self.again.set(sc);
        }
        self.drop_remote(sc, out);
        if ime {
            self.ime_local.set(sc);
        } else {
            self.passed.set(sc);
        }
    }

    /// `ime`＝IME のキー（`scan::is_ime_toggle`）の仮想キーの離し。番号が同じ半角/全角と Alt+半角/全角の覚えを混ぜない。
    fn release(&mut self, sc: u16, ime: bool, out: &mut Out) -> bool {
        self.again.take(sc);
        if sc == SC_HANKAKU {
            self.kanji = false;
        }
        // 最後の Alt を離した: Alt+半角/全角の押しの覚えは、離しを待たずにここで離す
        if self.kanji && scan::is_alt(sc) && ALT.iter().all(|a| *a == sc || !self.held(*a)) {
            self.release_kanji(out);
        }
        if ime {
            // IME のキー: 打ちの離し（配列の組の片方）は呑み、手元へ通した物と打っていない離しは手元へ
            let local = self.ime_local.take(sc);
            if self.ime.take(sc) {
                self.down.take(sc);
                return !local;
            }
            // 打ちの覚えが無く、同じ番号をふつうのキー（Alt+半角/全角）で押している: 離しの仮想キーが替わった物
            if self.down.has(sc) || self.passed.has(sc) {
                return self.release_plain(sc, out) && !local;
            }
            return false;
        }
        if self.ime.take(sc) {
            self.down.take(sc);
        }
        self.release_plain(sc, out)
    }

    /// Alt+半角/全角で押した覚えを離す（打ちの覚えはそのまま）。
    fn release_kanji(&mut self, out: &mut Out) {
        self.kanji = false;
        if !self.ime.has(SC_HANKAKU) && self.down.take(SC_HANKAKU) {
            self.push_up(SC_HANKAKU, out);
        }
        self.passed.take(SC_HANKAKU);
    }

    /// ふつうのキーの離し。
    fn release_plain(&mut self, sc: u16, out: &mut Out) -> bool {
        // 手元へ通した押しの離しは、何より先に手元へ通す
        if self.passed.take(sc) {
            self.drop_remote(sc, out);
            return false;
        }
        if self.muted.take(sc) {
            return true;
        }
        if self.synced.take(sc) {
            self.push_up(sc, out);
            return false;
        }
        if self.down.take(sc) {
            self.push_up(sc, out);
            return true;
        }
        false
    }

    /// AltGr を押したまま始めて合わせた左 Ctrl は、偽の左 Ctrl の離しで離れる。
    fn altgr_up(&mut self, raw: Raw, out: &mut Out) {
        if raw.scan == 0x21D && self.synced.take(LCTRL) {
            self.push_up(LCTRL, out);
        }
    }

    /// IME のキーの押し（離しとの前後は問わない）。前の押しから速すぎる物はくり返しとして打たない（待たせていた打ちも取り消す）。
    /// 長押しの最初のくり返しの時に当たる物は、次の速い押しを待ってから打つ。
    fn ime_key(&mut self, sc: u16, time: u32, opts: Opts, out: &mut Out) -> bool {
        let last = self.ime_last.filter(|l| l.sc == sc);
        let gap = last.map(|l| time.wrapping_sub(l.at));
        let (low, high) = ime_repeat_window(opts.repeat_every);
        let repeat = last.zip(gap).is_some_and(|(l, g)| g <= IME_HUMAN_MS || (l.run && (low..=high).contains(&g)));
        let first = !repeat && gap.is_some_and(|g| g.abs_diff(opts.repeat_ms.saturating_sub(100)) <= FIRST_SLACK);
        self.ime_last = Some(Ime { sc, at: time, run: repeat || first, pending: first, follow: high });
        if repeat {
            if last.is_some_and(|l| l.pending) {
                out.push(Ev::TapCancel);
            }
            return true;
        }
        // 同じ番号をふつうのキーとして押している（Alt+半角/全角の途中で替わった）: 先に離す
        if !self.ime.has(sc) && self.down.take(sc) {
            self.push_up(sc, out);
        }
        self.press_muted_again(opts.still, out);
        self.ime.set(sc);
        self.down.set(sc);
        out.push(if first { Ev::TapMaybe(sc) } else { Ev::Tap(sc) });
        true
    }

    /// 全画面を終了する前: 相手に押した修飾を全部離す（Alt・Win を Ctrl より先に）。手元で押したままの離しは黙って呑む。
    fn leave_full(&mut self, out: &mut Out) {
        for sc in ALT.iter().chain(&WIN).chain(&SHIFT).chain(&CTRL) {
            if self.down.take(*sc) {
                out.push(Ev::Up(*sc));
                self.muted.set(*sc);
            } else if self.synced.take(*sc) {
                out.push(Ev::Up(*sc));
                self.passed.set(*sc);
            }
        }
        self.spoil = false;
        out.push(Ev::LeaveFull);
    }

    /// 貼り付けの前: 相手の Ctrl・Shift を離す（手元の字がキーの組にならない）。
    fn mute_for_paste(&mut self, out: &mut Out) {
        for sc in CTRL.iter().chain(&SHIFT) {
            if self.down.take(*sc) {
                out.push(Ev::Up(*sc));
                self.muted.set(*sc);
            } else if self.synced.take(*sc) {
                out.push(Ev::Up(*sc));
                self.passed.set(*sc);
            }
        }
        out.push(Ev::Paste);
    }

    /// 貼り付けで離した修飾と、くり返しで手元へ移した修飾を、まだ押している間に別のキーを打ったら、押し直す。
    fn press_muted_again(&mut self, still: u8, out: &mut Out) {
        self.press_again(still, out);
        for sc in CTRL.iter().chain(&SHIFT) {
            if self.muted.take(*sc) {
                self.down.set(*sc);
                out.push(Ev::Down(*sc));
            }
        }
    }

    /// 素通しの間（画面のスレッド・送りのスレッドが固まった・手前のウィンドウでない・欄の外を押した）: 押しは手元へ。呑んで送っていた物は、手元へ通る時に
    /// 相手では離す（離しが来る前でも）。抜けるキーは、この間も効く（呑まずに印だけ出す）。
    pub fn passthrough(&mut self, raw: Raw) -> (bool, Out) {
        let mut out = Out::EMPTY;
        if self.exited {
            return (false, out);
        }
        // 字の仮のキーは番号が字そのもの: ほかのキーの覚えと混ぜない
        if raw.vk == VK_PACKET {
            return (false, out);
        }
        if raw.vk == 0xFF || scan::is_local_media(raw.vk) {
            return (false, out);
        }
        let Some(sc) = scan::normalize(raw.vk, raw.scan, raw.extended) else {
            if raw.up {
                self.altgr_up(raw, &mut out);
            }
            return (false, out);
        };
        self.seen(raw.vk, sc);
        if raw.up {
            self.release(sc, scan::is_ime_toggle(raw.vk), &mut out);
        } else if self.is_exit(raw) {
            self.exited = true;
            out.push(Ev::Exit);
        } else {
            let ime = scan::is_ime_toggle(raw.vk);
            // 待たせている打ちの次が速ければ、長押しのくり返し（素通しになっても取り消す）。手元へ通った物も、次の速い押しの見分けに使う
            let last = self.ime_last.filter(|l| l.sc == sc);
            if ime && last.is_some_and(|l| l.pending && raw.time.wrapping_sub(l.at) <= l.follow) {
                out.push(Ev::TapCancel);
            }
            let run = raw.vk == VK_KANJI || last.is_some_and(|l| l.run);
            self.ime_last = (ime || raw.vk == VK_KANJI).then_some(Ime { sc, at: raw.time, run, pending: false, follow: 0 });
            self.to_local(sc, ime, &mut out);
        }
        (false, out)
    }
}
