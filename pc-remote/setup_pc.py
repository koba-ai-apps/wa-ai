"""2台目からの PC（PC・PC など）にサーバーを入れる。管理者で1回（何度打っても同じ形）。

入れる PC の管理者の PowerShell で打つか、ssh のつながるどの PC からでも 利用者の手で（PC ごとに1行・ssh の先は管理者の権限で動く。README「他の PC にサーバーを入れる」）:
  ssh <台> "<python> <リポジトリ>/pc-remote/setup_pc.py"
  ssh <台> "<python> <リポジトリ>/pc-remote/setup_pc.py --prefix <網B>."
  入れてある PC の防火壁だけ入れ直す＝ … setup_pc.py --firewall-only（スマホの住所は要らない・--phones は受けるが使わない）

すること（順に）:
  1. 防火壁「pc-remote Tailscale」: サーバーの口 18777・相手は 100.64.0.0/10・Tailscale の口だけ・pythonw だけ。
     「pc-remote Wi-Fi」: 相手は複数の拠点の LAN（<網A>.0/24・<網B>.0/24・スマホごとの住所でない）・
     プライベートの網だけ・pythonw だけ。同じ名前の規則は新しい物を入れてから古い物を消す。
     サーバーを起こす前に入れる＝Windows の「アクセスを許可する」のウィンドウを出さない（PC は 利用者 が使っていることがある）。
  2. 証明書（無ければ作る・EC P-256・秘密の鍵はこの PC から出ない）。
  3. 網の印（wifi-here --save・--prefix で自宅の網 <網B>.）。その網に居なければ知らせて続ける（Tailscale の口だけで使える）。
  4. 予定作業「pc-remote」（ログオンの時に pythonw でサーバー・make_task.py）を入れ、止めてから今すぐ起こす。
--dry-run: 何も変えず、することと見つけた値だけ出す（管理者でなくてよい）。
鍵の受け渡し（連携）はこの後に: ふだんは QR（pc_remote.py pair-qr）か USB の自動登録（config の usb_autopair）で足りる。
命令で渡すならスマホを USB に挿した PC で（pair-export | pair-import → pair-commit）。
"""
import argparse
import ctypes
import ipaddress
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import pc_remote as pr  # noqa: E402
import pcr_defaults  # noqa: E402

RULE_TS, RULE_LAN = "pc-remote Tailscale", "pc-remote Wi-Fi"


def rule_names():
    """防火壁の規則の名前。公開版は Windows の「許可されたアプリ」の画面に出るので Wa-Ai の名前（前の版の名前の規則は入れ替える）。"""
    return pcr_defaults.FW_RULES_PUBLIC if pr.public_lan() else (RULE_TS, RULE_LAN)
TASK = pcr_defaults.TASK_NAME   # 段1b-1: 自分用は pc-remote


def is_admin():
    try:
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except (AttributeError, OSError):
        return False


def phones_arg(s):
    """スマホの住所の並び（"a,b"）。私的な IPv4 の1つずつだけ（範囲・任意・記号は断る＝打ち間違いで口を広く開けない）。"""
    out = []
    for p in (s or "").split(","):
        p = p.strip()
        if not p:
            continue
        try:
            a = ipaddress.IPv4Address(p)
        except ValueError:
            raise SystemExit("--phones は a.b.c.d の形の住所を , で並べる（範囲・any は入れない）: %r" % p) from None
        if not a.is_private or a.is_loopback or a.is_unspecified or str(a) != p:
            raise SystemExit("--phones は覚えた網の電話の住所だけ: %r" % p)
        if p not in out:
            out.append(p)
    return out


PATH_OK = re.compile(r"[A-Za-z]:[\\/][^'‘’‚‛\"`$;&|<>\r\n]*pythonw\.exe", re.I)
BAD_CHARS = re.compile(r"['‘’‚‛\"`$;&|<>\r\n]")   # 入れた exe の道にも同じ禁止字（PowerShell の単一引用符を破らせない）


def _replace_rule(name, new_args):
    """規則を入れ替える PowerShell の行（新しい物を仮の名前で入れてから古い物を消し、名前を替える＝途中で落ちても古い規則は残る）。"""
    tmp = name + " (new)"
    return [
        "Remove-NetFirewallRule -DisplayName '%s' -ErrorAction SilentlyContinue" % tmp,
        "New-NetFirewallRule -DisplayName '%s' %s | Out-Null" % (tmp, new_args),
        "Remove-NetFirewallRule -DisplayName '%s' -ErrorAction SilentlyContinue" % name,
        "Set-NetFirewallRule -DisplayName '%s' -NewDisplayName '%s'" % (tmp, name),
    ]


def lan_subnets():
    """網の道の規則の相手＝複数の拠点の LAN（サーバーの wifi_prefixes の /24・公開のビルドは覚えた網だけ）。無ければ ""。"""
    return ",".join(p + "0/24" for p in pr.wifi_prefixes())


