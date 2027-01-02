# -*- coding: utf-8 -*-
"""インストーラー（Inno Setup・installer/pc-remote.iss）が呼ぶ入れる・外す手順（pc-remote-cmd.exe setup｜unsetup｜stop）。

setup（入れた後・管理者）:
  1. 古いサーバーを止める（予定作業を切る→止める→入れた所の exe と pythonw の pc_remote.py serve（口 18777 の物）を止める）
  2. 防火壁 2 本を同じ名前で入れ替え（-Program＝入れた pc-remote.exe）
  3. 予定作業「pc-remote」を同じ名前で上書き（Command＝pc-remote.exe・Arguments＝serve・利用者は今の予定作業の人を引き継ぐ）＝古い python の物は消える
  4. screencap.exe・chooser.exe を入れた所の bin へ組む（管理者だけが書ける所）
  5. 起こし、30 秒の内に 127.0.0.1:18777 を入れた pc-remote.exe が取ったかを確かめる（取れなければ終わりのコード 3）
  失敗で抜ける時も予定作業は有効に戻す。<置き場>（鍵・証明書・記録・config）には触らない＝スマホの連携はそのまま。
  公開のビルド（--ask-network は画面のある時だけ iss が付ける）は、置き場の権限を本人・SYSTEM・Administrators だけにし、
  覚えた網が無ければ今の網を使うかを聞く。置き場は別の管理者の名前で昇格してもサーバーを動かす利用者の物。
stop（入れ替えの前・PrepareToInstall）: 1 だけ（予定作業は切ったまま＝5 分ごとの起動が入れ替え中に古い物を起こさない）。
  止め切れなければ終わりのコード 1＝Inno は何も変えずにやめる。
unsetup（外す時）: 予定作業「pc-remote」がその Command で入れた所を指す時だけ、止めて消す。python の予定作業は止めも切りもしない
  （入れた所の exe だけ止める）。「pc-remote-update」と、-Program が入れた exe の防火壁を消す。
  公開のビルドの --purge（「鍵と記録も消す」）は、サーバーが作る物だけを名指しで消す（置き場は PC 版の設定と同じ所）。
firewall（公開のビルドで網を覚えた後・管理者）: 防火壁の 2 本だけ入れ直す。
use-network（公開のビルド・スタートメニューの近道）: 昇格して、今のネットワークを覚え、防火壁を入れ直し、結果を画面に出す。
命令は System32 の絶対パスで起こす（名前だけだと作業フォルダの偽物を拾う）。
"""
import contextlib
import json
import os
import re
import shutil
import socket
import stat
import subprocess
import sys
import time

import pc_remote as pr
import pcr_defaults
from msg import L

TASK = pcr_defaults.TASK_NAME   # 段1b-1: 自分用は pc-remote（tact-private/defaults.properties の task.name）
TASK_UPDATE = pcr_defaults.TASK_UPDATE   # 自分用は pc-remote-update
NOWIN = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def _run(runner, cmd, **kw):
    return runner(cmd, capture_output=True, creationflags=NOWIN, **kw)


def schtasks(runner, *args):
    return _run(runner, [pr.sys_exe("schtasks")] + list(args))


def _ps(runner, script, timeout=60):
    script = pr.PS_UTF8 + script   # 利用者名・フォルダ名が日本語でも化けないように UTF-8 で出させる
    if pr.public_lan():
        script = pr.system_modules_only(script)
    r =_run(runner, [pr.sys_exe("powershell"), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script],
             text=True, encoding="utf-8", errors="replace", timeout=timeout)
    return r.returncode, (r.stdout or "") + (r.stderr or "")


def _q(s):
    return s.replace("'", "''")


# 止める物: 入れた所の exe（pc-remote.exe・pc-remote-cmd.exe・bin の screencap／chooser・自分は除く）と、
# python のサーバー（with_python の時だけ・コマンドの行に pc_remote.py と serve があり、口 18777 を使う物＝--port の試しは止めない）
PS_STOP = r"""
$ErrorActionPreference = 'SilentlyContinue'
$app = '__APP__\'
$py = __PY__
Get-CimInstance Win32_Process | Where-Object {
  $_.ProcessId -ne $PID -and $_.ProcessId -ne __ME__ -and (
    ($_.ExecutablePath -and $_.ExecutablePath.StartsWith($app, [StringComparison]::OrdinalIgnoreCase) -and
     -not $_.ExecutablePath.StartsWith($app + 'update\', [StringComparison]::OrdinalIgnoreCase) -and $_.Name -notlike 'unins*') -or
    ($py -and ($_.Name -ieq 'pythonw.exe' -or $_.Name -ieq 'python.exe') -and $_.CommandLine -like '*pc_remote.py*' -and
     $_.CommandLine -like '* serve*' -and $_.CommandLine -notlike '*--port*'))
} | ForEach-Object { 'stop:' + $_.ProcessId + ':' + $_.Name; Stop-Process -Id $_.ProcessId -Force }
Start-Sleep -Milliseconds 800
$o = Get-NetTCPConnection -LocalPort __PORT__ -State Listen | Select-Object -First 1
if ($o) { $p = Get-CimInstance Win32_Process -Filter ('ProcessId=' + $o.OwningProcess); 'port:' + $o.OwningProcess + ':' + $p.ExecutablePath }
"""


