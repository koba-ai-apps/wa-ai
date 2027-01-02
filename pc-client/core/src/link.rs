//! サーバーへのつなぎ（画面の外のスレッドが1本・標準のスレッドだけ・tokio は使わない）。
//!
//! 流れ（スマホの Link と同じ取り決め）:
//!  1. つなぐ → TLS 1.3 の握手（3 秒・値の違いは `BadPin`）→ サーバーの合言葉の1行（`nonce <32字>`・3 秒）。
//!  2. 1行ごとに印を付けて送る。最初の1行は `ping`（監視専用の接続は `notify 1`）。通し番号はつなぐたびに 1 から。
//!  3. サーバーの返事の印を確かめ、**印の合った `ok` が来て初めて `Up`**（偽のサーバーは鍵を知らず印を作れない）。印の合わない行が来たら `BadKey` で切る。
//!  4. 何も送る物が無ければ 1.5 秒ごとに `ping`（サーバーは 5 秒何も来ないと全部離して切る）。こちらも 5 秒何も来なければ切れたと見る。
//!  5. 切れたら間隔を広げてつなぎ直す（1・2・4…30 秒・鍵／時刻／値の違いは 3 秒から）。長く続いた接続が切れた時の1回目は寝ずにつなぎ直す。
//!  6. つながっていない間の命令は捨てる（つなぎ直した時に古い命令を打たない）。
//!  7. Tailscale の住所でつながっていて、サーバーが網内の住所（`addrs wifi=…`）を知らせたら、呼ぶ側が「暇」と言っている間
//!     （`Link::allow_move`・映していない・答え待ちも送りもターミナルも無い）に裏のスレッドでそこへつなげるか試し、合言葉まで届いて
//!     まだ暇なら乗り換える（登録の網内の住所が古い時の追いつき・証明書と鍵の確かめは同じ）。状態は Up のまま（切れたと出さない）で
//!     `Event::Moved` を出す（呼ぶ側はつなぎ直しの言い直しをする）。試すのは 30 秒に 1 回・失敗が続けば 5 分まで間を広げる。
//!     サーバーが開けていない網・届かない住所は Tailscale のまま。乗り換えた道がすぐ駄目になった住所は、この起動では試さない。
//!     鍵の確かめまで通った網内の住所は `Link::proven_lan` で分かる（呼ぶ側が覚え、次は `LinkConfig::prefer` で先に試す）。
//!
//! 待ち: socket は待たない形にし（読みも書きも止まらない）、する事が無い時は「サーバーから届く・命令が積まれる（起こす口）・
//! 書き残しがあれば書ける・`poll` が過ぎる」まで寝る（`wait`）。書き切れなかった分は TLS に残し、残る間は次の命令を取り出さずに読みを続ける
//! （サーバーは読みと送りが同じスレッド＝こちらが書きで止まって読まないと互いに待つ）。詰まりは持ち時間で切る（`STUCK_RECEIVING`）。
//!
//! 画面へは `Event` を `mpsc` で渡す（`wake` があれば毎回呼ぶ＝画面を描き直させる）。受けた行の型は `proto`。
//! つなぎ直した時は新しい接続なので、`Msg::Caps` を受けたら（その接続の最初の知らせ）`sessions N`・`watch <lid>` を言い直す事（呼ぶ側の仕事）。

use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::frames::FrameSlot;
use crate::i18n::tf;
use crate::proto::{self, Chan, CursorShape, Inbound, Key, Msg, PORT, VideoFrame, VideoHead};
use sha2::{Digest, Sha256};
use crate::tls::{self, ConnectError, Pin, Stream};
use crate::wait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// つながっていない（つなぎ直しの途中も）。
    Down,
    /// サーバーの印の合った `ok` を受けた。
    Up,
    /// 鍵が違う（サーバーが `ng key`・または印の合わない行が来た）。
    BadKey,
    /// 時計が ±30 秒より外（サーバーが `ng time`）。
    BadTime,
    /// 証明書の値が違う（登録のやり直し）。
    BadPin,
}

impl State {
    fn code(self) -> u8 {
        self as u8
    }

    fn from_code(c: u8) -> State {
        match c {
            1 => State::Up,
            2 => State::BadKey,
            3 => State::BadTime,
            4 => State::BadPin,
            _ => State::Down,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    State(State),
    /// 印を確かめた後のサーバーの行（`Ok` は状態に使うだけで渡さない）。
    Msg(Msg),
    /// サーバーが断った（`ng <訳>`）。訳は `key`・`time`・`seq`・`form`・`addr`・`watch`・`notify`・`used` など。
    Ng(String),
    /// 同じサーバーの網内の道へ乗り換えた（状態は Up のまま）。新しい接続＝`Caps` から言い直す。
    Moved,
}

/// 壁の時計（ms・サーバーの時計と ±30 秒に収める）。
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

fn wall_clock() -> Clock {
    Arc::new(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0))
}

/// 持ち時間・間隔（既定は取り決めの値）。
#[derive(Debug, Clone)]
pub struct Timing {
    pub connect: Duration,
    pub handshake: Duration,
    /// 握手の後、合言葉の行が来るまで。
    pub first_line: Duration,
    /// 何も来ないままこれだけ経ったら切れたと見る。
    pub idle: Duration,
    pub ping: Duration,
    pub retry_min: Duration,
    pub retry_max: Duration,
    /// 鍵・時刻・値の違いの後の最短の間。
    pub bad_min: Duration,
    /// 読みの待ちの上限（停止・ping・`idle` の見回りの粒度・起こす口が無い時は命令もこの間隔で拾う）。
    pub poll: Duration,
    /// 網内の道を試した後、次に試すまでの始めの間（試すたびに 2 倍・`PROBE_MAX` まで）。
    pub move_retry: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            connect: tls::CONNECT_TIMEOUT,
            handshake: tls::TIMEOUT,
            first_line: tls::TIMEOUT,
            idle: Duration::from_secs(5),
            ping: Duration::from_millis(1500),
            retry_min: Duration::from_secs(1),
            retry_max: Duration::from_secs(30),
            bad_min: Duration::from_secs(3),
            poll: Duration::from_millis(50),
            move_retry: Duration::from_secs(30),
        }
    }
}

#[derive(Clone)]
pub struct LinkConfig {
    /// keys.json の端末の名前。
    pub dev: String,
    pub key: Key,
    /// サーバーの証明書の値。
    pub pin: Pin,
    /// 試す住所（`<網A>.25`・`<網A>.25:18777`・名前）。順に試す。サーバーが知らせた住所（`addrs`）は後ろに足す。
    pub addrs: Vec<String>,
    /// 監視専用の接続（最初の行が `notify 1`・`ping`/`notify` 以外は送れない・通知の行が来る）。
    pub notify: bool,
    pub clock: Clock,
    pub timing: Timing,
    /// イベントを渡すたびに呼ぶ（画面を描き直させる）。
    pub wake: Option<Arc<dyn Fn() + Send + Sync>>,
    /// 相手の矢印（`cur`）の行だけ、`wake` の代わりに矢印の形（出ていなければ None）を添えて呼ぶ
    /// （毎秒何十回も来る＝呼ぶ側でまとめる）。None なら `wake`。
    pub cursor_wake: Option<Arc<dyn Fn(Option<CursorShape>) + Send + Sync>>,
    /// 画面の画像（`frame`）の置き場。`Event` の列には積まず、ここの「一番新しい 1 枚」へ移す。None なら捨てる。
    pub frames: Option<Arc<FrameSlot>>,
    /// 試験: つなぎの輪が回った数（空回りの確かめ）。
    #[cfg(test)]
    turns: Arc<AtomicUsize>,
    /// 試験: 起こす口を作らない。
    #[cfg(test)]
    no_bell: bool,
    /// 前に鍵の確かめまで通った網内の住所（`Link::proven_lan`）。`addrs` より先に試す（`addrs` は消さない）。
    pub prefer: Option<String>,
    /// 試験: この住所以外を Tailscale とみなし、乗り換え先をここにする。
    #[doc(hidden)]
    pub relan: Option<String>,
}

impl LinkConfig {
    pub fn new(dev: &str, key: Key, pin: Pin, addrs: Vec<String>) -> LinkConfig {
        LinkConfig {
            dev: dev.to_string(),
            key,
            pin,
            addrs,
            notify: false,
            clock: wall_clock(),
            timing: Timing::default(),
            wake: None,
            cursor_wake: None,
            frames: None,
            #[cfg(test)]
            turns: Arc::default(),
            #[cfg(test)]
            no_bell: false,
            prefer: None,
            relan: None,
        }
    }
}

pub struct Link {
    sender: LineSender,
    stop: Arc<AtomicBool>,
    th: Option<JoinHandle<()>>,
    /// 今の道が Tailscale の住所（100.64.0.0/10）。
    far: Arc<AtomicBool>,
    /// 乗り換えてよい（呼ぶ側が暇と言っている）。
    may_move: Arc<AtomicBool>,
    /// 鍵の確かめまで通った網内の住所。
    proven: Arc<Mutex<Option<String>>>,
    /// 今すぐ網内の道を試してほしい（`move_now`・試し終わるか乗り換えるまで真）。
    hurry: Arc<AtomicBool>,
}

/// 命令の行を積む口（画面のスレッドの外からも積める・`Link::sender`）。積んだ順のまま、つなぎのスレッドが送る。
#[derive(Clone)]
pub struct LineSender {
    tx: Sender<String>,
    state: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
    /// スレッドへ渡して、まだスレッドが取り出していない命令の数（`send` で増え、スレッドが取り出す・捨てるたびに減る）。
    queued: Arc<AtomicUsize>,
    /// 送ったのに、まだ `ok` が返っていない行の数（今の接続の通し番号の差）。
    unacked: Arc<AtomicUsize>,
    /// 命令を積んだらスレッドを起こす口（作れなければ None＝スレッドは `poll` ごとに拾う）。
    ringer: Option<Arc<wait::Ringer>>,
}

impl LineSender {
    /// 命令を送る（`Up` でない時は捨てて false）。印・通し番号・時刻はスレッドが付ける。
    pub fn send(&self, cmd: &str) -> bool {
        // 改行だけでなく \r・制御の字も断る・サーバーの行の上限（8192）を超える行は送らない（サーバーは形の違う行で接続ごと切る）
        if !self.is_up() || cmd.is_empty() || cmd.len() > MAX_CMD || cmd.chars().any(char::is_control) {
            return false;
        }
        self.queued.fetch_add(1, Ordering::AcqRel); // 先に数える（スレッドが先に取り出して引き算が先になるのを避ける）
        let ok = self.tx.send(cmd.to_string()).is_ok();
        if !ok {
            self.queued.fetch_sub(1, Ordering::AcqRel);
        } else if let Some(r) = &self.ringer {
            r.ring(); // 積んでから起こす
        }
        ok
    }

    /// つながっていて、止めていない。
    pub fn is_up(&self) -> bool {
        State::from_code(self.state.load(Ordering::Acquire)) == State::Up && !self.stop.load(Ordering::Acquire)
    }

    /// 溜まりの目安: まだスレッドが取り出していない行と、送ったのに `ok` が来ていない行の数。詰まっている時に、くり返しの行を捨てるのに使う。
    pub fn pending(&self) -> usize {
        self.queued.load(Ordering::Acquire) + self.unacked.load(Ordering::Acquire)
    }
}