def firewall_script(pythonw, port=pr.PORT):
    """防火壁の PowerShell。pythonw の道は単一引用符で包む（引用符・記号の入った道は断る）。
    「pc-remote Wi-Fi」の相手はスマホごとの住所でなく複数の拠点の LAN（<網A>.0/24・
    <網B>.0/24）・プライベートの網だけ・pythonw だけ（スマホの住所が DHCP で変わっても打ち替えない・誰かは鍵と TLS で確かめる）。
    出力は英字の印だけ（PowerShell の出力の字の形を気にしない）: rule:<名前>・skip-ts（Tailscale の口が無い）・skip-lan（覚えた網が無い）。
    覚えた網が無い時は LAN の規則を作らず、前の規則（同じ名前）を消す（相手が空の規則は作れない・前の広い規則も残さない）。"""
    # 入れたサーバー（C:\Program Files\pc-remote\pc-remote.exe ちょうど）も許す（任意の exe は許さない）
    if not (PATH_OK.fullmatch(pythonw) or (pr.is_installed_exe(pythonw) and BAD_CHARS.search(pythonw) is None)):
        raise SystemExit("pythonw の道が変です: %s" % pythonw)
    prog = pythonw.replace("/", "\\")   # 防火壁の -Program は Windows の道の書き方で比べる
    ts_args = ("-Direction Inbound -Protocol TCP -LocalPort %d -RemoteAddress 100.64.0.0/10 -InterfaceAlias Tailscale "
               "-Program '%s' -Action Allow -Profile Any" % (port, prog))
    ts_name, lan_name = rule_names()
    lines = ["$ErrorActionPreference = 'Stop'",
             "if (Get-NetAdapter -Name 'Tailscale' -ErrorAction SilentlyContinue) {"]
    lines += ["  " + l for l in _replace_rule(ts_name, ts_args)]
    if pr.public_lan():   # 前の版の名前の規則（Tailscale の口がある時は新しい名前に入れ替わった）
        lines.append("  Remove-NetFirewallRule -DisplayName '%s' -ErrorAction SilentlyContinue" % RULE_TS)
    lines += ["} else { 'skip-ts' }"]
    nets = lan_subnets()
    if nets:
        lan_args = ("-Direction Inbound -Protocol TCP -LocalPort %d -RemoteAddress %s -Profile Private -Program '%s' -Action Allow"
                    % (port, nets, prog))
        lines += _replace_rule(lan_name, lan_args)
    else:   # 消せなければ止まる（管でつないだ Remove の失敗は Stop）
        lines += ["Get-NetFirewallRule -DisplayName '%s' -ErrorAction SilentlyContinue | Remove-NetFirewallRule" % n
                  for n in (lan_name, lan_name + " (new)")]
        lines.append("'skip-lan'")
    if pr.public_lan():
        lines.append("Remove-NetFirewallRule -DisplayName '%s' -ErrorAction SilentlyContinue" % RULE_LAN)
    if pr.public_lan() and pr.is_installed_exe(pythonw):
        # この exe ちょうどを指す、自分の名前でない受信の規則（Windows の「許可しますか」で出来た広い許可・拒否）を消す。よその規則は触らない
        lines.append("Get-NetFirewallApplicationFilter -Program '%s' -ErrorAction SilentlyContinue | Get-NetFirewallRule | "
                     "Where-Object { $_.Direction -eq 'Inbound' -and $_.DisplayName -ne '%s' -and $_.DisplayName -ne '%s' -and $_.DisplayName -ne '%s' } | "
                     "ForEach-Object { 'other:' + $_.DisplayName; $_ | Remove-NetFirewallRule }" % (prog, ts_name, lan_name, RULE_TS))
    lines.append("Get-NetFirewallRule -DisplayName '%s' -ErrorAction SilentlyContinue | ForEach-Object { 'rule:' + $_.DisplayName }"
                 % ("Wa-Ai*" if pr.public_lan() else "pc-remote*"))
    script = "\n".join(lines)
    return pr.system_modules_only(script) if pr.public_lan() else script


def describe_firewall(stdout):
    """PowerShell の印を日本語の1行へ。"""
    rules, notes = [], []
    others = sum(1 for l in (stdout or "").splitlines() if l.strip().startswith("other:"))
    if others:
        notes.append("この exe の他の規則を %d 本消した" % others)
    for l in (stdout or "").splitlines():
        l = l.strip()
        if l.startswith("rule:"):
            rules.append(l[5:])
        elif l == "skip-ts":
            notes.append("Tailscale の口が無い＝Tailscale の規則は入れない（前の規則はそのまま）")
        elif l == "skip-lan":
            notes.append("登録したネットワークが無い＝Wi-Fi の許可は入れない（前の許可は消した）")
    return "・".join(rules or ["規則なし"]) + ("（" + "・".join(notes) + "）" if notes else "")