def stop_script(with_python=True):
    return (PS_STOP.replace("__APP__", _q(pr.install_dir())).replace("__PY__", "$true" if with_python else "$false")
            .replace("__ME__", str(os.getpid())).replace("__PORT__", str(pr.PORT)))


def _kill(runner, out, with_python=True):
    rc, text = _ps(runner, stop_script(with_python))
    stopped = [l for l in text.splitlines() if l.startswith("stop:")]
    held = [l.split(":", 2)[2] for l in text.splitlines() if l.startswith("port:")]
    out("止めた: %d 個%s" % (len(stopped), "（口 %d をまだ %s が持っています）" % (pr.PORT, held[0]) if held else ""))
    return held


def stop(runner=subprocess.run, out=print):
    """予定作業を切って止め、サーバーを止める。→ 口 18777 が空いたか。"""
    schtasks(runner, "/change", "/tn", TASK, "/disable")
    schtasks(runner, "/end", "/tn", TASK)
    return not _kill(runner, out)


PS_TASK = r"""
$t = Get-ScheduledTask -TaskName '__TASK__' -ErrorAction SilentlyContinue
if ($t) { 'cmd:' + $t.Actions[0].Execute; 'user:' + $t.Principal.UserId }
"""


def task_info(runner):
    """今の予定作業「pc-remote」の (Command, 利用者)。無ければ ("", "")。"""
    rc, text = _ps(runner, PS_TASK.replace("__TASK__", _q(TASK)))
    get = lambda k: next((l[len(k):].strip() for l in text.splitlines() if l.startswith(k)), "")   # noqa: E731
    return get("cmd:").strip('"'), get("user:")


PS_PORT_OWNER = r"""
$o = Get-NetTCPConnection -LocalPort __PORT__ -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
if ($o) { 'own:' + (Get-CimInstance Win32_Process -Filter ('ProcessId=' + $o.OwningProcess)).ExecutablePath }
"""


def port_owner(runner):
    rc, text = _ps(runner, PS_PORT_OWNER.replace("__PORT__", str(pr.PORT)))
    return next((l[4:].strip() for l in text.splitlines() if l.startswith("own:")), "")


def wait_port(port=pr.PORT, timeout=30.0, clock=time.monotonic, sleep=time.sleep):
    """127.0.0.1:port が待ち受けになるまで（True）。"""
    end = clock() + timeout
    while clock() < end:
        s = socket.socket()
        s.settimeout(1.0)
        try:
            s.connect(("127.0.0.1", port))
            return True
        except OSError:
            sleep(1.0)
        finally:
            s.close()
    return False


def task_is_highest(runner):
    """今の予定作業が管理者の権限で動く形か → True・False・None（予定作業が無い・読めない）。止めた（切った）作業でも読める。"""
    r = schtasks(runner, "/query", "/tn", TASK, "/xml")
    if r.returncode != 0:
        return None
    raw = r.stdout or b""
    if isinstance(raw, str):
        raw = raw.encode("utf-8", "replace")
    return b"<RunLevel>HighestAvailable</RunLevel>" in raw.replace(b"\0", b"")


def session_user():
    """この処理の画面のセッションにログオンしている。普段の利用者が別の管理者の名前で昇格しても、画面の前の人。
    分からなければ ""（画面の無いセッション・ssh）。"""
    try:
        import ctypes
        from ctypes import wintypes as w
        wts = ctypes.WinDLL("wtsapi32", use_last_error=True)
        wts.WTSQuerySessionInformationW.argtypes = [w.HANDLE, w.DWORD, ctypes.c_int, ctypes.POINTER(ctypes.c_void_p), ctypes.POINTER(w.DWORD)]
        wts.WTSFreeMemory.argtypes = [ctypes.c_void_p]

        def ask(cls):
            buf, n = ctypes.c_void_p(), w.DWORD()
            if not wts.WTSQuerySessionInformationW(None, 0xFFFFFFFF, cls, ctypes.byref(buf), ctypes.byref(n)):   # 今のセッション
                return ""
            try:
                return ctypes.wstring_at(buf) if buf.value else ""
            finally:
                wts.WTSFreeMemory(buf)
        name, dom = ask(5), ask(7)   # WTSUserName・WTSDomainName
    except (AttributeError, OSError, ImportError, ValueError):
        return ""
    return "%s\\%s" % (dom, name) if name and dom else ""


def _task_user(runner, cur_user):
    """予定作業の利用者: 今の予定作業の人を引き継ぐ（別の管理者の名前で昇格して入れても、サーバーの人を替えない）。"""
    if cur_user and "\\" in cur_user:
        return cur_user
    if cur_user:   # Get-ScheduledTask は SID や名前だけを返すことがある
        import make_task
        dom = make_task.default_user().split("\\", 1)[0]
        return "%s\\%s" % (dom, cur_user) if not cur_user.startswith("S-1-") else cur_user
    if pr.env_locked():   # ビルドした公開のビルドは環境変数の USERNAME でなく、画面の前の利用者（無ければ今の利用者の SID）
        got = session_user()
        if got and account_sid(got):
            return got
        if pr.token_sid():
            return pr.token_sid()
    import make_task
    return make_task.default_user()


# ---- 公開のビルド: 置き場（~/.waai）の持ち主と権限・ネットワークを覚える画面