impl Link {
    /// つなぎのスレッドを起こす。`ev` の受け手が無くなったらスレッドは止まる。
    pub fn start(cfg: LinkConfig, ev: Sender<Event>) -> Link {
        let (tx, rx) = channel();
        let state = Arc::new(AtomicU8::new(State::Down.code()));
        let stop = Arc::new(AtomicBool::new(false));
        let queued = Arc::new(AtomicUsize::new(0));
        let unacked = Arc::new(AtomicUsize::new(0));
        let pair = wait::bell().ok();
        #[cfg(test)]
        let pair = pair.filter(|_| !cfg.no_bell);
        let (ringer, bell) = pair.unzip();
        let ringer = ringer.map(Arc::new);
        let far = Arc::new(AtomicBool::new(false));
        let may_move = Arc::new(AtomicBool::new(false));
        let proven = Arc::new(Mutex::new(cfg.prefer.clone()));
        let hurry = Arc::new(AtomicBool::new(false));
        // 覚えた網内の住所は先に試す（登録の住所はそのまま残す）
        let mut addrs = cfg.addrs.clone();
        if let Some(p) = cfg.prefer.as_ref().filter(|p| !addrs.contains(p)) {
            addrs.insert(0, p.clone());
        }
        let mut w = Worker {
            tls: tls::client_config(cfg.pin),
            addrs,
            next: 0,
            cfg,
            rx,
            ev,
            state: state.clone(),
            stop: stop.clone(),
            queued: queued.clone(),
            unacked: unacked.clone(),
            bell,
            near: Nearby { far: far.clone(), may: may_move.clone(), proven: proven.clone(), hurry: hurry.clone(), ..Nearby::default() },
        };
        let th = std::thread::Builder::new()
            .name("remote-link".into())
            .spawn(move || {
                // スレッドが panic で死んだら Up のまま残さず Down にする（外枠で拾う）
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.run())).is_err() {
                    w.died();
                }
            })
            .expect("糸を起こせない");
        let sender = LineSender { tx, state, stop: stop.clone(), queued, unacked, ringer };
        Link { sender, stop, th: Some(th), far, may_move, proven, hurry }
    }

    /// 今の道が Tailscale の住所（つながっていない時は前の道の値）。
    pub fn tailscale(&self) -> bool {
        self.far.load(Ordering::Acquire)
    }

    /// 今、網内の道へ乗り換えてよい（映していない・答え待ちも送りも無い等。呼ぶ側が見回りのたびに言う）。
    pub fn allow_move(&self, on: bool) {
        self.may_move.store(on, Ordering::Release);
    }

    /// 網内の道を、次に試す時を待たずに今すぐ試す（映し始める前）。乗り換えるのは `allow_move(true)` の間だけ。
    pub fn move_now(&self) {
        self.hurry.store(true, Ordering::Release);
    }

    /// `move_now` の試しがまだ終わっていない。試す住所が無い・届かない・乗り換えた、で偽になる。
    pub fn hurrying(&self) -> bool {
        self.hurry.load(Ordering::Acquire)
    }

    /// 鍵の確かめまで通った、登録に無い網内の住所（無ければ None）。
    pub fn proven_lan(&self) -> Option<String> {
        self.proven.lock().ok().and_then(|p| p.clone())
    }

    pub fn state(&self) -> State {
        State::from_code(self.sender.state.load(Ordering::Acquire))
    }

    /// 画面のスレッドを待たずに行を積む口。
    pub fn sender(&self) -> LineSender {
        self.sender.clone()
    }

    /// 命令を送る（`Up` でない時は捨てて false）。印・通し番号・時刻はスレッドが付ける。
    pub fn send(&self, cmd: &str) -> bool {
        self.sender.send(cmd)
    }

    /// 渡したのにまだスレッドが取り出していない命令の数。大きな物（ファイルの `fdat`）を小分けで送る側が、これが小さい間だけ次を渡して
    /// スレッドが読みの手を止めない（サーバーの返事・`ping` を受け損ねて切れない）ようにするための目安（取り出した行は書いている最中かもしれない）。
    pub fn backlog(&self) -> usize {
        self.sender.queued.load(Ordering::Acquire)
    }

    /// サーバーが言った能力（`caps`）に合う命令だけ送る。能力の無い命令（古いサーバーが知らない命令）は送らず false
    /// （サーバーは知らない命令を `ng form` で断って接続ごと切る）。`caps` は接続ごとの最初の `Msg::Caps`。
    pub fn send_gated(&self, caps: &proto::Caps, cmd: &str) -> bool {
        caps.allows(cmd) && self.send(cmd)
    }

    /// 止めてスレッドの終わりを待つ（長くて持ち時間の 2〜3 秒）。
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.th.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Link {
    /// 待たずに止める（スレッドは 0.1 秒ほどで抜ける）。
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

// ---------------------------------------------------------------- スレッドの中

struct Worker {
    cfg: LinkConfig,
    tls: Arc<rustls::ClientConfig>,
    addrs: Vec<String>,
    next: usize,
    rx: Receiver<String>,
    ev: Sender<Event>,
    state: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
    /// `Link::queued` と同じ物（取り出す・捨てるたびに引く）。
    queued: Arc<AtomicUsize>,
    /// `LineSender::unacked` と同じ物。
    unacked: Arc<AtomicUsize>,
    /// 起こす口の待つ側（壊れたら `wait` が空にする）。
    bell: Option<wait::Bell>,
    near: Nearby,
}

/// Tailscale の道から網内の道への乗り換えの控え。
#[derive(Default)]
struct Nearby {
    /// 今の道が Tailscale（`Link::tailscale` と同じ物）。
    far: Arc<AtomicBool>,
    /// 呼ぶ側が暇と言っている・鍵の確かめまで通った網内の住所（`Link` と同じ物）。
    may: Arc<AtomicBool>,
    proven: Arc<Mutex<Option<String>>>,
    /// サーバーが最後に知らせた網内の住所（接続をまたいで覚える）。
    told: Vec<String>,
    /// `Link::move_now` の頼み（`Link` と同じ物）。
    hurry: Arc<AtomicBool>,
    /// 覚えた住所につながらなかった（次に別の住所で通れば覚えを消す）。
    memo_failed: bool,
    /// 合言葉まで届いた網内の道（次の回でそのまま使う）。
    ready: Option<Box<Ready>>,
    /// 乗り換えて使っている住所と、駄目だった住所。
    on: Option<String>,
    bad: Vec<String>,
    /// 次に試してよい時と、その後の間（試すたびに 2 倍・`PROBE_MAX` まで・乗り換えたら戻す）。
    next_probe: Option<Instant>,
    wait: Option<Duration>,
}

impl Nearby {
    /// サーバーが知らせた網内の住所。前に無かった住所があれば（起きた直後に住所が替わった等）、試す間を始めに戻し（暇ならすぐ試す）、
    /// その住所の駄目の印を外す。同じ知らせ（つなぎ直しのたび）では何も変えない＝すぐ切れる住所を繰り返し試さない。
    fn announced(&mut self, lan: Vec<String>) {
        if lan.iter().any(|s| !self.told.contains(s)) {
            (self.next_probe, self.wait) = (None, None);
            self.bad.retain(|b| !lan.contains(b) || self.told.contains(b));
        }
        self.told = lan;
    }
}

/// 裏のスレッドが合言葉まで届いた道。
struct Ready {
    spec: String,
    addr: SocketAddr,
    stream: Stream,
    rd: LineReader,
    nonce: String,
    at: Instant,
}

/// 届いた道を使える間（サーバーは合言葉の後 3 秒で最初の行を待つのをやめる）。
const READY_FOR: Duration = Duration::from_secs(2);
/// 網内の道を試す間（`Timing::move_retry` から 2 倍ずつ）の上限（続けて試し過ぎない）。
const PROBE_MAX: Duration = Duration::from_secs(300);
/// 乗り換えた道がこれより早く切れたら、その住所は試さない（行ったり来たりしない）。
const LAN_KEEP: Duration = Duration::from_secs(10);

/// 1回のつなぎの結末。
struct Outcome {
    /// 合言葉まで届いた。
    reached: bool,
    /// 印の合った ok を受けた（Up になった）。
    up: bool,
    /// 網内の道へ乗り換える（すぐ次の回へ）。
    switch: bool,
    /// サーバーが `ng` で断って切れた（網の切れ・追い出しとは分ける＝つなぎ直しの間隔を広げる）。
    refused: bool,
}

const MAX_ADDRS: usize = 8;
const MAX_LINE: usize = 1 << 20;
/// 画面の画像の行（`frame …`）だけの上限。PC 版が頼むのは長い辺 2560・質 80 まで＝約 6 MiB。ほかの行は `MAX_LINE` のまま。
const MAX_FRAME_LINE: usize = 8 << 20;
/// 読みの溜まりがこれより大きくなっていて、映していなければ、`SHRUNK_BUF` まで縮める（大きい画像の行の後に残る分）。
const BIG_BUF: usize = 2 << 20;
const SHRUNK_BUF: usize = 64 << 10;

/// 行の頭（届いている分）から、その行の長さの上限。
fn line_limit(head: &[u8]) -> usize {
    if head.starts_with(b"frame ") { MAX_FRAME_LINE } else { MAX_LINE }
}
/// 送る命令の長さの上限（バイト・サーバーの 1 行の上限）。
const MAX_CMD: usize = 8192;
const NEXT_ADDR_NAP: Duration = Duration::from_millis(50);
/// 1回の見回りで書く命令の数の上限（大きな物を小分けで送る間も、サーバーの返事を読み・ping を出す手を止めない）。
const MAX_WRITES_PER_TURN: usize = 64;
/// 1 回の見回りで続けて読む回数の上限（続けて届く間も、行を渡して書きに戻る）。
const MAX_DRAIN_READS: usize = 512;
/// 詰まりの数え方: 書き残しがあって 1 バイトも進まない時間を数える。サーバーは大きい流れを送っている間は読まないのが普通なので、
/// こちらに届き続けている間は詰まりと見ない。読みも書きも持ち時間（握手と同じ長さ＝3 秒）止まれば、相手は読まないと見て切る。
/// 届くだけで書きがずっと進まない相手は、持ち時間のこの倍数（30 秒・添付の「進まない」と同じ長さ）で切る。
const STUCK_RECEIVING: u32 = 10;

impl Worker {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn state(&self) -> State {
        State::from_code(self.state.load(Ordering::Acquire))
    }

    fn emit(&self, e: Event) -> bool {
        let arrow = match (&e, &self.cfg.cursor_wake) {
            (Event::Msg(Msg::Cursor(at)), Some(own)) => Some((own, at.map(|c| c.shape))),
            _ => None,
        };
        let ok = self.ev.send(e).is_ok();
        match arrow {
            Some((own, shape)) => own(shape),
            None => {
                if let Some(w) = &self.cfg.wake {
                    w();
                }
            }
        }
        if !ok {
            self.stop.store(true, Ordering::Release);
        }
        ok
    }

    /// スレッドが panic で死んだ後始末: 状態を Down にして知らせる（画面を起こす物が panic の元でも外へ出さない）。
    fn died(&self) {
        if self.state.swap(State::Down.code(), Ordering::AcqRel) != State::Down.code() {
            let _ = self.ev.send(Event::State(State::Down));
        }
        if let Some(w) = &self.cfg.wake {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w()));
        }
    }

    /// 命令を1つ取り出した・捨てた（`Link::backlog` から引く）。
    fn took(&self) {
        let _ = self.queued.try_update(Ordering::AcqRel, Ordering::Acquire, |n| Some(n.saturating_sub(1)));
    }

    fn set(&self, s: State) {
        if self.state.swap(s.code(), Ordering::AcqRel) != s.code() {
            self.emit(Event::State(s));
        }
    }

    /// 寝る（寝ている間に来た命令は捨てる）。止める時は false。
    fn nap(&self, d: Duration) -> bool {
        let end = Instant::now() + d;
        loop {
            if self.stopped() {
                return false;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            match self.rx.recv_timeout(left.min(Duration::from_millis(100))) {
                Ok(_) => self.took(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
    }

    fn backoff(&self, streak: u32) -> Duration {
        let t = &self.cfg.timing;
        let mul = 1u32 << streak.saturating_sub(1).min(8);
        (t.retry_min * mul).min(t.retry_max)
    }

    fn run(&mut self) {
        if self.addrs.is_empty() {
            return;
        }
        let mut streak = 0u32; // 続けて Up にならなかった数（間隔を広げる元）
        let mut tried = 0usize; // この一巡で試した住所の数（一巡するまでは寝ずに次の住所へ）
        let mut pin_bads = 0usize; // この一巡で値の違い（BadPin）だった住所の数
        while !self.stopped() {
            let began = Instant::now();
            let memo = self.near.proven.lock().ok().and_then(|p| p.clone());
            let on_memo = self.near.ready.is_none() && memo.as_ref() == Some(&self.addrs[self.next % self.addrs.len()]);
            let (out, bad) = self.session();
            if self.stopped() {
                break;
            }
            if on_memo && !out.up {
                self.near.memo_failed = true;
            }
            if let Some(spec) = self.near.on.take().filter(|_| !out.up || began.elapsed() < LAN_KEEP) {
                self.near.bad.push(spec);
            }
            if out.switch {
                if let Some(spec) = self.near.ready.as_ref().map(|r| r.spec.clone()) {
                    self.next = self.addrs.iter().position(|a| *a == spec).unwrap_or_else(|| {
                        self.addrs.push(spec);
                        self.addrs.len() - 1
                    });
                    (streak, tried, pin_bads) = (0, 0, 0);
                    self.near.wait = None;
                    self.emit(Event::Moved);
                    continue;
                }
            }
            // 値の違いは住所ごとの失敗（別の口・別の PC の可能性）＝一巡して全部がそうだった時だけ BadPin（下）。
            // 合言葉まで届かなかった・Up のまま切れた＝Down（前の BadKey 等を残さない）
            let pin_bad = bad == Some(State::BadPin);
            let now = self.state();
            if !pin_bad && (!out.reached || now == State::Up) {
                self.set(State::Down);
            }
            if out.reached {
                tried = 0;
                pin_bads = 0;
            }
            let bad_now = matches!(self.state(), State::BadKey | State::BadTime | State::BadPin);
            if !bad_now && out.up && !out.refused && began.elapsed() >= self.cfg.timing.retry_min {
                streak = 0; // 長く続いた接続が切れた（網が替わった・サーバーが起こし直した）＝1回目は寝ずに。サーバーに断られた時は広げる
                continue;
            }
            if !out.reached {
                tried += 1;
                if pin_bad {
                    pin_bads += 1;
                }
                self.next = (self.next + 1) % self.addrs.len();
                if tried < self.addrs.len() {
                    if !self.nap(NEXT_ADDR_NAP) {
                        break;
                    }
                    continue;
                }
                // 一巡した: 全部が値の違いなら BadPin（登録のやり直し）・一部なら Down
                if pin_bad {
                    self.set(if pin_bads >= self.addrs.len() { State::BadPin } else { State::Down });
                }
                tried = 0;
                pin_bads = 0;
            }
            let bad_now = matches!(self.state(), State::BadKey | State::BadTime | State::BadPin);
            streak += 1;
            let mut d = self.backoff(streak);
            if bad_now {
                d = d.max(self.cfg.timing.bad_min);
            }
            if !self.nap(d) {
                break;
            }
        }
    }

    fn resolve(&self, spec: &str) -> Result<SocketAddr, String> {
        if let Ok(a) = spec.parse::<SocketAddr>() {
            return Ok(a);
        }
        let mut it = if spec.contains(':') && !spec.starts_with('[') { spec.to_socket_addrs() } else { (spec, PORT).to_socket_addrs() }
            .map_err(|e| tf("link.resolve_err", &[("spec", spec), ("e", &e.to_string())]))?;
        it.next().ok_or_else(|| tf("link.resolve", &[("spec", spec)]))
    }

    /// 1回のつなぎ。戻りの Option は値の違い（BadPin）。
    fn session(&mut self) -> (Outcome, Option<State>) {
        let mut out = Outcome { reached: false, up: false, refused: false, switch: false };
        let t = self.cfg.timing.clone();
        let ready = self.near.ready.take().filter(|r| r.at.elapsed() < READY_FOR);
        let moved = ready.is_some();
        let (mut s, mut rd, nonce, addr) = match ready {
            // 裏で合言葉まで届いた網内の道
            Some(r) => {
                let r = *r;
                self.near.on = Some(r.spec);
                (r.stream, r.rd, r.nonce, r.addr)
            }
            None => {
                let spec = self.addrs[self.next % self.addrs.len()].clone();
                let Ok(addr) = self.resolve(&spec) else { return (out, None) };
                let mut s = match tls::connect(addr, &self.tls, t.connect, t.handshake) {
                    Ok(s) => s,
                    Err(ConnectError::BadPin) => return (out, Some(State::BadPin)),
                    Err(_) => return (out, None),
                };
                let mut rd = LineReader::default();
                // 合言葉の1行
                let nonce = match first_line(&mut s, &mut rd, &t, &self.stop) {
                    Some(n) => n,
                    None => return (out, None),
                };
                (s, rd, nonce, addr)
            }
        };
        out.reached = true;
        if moved {
            self.near.hurry.store(false, Ordering::Release); // 乗り換えた（呼ぶ側へは先に `Moved` を出してある）
        }
        self.near.far.store(self.is_far(addr), Ordering::Release);
        let mut told: Vec<proto::Cand> = Vec::new(); // この接続でサーバーが知らせた住所
        let mut probe: Option<Receiver<Box<Ready>>> = None; // 網内の道を試しているスレッドの返り
        let mut found: Option<Box<Ready>> = None;
        // 前の接続の分の命令は捨てる（乗り換えは切れていない＝その間に積んだ命令は新しい道で送る）
        while !moved && self.rx.try_recv().is_ok() {
            self.took();
        }
        let mut chan = Chan::new(&self.cfg.dev, self.cfg.key, &nonce);
        let mut last_ok = 0u64; // 受けた一番新しい `ok` の通し番号
        self.unacked.store(0, Ordering::Release);
        let first = if self.cfg.notify { proto::CMD_NOTIFY } else { proto::CMD_PING };
        if send_line(&mut s, &chan.line(first, (self.cfg.clock)())).is_err() {
            return (out, None);
        }
        let mut last_tx = Instant::now();
        let mut last_rx = Instant::now();
        let mut stuck: Option<Instant> = None; // 書き残しが進まなくなった時
        let mut area: Option<proto::Area> = None; // 次の画像の範囲（`parea`・この接続の中だけ）
        let mut age: Option<(u64, u32)> = None; // 次の画像の経った時間（`vage`）
        let mut video: Option<PendingVideo> = None; // 頭の行を読んで、中身を待っている動画の 1 枚
        loop {
            if self.stopped() {
                return (out, None);
            }
            #[cfg(test)]
            self.cfg.turns.fetch_add(1, Ordering::Relaxed);
            // 読む
            let mut more = false; // まだ読み残しがあるかもしれない＝待たずに次の回へ
            let mut closed_after = false; // 続けて読んだ先で閉じられていた（溜まった行を先に読んでから終える）
            match rd.fill(&mut s) {
                Fill::Data => {
                    last_rx = Instant::now();
                    // 来ている分は読み切る。サーバーは命令 1 行ごとに `ok` を返す＝ファイルの `fdat` を次々に送る間、読みが追いつかないと
                    // サーバーの送りが詰まってサーバーが読まなくなり、こちらの書きも止まる（20 MB 近くで実際に詰まった）。
                    more = true;
                    for _ in 0..MAX_DRAIN_READS {
                        match rd.fill(&mut s) {
                            Fill::Data => {}
                            Fill::Idle => {
                                more = false;
                                break;
                            }
                            Fill::Closed => {
                                closed_after = true;
                                break;
                            }
                        }
                    }
                }
                Fill::Idle => {}
                Fill::Closed => return (out, None),
            }
            loop {
                // 動画の頭の行の後は、行でなく二進の中身
                if let Some(p) = video.take() {
                    let Some(data) = rd.take(p.head.len) else {
                        video = Some(p);
                        break;
                    };
                    if <[u8; 32]>::from(Sha256::digest(&data)) != p.head.sha {
                        // 中身が頭の印と合わない＝差し替えか壊れた流れ
                        self.set(State::BadKey);
                        return (out, None);
                    }
                    if let Some(slot) = &self.cfg.frames {
                        let h = p.head;
                        slot.put_video(VideoFrame { id: h.id, w: h.w, h: h.h, key: h.key, data, area: p.area, age_ms: p.age_ms, since: p.since });
                    }
                    continue;
                }
                let line = match rd.pop() {
                    Ok(Some(l)) => l,
                    Ok(None) => break,
                    Err(()) => return (out, None), // 長すぎる行（壊れた流れ）
                };
                match chan.open(&line) {
                    Inbound::Forged => {
                        // 偽のサーバーか壊れた流れ＝つながったと出さずに切る
                        self.set(State::BadKey);
                        return (out, None);
                    }
                    Inbound::Ng(why) => {
                        match why.as_str() {
                            "key" => self.set(State::BadKey),
                            "time" => self.set(State::BadTime),
                            _ => {}
                        }
                        self.emit(Event::Ng(why));
                        out.refused = true;
                        return (out, None); // サーバーは断ったら切る
                    }
                    // 形の違う動画の頭: 後ろの二進の長さが分からない＝読み続けられない
                    Inbound::Skip if line.starts_with("vframe ") => return (out, None),
                    Inbound::Skip => {}
                    Inbound::Msg(Msg::Ok(n)) => {
                        last_ok = last_ok.max(n);
                        self.unacked.store(chan.seq().saturating_sub(last_ok) as usize, Ordering::Release);
                        if !out.up {
                            self.prove(addr);
                        }
                        out.up = true;
                        self.set(State::Up);
                    }
                    // 画面の画像は印を確かめた後、置き場の「一番新しい 1 枚」へ（`Event` の列は上限が無く、行ごとに描き直しが起きる）
                    Inbound::Msg(Msg::Area(a)) => area = Some(a),
                    Inbound::Msg(Msg::Age { id, ms }) => age = Some((id, ms)),
                    Inbound::Msg(Msg::VideoHead(head)) => {
                        let (area, age_ms) = (area.take().filter(|a| a.id == head.id), age.take().filter(|a| a.0 == head.id).map(|a| a.1));
                        video = Some(PendingVideo { head, area, age_ms, since: Instant::now() });
                    }
                    Inbound::Msg(Msg::Frame(mut f)) => {
                        f.area = area.take().filter(|a| a.id == f.id);
                        f.age_ms = age.take().filter(|a| a.0 == f.id).map(|a| a.1);
                        if let Some(slot) = &self.cfg.frames {
                            slot.put(f);
                        }
                    }
                    Inbound::Msg(m) => {
                        if let Msg::Addrs(c) = &m {
                            self.learn(c, addr.port());
                            told = c.clone();
                            self.near.announced(c.iter().filter(|c| c.kind == proto::CandKind::Lan).map(|c| format!("{}:{}", c.ip, addr.port())).collect());
                        }
                        self.emit(Event::Msg(m));
                    }
                }
                if self.stopped() {
                    return (out, None);
                }
            }
            if !self.cfg.frames.as_ref().is_some_and(|s| s.is_on()) {
                rd.shrink(); // 映すのをやめた後に、大きい画像の行の分の溜まりを返す
            }
            if closed_after {
                return (out, None);
            }
            if last_rx.elapsed() >= t.idle {
                return (out, None); // 何も来ない＝切れた
            }
            // 網内の道: 呼ぶ側が暇な時に試し、開けていてまだ暇なら乗り換える
            let may = self.near.may.load(Ordering::Acquire) && self.state() == State::Up;
            let hurry = self.near.hurry.load(Ordering::Acquire);
            if may && probe.is_none() && found.is_none() && (hurry || self.near.next_probe.is_none_or(|t| Instant::now() >= t)) {
                probe = self.probe_lan(&told, addr);
                if probe.is_some() {
                    let wait = self.near.wait.unwrap_or(t.move_retry);
                    self.near.next_probe = Some(Instant::now() + wait);
                    self.near.wait = Some((wait * 2).min(PROBE_MAX));
                } else if hurry {
                    self.near.hurry.store(false, Ordering::Release); // 試す住所が無い
                }
            }
            match probe.as_ref().map(Receiver::try_recv) {
                Some(Ok(r)) => (found, probe) = (Some(r), None),
                Some(Err(TryRecvError::Disconnected)) => {
                    probe = None;
                    self.near.hurry.store(false, Ordering::Release); // 届かなかった
                }
                _ => {}
            }
            found = found.filter(|f| f.at.elapsed() < READY_FOR);
            if found.is_some() && may && self.queued.load(Ordering::Acquire) == 0 && chan.seq() <= last_ok {
                self.near.ready = found.take();
                out.switch = true;
                return (out, None);
            }
            // 書く（命令・ping）。1回に書くのは `MAX_WRITES_PER_TURN` 行まで（ファイルの `fdat` を次々に渡されても、読みと ping に戻る）。
            // 前の書き残しを先に流し、残る間は次の命令を取り出さない（順番のまま channel に残る）
            let Ok(mut moved) = flush_some(&mut s) else { return (out, None) };
            let mut wrote = 0usize;
            loop {
                if wrote >= MAX_WRITES_PER_TURN || s.conn.wants_write() {
                    break;
                }
                match self.rx.try_recv() {
                    Ok(cmd) => {
                        self.took();
                        if self.state() != State::Up {
                            continue; // Up の前の命令は捨てる
                        }
                        let Ok(m) = send_line(&mut s, &chan.line(&cmd, (self.cfg.clock)())) else { return (out, None) };
                        self.unacked.store(chan.seq().saturating_sub(last_ok) as usize, Ordering::Release);
                        moved |= m;
                        last_tx = Instant::now();
                        wrote += 1;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.stop.store(true, Ordering::Release);
                        return (out, None);
                    }
                }
            }
            if last_tx.elapsed() >= t.ping && !s.conn.wants_write() {
                let Ok(m) = send_line(&mut s, &chan.line(proto::CMD_PING, (self.cfg.clock)())) else { return (out, None) };
                moved |= m;
                last_tx = Instant::now();
            }
            // 詰まりの監視
            let blocked = s.conn.wants_write();
            if !blocked {
                stuck = None;
            } else {
                if moved {
                    stuck = None;
                }
                let held = stuck.get_or_insert_with(Instant::now).elapsed();
                if held >= t.handshake && (last_rx.elapsed() >= t.handshake || held >= t.handshake * STUCK_RECEIVING) {
                    return (out, None);
                }
            }
            // 寝る。読み残し・まだ書ける命令がある時と、TLS が復号済みの分を抱える時（socket は鳴らない）は寝ない
            if !more && (blocked || wrote < MAX_WRITES_PER_TURN) && s.conn.wants_read() {
                wait::wait(&s.sock, &mut self.bell, t.poll, blocked);
            }
        }
    }

    /// 今の道が Tailscale（試験: `relan` 以外の住所）。
    fn is_far(&self, addr: SocketAddr) -> bool {
        match &self.cfg.relan {
            Some(spec) => *spec != addr.to_string(),
            None => matches!(addr.ip(), IpAddr::V4(ip) if proto::is_tailnet(ip)),
        }
    }

    /// 印の合った `ok` が来た道が、登録に無い網内の住所なら覚える（鍵と証明書の確かめを通った）。覚えた住所につながらず
    /// 別の住所で通った時は覚えを消す（次から毎回その待ちを払わない）。
    fn prove(&mut self, addr: SocketAddr) {
        let spec = addr.to_string();
        let failed = std::mem::take(&mut self.near.memo_failed);
        let lan = matches!(addr.ip(), IpAddr::V4(ip) if proto::is_lan(ip)) || self.cfg.relan.as_ref() == Some(&spec);
        if let Ok(mut p) = self.near.proven.lock() {
            if lan && !self.cfg.addrs.iter().any(|a| *a == spec || *a == addr.ip().to_string()) {
                *p = Some(spec);
            } else if failed && p.as_ref() != Some(&spec) {
                *p = None;
            }
        }
    }

    /// 乗り換えを試す網内の住所（今が Tailscale の住所の、操作もできる接続だけ）。
    fn lan_specs(&self, told: &[proto::Cand], addr: SocketAddr) -> Vec<String> {
        if self.cfg.notify || !self.is_far(addr) {
            return Vec::new();
        }
        if let Some(spec) = &self.cfg.relan {
            return Some(spec.clone()).filter(|s| !self.near.bad.contains(s)).into_iter().collect();
        }
        told.iter().filter(|c| c.kind == proto::CandKind::Lan).map(|c| format!("{}:{}", c.ip, addr.port())).filter(|s| !self.near.bad.contains(s)).collect()
    }

    /// 裏のスレッドで、網内の住所へ順につないで合言葉まで（今の接続は止めない）。
    fn probe_lan(&self, told: &[proto::Cand], addr: SocketAddr) -> Option<Receiver<Box<Ready>>> {
        let specs = self.lan_specs(told, addr);
        if specs.is_empty() {
            return None;
        }
        let (tx, rx) = channel();
        let (tls_cfg, t, stop) = (self.tls.clone(), self.cfg.timing.clone(), self.stop.clone());
        std::thread::Builder::new()
            .name("remote-near".into())
            .spawn(move || {
                for spec in specs {
                    let Ok(addr) = spec.parse::<SocketAddr>() else { continue };
                    let Ok(mut stream) = tls::connect(addr, &tls_cfg, t.connect, t.handshake) else { continue };
                    let mut rd = LineReader::default();
                    if let Some(nonce) = first_line(&mut stream, &mut rd, &t, &stop) {
                        let _ = tx.send(Box::new(Ready { spec, addr, stream, rd, nonce, at: Instant::now() }));
                        break;
                    }
                }
            })
            .ok()?;
        Some(rx)
    }

    /// サーバーが知らせた住所を試す先の後ろに足す（印を確かめた後だけ来る・同じ番号で）。上限（`MAX_ADDRS`）では古い教わった住所を押し出す。
    fn learn(&mut self, told: &[proto::Cand], port: u16) {
        // 登録の住所（`cfg.addrs`）は残す。教わった住所が上限に達したら、古い教わった住所を押し出して新しい物を入れる。
        let fixed = (self.cfg.addrs.len() + usize::from(self.cfg.prefer.is_some())).min(self.addrs.len());
        for c in told {
            let spec = format!("{}:{}", c.ip, port);
            if self.addrs.iter().any(|a| a == &spec || a == &c.ip.to_string()) {
                continue;
            }
            if self.addrs.len() >= MAX_ADDRS {
                if self.addrs.len() <= fixed {
                    continue; // 登録の住所だけで一杯
                }
                self.addrs.remove(fixed);
                if self.next > fixed {
                    self.next -= 1;
                }
            }
            self.addrs.push(spec);
        }
    }
}

/// 握手の後の最初の行（`nonce <32字>`）。持ち時間までに来ない・形が違えば None。
fn first_line(s: &mut Stream, rd: &mut LineReader, t: &Timing, stop: &AtomicBool) -> Option<String> {
    let end = Instant::now() + t.first_line;
    // ここからずっと待たない形（読みも書きも。待つのは `wait`）
    s.sock.set_nonblocking(true).ok()?;
    loop {
        if stop.load(Ordering::Acquire) || Instant::now() >= end {
            return None;
        }
        match rd.fill(s) {
            Fill::Closed => return None,
            Fill::Idle => wait::wait(&s.sock, &mut None, t.poll, false),
            Fill::Data => {}
        }
        match rd.pop() {
            Ok(Some(l)) => {
                let n = l.strip_prefix("nonce ")?.trim();
                return proto::valid_nonce(n).then(|| n.to_string());
            }
            Ok(None) => {}
            Err(()) => return None, // 長すぎる・壊れた流れ＝打ち切る
        }
    }
}

/// 1 行（改行まで）を TLS の記録 1 つにして積み、socket が今受ける分だけ流す（待たない）。書き残しが無い時に呼ぶ。
fn send_line(s: &mut Stream, line: &str) -> io::Result<bool> {
    let mut b = Vec::with_capacity(line.len() + 1);
    b.extend_from_slice(line.as_bytes());
    b.push(b'\n');
    s.conn.writer().write_all(&b)?;
    flush_some(s)
}

/// TLS の書き残しを、socket が今受ける分だけ流す（待たない）。少しでも進めば true（残りがあるかは `conn.wants_write()`）。
fn flush_some(s: &mut Stream) -> io::Result<bool> {
    let mut moved = false;
    while s.conn.wants_write() {
        match s.conn.write_tls(&mut s.sock) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(_) => moved = true,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(moved)
}

// ---------------------------------------------------------------- 行の読み

/// 頭の行を読んで、二進の中身を待っている動画の 1 枚。
struct PendingVideo {
    head: VideoHead,
    area: Option<proto::Area>,
    age_ms: Option<u32>,
    since: Instant,
}

enum Fill {
    Data,
    Idle,
    Closed,
}

#[derive(Default)]
struct LineReader {
    buf: Vec<u8>,
    /// `buf` の中の、まだ読み出していない先頭の位置（毎行 buf の頭を詰めない）。
    start: usize,
    /// 改行を探し終えた位置（長い行が少しずつ届く時に、頭から探し直さない）。
    scan: usize,
}

impl LineReader {
    /// 読む（今ある分だけ・待たない）。`StreamOwned::read` は使わない: 書き残しがあると読みの中で書きに行き、
    /// 待たない socket では読みも書きも出来ない間を rustls の中で回り続ける。
    fn fill(&mut self, s: &mut Stream) -> Fill {
        let mut chunk = [0u8; 16 * 1024];
        loop {
            match s.conn.reader().read(&mut chunk) {
                Ok(0) => return Fill::Closed,
                Ok(n) => {
                    self.compact();
                    self.buf.extend_from_slice(&chunk[..n]);
                    return Fill::Data;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return Fill::Closed,
            }
            // 復号済みの分は無い＝socket から（相手の閉じは、次の `reader` が言う）
            match s.conn.read_tls(&mut s.sock) {
                Ok(_) => {
                    if s.conn.process_new_packets().is_err() {
                        let _ = s.conn.write_tls(&mut s.sock); // TLS の警告を送ってから閉じる（送れなくてもよい）
                        return Fill::Closed;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Fill::Idle,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Fill::Closed,
            }
        }
    }

    /// 読み出し済みの頭を詰める（足す時だけ＝読んだ量に比例・全体では線形）。
    fn compact(&mut self) {
        if self.start > 0 {
            self.buf.drain(..self.start);
            self.scan = self.scan.saturating_sub(self.start);
            self.start = 0;
        }
    }

    /// 溜まった中の `n` バイトをそのまま取る（足りなければ None）。
    fn take(&mut self, n: usize) -> Option<Vec<u8>> {
        if self.buf.len() - self.start < n {
            return None;
        }
        let out = self.buf[self.start..self.start + n].to_vec();
        self.start += n;
        self.scan = self.start;
        if self.start == self.buf.len() {
            self.buf.clear();
            (self.start, self.scan) = (0, 0);
        }
        Some(out)
    }

    /// 読み切っていて大きいままの溜まりを縮める。
    fn shrink(&mut self) {
        if self.buf.is_empty() && self.buf.capacity() > BIG_BUF {
            self.buf.shrink_to(SHRUNK_BUF);
        }
    }

    /// 溜まった中の1行（改行まで・末尾の \r は捨てる・UTF-8）。長すぎる行（改行付きでも）・壊れた UTF-8 は Err（つなぎを切る）。
    fn pop(&mut self) -> Result<Option<String>, ()> {
        let from = self.scan.max(self.start);
        match self.buf[from..].iter().position(|b| *b == b'\n') {
            Some(i) => {
                let (head, nl) = (self.start, from + i);
                self.start = nl + 1;
                self.scan = self.start;
                let mut line = &self.buf[head..nl];
                if line.len() > line_limit(line) {
                    return Err(());
                }
                if line.last() == Some(&b'\r') {
                    line = &line[..line.len() - 1];
                }
                let r = std::str::from_utf8(line).map(str::to_owned).map_err(|_| ());
                if self.start == self.buf.len() {
                    self.buf.clear();
                    self.start = 0;
                    self.scan = 0;
                }
                r.map(Some)
            }
            None => {
                self.scan = self.buf.len();
                let rest = &self.buf[self.start..];
                if rest.len() > line_limit(rest) { Err(()) } else { Ok(None) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_reader_splits_lines() {
        let mut r = LineReader::default();
        r.buf.extend_from_slice(b"nonce abc\r\nok 1 x\nrest");
        assert_eq!(r.pop().unwrap().as_deref(), Some("nonce abc"));
        assert_eq!(r.pop().unwrap().as_deref(), Some("ok 1 x"));
        assert_eq!(r.pop().unwrap(), None, "改行が来るまで溜める");
        r.buf.extend_from_slice(b"\n");
        assert_eq!(r.pop().unwrap().as_deref(), Some("rest"));
        r.buf.extend(std::iter::repeat_n(b'a', MAX_LINE + 1));
        assert!(r.pop().is_err(), "長すぎる流れは壊れた物");
    }

    /// 上限 8 MiB は `frame ` の行だけ（他の行は 1 MiB のまま）。改行付き・改行がまだの両方で境目を見る。
    #[test]
    fn only_the_frame_line_may_be_8mib_and_the_others_stay_at_1mib() {
        let line = |head: &[u8], len: usize, nl: bool| {
            let mut r = LineReader::default();
            r.buf.extend_from_slice(head);
            r.buf.extend(std::iter::repeat_n(b'a', len - head.len()));
            if nl {
                r.buf.push(b'\n');
            }
            r.pop().map(|l| l.map(|l| l.len()))
        };
        for nl in [true, false] {
            let want = |len: usize| if nl { Ok(Some(len)) } else { Ok(None) };
            assert_eq!(line(b"frame ", MAX_FRAME_LINE, nl), want(MAX_FRAME_LINE), "nl={nl}");
            assert!(line(b"frame ", MAX_FRAME_LINE + 1, nl).is_err(), "nl={nl}");
            // サーバーの仕上げの 1 枚の上限（中身 6,000,000 バイト＝base64 で 8,000,000 字）＋番号・大きさ・印は、行の上限に収まる
            let still = "frame ".len() + 4 * 6_000_000_usize.div_ceil(3) + " 999999999999999999 4096 4096 ".len() + 1 + 64;
            assert!(still <= MAX_FRAME_LINE, "{still}");
            assert_eq!(line(b"answer ", MAX_LINE, nl), want(MAX_LINE), "nl={nl}");
            assert!(line(b"answer ", MAX_LINE + 1, nl).is_err(), "他の行は 1 MiB のまま nl={nl}");
            for head in [b"frames ".as_slice(), b"frame\t", b"odat ", b"vframe "] {
                assert!(line(head, MAX_LINE + 1, nl).is_err(), "{head:?} は広げない nl={nl}");
            }
        }
        assert_eq!(MAX_FRAME_LINE, 8 * 1024 * 1024);
    }

    #[test]
    fn a_big_buffer_is_given_back_after_it_is_read() {
        let mut r = LineReader::default();
        r.buf.extend_from_slice(b"frame ");
        r.buf.extend(std::iter::repeat_n(b'a', 4 << 20));
        r.buf.push(b'\n');
        r.shrink();
        assert!(r.buf.capacity() > BIG_BUF, "読み切る前は縮めない");
        assert!(r.pop().unwrap().is_some());
        r.shrink();
        assert!(r.buf.capacity() <= SHRUNK_BUF * 2, "{}", r.buf.capacity());
    }

    /// 画面の画像は印を確かめてから置き場へ（`Event` には積まない）。印の違う画像は置かず、今の行と同じく切る。
    #[test]
    fn a_frame_goes_to_the_slot_not_the_events_and_a_forged_one_is_dropped() {
        let big = "A".repeat(3 << 20);
        let (go_tx, go) = channel::<()>();
        let (_end, end) = channel::<()>();
        let line = big.clone();
        let mut cfg = fake(move |mut s| {
            let _ = go.recv_timeout(LONG);
            s.send(&Server::signed("parea 1 full 0 0 8 4 0 0 8 4"));
            s.send(&Server::signed(&format!("frame 1 4 2 {line}")));
            s.send(&Server::signed("answer 1 1 ok"));
            let _ = go.recv_timeout(LONG);
            s.send(&format!("frame 2 4 2 AQID {}\n", "0".repeat(64)));
            let _ = end.recv_timeout(LONG);
        });
        let slot = FrameSlot::new(None);
        slot.set_on(true);
        cfg.frames = Some(slot.clone());
        let (link, rx) = up(cfg);
        go_tx.send(()).unwrap();
        // 次の行（answer）が来た時には、画像は Event でなく置き場にある
        assert_eq!(answer(&rx), 1);
        let got = one_still(&slot);
        assert_eq!((got.id, got.w, got.h), (1, 4, 2));
        assert_eq!(got.area.map(|a| (a.id, a.full)), Some((1, [0, 0, 8, 4])), "直前の parea が付く");
        go_tx.send(()).unwrap();
        let next = rx.recv_timeout(Duration::from_secs(8)).expect("切れない");
        assert_eq!(next, Event::State(State::BadKey), "印の違う行は今まで通り切る");
        assert!(slot.drain().packets.is_empty(), "印の違う絵は置かない");
        drop(link);
    }

    fn one_still(slot: &FrameSlot) -> crate::proto::ScreenFrame {
        match slot.drain().packets.pop().expect("絵が置き場に無い") {
            crate::frames::Packet::Still { frame, .. } => frame,
            crate::frames::Packet::Video(_) => panic!("静止画でない"),
        }
    }

    fn videos(slot: &FrameSlot) -> Vec<VideoFrame> {
        slot.drain().packets.into_iter().filter_map(|p| match p {
            crate::frames::Packet::Video(v) => Some(v),
            crate::frames::Packet::Still { .. } => None,
        }).collect()
    }

    fn head(id: u64, data: &[u8]) -> String {
        let sha: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        format!("vframe {id} 64 32 1 {} {sha}", data.len())
    }

    impl Server {
        fn bytes(&mut self, data: &[u8]) {
            self.tls.write_all(data).unwrap();
            self.tls.flush().unwrap();
        }
    }

    /// 動画の頭の行の後の二進（改行・0・壊れた UTF-8 を含む）は行として読まず、切れ切れに届いても中身の通りに置き場へ移る。
    /// 後ろの行はそのまま読める。映していない間の中身も読み飛ばして流れがずれない。
    #[test]
    fn the_bytes_after_a_video_head_are_taken_as_they_are_and_the_next_line_is_still_read() {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 253) as u8).chain([b'\n', 0, 0xff, b'\n']).collect();
        let (go_tx, go) = channel::<()>();
        let (_end, end) = channel::<()>();
        let sent = data.clone();
        let mut cfg = fake(move |mut s| {
            let _ = go.recv_timeout(LONG);
            s.send(&Server::signed("parea 7 full 0 0 64 32 0 0 64 32"));
            s.send(&Server::signed("vage 7 33"));
            s.send(&Server::signed(&head(7, &sent)));
            for part in sent.chunks(7001) {
                s.bytes(part);
            }
            s.send(&Server::signed("answer 1 1 ok"));
            let _ = go.recv_timeout(LONG);
            s.send(&Server::signed(&head(8, &sent)));
            s.bytes(&sent);
            s.send(&Server::signed("answer 2 1 ok"));
            let _ = end.recv_timeout(LONG);
        });
        let slot = FrameSlot::new(None);
        slot.set_on(true);
        cfg.frames = Some(slot.clone());
        let (link, rx) = up(cfg);
        go_tx.send(()).unwrap();
        assert_eq!(answer(&rx), 1);
        let got = videos(&slot);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id, got[0].w, got[0].h, got[0].key, got[0].age_ms), (7, 64, 32, true, Some(33)));
        assert_eq!(got[0].area.map(|a| a.full), Some([0, 0, 64, 32]));
        assert_eq!(got[0].data, data);
        slot.set_on(false);
        go_tx.send(()).unwrap();
        assert_eq!(answer(&rx), 2);
        assert!(videos(&slot).is_empty());
        drop(link);
    }

    /// 中身が頭の印と違う・頭の形が違う・頭の印が違う・長さが上限より大きい流れは切る。
    #[test]
    fn a_video_picture_that_does_not_match_its_head_cuts_the_link() {
        let good = vec![5u8; 100];
        let other = vec![6u8; 100];
        let sha: String = Sha256::digest(&good).iter().map(|b| format!("{b:02x}")).collect();
        let huge = format!("vframe 1 64 32 1 {} {sha}", proto::VIDEO_MAX_BYTES + 1);
        let cases = [
            (Server::signed(&head(1, &good)), other.clone(), State::BadKey),
            (Server::signed(&huge), good.clone(), State::Down),
            (Server::signed(&format!("vframe 1 9000 32 1 100 {sha}")), good.clone(), State::Down),
            (format!("{} {}\n", head(1, &good), "0".repeat(64)), good.clone(), State::BadKey),
        ];
        for (n, (line, bytes, want)) in cases.into_iter().enumerate() {
            let (_end, end) = channel::<()>();
            let mut cfg = fake(move |mut s| {
                s.send(&line);
                s.bytes(&bytes);
                let _ = end.recv_timeout(LONG);
            });
            let slot = FrameSlot::new(None);
            slot.set_on(true);
            cfg.frames = Some(slot.clone());
            let (tx, rx) = channel();
            let link = Link::start(cfg, tx);
            let mut up = false;
            loop {
                match rx.recv_timeout(Duration::from_secs(8)).expect("切れない") {
                    Event::State(State::Up) => up = true,
                    Event::State(s) if up => {
                        assert_eq!(s, want, "{n}");
                        break;
                    }
                    _ => {}
                }
            }
            assert!(videos(&slot).is_empty(), "{n}: 合わない中身は置かない");
            drop(link);
        }
    }

    #[test]
    fn backoff_widens_and_caps() {
        let (tx, _rx) = channel();
        let (_t, rx2) = channel();
        let w = Worker {
            tls: tls::client_config([0; 32]),
            cfg: LinkConfig::new("x7pro", [0; 32], [0; 32], vec!["127.0.0.1".into()]),
            addrs: vec![],
            next: 0,
            rx: rx2,
            ev: tx,
            state: Arc::new(AtomicU8::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            queued: Arc::new(AtomicUsize::new(0)),
            unacked: Arc::new(AtomicUsize::new(0)),
            bell: None,
            near: Nearby::default(),
        };
        let secs: Vec<u64> = (1..=8).map(|n| w.backoff(n).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 16, 30, 30, 30]);
    }

    #[test]
    fn learned_addresses_are_appended_once() {
        let (tx, _rx) = channel();
        let (_t, rx2) = channel();
        let mut w = Worker {
            tls: tls::client_config([0; 32]),
            cfg: LinkConfig::new("x7pro", [0; 32], [0; 32], vec![]),
            addrs: vec!["192.168.1.25".into()],
            next: 0,
            rx: rx2,
            ev: tx,
            state: Arc::new(AtomicU8::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            queued: Arc::new(AtomicUsize::new(0)),
            unacked: Arc::new(AtomicUsize::new(0)),
            bell: None,
            near: Nearby::default(),
        };
        let cand = |ip: &str| proto::Cand { kind: proto::CandKind::Lan, ip: ip.parse().unwrap() };
        w.learn(&[cand("192.168.1.25"), cand("192.168.2.7"), cand("192.168.2.7")], 18777);
        assert_eq!(w.addrs, vec!["192.168.1.25".to_string(), "192.168.2.7:18777".to_string()], "知っている住所は足さない・同じ住所は1回");
        for i in 0..20 {
            w.learn(&[cand(&format!("10.0.0.{i}"))], 18777);
        }
        assert_eq!(w.addrs.len(), MAX_ADDRS, "候補は {MAX_ADDRS} まで");
    }

    /// スレッドを起こさないつなぎ（積むだけ）。
    fn bare_link(tx: Sender<String>, state: Arc<AtomicU8>, queued: Arc<AtomicUsize>) -> Link {
        let stop = Arc::new(AtomicBool::new(false));
        let sender = LineSender { tx, state, stop: stop.clone(), queued, unacked: Arc::default(), ringer: None };
        Link { sender, stop, th: None, far: Arc::default(), may_move: Arc::default(), proven: Arc::default(), hurry: Arc::default() }
    }

    #[test]
    fn a_line_sender_queues_in_order_and_says_when_the_link_is_gone() {
        let (tx, rx) = channel();
        let link = bare_link(tx, Arc::new(AtomicU8::new(State::Up.code())), Arc::default());
        let out = link.sender();
        assert!(out.send("rkey d 1e") && link.send("ping") && out.send("rkey u 1e"));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), ["rkey d 1e", "ping", "rkey u 1e"]);
        assert_eq!(out.pending(), 3, "取り出されるまで溜まりに数える");
        assert!(!out.send("a\nb"));
        drop(link);
        assert!(!out.is_up() && !out.send("ping"), "つなぎを落としたら送らない");
    }

    #[test]
    fn backlog_counts_commands_the_thread_has_not_taken_yet() {
        let (tx, rx) = channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let state = Arc::new(AtomicU8::new(State::Up.code()));
        let link = bare_link(tx, state.clone(), queued.clone());
        let (etx, _erx) = channel();
        let w = Worker {
            tls: tls::client_config([0; 32]),
            cfg: LinkConfig::new("x7pro", [0; 32], [0; 32], vec![]),
            addrs: vec![],
            next: 0,
            rx,
            ev: etx,
            state,
            stop: Arc::new(AtomicBool::new(false)),
            queued,
            unacked: Arc::new(AtomicUsize::new(0)),
            bell: None,
            near: Nearby::default(),
        };
        assert_eq!(link.backlog(), 0);
        for i in 0..5 {
            assert!(link.send(&format!("fdat 1 {i} x")));
        }
        assert_eq!(link.backlog(), 5);
        assert!(w.rx.try_recv().is_ok());
        w.took();
        assert_eq!(link.backlog(), 4, "糸が取り出したら減る");
        assert!(!link.send("a\nb"), "送れなかった命令は数えない");
        assert_eq!(link.backlog(), 4);
        for _ in 0..10 {
            w.took();
        }
        assert_eq!(link.backlog(), 0, "引きすぎて 0 を割らない");
        link.sender.state.store(State::Down.code(), Ordering::Release);
        assert!(!link.send("ping") && link.backlog() == 0, "つながっていない時は渡さない・数えない");
    }

    /// M2: 改行付きでも MAX_LINE を超える行は Err（改行があれば通る、は穴）。
    #[test]
    fn line_reader_refuses_over_long_line_even_with_newline() {
        let mut r = LineReader::default();
        r.buf.extend(std::iter::repeat_n(b'a', MAX_LINE + 10));
        r.buf.push(b'\n');
        r.buf.extend_from_slice(b"ok 1 x\n");
        assert!(r.pop().is_err(), "長すぎる行は改行付きでも壊れた物");
        let mut r = LineReader::default();
        r.buf.extend(std::iter::repeat_n(b'a', MAX_LINE));
        r.buf.push(b'\n');
        assert_eq!(r.pop().unwrap().map(|l| l.len()), Some(MAX_LINE), "ちょうど MAX_LINE までは通る");
    }

    /// M2: 小さな行を大量に読んでも線形（毎行 buf の先頭を詰めない）。
    #[test]
    fn line_reader_is_linear_for_many_small_lines() {
        let mut r = LineReader::default();
        let n = 300_000;
        for _ in 0..n {
            r.buf.extend_from_slice(b"ok 1 xxxx\n");
        }
        let t = Instant::now();
        let mut got = 0;
        while let Some(l) = r.pop().unwrap() {
            assert_eq!(l, "ok 1 xxxx");
            got += 1;
        }
        assert_eq!(got, n);
        assert!(t.elapsed() < Duration::from_secs(2), "線形でない: {:?}", t.elapsed());
        // 読み終えた後に足しても続けて読める
        r.buf.extend_from_slice(b"next\npart");
        assert_eq!(r.pop().unwrap().as_deref(), Some("next"));
        assert_eq!(r.pop().unwrap(), None);
        r.buf.extend_from_slice(b"ial\n");
        assert_eq!(r.pop().unwrap().as_deref(), Some("partial"));
    }

    /// M3: 壊れた UTF-8 の行は形の違う行として切る（Err＝つなぎを切る・BadKey にしない）。
    #[test]
    fn line_reader_cuts_on_invalid_utf8() {
        let mut r = LineReader::default();
        r.buf.extend_from_slice(b"ok 1 \xff\xfe\nok 2 x\n");
        assert!(r.pop().is_err(), "壊れた UTF-8");
    }

    /// M8: send は改行だけでなく \r・制御の字も断る・8192 バイトを超える行は送らない。
    #[test]
    fn send_refuses_control_chars_and_over_long_lines() {
        let (tx, _rx) = channel();
        let link = bare_link(tx, Arc::new(AtomicU8::new(State::Up.code())), Arc::new(AtomicUsize::new(0)));
        assert!(link.send("front local_x"));
        for bad in ["a\rb", "a\nb", "a\x01b", "a\x1bb", "a\x7fb", "a\u{85}b", "a\0b"] {
            assert!(!link.send(bad), "{bad:?}");
        }
        assert!(link.send(&"a".repeat(8192)), "8192 までは送る");
        assert!(!link.send(&"a".repeat(8193)), "8192 を超える行は送らない");
        assert!(link.send("say 日本語"), "日本語は通す");
    }

    /// M11: サーバーから教わった住所が 8 件に達したら、新しい物を入れて古い教わった住所を押し出す（登録の住所は残る）。
    #[test]
    fn learned_addresses_push_out_the_oldest_learned_one() {
        let (tx, _rx) = channel();
        let (_t, rx2) = channel();
        let mut w = Worker {
            tls: tls::client_config([0; 32]),
            cfg: LinkConfig::new("x7pro", [0; 32], [0; 32], vec!["192.168.1.25".into()]),
            addrs: vec!["192.168.1.25".into()],
            next: 0,
            rx: rx2,
            ev: tx,
            state: Arc::new(AtomicU8::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            queued: Arc::new(AtomicUsize::new(0)),
            unacked: Arc::new(AtomicUsize::new(0)),
            bell: None,
            near: Nearby::default(),
        };
        let cand = |ip: &str| proto::Cand { kind: proto::CandKind::Lan, ip: ip.parse().unwrap() };
        for i in 0..20 {
            w.learn(&[cand(&format!("10.0.0.{i}"))], 18777);
        }
        assert_eq!(w.addrs.len(), MAX_ADDRS);
        assert_eq!(w.addrs[0], "192.168.1.25", "登録の住所は残る");
        assert!(w.addrs.contains(&"10.0.0.19:18777".to_string()), "新しい物が入る: {:?}", w.addrs);
        assert!(!w.addrs.contains(&"10.0.0.0:18777".to_string()), "古い物は押し出される: {:?}", w.addrs);
        // すでに知っている物を足し直しても押し出さない
        let before = w.addrs.clone();
        w.learn(&[cand("10.0.0.19")], 18777);
        assert_eq!(w.addrs, before);
    }

    #[test]
    fn state_codes_round_trip() {
        for s in [State::Down, State::Up, State::BadKey, State::BadTime, State::BadPin] {
            assert_eq!(State::from_code(s.code()), s);
        }
    }

    // ---------------------------------------------------------------- 待ち方（本物の TLS の偽のサーバーをスレッドで立てる・127.0.0.1 だけ）

    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    use std::net::{TcpListener, TcpStream};

    const NONCE: &str = "0123456789abcdef0123456789abcdef";
    const KEY: Key = [9; 32];
    const LONG: Duration = Duration::from_secs(30);

    struct Server {
        tls: rustls::StreamOwned<rustls::ServerConnection, TcpStream>,
        buf: Vec<u8>,
    }

    impl Server {
        /// 次の行（`端末 通し 時刻 命令… 印`）の命令。切れたら None。
        fn cmd(&mut self) -> Option<String> {
            loop {
                if let Some(i) = self.buf.iter().position(|b| *b == b'\n') {
                    let line = String::from_utf8(self.buf.drain(..=i).collect()).unwrap();
                    let body = line.trim_end().rsplit_once(' ')?.0;
                    return body.splitn(4, ' ').nth(3).map(str::to_owned);
                }
                let mut chunk = [0u8; 4096];
                match self.tls.read(&mut chunk) {
                    Ok(0) | Err(_) => return None,
                    Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                }
            }
        }

        fn signed(body: &str) -> String {
            format!("{body} {}\n", proto::sign_reply(&KEY, NONCE, body))
        }

        fn send(&mut self, text: &str) {
            self.tls.write_all(text.as_bytes()).unwrap();
            self.tls.flush().unwrap();
        }
    }

    /// 1 接続ぶんの偽のサーバーを立てる（握手・合言葉・最初の行への `ok` の後は `then`）。
    /// 返す設定は ping・idle と（Windows は）見回りを遠くしてある＝時間で起きるのに頼る道は試験が時間切れになる。
    /// Windows 以外は起こす口が無い（命令は見回りで拾う）ので、見回りは短いまま。
    fn fake(then: impl FnOnce(Server) + Send + 'static) -> LinkConfig {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pc-remote/testdata");
        let cert = CertificateDer::from_pem_file(dir.join("test-cert.pem")).unwrap();
        let key = PrivateKeyDer::from_pem_file(dir.join("test-key.pem")).unwrap();
        let pin = tls::pin_of_der(cert.as_ref());
        #[allow(deprecated)] // tls::client_config と同じ訳
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let server = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let (sock, _) = listener.accept().unwrap();
            let conn = rustls::ServerConnection::new(Arc::new(server)).unwrap();
            let mut s = Server { tls: rustls::StreamOwned::new(conn, sock), buf: vec![] };
            s.send(&format!("nonce {NONCE}\n"));
            assert_eq!(s.cmd().as_deref(), Some("ping"));
            s.send(&Server::signed("ok 1"));
            then(s);
        });
        let mut c = LinkConfig::new("x7pro", KEY, pin, vec![addr]);
        let poll = if cfg!(windows) { Duration::from_secs(10) } else { Timing::default().poll };
        c.timing = Timing { poll, ping: LONG, idle: LONG, ..Timing::default() };
        c
    }

    fn up(cfg: LinkConfig) -> (Link, Receiver<Event>) {
        let (tx, rx) = channel();
        let link = Link::start(cfg, tx);
        while rx.recv_timeout(Duration::from_secs(5)).expect("Up にならない") != Event::State(State::Up) {}
        (link, rx)
    }

    /// 次の `answer` の番号（途中で状態が変われば落ちる）。
    fn answer(rx: &Receiver<Event>) -> u64 {
        match rx.recv_timeout(Duration::from_secs(8)).expect("行が来ない") {
            Event::Msg(Msg::Answer { id, .. }) => id,
            other => panic!("answer でない: {other:?}"),
        }
    }

    /// Tailscale の道で、呼ぶ側が暇と言うまでは動かさず、言えば網内の道へ乗り換える。状態は Up のまま（`Moved` だけ）・
    /// 鍵の確かめまで通った住所を覚え、次のつなぎはそこから。
    #[test]
    fn a_link_on_tailscale_moves_to_the_lan_address_only_when_the_app_is_idle() {
        let (_end, end) = channel::<()>();
        let (got_tx, got) = channel();
        let near = fake(move |mut s| {
            s.send(&Server::signed("answer 2 1 ok"));
            while let Some(c) = s.cmd() {
                let _ = got_tx.send(c);
            }
        });
        let mut cfg = fake(move |mut s| {
            s.send(&Server::signed("addrs wifi=10.9.9.9"));
            while s.cmd().is_some() {}
            let _ = end.recv_timeout(LONG);
        });
        cfg.timing.poll = Duration::from_millis(50);
        cfg.relan = Some(near.addrs[0].clone());
        let (link, rx) = up(cfg);
        assert!(link.tailscale());
        std::thread::sleep(Duration::from_millis(600));
        assert!(rx.try_iter().all(|e| !matches!(e, Event::State(_) | Event::Moved)), "暇と言うまで動かさない");
        link.allow_move(true);
        let mut moved = false;
        loop {
            match rx.recv_timeout(Duration::from_secs(8)).expect("乗り換わらない") {
                Event::State(s) => panic!("状態は変えない: {s:?}"),
                Event::Moved => moved = true,
                Event::Msg(Msg::Answer { id: 2, .. }) => break,
                _ => {}
            }
        }
        assert!(moved && !link.tailscale() && link.state() == State::Up);
        assert_eq!(link.proven_lan().as_ref(), Some(&near.addrs[0]), "鍵の確かめまで通った住所");
        assert!(link.send("front c"));
        assert_eq!(got.recv_timeout(Duration::from_secs(5)).expect("新しい道に届く"), "front c");
    }

    /// 知らされた網内の住所が替わったら、試す間を始めに戻して駄目の印も外す。同じ知らせでは変えない。
    #[test]
    fn a_new_lan_address_resets_the_wait_and_its_bad_mark() {
        let spec = |n: u8| format!("192.168.1.{n}:18777");
        let waited = || Nearby { next_probe: Some(Instant::now() + LONG), wait: Some(PROBE_MAX), told: vec![spec(26)], bad: vec![spec(101)], ..Nearby::default() };
        let mut near = waited();
        near.announced(vec![spec(26)]);
        assert!(near.next_probe.is_some() && near.wait.is_some() && near.bad == vec![spec(101)], "同じ知らせ");
        near.announced(vec![spec(101)]);
        assert!(near.next_probe.is_none() && near.wait.is_none() && near.bad.is_empty(), "替わった住所はすぐ試せる");
        let mut near = waited();
        near.bad = vec![spec(26)];
        near.announced(vec![spec(26), spec(101)]);
        assert_eq!(near.bad, vec![spec(26)], "前から知らされている駄目な住所の印は残す");
    }

    /// 網内の道が駄目で次の試しが先でも、新しい網内の住所を知らされたらすぐ試して乗り換える。
    #[test]
    fn a_newly_told_lan_address_is_tried_at_once() {
        let (_end, end) = channel::<()>();
        let (tell_tx, tell) = channel::<()>();
        // 網内の道の代わり: 開けるまで、来た接続はすぐ切る
        let near = TcpListener::bind("127.0.0.1:0").unwrap();
        let spec = near.local_addr().unwrap().to_string();
        let real = fake(move |mut s| {
            s.send(&Server::signed("answer 5 1 ok"));
            while s.cmd().is_some() {}
        });
        let (open_tx, open) = channel::<()>();
        let to = real.addrs[0].clone();
        std::thread::spawn(move || {
            let mut opened = false;
            for client in near.incoming().map_while(Result::ok) {
                opened |= open.try_recv().is_ok();
                if !opened {
                    continue;
                }
                let server = std::net::TcpStream::connect(&to).unwrap();
                for (mut from, mut into) in [(client.try_clone().unwrap(), server.try_clone().unwrap()), (server, client)] {
                    std::thread::spawn(move || std::io::copy(&mut from, &mut into));
                }
                return;
            }
        });
        let mut cfg = fake(move |mut s| {
            s.send(&Server::signed("addrs wifi=192.168.1.26"));
            let _ = tell.recv_timeout(LONG);
            s.send(&Server::signed("addrs wifi=192.168.1.101"));
            let _ = end.recv_timeout(LONG);
        });
        cfg.timing.poll = Duration::from_millis(50);
        cfg.timing.move_retry = LONG;
        cfg.relan = Some(spec);
        let (link, rx) = up(cfg);
        link.allow_move(true);
        std::thread::sleep(Duration::from_millis(600));
        assert!(link.tailscale(), "始めの試しは届かない");
        open_tx.send(()).unwrap();
        tell_tx.send(()).unwrap();
        loop {
            match rx.recv_timeout(Duration::from_secs(8)).expect("乗り換わらない") {
                Event::Msg(Msg::Answer { id: 5, .. }) => break,
                _ => {}
            }
        }
        assert!(!link.tailscale());
    }

    /// 覚えた網内の住所は先に試し、駄目なら登録の住所へ。
    #[test]
    fn the_remembered_lan_address_is_tried_first() {
        let (_end, end) = channel::<()>();
        let remembered = fake(move |mut s| {
            s.send(&Server::signed("answer 3 1 ok"));
            let _ = end.recv_timeout(LONG);
        });
        let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        let mut cfg = remembered.clone();
        cfg.addrs = vec![dead.clone()];
        cfg.prefer = Some(remembered.addrs[0].clone());
        let (link, rx) = up(cfg);
        assert_eq!(answer(&rx), 3);
        drop(link);
        // 覚えた方が届かなければ登録の住所
        let (_end2, end2) = channel::<()>();
        let mut cfg = fake(move |mut s| {
            s.send(&Server::signed("answer 4 1 ok"));
            let _ = end2.recv_timeout(LONG);
        });
        cfg.prefer = Some(dead);
        let (link, rx) = up(cfg);
        assert_eq!(answer(&rx), 4);
        assert_eq!(link.proven_lan(), None, "届かず別の住所で通った覚えは消す（登録の住所は覚えに入れない）");
    }

    /// 網内の住所へつなげない（サーバーが開けていない網など）なら、今の道のまま。試し直しは間を空ける。
    #[test]
    fn a_lan_address_that_does_not_answer_keeps_the_current_link() {
        let (_end, end) = channel::<()>();
        let (got_tx, got) = channel();
        let mut cfg = fake(move |mut s| {
            while let Some(c) = s.cmd() {
                let _ = got_tx.send(c);
            }
            let _ = end.recv_timeout(LONG);
        });
        cfg.timing.poll = Duration::from_millis(50);
        let dead = TcpListener::bind("127.0.0.1:0").unwrap();
        let spec = dead.local_addr().unwrap().to_string();
        dead.set_nonblocking(true).unwrap();
        cfg.relan = Some(spec);
        let (link, rx) = up(cfg);
        link.allow_move(true);
        // 試しのつなぎは 1 回だけ（すぐ閉じる受け手を数える）
        let mut tries = 0;
        let end_at = Instant::now() + Duration::from_millis(3000);
        while Instant::now() < end_at {
            if let Ok((sock, _)) = dead.accept() {
                tries += 1;
                drop(sock);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(tries, 1, "続けて試し過ぎない");
        assert!(rx.try_iter().all(|e| !matches!(e, Event::State(_) | Event::Moved)), "切れない");
        assert!(link.send("front c"));
        assert_eq!(got.recv_timeout(Duration::from_secs(5)).expect("今の道に届く"), "front c");
    }

    #[test]
    fn only_a_tailscale_address_looks_for_the_lan_one() {
        let (tx, _rx) = channel();
        let (_t, rx2) = channel();
        let mut w = Worker {
            tls: tls::client_config([0; 32]),
            cfg: LinkConfig::new("x7pro", [0; 32], [0; 32], vec![]),
            addrs: vec![],
            next: 0,
            rx: rx2,
            ev: tx,
            state: Arc::new(AtomicU8::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            queued: Arc::new(AtomicUsize::new(0)),
            unacked: Arc::new(AtomicUsize::new(0)),
            bell: None,
            near: Nearby::default(),
        };
        let cand = |kind, ip: &str| proto::Cand { kind, ip: ip.parse().unwrap() };
        let told = [cand(proto::CandKind::Lan, "192.168.1.5"), cand(proto::CandKind::Ts, "100.64.0.9"), cand(proto::CandKind::Lan, "192.168.2.5")];
        let ts: SocketAddr = "100.64.0.9:18777".parse().unwrap();
        assert_eq!(w.lan_specs(&told, ts), ["192.168.1.5:18777", "192.168.2.5:18777"]);
        assert!(w.lan_specs(&told, "192.168.2.5:18777".parse().unwrap()).is_empty(), "網内でつながっている");
        w.near.bad.push("192.168.1.5:18777".into());
        assert_eq!(w.lan_specs(&told, ts), ["192.168.2.5:18777"], "駄目だった住所は試さない");
        w.cfg.notify = true;
        assert!(w.lan_specs(&told, ts).is_empty(), "見張りの接続は動かさない");
    }

    #[test]
    fn a_queued_command_is_sent_at_once_not_at_the_next_poll() {
        let (got_tx, got) = channel();
        let (link, _rx) = up(fake(move |mut s| {
            while let Some(c) = s.cmd() {
                let _ = got_tx.send((c, Instant::now()));
            }
        }));
        for i in 0..5 {
            std::thread::sleep(Duration::from_millis(100)); // スレッドが寝てから積む
            let t = Instant::now();
            assert!(link.send(&format!("front c{i}")));
            let (c, at) = got.recv_timeout(Duration::from_secs(5)).expect("命令が届かない");
            assert_eq!(c, format!("front c{i}"));
            assert!(at.duration_since(t) < Duration::from_secs(1), "見回りまで待っている: {:?}", at.duration_since(t));
        }
    }

    /// 相手の矢印（`cur`）の行は `cursor_wake` で起こす（呼ぶ側がまとめる）・ほかの行は今までどおり `wake`。
    #[test]
    fn the_arrow_line_wakes_through_its_own_call_and_the_others_do_not() {
        let (_end, end) = channel::<()>();
        let mut cfg = fake(move |mut s| {
            s.send(&Server::signed("cur 1 2 arrow"));
            s.send(&Server::signed("answer 1 1 ok"));
            let _ = end.recv_timeout(LONG);
        });
        let (all, arrow) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (n, m) = (all.clone(), arrow.clone());
        cfg.wake = Some(Arc::new(move || {
            n.fetch_add(1, Ordering::SeqCst);
        }));
        cfg.cursor_wake = Some(Arc::new(move |shape| {
            assert_eq!(shape, Some(crate::proto::CursorShape::Arrow));
            m.fetch_add(1, Ordering::SeqCst);
        }));
        let (tx, rx) = channel();
        let link = Link::start(cfg, tx);
        let mut events = 0;
        loop {
            events += 1;
            if let Event::Msg(Msg::Answer { .. }) = rx.recv_timeout(Duration::from_secs(8)).expect("行が来ない") {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100)); // 起こすのは渡した後
        assert_eq!(arrow.load(Ordering::SeqCst), 1);
        assert_eq!(all.load(Ordering::SeqCst), events - 1, "矢印の分だけ `wake` を呼ばない");
        drop(link);
    }

    #[test]
    fn lines_already_received_are_handled_without_waiting() {
        let (_end, end) = channel::<()>();
        let (link, rx) = up(fake(move |mut s| {
            let all: String = (1..=3000).map(|i| Server::signed(&format!("answer {i} 1 ok"))).collect();
            s.send(&all);
            let _ = end.recv_timeout(LONG); // 開いたまま黙る
        }));
        let t = Instant::now();
        for i in 1..=3000 {
            assert_eq!(answer(&rx), i);
        }
        assert!(t.elapsed() < Duration::from_secs(5), "溜まった行を待ってから読んでいる: {:?}", t.elapsed());
        drop(link);
    }

    #[test]
    fn an_idle_connection_does_not_spin() {
        let (_end, end) = channel::<()>();
        let mut cfg = fake(move |_s| {
            let _ = end.recv_timeout(LONG);
        });
        cfg.timing.poll = Duration::from_millis(100);
        let turns = cfg.turns.clone();
        let (link, _rx) = up(cfg);
        std::thread::sleep(Duration::from_millis(300));
        let before = turns.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_secs(1));
        let n = turns.load(Ordering::Relaxed) - before;
        assert!((3..=20).contains(&n), "1 秒に約 10 回のはず: {n} 回");
        drop(link);
    }

    #[test]
    fn works_without_a_bell() {
        let (got_tx, got) = channel();
        let mut cfg = fake(move |mut s| {
            while let Some(c) = s.cmd() {
                s.send(&Server::signed("answer 7 1 ok"));
                let _ = got_tx.send(c);
            }
        });
        cfg.no_bell = true;
        cfg.timing.poll = Duration::from_millis(50);
        let turns = cfg.turns.clone();
        let (link, rx) = up(cfg);
        assert!(link.sender.ringer.is_none());
        assert!(link.send("front c"));
        assert_eq!(got.recv_timeout(Duration::from_secs(2)).expect("見回りで拾う"), "front c");
        assert_eq!(answer(&rx), 7);
        let before = turns.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_secs(1));
        let n = turns.load(Ordering::Relaxed) - before;
        assert!(n <= 40, "口が無くても空回りしない: {n} 回");
        drop(link);
    }

    #[test]
    fn long_lines_back_to_back_do_not_cut() {
        let (got_tx, got) = channel();
        let (link, rx) = up(fake(move |mut s| {
            let filler = "x".repeat(900_000);
            for i in 1..=30 {
                s.send(&Server::signed(&format!("zz {filler}"))); // 知らない種類＝読み飛ばす
                s.send(&Server::signed(&format!("answer {i} 1 ok")));
            }
            while let Some(c) = s.cmd() {
                let _ = got_tx.send(c);
            }
        }));
        for i in 1..=30 {
            assert_eq!(answer(&rx), i);
            assert!(link.send(&format!("front c{i}")), "受けている間も送れる");
        }
        for i in 1..=30 {
            assert_eq!(got.recv_timeout(Duration::from_secs(5)).expect("命令が届かない"), format!("front c{i}"));
        }
        assert_eq!(link.state(), State::Up);
        drop(link);
    }

    #[test]
    fn the_thread_ends_when_we_close_or_the_peer_closes() {
        // こちらが閉じる（間隔は既定）
        let (_end, end) = channel::<()>();
        let mut cfg = fake(move |_s| {
            let _ = end.recv_timeout(LONG);
        });
        cfg.timing = Timing::default();
        let (link, _rx) = up(cfg);
        let t = Instant::now();
        link.stop();
        assert!(t.elapsed() < Duration::from_secs(1), "閉じるのが遅い: {:?}", t.elapsed());
        // 相手が閉じる（見回りが遠くてもすぐ分かる）
        let (close, closed) = channel::<()>();
        let (link, rx) = up(fake(move |s| {
            let _ = closed.recv_timeout(LONG);
            drop(s);
        }));
        std::thread::sleep(Duration::from_millis(100));
        let t = Instant::now();
        close.send(()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Event::State(State::Down)));
        assert!(t.elapsed() < Duration::from_secs(1), "切れに気づくのが遅い: {:?}", t.elapsed());
        link.stop();
    }

    /// 大きいファイルの送りの途中でサーバーから大きい流れ（`oget` の `odat`）が来ても、切れずに両方が最後まで届く。
    /// 偽のサーバーは本物と同じく読みと送りが同じスレッド＝送りが詰まっている間は読まない。こちらが書きで止まって読まないと、互いに待って切れる。
    /// 続けて届く間の recv の失敗（os error 997）の再発は、この試験では見ていない（確率で起きる物）。
    #[test]
    fn a_big_upload_and_a_big_download_at_once_both_arrive() {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
        use base64::Engine;
        const OID: &str = "0123456789ab";
        const EVERY: usize = 600; // この行数を受けるたびに流れを送る
        let noise = |n: usize, seed: u32| (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761).wrapping_add(seed) >> 13) as u8).collect::<Vec<u8>>();
        let up_data = Arc::new(noise(20 << 20, 1));
        let down_data = Arc::new(noise(6 << 20, 7));
        let (got_tx, got) = channel();
        let src = down_data.clone();
        let mut cfg = fake(move |mut s| {
            let burst: String = src
                .chunks(proto::FILE_CHUNK)
                .enumerate()
                .map(|(i, c)| Server::signed(&format!("odat {OID} {} {}", i * proto::FILE_CHUNK, B64.encode(c))))
                .collect();
            let (mut file, mut lines, mut bursts) = (Vec::new(), 0usize, 0usize);
            while let Some(c) = s.cmd() {
                let p: Vec<&str> = c.split(' ').collect();
                match p[0] {
                    "fdat" => {
                        assert_eq!(p[2].parse::<usize>().unwrap(), file.len(), "順番が崩れた");
                        file.extend(B64.decode(p[3]).unwrap());
                        lines += 1;
                        if lines % EVERY == 0 {
                            s.send(&burst);
                            bursts += 1;
                        }
                    }
                    "fend" => break,
                    _ => {}
                }
            }
            s.send(&Server::signed("answer 1 1 ok"));
            let _ = got_tx.send((file, bursts));
            while s.cmd().is_some() {}
        });
        // 持ち時間・間隔は本番の値。idle だけ長く（重い台ではサーバーの担当が 5 秒黙る事があり、それはこの試験の見る物でない）
        cfg.timing = Timing { idle: LONG, ..Timing::default() };
        let (link, rx) = up(cfg);
        let (mut off, mut ended, mut down, mut done) = (0usize, false, 0usize, false);
        let t = Instant::now();
        while !done {
            assert!(t.elapsed() < Duration::from_secs(60), "終わらない（送り {off}・受け {down}）");
            let mut idle = true;
            if off < up_data.len() && link.backlog() < 96 {
                assert!(link.send(&proto::cmd_fdat(1, &up_data, off).unwrap()), "送りの途中で切れた（送り {off}・受け {down}）");
                off += proto::FILE_CHUNK;
                idle = false;
            } else if off >= up_data.len() && !ended {
                ended = link.send(&proto::cmd_fend(1, &up_data));
            }
            while let Ok(e) = rx.try_recv() {
                idle = false;
                match e {
                    Event::Msg(Msg::ObjData { off: at, data, .. }) => {
                        let at = at as usize;
                        assert_eq!(at, down % down_data.len(), "受けの順番が崩れた");
                        assert!(data == down_data[at..at + data.len()], "受けの中身が違う（{at}）");
                        down += data.len();
                    }
                    Event::Msg(Msg::Answer { .. }) => done = true,
                    Event::State(s) => panic!("切れた: {s:?}（送り {off}・受け {down}・{:?}）", t.elapsed()),
                    _ => {}
                }
            }
            if idle {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let (file, bursts) = got.recv_timeout(Duration::from_secs(10)).expect("受け口が受け終わらない");
        assert!(file == *up_data, "送りの中身が違う（{} バイト）", file.len());
        assert!(bursts >= 5, "送りの途中に流れが来ていない: {bursts}");
        assert_eq!(down, bursts * down_data.len(), "流れが最後まで届いていない");
        drop(link);
    }

    /// 詰まりの試験の持ち時間（`STUCK_RECEIVING` 倍で 5 秒）。
    const STALL: Duration = Duration::from_millis(500);

    /// 詰まりの試験の偽のサーバー: 見回りは本番の値・持ち時間だけ短い。
    fn stalling(then: impl FnOnce(Server) + Send + 'static) -> (Link, Receiver<Event>) {
        let mut cfg = fake(then);
        cfg.timing.poll = Timing::default().poll;
        cfg.timing.handshake = STALL;
        up(cfg)
    }

    /// 大きい命令を 1 つ渡す（スレッドが取り出さない間は増やさない）。
    fn feed(link: &Link, big: &str) -> bool {
        if link.backlog() < 64 {
            return link.send(big);
        }
        std::thread::sleep(Duration::from_millis(1));
        false
    }

    /// 少しずつ読む相手: 詰まりは持ち時間より長く続くが、書きは進む＝切らない（相手は黙っている＝届く物では守られない）。
    #[test]
    fn a_slow_reader_that_keeps_making_progress_is_not_cut() {
        const LINES: usize = 1500; // 約 12 MB
        let (link, rx) = stalling(|mut s| {
            let mut chunk = vec![0u8; 16 * 1024];
            let (mut since, mut lines) = (0usize, 0usize);
            while lines <= LINES {
                let Ok(n @ 1..) = s.tls.read(&mut chunk) else { return };
                lines += chunk[..n].iter().filter(|b| **b == b'\n').count();
                since += n;
                // 少しずつ（空きが 1 回の書き（64 行）に届かない量＝詰まったまま進む）
                if since >= 128 * 1024 {
                    since = 0;
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
            s.send(&Server::signed("answer 1 1 ok"));
            while s.cmd().is_some() {}
        });
        // 先に全部積む（スレッドの手元が途中で空にならない）
        let big = "a".repeat(8000);
        let t = Instant::now();
        for _ in 0..LINES {
            assert!(link.send(&big));
        }
        assert!(link.send("front done"));
        while link.backlog() > 0 {
            assert_eq!(link.state(), State::Up, "進んでいるのに切った（残り {} 行・{:?}）", link.backlog(), t.elapsed());
            assert!(t.elapsed() < Duration::from_secs(30), "終わらない");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(answer(&rx), 1);
        assert!(t.elapsed() > STALL * 3, "詰まりが短すぎて確かめになっていない: {:?}", t.elapsed());
    }

    /// 持ち時間より長く読まないが、送り続ける相手（大きい流れを送っているサーバー）: 切らない。読み始めれば送りも終わる。
    #[test]
    fn a_busy_sender_that_does_not_read_for_a_while_is_not_cut() {
        let (link, rx) = stalling(|mut s| {
            let t = Instant::now();
            while t.elapsed() < STALL * 4 {
                s.send(&Server::signed("answer 2 1 ok"));
                std::thread::sleep(Duration::from_millis(50));
            }
            while s.cmd().is_some_and(|c| c != "front done") {}
            s.send(&Server::signed("answer 1 1 ok"));
            while s.cmd().is_some() {}
        });
        let big = "a".repeat(8000);
        let t = Instant::now();
        while t.elapsed() < STALL * 3 {
            assert_eq!(link.state(), State::Up, "届き続けているのに切った: {:?}", t.elapsed());
            feed(&link, &big);
        }
        assert!(link.backlog() > 0, "詰まっていない＝確かめになっていない");
        while !link.send("front done") {
            assert_eq!(link.state(), State::Up);
        }
        while answer(&rx) != 1 {}
        assert_eq!(link.state(), State::Up);
    }

    /// 送り続けるが読まないままの相手: 持ち時間の `STUCK_RECEIVING` 倍で切る。
    #[test]
    fn a_sender_that_never_reads_is_cut_in_the_end() {
        let (link, _rx) = stalling(|mut s| {
            let line = Server::signed("answer 2 1 ok");
            while s.tls.write_all(line.as_bytes()).and_then(|()| s.tls.flush()).is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let big = "a".repeat(8000);
        let t = Instant::now();
        let limit = STALL * STUCK_RECEIVING;
        while link.state() == State::Up {
            assert!(t.elapsed() < limit + Duration::from_secs(5), "書きが進まない相手を切らない");
            feed(&link, &big);
        }
        assert!(t.elapsed() >= limit, "早すぎる: {:?}", t.elapsed());
    }

    /// 大きい送りの途中で相手が読まなくなったら、書きの持ち時間（握手と同じ長さ＝約 3 秒）で切る。詰まっている間は空回りしない。
    #[test]
    fn a_peer_that_stops_reading_still_fails_the_write() {
        let (_end, end) = channel::<()>();
        let mut cfg = fake(move |_s| {
            let _ = end.recv_timeout(LONG);
        });
        cfg.timing.poll = Timing::default().poll;
        let turns = cfg.turns.clone();
        let (link, rx) = up(cfg);
        let big = "a".repeat(8000);
        let t = Instant::now();
        while link.state() == State::Up {
            assert!(t.elapsed() < Duration::from_secs(20), "読まない相手に書き続けている");
            if link.backlog() < 64 {
                link.send(&big);
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let held = t.elapsed();
        assert!(held >= Duration::from_millis(2500) && held <= Duration::from_secs(8), "切れるまで {held:?}");
        let n = turns.load(Ordering::Relaxed);
        assert!(n <= 2000, "詰まっている間に空回り: {n} 回");
        eprintln!("読まない相手: 切れるまで {held:?}・輪 {n} 回");
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Event::State(State::Down)));
    }
}