def main(argv=None, runner=subprocess.run, out=print):
    ap = argparse.ArgumentParser(description="2台目からの PC に受け口を入れる（管理者で1回）")
    ap.add_argument("--phones", default="", help="1.36 から使わない（網の道の相手は覚えた網の LAN 全体・古い命令が落ちないよう受けるだけ）")
    ap.add_argument("--prefix", choices=None if pr.public_lan() else pr.WIFI_PREFIXES, help="この PC の網の頭（既定は設定の最初の網・もう一方の網はそちらの頭を指す）")
    ap.add_argument("--firewall-only", action="store_true", help="1.36: 防火壁の規則だけ入れ直す（証明書・網の印・予定作業は触らない）")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args(argv)
    phones_arg(a.phones)   # 形だけ確かめる（使わない）
    pythonw = os.path.join(os.path.dirname(os.path.abspath(sys.executable)), "pythonw.exe")
    user = "%s\\%s" % (os.environ.get("COMPUTERNAME", ""), os.environ.get("USERNAME", ""))   # ssh の先は USERDOMAIN が WORKGROUP になる
    out("PC: %s・利用者 %s・pythonw %s・受け口 %s" % (os.environ.get("COMPUTERNAME", "?"), user, pythonw, HERE))
    out("網の道の相手: %sの LAN（%s）・電話の住所は問わない（鍵と TLS で確かめる）%s" % (
        pr.site_names_text(), lan_subnets() or "まだ無い", "・--phones は 1.36 から使いません" if a.phones else ""))
    script = firewall_script(pythonw)
    if a.dry_run:
        out("--dry-run: 何も変えません。防火壁の PowerShell:\n" + script)
        out("網の印: wifi-here --save%s・予定作業: make_task.py %s %s・schtasks /end → /run" % (
            " --prefix " + a.prefix if a.prefix else "", pythonw, user))
        return 0
    if not is_admin():
        raise SystemExit("管理者の権限がありません（ssh で打つか、管理者の PowerShell で）")
    if not os.path.isfile(pythonw):
        raise SystemExit("pythonw がありません: %s" % pythonw)
    # 1. 防火壁（サーバーを起こす前）
    r = runner(["powershell", "-NoProfile", "-NonInteractive", "-Command", script], capture_output=True, text=True,
               encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise SystemExit("防火壁を入れられませんでした: %s" % pr.mask_secrets((r.stdout or "") + (r.stderr or ""))[:400])
    out("1. 防火壁: " + describe_firewall(r.stdout))
    if a.firewall_only:
        out("--firewall-only: ここまで（受け口の起こし直しは要らない＝防火壁は待っている口にすぐ効く）")
        return 0
    # 2. 証明書
    pin = pr.ensure_cert()
    out("2. 証明書: あり（値の頭 %s…・秘密の鍵はこの PC の %s）" % (pin[:16], pr.cert_paths()[1]))
    # 3. 網の印
    warn = []
    try:
        # 網の一覧は出さず、★の注意（網の種類がプライベートでない＝口を開けない）だけは出す
        picked = pr.wifi_here(True, prefix=a.prefix, out=lambda s: warn.append(s) if s.startswith("★") else None)
        out("3. 網の印: 覚えました（%s）%s" % (a.prefix or pr.WIFI_PREFIX or picked.get("name"), "".join("\n   " + w for w in warn)))
        if pr.public_lan():   # 公開のビルドは覚えた網が防火壁の相手＝覚えた後に入れ直す
            r = runner(["powershell", "-NoProfile", "-NonInteractive", "-Command", firewall_script(pythonw)], capture_output=True, text=True,
                       encoding="utf-8", errors="replace")
            out("   防火壁: " + (describe_firewall(r.stdout) if r.returncode == 0 else "入れ直せませんでした（--firewall-only で打ち直す）"))
    except SystemExit as e:
        out("3. 網の印: 覚えられませんでした（%s）＝Tailscale の口だけで使えます" % e)
    # 4. 予定作業（ログオンの時にサーバー）→ 止めて今すぐ起こす
    import make_task
    rc = make_task.main([pythonw, user])
    if rc:
        raise SystemExit("予定作業を入れられませんでした（schtasks %s）" % rc)
    runner(["schtasks", "/end", "/tn", TASK], capture_output=True, text=True)
    r = runner(["schtasks", "/run", "/tn", TASK], capture_output=True, text=True, encoding="cp932", errors="replace")
    out("4. 予定作業: 入れて起こしました" if r.returncode == 0 else "4. 予定作業: 入れましたが起こせませんでした（ログオンし直すと動きます）")
    out("次: 鍵を渡す（ふだんはこの PC の pair-qr の QR を電話で読むか、USB の自動登録で足ります。"
        "命令なら電話を USB に挿した PC で pair-export | pair-import → pair-commit・README「他の PC に受け口を入れる」）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