def account_sid(name):
    """利用者の名前（DOM\\名前 か SID）→ SID の字。利用者でない（組など）・分からなければ None。"""
    if not name or not isinstance(name, str):
        return None
    if re.fullmatch(r"S-1-5-21(-[0-9]+){4}|S-1-12-1(-[0-9]+){4}", name):
        return name
    try:
        import ctypes
        from ctypes import wintypes as w
        a, k = ctypes.WinDLL("advapi32", use_last_error=True), ctypes.WinDLL("kernel32", use_last_error=True)
        sid, dom, text = ctypes.create_string_buffer(256), ctypes.create_unicode_buffer(256), ctypes.c_void_p()
        cb, cch, use = w.DWORD(len(sid)), w.DWORD(len(dom)), w.DWORD()
        if not a.LookupAccountNameW(None, name, sid, ctypes.byref(cb), dom, ctypes.byref(cch), ctypes.byref(use)) or use.value != 1:
            return None   # 1＝SidTypeUser
        a.ConvertSidToStringSidW.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
        if not a.ConvertSidToStringSidW(sid, ctypes.byref(text)):
            return None
        try:
            return ctypes.wstring_at(text)
        finally:
            k.LocalFree.argtypes = [ctypes.c_void_p]
            k.LocalFree(text)
    except (AttributeError, OSError, ImportError, ValueError):
        return None


profile_dir = pr.profile_dir   # SID の利用者のホーム（ProfileList）


@contextlib.contextmanager
def user_home(user):
    """公開のビルド: 別の管理者の名前で昇格して打っても、置き場はサーバーを動かす利用者の物にする（中だけ pr.home() を向ける）。
    固めていない時だけは、今ある環境変数 PC_REMOTE_HOME を優先する。"""
    d = None
    if pr.public_lan() and (pr.env_locked() or not os.environ.get("PC_REMOTE_HOME")):
        sid = account_sid(user)
        prof = profile_dir(sid) if sid else None
        if prof:
            d = pcr_defaults.os_data_dir("win32", home=prof)
    if d is None:
        yield
        return
    pr._HOME_FOR.append(d)
    try:
        yield
    finally:
        pr._HOME_FOR.pop()


def receiver_home(runner=subprocess.run):
    """サーバーを動かす利用者（今の予定作業の人・無ければ今の利用者）の置き場へ向ける。"""
    return user_home(_task_user(runner, task_info(runner)[1]))


def final_path(path):
    """path をたどり着いた先の道（リンク・短い名前を解く・Windows）。分からなければ None。"""
    try:
        import ctypes
        from ctypes import wintypes as w
        k = ctypes.WinDLL("kernel32", use_last_error=True)
        k.CreateFileW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, ctypes.c_void_p, w.DWORD, w.DWORD, w.HANDLE]
        k.CreateFileW.restype = w.HANDLE
        k.CloseHandle.argtypes = [w.HANDLE]
        k.GetFinalPathNameByHandleW.argtypes = [w.HANDLE, w.LPWSTR, w.DWORD, w.DWORD]
        h = k.CreateFileW(path, 0x80, 7, None, 3, 0x02000000, None)
        if h in (None, w.HANDLE(-1).value):
            return None
        try:
            buf = ctypes.create_unicode_buffer(32768)
            return os.path.normcase(buf.value) if k.GetFinalPathNameByHandleW(h, buf, len(buf), 0) else None
        finally:
            k.CloseHandle(h)
    except (AttributeError, OSError, ImportError):
        return None


def data_dir_of(sid):
    """sid の利用者の置き場（ホームの .waai）のたどり着いた先の道。分からなければ None。"""
    prof = profile_dir(sid) if sid else None
    top = final_path(prof) if prof else None
    return os.path.join(top.rstrip(os.sep), ".waai") if top else None


def is_reparse(path):
    """ジャンクション・シンボリックリンク（先を追わない）。"""
    st = os.lstat(path)
    return stat.S_ISLNK(st.st_mode) or bool(getattr(st, "st_file_attributes", 0) & 0x400)


class WrongDataDir(OSError):
    """置き場が利用者のホームの .waai でない（よそを指している）。"""


def restrict_tree(root, sid):
    """置き場を締める（restrict_any）。root は sid の利用者のホームの .waai ちょうどだけ（違えば WrongDataDir）。"""
    want = data_dir_of(sid)
    if want is None or final_path(root) != want:
        raise WrongDataDir("置き場が利用者のホームの .waai でない")
    return restrict_any(root, sid)


