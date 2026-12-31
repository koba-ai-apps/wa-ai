//! つなぎのスレッドの待ち: 「サーバーから届いた」「命令が積まれた（起こす口）」「書けるようになった（書き残しがある時だけ）」「時間切れ」のどれかまで寝る。
//! 時間切れのある recv は使わない（Windows は続けて大きく届く間に os error 997 を返すことがあり、指定の時間どおりにも起きない）。
//! socket は呼ぶ側が待たない形にしておく。ここは待つだけで、読みも書きもしない。
//!
//! 起こす口は 127.0.0.1 の UDP 2 つ（鳴らす側 → 待つ側）。待つ側は鳴らす側にだけ `connect` する＝ほかの送り主の分は OS が捨てる。
//! 中身は使わない。作れない・壊れた時は socket と時間だけで待つ（`max` ごとの見回り）。
//! Windows 以外は起こす口を持たない（`max` ごとの見回り）。

use std::io;
use std::net::{TcpStream, UdpSocket};
use std::time::Duration;

/// 鳴らす側（命令を積むスレッドが持つ）。
pub(crate) struct Ringer(UdpSocket);

/// 待つ側（つなぎのスレッドが持つ）。
pub(crate) struct Bell(UdpSocket);

impl Ringer {
    /// 待っているスレッドを起こす（待たない送り・送れなくても次の見回りで拾う）。
    pub(crate) fn ring(&self) {
        let _ = self.0.send(&[0]);
    }
}

/// 起こす口を作る。
#[cfg(windows)]
pub(crate) fn bell() -> io::Result<(Ringer, Bell)> {
    use std::net::Ipv4Addr;
    let bell = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    let ringer = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    ringer.connect(bell.local_addr()?)?;
    bell.connect(ringer.local_addr()?)?;
    bell.set_nonblocking(true)?;
    ringer.set_nonblocking(true)?;
    Ok((Ringer(ringer), Bell(bell)))
}

#[cfg(not(windows))]
pub(crate) fn bell() -> io::Result<(Ringer, Bell)> {
    Err(io::ErrorKind::Unsupported.into())
}

/// `sock` に届くか（`write` なら書けるようになるか）、起こされるか、`max` が過ぎるまで寝る。起こす口が壊れていたら `bell` を空にする。
#[cfg(windows)]
pub(crate) fn wait(sock: &TcpStream, bell: &mut Option<Bell>, max: Duration, write: bool) {
    use std::os::windows::io::{AsRawSocket, RawSocket};
    use windows::Win32::Networking::WinSock::{POLLERR, POLLHUP, POLLNVAL, POLLRDNORM, POLLWRNORM, SOCKET, WSAPOLLFD, WSAPoll};
    let fd = |s: RawSocket| WSAPOLLFD { fd: SOCKET(s as usize), events: POLLRDNORM, revents: Default::default() };
    let mut fds = [fd(sock.as_raw_socket()), fd(bell.as_ref().map_or(0, |b| b.0.as_raw_socket()))];
    if write {
        fds[0].events |= POLLWRNORM;
    }
    let n = if bell.is_some() { 2 } else { 1 };
    let ms = max.as_millis().clamp(1, i32::MAX as u128) as i32;
    // SAFETY: 配列の頭の `n` 個は生きている socket で、`n` は配列の長さ以下。
    if unsafe { WSAPoll(fds.as_mut_ptr(), n, ms) } < 0 {
        std::thread::sleep(max); // 待てない＝周期の見回り（空回りさせない）
        return;
    }
    let got = fds[1].revents;
    if let Some(b) = bell
        && got.0 != 0
        && ((got & (POLLERR | POLLHUP | POLLNVAL)).0 != 0 || !b.drain())
    {
        *bell = None;
    }
}

/// 起こす口は無い: 届くか `max` まで（覗くだけの待つ読み）。書けるようになるのは std では待てない＝書き残しがある間は短く寝て試し直す。
#[cfg(not(windows))]
pub(crate) fn wait(sock: &TcpStream, _bell: &mut Option<Bell>, max: Duration, write: bool) {
    let max = if write { max.min(Duration::from_millis(10)) } else { max };
    if sock.set_nonblocking(false).is_ok() && sock.set_read_timeout(Some(max)).is_ok() {
        let _ = sock.peek(&mut [0u8]);
    } else {
        std::thread::sleep(max);
    }
    let _ = sock.set_nonblocking(true);
}

/// 1 回の起きで捨てる数の上限（鳴らし続けられても抜ける）。
#[cfg(windows)]
const DRAIN: usize = 64;

