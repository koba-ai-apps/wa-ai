//! この PC で Tailscale がつながっているか（サーバーの `ts_choice` と同じ考え＝口の名前が Tailscale で、100.64.0.0/10 の住所がある）。
//! Windows の口の一覧を読むだけ（`GetAdaptersAddresses`）: 子の処理を起こさない・外へ通信しない・管理者の権限は要らない・Tailscale の設定は変えない。

use std::net::Ipv4Addr;

/// 口 1 つ（名前・動いているか・IPv4 の住所）。
pub type Adapter = (String, bool, Vec<Ipv4Addr>);

/// 口の一覧から決める。100.64.0.0/10 は携帯や衛星の共有の帯でもある＝口の名前が Tailscale の物だけ見る。
pub fn ready(adapters: &[Adapter]) -> bool {
    adapters.iter().any(|(name, up, ips)| {
        *up && name.to_lowercase().contains("tailscale") && ips.iter().any(|ip| matches!(ip.octets(), [100, b, _, _] if (64..128).contains(&b)))
    })
}

/// 今の様子。分からなければ「つながっていない」。
pub fn connected() -> bool {
    ready(&adapters())
}

#[cfg(windows)]
fn adapters() -> Vec<Adapter> {
    use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::{GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH};
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    let mut size: u32 = 16 * 1024;
    // 大きさが足りない時は、OS が言った大きさで取り直す
    for _ in 0..3 {
        let mut buf = vec![0u64; (size as usize).div_ceil(8)]; // 構造体の境目（8 バイト）にそろえる
        let first = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `first` は `size` バイト以上の書ける所。返った連なりは `buf` の中を指し、`buf` はこの回の終わりまで生きる。
        unsafe {
            let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
            let rc = GetAdaptersAddresses(u32::from(AF_INET.0), flags, None, Some(first), &mut size);
            if rc == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if rc != NO_ERROR.0 {
                break;
            }
            let mut out = Vec::new();
            let mut p = first;
            while let Some(a) = p.as_ref() {
                let mut ips = Vec::new();
                let mut u = a.FirstUnicastAddress;
                while let Some(one) = u.as_ref() {
                    if let Some(sa) = one.Address.lpSockaddr.as_ref().filter(|s| s.sa_family == AF_INET) {
                        let b = (*std::ptr::from_ref(sa).cast::<SOCKADDR_IN>()).sin_addr.S_un.S_un_b;
                        ips.push(Ipv4Addr::new(b.s_b1, b.s_b2, b.s_b3, b.s_b4));
                    }
                    u = one.Next;
                }
                out.push((a.FriendlyName.to_string().unwrap_or_default(), a.OperStatus == IfOperStatusUp, ips));
                p = a.Next;
            }
            return out;
        }
    }
    Vec::new()
}

#[cfg(not(windows))]
fn adapters() -> Vec<Adapter> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(name: &str, up: bool, ip: [u8; 4]) -> Adapter {
        (name.to_owned(), up, vec![Ipv4Addr::from(ip)])
    }

    #[test]
    fn only_a_live_tailscale_adapter_with_a_tailnet_address_counts() {
        assert!(ready(&[a("Wi-Fi", true, [10, 0, 0, 2]), a("Tailscale", true, [100, 101, 2, 3])]));
        assert!(ready(&[a("tailscale0", true, [100, 64, 0, 1])]));
        assert!(!ready(&[a("Tailscale", false, [100, 101, 2, 3])]), "切れている");
        assert!(!ready(&[a("Tailscale", true, [169, 254, 1, 1])]), "ログインしていない");
        assert!(!ready(&[a("Wi-Fi", true, [100, 101, 2, 3])]), "携帯などの共有の帯は数えない");
        assert!(!ready(&[a("Tailscale", true, [100, 128, 0, 1])]) && !ready(&[]));
        let _ = connected(); // この PC の一覧が読めて落ちない
    }
}