def restrict_any(root, sid):
    """root と中の全部の権限を「sid の利用者・SYSTEM・Administrators」だけにする（継いだ分も外す）。→ 締めなかった数。
    道は確かめない＝サーバーからは restrict_tree だけを使う。持ち主の暗黙の権利は読むだけに絞る（別の利用者が
    持ち主の物から、自分で権限を足させない）。
    置き場は利用者が書ける所＝管理者の権限で先へたどらない: リンク・ハードリンク・root の外へ出た物は触らず数える（開いた物そのものに付ける）。"""
    import ctypes
    from ctypes import wintypes as w

    class Info(ctypes.Structure):
        _fields_ = [("attrs", w.DWORD), ("created", w.FILETIME), ("accessed", w.FILETIME), ("written", w.FILETIME), ("volume", w.DWORD),
                    ("size_high", w.DWORD), ("size_low", w.DWORD), ("links", w.DWORD), ("index_high", w.DWORD), ("index_low", w.DWORD)]
    k, a = ctypes.WinDLL("kernel32", use_last_error=True), ctypes.WinDLL("advapi32", use_last_error=True)
    k.CreateFileW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, ctypes.c_void_p, w.DWORD, w.DWORD, w.HANDLE]
    k.CreateFileW.restype = w.HANDLE
    k.CloseHandle.argtypes = [w.HANDLE]
    k.LocalFree.argtypes = [ctypes.c_void_p]
    k.GetFileInformationByHandle.argtypes = [w.HANDLE, ctypes.POINTER(Info)]
    k.GetFinalPathNameByHandleW.argtypes = [w.HANDLE, w.LPWSTR, w.DWORD, w.DWORD]
    a.ConvertStringSecurityDescriptorToSecurityDescriptorW.argtypes = [w.LPCWSTR, w.DWORD, ctypes.c_void_p, ctypes.c_void_p]
    a.SetKernelObjectSecurity.argtypes = [w.HANDLE, w.DWORD, ctypes.c_void_p]
    sds = []
    for flags in ("OICI", ""):   # フォルダ（中へ継がせる）・ファイル
        sd = ctypes.c_void_p()
        sddl = "D:P" + "".join("(A;%s;FA;;;%s)" % (flags, who) for who in (sid, "SY", "BA")) + "(A;%s;RC;;;OW)" % flags   # OW＝持ち主の権利
        if not a.ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, 1, ctypes.byref(sd), None):
            raise OSError("権限の形を作れない（%d）" % ctypes.get_last_error())
        sds.append(sd)
    skipped, todo, top = 0, [root], None
    try:
        while todo:
            path = todo.pop()
            # READ_CONTROL|WRITE_DAC|属性を読む・共有は全部・あるものを開く・フォルダも開ける＋リンクの先へ行かない
            h = k.CreateFileW(path, 0x20000 | 0x40000 | 0x80, 7, None, 3, 0x02000000 | 0x00200000, None)
            if h in (None, w.HANDLE(-1).value):
                skipped += 1
                continue
            try:
                info, final = Info(), ctypes.create_unicode_buffer(32768)
                if not k.GetFileInformationByHandle(h, ctypes.byref(info)) or not k.GetFinalPathNameByHandleW(h, final, len(final), 0):
                    skipped += 1
                    continue
                folder = bool(info.attrs & 0x10)
                real = os.path.normcase(final.value)
                if info.attrs & 0x400 or (not folder and info.links > 1) or (top is not None and not real.startswith(top + os.sep)):
                    skipped += 1
                    continue
                if not a.SetKernelObjectSecurity(h, 4, sds[0 if folder else 1]):   # 4＝DACL_SECURITY_INFORMATION
                    skipped += 1
                if top is None:
                    top = real.rstrip(os.sep)
                if folder:
                    try:
                        todo += [os.path.join(path, n) for n in os.listdir(path)]
                    except OSError:
                        skipped += 1
            finally:
                k.CloseHandle(h)
    finally:
        for sd in sds:
            k.LocalFree(sd)
    return skipped


def secure_data_dir(user, out):
    """公開のビルド: 置き場を本人（サーバーを動かす利用者）・SYSTEM・Administrators だけにする。失敗は1行（setup は続ける）。
    置き場がよそを指していて断った時だけは WrongDataDir を投げる（そこへ鍵を作らない＝setup は失敗）。"""
    sid = account_sid(user)
    if not sid:
        out("置き場の権限を締められませんでした（利用者が分かりません）")
        return False
    try:
        os.makedirs(pr.home(), exist_ok=True)
        skipped = restrict_tree(pr.home(), sid)
    except WrongDataDir:
        raise
    except Exception as e:   # noqa: BLE001 — 締められなくても入れるのは続ける
        out("置き場の権限を締められませんでした（%s）" % type(e).__name__)
        return False
    if skipped:
        out("置き場の権限を締められない物が %d 個ありました" % skipped)
    return not skipped


def _box(text, flags, timeout_s):
    """画面の知らせ・問い（最前面・時間で閉じる）→ 押されたボタンの番号（出せなければ 0）。"""
    try:
        import ctypes
        return ctypes.windll.user32.MessageBoxTimeoutW(None, text, pcr_defaults.INST_APP_NAME, flags | 0x40000 | 0x10000, 0,
                                                       int(timeout_s * 1000))
    except (AttributeError, OSError, ImportError):
        return 0


def ask_yes(text, timeout_s=300):
    """はい・いいえ（既定は「いいえ」）→ True は「はい」だけ（閉じた・時間切れ・出せないは False）。"""
    return _box(text, 0x4 | 0x20 | 0x100, timeout_s) == 6


def show_box(text, timeout_s=300):
    _box(text, 0x40, timeout_s)


def ask_network(name, replaces=""):
    text = L("このネットワーク「%s」で、スマホと Wi-Fi でつなげるようにしますか？\n\n"
             "自宅や仕事場など、知っている人だけが使うネットワークなら「はい」を選んでください。\n"
             "お店や駅などのネットワークでは「いいえ」を選んでください（後から設定できます）。",
             "Let your phone connect over Wi-Fi on the network \"%s\"?\n\n"
             "Choose \"Yes\" for a network that only people you know use, such as home or your workplace.\n"
             "Choose \"No\" for networks in shops, stations and so on (you can set this up later).") % name
    if replaces:
        text += L("\n\n「はい」を選ぶと、前に登録した「%s」は使えなくなります（住所の番号が同じ別のネットワークです）。",
                  "\n\nIf you choose \"Yes\", the previously registered network \"%s\" stops working (a different network with the same address range).") % replaces
    return ask_yes(text)