#[cfg(windows)]
impl Bell {
    /// 鳴らされた分を捨てる（中身は見ない）。偽＝壊れた。
    fn drain(&self) -> bool {
        let mut b = [0u8; 8];
        for _ in 0..DRAIN {
            if let Err(e) = self.0.recv(&mut b) {
                return e.kind() == io::ErrorKind::WouldBlock;
            }
        }
        true
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Instant;

    /// 何も届かない socket（相手の端は返す＝閉じない）。
    fn quiet() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (b, _) = l.accept().unwrap();
        a.set_nonblocking(true).unwrap();
        (a, b)
    }

    fn took(sock: &TcpStream, bell: &mut Option<Bell>, max: Duration) -> Duration {
        let t = Instant::now();
        wait(sock, bell, max, false);
        t.elapsed()
    }

    #[test]
    fn ringing_ends_the_wait_and_is_consumed() {
        let (sock, _peer) = quiet();
        let (ringer, b) = bell().unwrap();
        let mut b = Some(b);
        for _ in 0..1000 {
            ringer.ring(); // 溜まっても害は無い
        }
        assert!(took(&sock, &mut b, Duration::from_secs(5)) < Duration::from_secs(1), "鳴っていれば待たない");
        while took(&sock, &mut b, Duration::from_millis(20)) < Duration::from_millis(10) {}
        assert!(took(&sock, &mut b, Duration::from_millis(200)) >= Duration::from_millis(150), "捨てた後は時間まで待つ");
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                ringer.ring();
            });
            let d = took(&sock, &mut b, Duration::from_secs(5));
            assert!(d >= Duration::from_millis(50) && d < Duration::from_secs(1), "寝ている間に起こす: {d:?}");
        });
        assert!(b.is_some());
    }

    #[test]
    fn datagrams_from_others_do_not_wake() {
        let (sock, _peer) = quiet();
        let (_ringer, b) = bell().unwrap();
        let to = b.0.local_addr().unwrap();
        let mut b = Some(b);
        let other = UdpSocket::bind("127.0.0.1:0").unwrap();
        for _ in 0..500 {
            other.send_to(b"wake", to).unwrap();
        }
        assert!(took(&sock, &mut b, Duration::from_millis(200)) >= Duration::from_millis(150), "ほかの送り主では起きない");
        assert!(b.is_some());
    }

    #[test]
    fn a_broken_bell_is_dropped_and_the_wait_still_times_out() {
        let (sock, _peer) = quiet();
        let (ringer, b) = bell().unwrap();
        let mut b = Some(b);
        ringer.0.send(&[0u8; 64]).unwrap(); // 受け皿より大きい＝recv が失敗する（壊れた口の代わり）
        wait(&sock, &mut b, Duration::from_secs(1), false);
        assert!(b.is_none(), "壊れた口は外す");
        assert!(took(&sock, &mut b, Duration::from_millis(200)) >= Duration::from_millis(150), "以後は時間で回る");
    }

    #[test]
    fn a_full_socket_is_waited_for_until_it_can_be_written() {
        let (mut sock, mut peer) = quiet();
        let t = Instant::now();
        wait(&sock, &mut None, Duration::from_secs(5), true);
        assert!(t.elapsed() < Duration::from_secs(1), "書ける時は待たない");
        // 相手が読まないので詰まる。受け皿は後から広がる事がある＝間を置いて書き足しても書けないのを確かめてから測る
        let chunk = [0u8; 64 * 1024];
        let filling = Instant::now();
        loop {
            while std::io::Write::write(&mut sock, &chunk).is_ok() {}
            std::thread::sleep(Duration::from_millis(100));
            if std::io::Write::write(&mut sock, &chunk).is_err() {
                break;
            }
            assert!(filling.elapsed() < Duration::from_secs(10), "詰まらない");
        }
        let t = Instant::now();
        wait(&sock, &mut None, Duration::from_millis(200), true);
        assert!(t.elapsed() >= Duration::from_millis(150), "詰まっている間は時間まで寝る: {:?}", t.elapsed());
        peer.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        let mut got = vec![0u8; 64 * 1024];
        while matches!(std::io::Read::read(&mut peer, &mut got), Ok(n) if n > 0) {}
        let t = Instant::now();
        wait(&sock, &mut None, Duration::from_secs(5), true);
        assert!(t.elapsed() < Duration::from_secs(1), "空いたら起きる");
    }

    #[test]
    fn data_on_the_socket_ends_the_wait() {
        let (sock, mut peer) = quiet();
        std::io::Write::write_all(&mut peer, b"x").unwrap();
        assert!(took(&sock, &mut None, Duration::from_secs(5)) < Duration::from_secs(1));
    }
}