def ask_forget(name):
    return ask_yes(L("ネットワーク「%s」は登録されています。登録を削除しますか？（このネットワークでは Wi-Fi でつながらなくなります）",
                     "The network \"%s\" is registered. Remove it? (Your phone will no longer connect over Wi-Fi on this network.)") % name)


def make_room(drop):
    """登録が上限の時、一覧から 1 つ選んで削除する（はい・いいえを順に聞く）→ 空きができたら True。"""
    marks = pr.cfg_marks(pr.load_config())
    for i, m in enumerate(marks):
        if drop(L("登録できるネットワークは %d 個までです。どれかを削除すると、今のネットワークを登録できます。\n\n"
                  "「%s」（%sx）を削除しますか？（%d / %d）",
                  "You can register up to %d networks. Remove one to register the current network.\n\n"
                  "Remove \"%s\" (%sx)? (%d of %d)") % (pr.WIFI_MAX, m.get("profile"), m["prefix"], i + 1, len(marks))):
            return pr.wifi_forget(m["prefix"], out=lambda s: None)
    return False


def choose_network(ps, ask, say, forget=None, quiet_none=False, drop=None, saved=None):
    """今のネットワークを使うかを聞いて登録する（インストーラーの問いとスタートメニューの近道の同じ部品）。
    → "saved"（登録した）・"forgot"（削除した）・""（何も変えていない）。saved（並び）には登録した住所の頭を足す。
    ask(名前[, 使えなくなる前の名前])＝使うか・forget(名前)＝登録済みの網（名前と出口の機器が同じ）に「いいえ」の時に削除するか・
    drop(文)＝上限の時に削除する物を選ぶ。quiet_none＝つながっていない時は知らせを出さない。
    種類が「パブリック」の時は変え方を知らせる（勝手には変えない）。"""
    ifaces = pr.probe(ps)
    if ifaces is None:
        say(L("ネットワークを調べられませんでした。少し待ってから、もう一度お試しください。",
              "Couldn't check the network. Wait a moment and try again."))
        return ""
    private, blocked = pr.private_nets_here(ifaces), pr.blocked_nets_here(ifaces)
    got = ""
    for prefix, net in private.items():
        name, old = str(net.get("name")), pr.mark_of(prefix)
        replaces = pr.replaced_name(old, net)
        if ask(name, replaces) if replaces else ask(name):
            if old is None and len(pr.cfg_marks(pr.load_config())) >= pr.WIFI_MAX and drop is not None:
                if not make_room(drop):
                    continue
                got = got or "forgot"   # 削除した分はファイアウォールも入れ直す
            try:
                pr.wifi_here(True, runner=ps, prefix=prefix, out=lambda s: None)
                got = "saved"
                if saved is not None:
                    saved.append(prefix)
            except (SystemExit, OSError) as e:
                say(str(e))
        elif forget is not None and pr.same_network(old, net) and forget(name):
            if pr.wifi_forget(prefix, out=lambda s: None):
                got = got or "forgot"
    if not got and blocked:
        say(L("ネットワーク「%s」の種類が「パブリック」になっているため、Wi-Fi ではつながりません。\n\n%s",
              "Your phone can't connect over Wi-Fi because the network \"%s\" is set to \"Public\".\n\n%s")
            % (next(iter(blocked.values())).get("name"), pr.private_howto()))
    elif not private and not blocked and not quiet_none:
        say(L("使えるネットワークにつながっていません。自宅などのネットワークにつないでから、もう一度お試しください。",
              "You're not connected to a usable network. Connect to your home network (for example) and try again."))
    return got


def offer_network(runner, out, ask, say):
    """公開のビルド・画面のある setup: 登録したネットワークが無ければ、今のネットワークを使うかを聞く。"""
    if pr.wifi_prefixes():
        return

    def ps(cmd, timeout=20, input=None):
        return runner([pr.sys_exe("powershell")] + cmd[1:], timeout=timeout)
    if choose_network(ps, ask, say, quiet_none=True):
        out("Wi-Fi で使うネットワークを登録しました")
    else:
        out("Wi-Fi で使うネットワークは設定していません。後で%s" % pr.net_how())


def use_network(runner=subprocess.run, out=print, ask=None, forget=None, say=None, net_runner=None, elevate=None, drop=None,
                check=None):
    """スタートメニューの「このネットワークを使う（Wi-Fi）」: 管理者でなければ昇格の確認を出して打ち直し、今のネットワークを登録して
    ファイアウォールの許可を入れ直し、許可を確かめて（check(住所の頭)・既定は lan_rule_allows）結果を画面に出す。"""
    import setup_pc
    say = say or show_box
    if not pr.public_lan():
        out("この操作は公開版だけです")
        return 2
    if not setup_pc.is_admin():
        import pcr_update
        if not (elevate or pcr_update._runas)(["use-network"]):
            say(L("管理者として実行できなかったため、何も変えていません。", "Couldn't run as administrator, so nothing was changed."))
            return 1
        return 0
    exe = os.path.join(pr.install_dir(), "pc-remote.exe")
    check = check or (lambda prefix: pr.lan_rule_allows(prefix, pr.PORT, [exe], runner=net_runner))
    user = _task_user(runner, task_info(runner)[1])
    with user_home(user):
        try:   # setup と同じ: 置き場がよそを指していたら、管理者の権限では何も書かない
            secure_data_dir(user, out)
        except WrongDataDir as e:
            out("★%s＝何も変えずに中止します（%s）" % (e, pr.home()))
            say(L("設定の置き場が正しくないため、何も変えていません。", "The settings folder isn't where it should be, so nothing was changed."))
            return 1
        saved = []
        got = choose_network(net_runner or pr.run, ask or ask_network, say, forget=forget or ask_forget, drop=drop or ask_yes,
                             saved=saved)
        if not got:
            return 1
        if firewall(runner, out):
            say(L("Windows のファイアウォールを設定できませんでした。もう一度お試しください。\n記録: %s",
                  "Couldn't set up Windows Firewall. Try again.\nLog: %s") % os.path.join(pr.home(), "install.log"))
            return 1
        allowed = all(check(p) is True for p in saved)
    if got != "saved":
        say(L("ネットワークの登録を削除しました。", "The network was removed."))
    elif allowed:
        say(L("このネットワークで、スマホと Wi-Fi でつながるようになりました。", "Your phone can now connect over Wi-Fi on this network."))
    else:
        say(L("ネットワークは登録しましたが、Windows のファイアウォールの許可を確かめられませんでした。\n"
              "スマホがつながらない時は、もう一度この操作をしてください。",
              "The network was registered, but the Windows Firewall permission couldn't be confirmed.\n"
              "If your phone can't connect, run this again."))
    return 0


def reapply_firewall(runner=subprocess.run, out=print):
    """ネットワークの登録を削除した後の入れ直し（管理者でなければ昇格の確認を出す）。"""
    if not pr.FROZEN:
        out("Windows のファイアウォールも入れ直してください（管理者として）: python setup_pc.py --firewall-only")
        return
    import setup_pc
    import pcr_update
    if setup_pc.is_admin():
        firewall(runner, out)
    elif not pcr_update._runas(["firewall"]):
        out("Windows のファイアウォールを入れ直せませんでした。%s" % pr.net_how())


def setup(runner=subprocess.run, out=print, exe=None, user=None, wait=wait_port, ask=None, net_runner=None, say=None, admin=None):
    """admin＝予定作業を管理者の権限で動かすか。None は今のまま（上書き更新で勝手に下げない・上げない）。予定作業がまだ無い時は、公開版は
    普段の権限・自分用は管理者の権限。"""
    import make_task
    import setup_pc
    exe = exe or os.path.join(pr.install_dir(), "pc-remote.exe")
    if not pr.is_installed_exe(exe) or not os.path.isfile(exe):
        out("入れた所の pc-remote.exe ではありません: %s" % exe)
        return 2
    if not setup_pc.is_admin():
        out("管理者の権限がありません")
        return 2
    _, cur_user = task_info(runner)
    if admin is None:
        admin = task_is_highest(runner)
        if admin is None:
            admin = not pcr_defaults.plain_public()
    stop(runner, out)
    try:
        who = user or _task_user(runner, cur_user)
        with user_home(who):
            return _setup(runner, out, exe, who, wait, make_task, setup_pc, ask, net_runner or pr.run, say or show_box, admin)
    finally:
        schtasks(runner, "/change", "/tn", TASK, "/enable")   # 失敗で抜けても切ったままにしない（m7）


def _setup(runner, out, exe, user, wait, make_task, setup_pc, ask=None, net_runner=None, say=None, admin=True):
    if pr.public_lan():
        for w in pcr_defaults.SITE_WARNINGS:
            out(w)
        try:
            secure_data_dir(user, out)
        except WrongDataDir as e:
            out("★%s＝鍵と証明書は作らずに中止します（%s）" % (e, pr.home()))
            return 1
        try:   # サーバーは証明書が無いと起きない（権限を締めた置き場に作る）
            pr.ensure_cert()
        except (SystemExit, OSError) as e:
            out("★%s" % e)
        if ask is not None:
            offer_network(net_runner or pr.run, out, ask, say or show_box)
    # 2. 防火壁
    rc, text = _ps(runner, setup_pc.firewall_script(exe))
    if rc != 0:
        out("防火壁を入れられませんでした: %s" % pr.mask_secrets(text)[:300])
        return 1
    out("防火壁: " + setup_pc.describe_firewall(text))
    # 3. 予定作業（入れた所に写しを置く＝利用者の書ける所から schtasks に読ませない）
    x = make_task.build(user, exe, workdir=pr.install_dir(), args="serve", highest=admin)
    rc = make_task.register(x, os.path.join(pr.install_dir(), "task-filled.xml"),
                            runner=lambda c: _run(runner, [pr.sys_exe("schtasks")] + c[1:]))
    if rc:
        out("予定作業を入れられませんでした（schtasks %s）" % rc)
        return 1
    out("予定作業: %s（%s・pc-remote.exe serve・%s）" % (TASK, user, "管理者として" if admin else "ふつうの利用者として"))
    # 4. 補助の exe（サーバーの起動を待たせない・組めなくてもサーバーは今までの撮り方で動く）
    for name, f in (("screencap", pr.build_screencap), ("chooser", pr.build_chooser)):
        try:
            got = f(runner=runner)
        except Exception as e:   # noqa: BLE001
            got = None
            out("組めない: %s（%s）" % (name, type(e).__name__))
        out("%s: %s" % (name, got or "組めない（受け口が起きた時にもう一度試す）"))
    if pr.public_lan():
        if not pr.wifi_prefixes():
            out("Wi-Fi で使うネットワークはまだ登録されていません: そのネットワークで%s" % pr.net_how())
    elif not pr.load_config().get("wifi"):   # label だけの config.json でも網の印が無ければ案内する
        out("★網の印（config.json）がありません: %sの網で pc-remote-cmd.exe wifi-here --save を1回" % pr.site_names_text())
    cert, key = pr.cert_paths()
    if not (os.path.isfile(cert) and os.path.isfile(key)):
        out("★証明書がありません（もう一度インストールしてください）" if pr.public_lan() else
            "★証明書がありません（新しい PC）: README の「新しい端末を足す」（Git for Windows の openssl が要る）")
    # 5. 起こす（有効に戻してから）
    schtasks(runner, "/change", "/tn", TASK, "/enable")
    schtasks(runner, "/run", "/tn", TASK)
    if not wait():
        out("★受け口が 30 秒の内に口 %d を取れませんでした（記録 %s）" % (pr.PORT, os.path.join(pr.home(), "pc-remote.log")))
        return 3
    own = port_owner(runner)
    if own and not pr.is_installed_exe(own):   # 止め損ねた古いサーバーが口を持っている（m3）
        out("★口 %d を入れた受け口でない物が持っています: %s" % (pr.PORT, own))
        return 3
    out("受け口 %s が動いています（127.0.0.1:%d）" % (pr.VERSION, pr.PORT))
    return 0


PS_FW_REMOVE = r"""
$ErrorActionPreference = 'SilentlyContinue'
@(Get-NetFirewallRule -DisplayName 'pc-remote*') + @(Get-NetFirewallRule -DisplayName 'Wa-Ai*') | Where-Object { $_ } | ForEach-Object {
  $p = ($_ | Get-NetFirewallApplicationFilter).Program
  if ($p -ieq '__EXE__') { 'rm:' + $_.DisplayName; Remove-NetFirewallRule -Name $_.Name }
}
"""


# サーバーが置き場に作る物（「鍵と記録も消す」はこれだけを消す。置き場は PC 版の設定と同じ所＝丸ごと消さない・足したらここへ）
PURGE_FILES = (
    "keys.json", "phones.json", "pending.json", "config.json", "cert.pem", "cert-key.pem", "hookperm.key", "wifi-seen.json",
    "made_dirs.json", "projects.json", "aliases.json", "archived.json", "pc-seen.json", "own-devices.json", "admin-carried.json", "own-pc.done", "seen-devices.json",
    "choices.json", "replies.json", "replies-done.json", "ask-steps.json", "codex-queue.json", "srvq.json",
    "choices.seq", "replies.sids", "codex-queue-gone.json", "auth_state.json",
    "qr-req.json", "update-asked.json", "gemini-quota-est.json", "feedback.jsonl", "pc-remote.log", "install.log", "task-filled.xml",
    "screencap.exe", "screencap.src", "chooser.exe", "chooser.src")
PURGE_DIRS = ("agents", "agy-usage", "usage-probe", "opts-probe", "sug-probe", "previews")
PURGE_TAIL = re.compile(r"(\.[0-9]+){0,2}\.tmp|\.new|\.pending|\.pending\.bad|\.bad-[0-9-]+|\.[1-9]")   # 書きかけ・控え・回した記録


def purge_data(home, sid, out):
    """サーバーが作る物だけを名指しで消す。空になった時だけ置き場も消す。home が sid の利用者のホームの .waai ちょうどでなければ消さない。"""
    try:
        if is_reparse(home) or not os.path.isdir(home):
            return
        want = data_dir_of(sid)
        if want is None or final_path(home) != want:
            out("置き場が利用者のホームの .waai でないので消しません（%s）" % home)
            return
        names = os.listdir(home)
    except OSError:
        return
    failed = 0
    for name in names:
        p, low = os.path.join(home, name), name.lower()
        ours = any(low == b or (low.startswith(b + ".") and PURGE_TAIL.fullmatch(low[len(b):])) for b in PURGE_FILES)
        try:
            if ours and not os.path.isdir(p):
                os.remove(p)
            elif low in PURGE_DIRS and os.path.isdir(p) and not is_reparse(p):
                shutil.rmtree(p)
        except OSError:
            failed += 1
    try:
        os.rmdir(home)   # PC 版の設定などが残っていれば消えない
    except OSError:
        pass
    if failed:
        out("消せない物が %d 個ありました（%s）" % (failed, home))


def hook_settings_files(who):
    """サーバーの利用者の Claude の settings.json（許可のフックを `hookperm-install` で足した所）。ビルドしたサーバー（入れた exe）で動く時だけ＝
    開発の台の python からは触らない。別の管理者の名前で昇格して外してもサーバーの利用者の物。"""
    if not pr.FROZEN:
        return []
    sid = account_sid(who)
    prof = profile_dir(sid) if sid else None
    found = [os.path.join(prof, ".claude", "settings.json")] if prof else []
    if sid and sid == pr.token_sid() and os.environ.get("CLAUDE_CONFIG_DIR"):
        found.append(os.path.join(os.environ["CLAUDE_CONFIG_DIR"], "settings.json"))
    return found


def remove_hooks(path, inside, out):
    """path の settings.json から、inside（入れた所）のサーバーを指す許可のフックだけを外す（ほかのフック・欄はそのまま・前に控え）。
    同じファイルに書き戻す（持ち主と権限を替えない）。→ 偽＝読めない・書けないので触っていない（手で消してもらう）。"""
    try:
        with open(path, "r+b") as f:
            raw = f.read()
            if b"hookperm" not in raw:
                return True
            new, n = pr.hookperm_strip(json.loads(raw.decode("utf-8-sig")), inside)
            if not n:
                return True
            bak = "%s.hookperm-%s.bak" % (path, time.strftime("%Y%m%d-%H%M%S"))
            with open(bak, "xb") as b:
                b.write(raw)
            f.seek(0)
            f.write((json.dumps(new, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
            f.truncate()
    except FileNotFoundError:
        return True
    except (OSError, ValueError, RecursionError) as e:
        out("Claude の設定を読めないので触りません（%s）: %s の許可のフック（pc-remote-cmd.exe hookperm）は手で消してください" % (type(e).__name__, path))
        return False
    out("Claude の許可のフックを外しました: %s（控え %s）" % (path, bak))
    return True


def firewall(runner=subprocess.run, out=print, exe=None):
    """防火壁の許可を、今の覚えた網で入れ直す（入れた exe・管理者）。"""
    import setup_pc
    exe = exe or os.path.join(pr.install_dir(), "pc-remote.exe")
    if not pr.is_installed_exe(exe) or not os.path.isfile(exe):
        out("入れた所の pc-remote.exe ではありません: %s" % exe)
        return 2
    if not setup_pc.is_admin():
        out("管理者の権限がありません（管理者として実行してください）")
        return 2
    _, cur_user = task_info(runner)
    with user_home(_task_user(runner, cur_user)):
        rc, text = _ps(runner, setup_pc.firewall_script(exe))
        if rc != 0:
            out("防火壁を入れられませんでした: %s" % pr.mask_secrets(text)[:300])
            return 1
        out("防火壁: " + setup_pc.describe_firewall(text))
    return 0


def unsetup(runner=subprocess.run, out=print, purge=False):
    exe = os.path.join(pr.install_dir(), "pc-remote.exe")
    cmd, cur_user = task_info(runner)
    if cmd and pr.is_installed_exe(cmd):
        schtasks(runner, "/end", "/tn", TASK)
        schtasks(runner, "/delete", "/tn", TASK, "/f")
        out("予定作業 %s を消しました" % TASK)
    elif cmd:
        out("予定作業 %s は入れた所を指していない（%s）＝止めずに残します" % (TASK, cmd))
    else:
        out("予定作業 %s はありません（読めない時も消さない）" % TASK)
    schtasks(runner, "/delete", "/tn", TASK_UPDATE, "/f")
    _kill(runner, out, with_python=False)   # 入れた所の exe だけ（python のサーバーは止めない）
    for path in hook_settings_files(_task_user(runner, cur_user)):   # 消える exe を指すフックを残さない
        if not remove_hooks(path, pr.install_dir(), out):
            show_box(L("Claude Code の設定ファイルを読めないため、このアプリの許可のフックを外せませんでした。\n次のファイルから「hookperm」の行を手で消してください。\n\n%s",
                       "This app's permission hook couldn't be removed because the Claude Code settings file can't be read.\n"
                       "Please delete the \"hookperm\" entry from this file by hand.\n\n%s") % path, 60)
    rc, text = _ps(runner, PS_FW_REMOVE.replace("__EXE__", _q(exe)))
    out("防火壁: %d 本消しました" % sum(1 for l in text.splitlines() if l.startswith("rm:")))
    if purge and pr.public_lan():   # 自分用のビルドは iss が置き場ごと消す
        who = _task_user(runner, cur_user)
        with user_home(who):
            purge_data(pr.home(), account_sid(who), out)
    return 0


def main(argv, runner=subprocess.run, out=None):
    cmd = argv[0] if argv else ""
    if out is None:   # インストーラーはウィンドウを隠して呼ぶ＝<置き場>/install.log にも残す
        def out(s):
            try:
                print(s)
            except (OSError, ValueError, AttributeError, UnicodeError):
                pass
            try:
                log = os.path.join(pr.home(), "install.log")
                if cmd == "unsetup" and pr.public_lan() and not os.path.exists(log):
                    return   # 「鍵と記録も消す」の後の外しで記録を作り直さない
                os.makedirs(pr.home(), exist_ok=True)
                with open(log, "a", encoding="utf-8") as f:
                    f.write("%s %s %s: %s\n" % (time.strftime("%Y-%m-%d %H:%M:%S"), pr.VERSION, cmd, s))
            except OSError:
                pass
    if cmd == "setup":
        kw = {"admin": "--admin" in argv[1:]} if {"--admin", "--no-admin"} & set(argv[1:]) else {}
        return setup(runner, out, ask=ask_network if "--ask-network" in argv[1:] else None, **kw)
    if cmd == "unsetup":
        return unsetup(runner, out, purge="--purge" in argv[1:])
    if cmd == "firewall":
        return firewall(runner, out)
    if cmd == "use-network":
        return use_network(runner, out)
    if cmd == "stop":
        return 0 if stop(runner, out) else 1
    out("pc-remote-cmd.exe setup｜unsetup｜stop｜firewall｜use-network")
    return 2
