# -*- coding: utf-8 -*-
"""入れたサーバー（pc-remote.exe）の更新（UI の決まり の「配る」・計画は README）。

- 配布サーバー: 配布サーバー の家の中だけの口 app_dist_lan（`/app/<パッケージ名>/latest`・`/file`）。置くのは組む台の installer/publish.sh。
- 本物の確かめ: setup.exe には買った署名が無い＝組む台の自前の RSA 鍵で「名前・版の番号・版・sha256・大きさ」に署名し、
  サーバーは同梱の公開の鍵（release_keys）で確かめる（標準の部品だけ・PKCS#1 v1.5・SHA-256）。latest のほかの値は信じない。
- 無人で勝手に入れ替えない（全 PC が同時に止まり、悪い版だと出先から戻せない）。サーバーは見つけた版を取って確かめ、
  スマホがつながっていない時にだけ PC の画面で1回聞く（既定のボタンは「いいえ」・時間で閉じる＝次の回にまた聞く）。
  は ssh で `pc-remote-cmd.exe update --yes`。
  例外は config.json の "auto_update": true の PC（PC だけ・止まっても困らない台）＝スマホも PC 版もつながっていない時に聞かずに入れる。
- 入れ替えは ssh・サーバーのジョブの外で: setup を入れた所の update（管理者だけが書ける）に置き、使い捨ての予定作業
  「pc-remote-update」（S4U＝パスワードを持たない・最上位の権限）を入れて /run し、待たずに終わる。
  setup の %TEMP% も同じ所の下へ向ける（利用者の書ける所で管理者の物を展開しない）。
"""
import base64
import hashlib
import hmac
import json
import os
import re
import subprocess
import sys
import threading
import time
import urllib.request
from xml.sax.saxutils import escape

import pc_remote as pr
import pcr_defaults
import release_keys
from msg import L

PKG = pcr_defaults.PKG_UPDATE   # 自分用は io.github.kobaaiapps.pcremote（tact-private/defaults.properties）
BASES = pcr_defaults.UPDATE_BASES   # 配布サーバー（自分用は 配布サーバー・LAN→Tailscale・pc_remote の USAGE_URLS と同じ所＝tact-private の update.hosts・公開版は空）
MAX_SIZE = 64 * 1024 * 1024
NAME_RE = re.compile(r"(\d{1,3})\.(\d{1,3})(?:\.(\d{1,3}))?")
SHA_RE = re.compile(r"[0-9a-f]{64}")
TASK = pcr_defaults.TASK_UPDATE   # 段1b-1: 自分用は pc-remote-update（tact-private/defaults.properties の task.update）
FIRST_S = 120.0          # 起動から最初に見るまで
EVERY_S = 6 * 3600.0     # 見る間
ASK_S = 120              # 聞くウィンドウを閉じるまで（閉じたら「いいえ」とは数えない＝次の回にまた聞く）
BUSY_S = 60.0            # スマホがつながっている間は聞かない・見直す間
STUCK_S = 6 * 3600.0     # 自動の更新: 同じ物がこれだけ動いたままなら記録に 1 行（入れずに待ち続ける）


def version_code(name):
    """'' → 1066000・'' → 1066001（大小を整数で比べる・配布サーバー の version_code と同じ）。形が違えば None。"""
    m = NAME_RE.fullmatch(name or "") if isinstance(name, str) else None
    if not m:
        return None
    return int(m.group(1)) * 1000000 + int(m.group(2)) * 1000 + int(m.group(3) or 0)


def signed_text(code, name, sha256, size, pkg=PKG):
    """署名する文（publish.sh と同じ形・最後に改行）。"""
    return ("%s\n%d\n%s\n%s\n%d\n" % (pkg, code, name, sha256, size)).encode("ascii")


_DIGEST_INFO = bytes.fromhex("3031300d060960864801650304020105000420")   # SHA-256 の DigestInfo の頭（RFC 8017 9.2）


def rsa_verify(msg, sig, n, e=release_keys.E):
    """RSASSA-PKCS1-v1_5（SHA-256）の確かめ。詰め方（EM）を丸ごと作って比べる（部分を読み解かない）。"""
    k = (n.bit_length() + 7) // 8
    if not isinstance(sig, (bytes, bytearray)) or len(sig) != k:
        return False
    s = int.from_bytes(sig, "big")
    if s >= n:
        return False
    em = pow(s, e, n).to_bytes(k, "big")
    t = _DIGEST_INFO + hashlib.sha256(msg).digest()
    if k < len(t) + 11:
        return False
    want = b"\x00\x01" + b"\xff" * (k - len(t) - 3) + b"\x00" + t
    return hmac.compare_digest(em, want)


def check_sig(info, keys=None):
    """latest の sig（"<鍵の番号>:<base64>"）が、同梱の鍵のどれかで info の値に合うか。"""
    keys = release_keys.KEYS if keys is None else keys
    sig = info.get("sig")
    if not isinstance(sig, str) or ":" not in sig:
        return False
    kid, b64 = sig.split(":", 1)
    if not kid.isdigit() or int(kid) not in keys:
        return False
    try:
        raw = base64.b64decode(b64, validate=True)
    except (ValueError, TypeError):
        return False
    return rsa_verify(signed_text(info["version_code"], info["version_name"], info["sha256"], info["size"]), raw, keys[int(kid)])


def parse_latest(raw):
    """配布サーバー の latest（JSON の bytes）→ 形の合った dict か None（署名はまだ見ない）。"""
    try:
        j = json.loads(raw.decode("utf-8"))
    except (ValueError, UnicodeDecodeError, AttributeError):
        return None
    if not isinstance(j, dict) or j.get("package") not in (None, PKG):
        return None
    code, name, sha, size, sig = (j.get(k) for k in ("version_code", "version_name", "sha256", "size", "sig"))
    if not (type(code) is int and isinstance(name, str) and version_code(name) == code
            and isinstance(sha, str) and SHA_RE.fullmatch(sha) and type(size) is int and 0 < size <= MAX_SIZE
            and isinstance(sig, str)):
        return None
    return {"version_code": code, "version_name": name, "sha256": sha, "size": size, "sig": sig}


def _get(url, timeout, opener):
    with (opener or urllib.request.urlopen)(url, timeout=timeout) as r:
        return r.read(64 * 1024)


NO_BASES = "更新の確かめ先は設定されていません"   # 公開のビルドで site.json が無い（ふつう）


def fetch_latest(bases=BASES, opener=None, timeout=5):
    """(署名の合った新しい版の情報, 取った口) か (None, 訳)。今の版以下は None（古い版へ戻さない）。"""
    if not bases and pcr_defaults.FLAVOR == "public":
        return None, NO_BASES
    why = "配り口に届かない"
    for b in bases:
        try:
            raw = _get("%s/app/%s/latest" % (b, PKG), timeout, opener)
        except Exception as e:   # noqa: BLE001 — 404・届かない・時間切れは次の口へ
            why = "配り口に届かない（%s）" % type(e).__name__
            continue
        info = parse_latest(raw)
        if info is None:
            return None, "配り口の版の形が違う"
        if not check_sig(info):
            return None, "配り口の版の署名が合わない（%s）" % info["version_name"]
        if info["version_code"] <= version_code(pr.VERSION):
            return None, "新しい版はありません（今 %s・配り口 %s）" % (pr.VERSION, info["version_name"])
        return info, b
    return None, why


def stage_dir():
    return os.path.join(pr.install_dir(), "update")


def download(info, base, dst_dir=None, opener=None, timeout=30):
    """setup を dst_dir（既定は入れた所の update＝管理者だけが書ける）へ取り、大きさと sha256 を確かめる。→ 置いた道。違えば ValueError。"""
    d = dst_dir or stage_dir()
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, "pc-remote-setup-%s.exe" % info["version_name"])
    if verify_file(path, info):   # 前の回に取って確かめた物（6 時間ごとに取り直さない）
        return path
    tmp = path + ".part"
    h, n = hashlib.sha256(), 0
    try:
        with (opener or urllib.request.urlopen)("%s/app/%s/file" % (base, PKG), timeout=timeout) as r, open(tmp, "wb") as f:
            while True:
                b = r.read(min(1 << 20, info["size"] + 1 - n))
                if not b:
                    break
                n += len(b)
                if n > info["size"]:
                    break
                h.update(b)
                f.write(b)
        if n != info["size"] or not hmac.compare_digest(h.hexdigest(), info["sha256"]):
            raise ValueError("取った setup の大きさか sha256 が配り口の値と違う（%d/%d）" % (n, info["size"]))
        os.replace(tmp, path)
    finally:
        if os.path.exists(tmp):   # 途中で切れた・違った書きかけを残さない（m6）
            try:
                os.remove(tmp)
            except OSError:
                pass
    for old in os.listdir(d):   # 前の版の setup は残さない
        p = os.path.join(d, old)
        if old.startswith("pc-remote-setup-") and p != path and os.path.isfile(p):
            try:
                os.remove(p)
            except OSError:
                pass
    return path


def verify_file(path, info):
    """起こす直前にもう一度（置いた後に替わっていないか）。"""
    h = hashlib.sha256()
    try:
        with open(path, "rb") as f:
            for b in iter(lambda: f.read(1 << 20), b""):
                h.update(b)
        size = os.path.getsize(path)
    except OSError:
        return False
    return size == info["size"] and hmac.compare_digest(h.hexdigest(), info["sha256"])


TASK_XML = """<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>pc-remote: install a verified update once (made by pc-remote-cmd.exe update)</Description><URI>\\__TASK__</URI></RegistrationInfo>
  <Principals><Principal id="Author"><UserId>__USER__</UserId><LogonType>S4U</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>PT30M</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>__CMD__</Command><Arguments>__ARGS__</Arguments><WorkingDirectory>__DIR__</WorkingDirectory></Exec></Actions>
</Task>
"""


def task_xml(user, setup_path):
    """使い捨ての予定作業の xml。cmd で TMP・TEMP を入れた所の update\\tmp に向けてから setup を黙って起こす。"""
    d = os.path.dirname(setup_path)
    tmp = os.path.join(d, "tmp")
    log = os.path.join(d, "setup.log")
    cmd = pr.sys_exe("cmd")   # 環境変数の SystemRoot を読まない
    args = '/c set "TMP=%s" &amp; set "TEMP=%s" &amp; "%s" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG="%s"' % (
        escape(tmp), escape(tmp), escape(setup_path), escape(log))
    return (TASK_XML.replace("__TASK__", escape(TASK)).replace("__USER__", escape(user)).replace("__CMD__", escape(cmd))
            .replace("__ARGS__", args).replace("__DIR__", escape(d)))


def schedule(setup_path, info, user=None, runner=subprocess.run):
    """確かめた setup を使い捨ての予定作業で起こす（待たない）。→ (ok, 文)。"""
    if not verify_file(setup_path, info):
        return False, "setup が取った時と違う（起こさない）"
    import make_task
    if not user and pcr_defaults.FLAVOR == "public":   # 更新がある台は site.json がある＝plain_public() では決して通らない
        # 公開版: 普段の利用者は管理者でないことがある（別の管理者の名前で UAC を通した）＝今の管理者で入れる
        # （setup はサーバーの予定作業の利用者を引き継ぐ＝入れ直してもサーバーの人は替わらない）
        user = pr.token_sid()
    if not user:   # サーバーの予定作業の人（別の管理者の名前で昇格していても、その人の setup にしない）
        import pcr_install
        user = pcr_install._task_user(runner, pcr_install.task_info(runner)[1])
    user = user or make_task.default_user()
    d = os.path.dirname(setup_path)
    os.makedirs(os.path.join(d, "tmp"), exist_ok=True)
    x = os.path.join(d, "update-task.xml")
    with open(x, "w", encoding="utf-16") as f:
        f.write(task_xml(user, setup_path))
    flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    r = runner([pr.sys_exe("schtasks"), "/create", "/tn", TASK, "/xml", x, "/f"], capture_output=True, creationflags=flags)
    if r.returncode != 0:
        return False, "予定作業 %s を入れられない（%s）" % (TASK, r.returncode)
    r = runner([pr.sys_exe("schtasks"), "/run", "/tn", TASK], capture_output=True, creationflags=flags)
    if r.returncode != 0:
        return False, "予定作業 %s を起こせない（%s）" % (TASK, r.returncode)
    return True, "%s を入れ始めました（記録 %s）" % (info["version_name"], os.path.join(d, "setup.log"))


def is_admin():
    try:
        import ctypes
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except (AttributeError, OSError, ImportError):
        return False


def asked_path():
    return os.path.join(pr.home(), "update-asked.json")


def _asked():
    try:
        with open(asked_path(), encoding="utf-8") as f:
            j = json.load(f)
        return j if isinstance(j, dict) else {}
    except (OSError, ValueError):
        return {}


def _mark(code, ans):
    try:
        a = _asked()
        a[str(code)] = ans
        pr._write_json(a, asked_path())
    except Exception:   # noqa: BLE001 — 覚えられなくても次に聞くだけ
        return False
    return True


def ask_box(info, timeout_s=ASK_S):
    """PC の画面で「入れますか？」→ True（はい）・False（いいえ）・None（時間で閉じた・出せない）。既定のボタンは「いいえ」。"""
    try:
        import ctypes
        u = ctypes.windll.user32
    except (AttributeError, OSError, ImportError):
        return None
    # MB_YESNO・MB_ICONQUESTION・MB_DEFBUTTON2・MB_TOPMOST（前へは奪わない＝打っている字で「はい(Y)」を押させない・m5）
    flags = 0x4 | 0x20 | 0x100 | 0x40000
    text = ("Wa-Ai の受け口の新しい版 %s があります（今 %s）。\n今入れますか？（入れる間、電話はつながりません・1 分ほど）\n\n"
            "%d 秒で閉じます（後でスタートメニューの「受け口の版と更新を確かめる」からも入れられます）。") % (
        info["version_name"], pr.VERSION, timeout_s)
    if pcr_defaults.FLAVOR == "public":
        text = L("新しいバージョン %s があります（今 %s）。\n今インストールしますか？（1 分ほど、スマホはつながりません）\n\n"
                 "%d 秒で閉じます（後でスタートメニューの「更新を確認」からもインストールできます）。",
                 "A new version %s is available (installed: %s).\nInstall it now? (your phone disconnects for about a minute)\n\n"
                 "This closes in %d seconds (you can also install it later from \"Check for updates\" in the Start menu).") % (
            info["version_name"], pr.VERSION, timeout_s)
    try:
        r = u.MessageBoxTimeoutW(None, text, box_title(), flags, 0, int(timeout_s * 1000))
    except (AttributeError, OSError):
        return None
    return True if r == 6 else False if r == 7 else None


class Watcher:
    """serve の裏のスレッド: 起動の FIRST_S 後と EVERY_S ごとに配布サーバーを見て、新しい版を取って聞く。"""

    def __init__(self, srv, fetch=fetch_latest, get=download, ask=ask_box, sched=schedule, sleep=time.sleep, log=pr.log, admin=None, runas=None):
        self.srv, self.fetch, self.get, self.ask, self.sched, self.sleep, self.log = srv, fetch, get, ask, sched, sleep, log
        self.admin = admin or (lambda: True)   # このサーバーが管理者の権限で動いているか（loop が本物に替える）
        self.runas = runas or (lambda args: _runas(args))
        self.said = None

    def busy(self):
        return bool(getattr(self.srv, "active", None))

    def held(self):
        """サーバーを止めると切れる物で動いている物の名前の集まり（自動で入れる時だけ見る）＝ターミナル（開いている物全部）・
        サーバーが起こした会話（Agents.held_busy）・裏の会話へ送っている最中（CliSay.doing）・自動で再起動の切り替え（ka_run）・
        Codex の新しい会話を始めている最中（anew_busy）。"""
        term, agents, say, lock = (getattr(self.srv, k, None) for k in ("term", "agents", "clisay", "lock"))
        out = set()
        if term is not None and term.live():
            out.add("ターミナル")
        if agents is not None:
            out.update("会話 %s…" % t[:8] for t in agents.held_busy())
        if say is not None:
            with say.lock:
                out.update("送信中 %s…" % s[:8] for s in say.doing)
        if lock is not None:   # どちらもサーバー（Server）の錠の中で出し入れする
            with lock:
                out.update("自動で再起動の切り替え %s…" % x[:14] for x in getattr(self.srv, "ka_run", ()))
                out.update("Codex の新しい会話（%s）" % x for x in getattr(self.srv, "anew_busy", ()))
        return out

    def closed(self):
        return bool(getattr(self.srv, "closed", False))   # サーバーが止まる＝待ちを抜ける

    def auto(self, info):
        """config.json の "auto_update": true の PC で、この版を聞かずに入れてよいか。True＝入れる・False＝画面で聞く・
        None＝サーバーが握る物が動いている（聞かずに空くのを待つ）。1 つの版を自動で入れ始めるのは 1 回だけ
        （入れ損ねた版を起こし直しのたびに入れ続けない＝2 回目からは画面で聞く）。覚えられない時も聞く。"""
        if pr.load_config().get("auto_update") is not True:
            return False
        if _asked().get(str(info["version_code"])) == "auto":
            self.log("更新: %s は前に自動で入れ始めたが入っていない＝自動では入れ直さず画面で聞く" % info["version_name"])
            return False
        if self.held():
            return None
        return _mark(info["version_code"], "auto")

    def once(self):
        """見回り 1 回。自動で入れる直前に配布サーバーの版が替わった・取れなかった時は、BUSY_S 後に取り直しから 1 回やり直す。"""
        while self._once() and not self.closed():
            self.sleep(BUSY_S)

    def elevate(self, info):
        """普段の権限のサーバー（公開版）: 入れる所（Program Files）は書けない＝聞いて「はい」なら、管理者（UAC の確認）で起こし直して
        取るところから入れるところまでする。自動の更新は使えない（確認のウィンドウが要る）。"""
        a = self.ask(info)
        if a is True:
            if not self.runas(["update", "--yes"]):
                self.log("更新: 管理者として実行できなかった（次の回にまた聞く）")
                return
            _mark(info["version_code"], "yes")
            self.log("更新: %s を管理者の権限で入れ始めます" % info["version_name"])
        elif a is False:
            _mark(info["version_code"], "no")
            self.log("更新: %s は入れない（いいえ）" % info["version_name"])

    def _once(self):
        """once の中身。真＝取り直しからやり直す。"""
        info, base = self.fetch()
        if info is None:
            if base != self.said:   # 同じ訳は二度書かない
                self.log("更新: %s" % base)
                self.said = base
            return
        if _asked().get(str(info["version_code"])) == "no":
            return
        if not self.admin():
            while self.busy() and not self.closed():   # スマホがつながっている間は聞かない
                self.sleep(BUSY_S)
            if not self.closed():
                self.elevate(info)
            return
        path = self.get(info, base)
        self.log("更新: 新しい版 %s を取って確かめました（%s）" % (info["version_name"], path))
        stuck, told = {}, False   # 自動の時に動いていた物 → 続けて待った秒
        while True:
            if self.closed():
                return
            if self.busy():   # スマホがつながっている間は聞かない（スマホから打った Enter で「はい」にしない）・自動でも入れない
                self.sleep(BUSY_S)
                continue
            auto = self.auto(info)
            if auto is None:   # 次の見回り（6 時間後）まで待つと重なりが続く間ずっと入らない＝ここで見直し続ける
                if not told:
                    self.log("更新: 受け口が握る会話・ターミナル等が動いている＝%s は空くまで自動では入れず待つ" % info["version_name"])
                    told = True
                stuck = {k: stuck.get(k, 0) + BUSY_S for k in self.held()}
                long = sorted(k for k, s in stuck.items() if s - BUSY_S < STUCK_S <= s)
                if long:
                    self.log("更新: %s が %g 時間動いたまま＝%s は入れていない" % ("・".join(long), STUCK_S / 3600, info["version_name"]))
                self.sleep(BUSY_S)
                continue
            if not auto:
                break
            self.log("更新: つながっている端末がない＝auto_update で %s を聞かずに入れます" % info["version_name"])
            now = self.fetch()[0]   # 待つ間に配布サーバーの版が差し替わった・取り下げられたかもしれない（空いた時だけ取り直す）
            if now is None or any(now.get(k) != info.get(k) for k in ("version_code", "sha256")):
                _mark(info["version_code"], "yes")
                self.log("更新: 配り口の版が替わったか取れない＝%s は入れず取り直す" % info["version_name"])
                return True
            if self.closed() or self.busy() or self.held():   # 入れる直前にもう一度（上で確かめた後につながった・始まった）
                _mark(info["version_code"], "yes")   # 入れ始めていない＝空いたらもう一度自動で
                self.log("更新: 直前につながったか動き始めた＝今は入れない")
                self.sleep(BUSY_S)
                continue
            ok, text = self.sched(path, info)
            if not ok:
                _mark(info["version_code"], "yes")   # 入れ始められなかった（サーバーは止まっていない）＝次の回にもう一度
            self.log("更新: " + text)
            return
        a = self.ask(info)
        if a is True:
            _mark(info["version_code"], "yes")
            ok, text = self.sched(path, info)
            self.log("更新: " + text)
        elif a is False:
            _mark(info["version_code"], "no")
            self.log("更新: %s は入れない（いいえ）＝スタートメニューの「確かめる」からは入れられます" % info["version_name"])

    def loop(self):
        if not is_admin():
            if pcr_defaults.FLAVOR != "public":
                self.log("更新: 受け口が管理者の権限で動いていない＝更新を見ない")
                return
            self.admin = is_admin   # 公開版の普段の権限: 見つけたら聞いて、管理者の確認（UAC）を出して入れる
        self.sleep(FIRST_S)
        while True:
            try:
                self.once()
            except Exception as e:   # noqa: BLE001 — 取れない・書けないは次の回に
                self.log("更新: 見られない（%s: %s）" % (type(e).__name__, str(e)[:120]))
            self.sleep(EVERY_S)


def start(srv):
    """serve から（入れた exe の時だけ・config の "update": false で切・"auto_update" は見るたびに読み直す）。"""
    if not pr.running_installed() or pr.load_config().get("update") is False:
        return None
    if not BASES and pcr_defaults.FLAVOR == "public":   # 確かめ先が無い＝見回りを起こさない
        return None
    t = threading.Thread(target=Watcher(srv).loop, name="update", daemon=True)
    t.start()
    return t


def main(argv, out=print, inp=input):
    """pc-remote-cmd.exe update [--yes] [--check]（は ssh で --yes）・pc-remote.exe update（スタートメニュー＝ウィンドウで聞く）。"""
    yes, check = "--yes" in argv, "--check" in argv
    gui = sys.stdout is None
    say = (lambda s: _box(s)) if gui else out
    info, base = fetch_latest()
    if info is None and base == NO_BASES:   # 公開版で配布サーバーが無い＝新しい版はリリースのページで（勝手には取らない・入れない）
        releases(gui, out)
        return 0
    if info is None:
        say("今の版 %s。%s" % (pr.VERSION, base))
        return 0 if base.startswith("新しい版はありません") else 1
    if check:
        say("今の版 %s・配り口に %s（署名は合っています）" % (pr.VERSION, info["version_name"]))
        return 0
    if not is_admin():
        if gui and ask_box(info, timeout_s=300) is True:   # スタートメニューから: 聞いてから管理者で起こし直す（UAC のウィンドウ）
            return 0 if _runas(["update", "--yes"]) else 1
        if not gui:
            say("管理者の権限がありません（管理者で開くか、ssh で打つ）")
            return 1
        return 0
    path = download(info, base)
    if not yes:
        if gui:
            a = ask_box(info, timeout_s=300)
            if a is not True:
                return 0
        elif inp("%s を入れますか？ [y/N] " % info["version_name"]).strip().lower() != "y":
            return 0
    _mark(info["version_code"], "yes")
    ok, text = schedule(path, info)
    say(text)
    return 0 if ok else 1


def releases(gui, out=print, ask=None, opener=None):
    """公開版の「更新を確認」: 今の版と新しい版の置き場を出し、ウィンドウからは「はい」ならブラウザで開く（開くのは人が押した時だけ）。"""
    text = L("今のバージョン %s。\n新しいバージョンは次のページで確認できます。\n%s", "Installed version %s.\nCheck for new versions on this page:\n%s") % (
        pr.VERSION, pcr_defaults.RELEASES_URL)
    if not gui:
        out(text)
        return
    if (ask or _ask_open)(text + L("\n\nページを開きますか？", "\n\nOpen the page?")):
        try:   # explorer に渡す＝管理者の権限で打たれてもブラウザは普段の権限で開く
            (opener or subprocess.Popen)([os.path.join(os.path.dirname(pr.system_dir()), "explorer.exe"), pcr_defaults.RELEASES_URL])
        except OSError:
            _box(text)


def _ask_open(text):
    try:
        import ctypes
        return ctypes.windll.user32.MessageBoxW(None, text, box_title(), 0x4 | 0x40 | 0x40000) == 6
    except (AttributeError, OSError, ImportError):
        return False


def _runas(args):
    """自分（pc-remote.exe）を管理者で起こし直す（UAC のウィンドウ）。"""
    try:
        import ctypes
        exe = os.path.join(pr.install_dir(), "pc-remote.exe")
        return ctypes.windll.shell32.ShellExecuteW(None, "runas", exe, " ".join(args), pr.install_dir(), 1) > 32
    except (AttributeError, OSError, ImportError):
        return False


def box_title():
    return "%s の更新" % pcr_defaults.INST_APP_NAME if pcr_defaults.FLAVOR == "public" else "Wa-Ai の受け口の更新"


def _box(text):
    try:
        import ctypes
        ctypes.windll.user32.MessageBoxW(None, text, box_title(), 0x40 | 0x40000)
    except (AttributeError, OSError, ImportError):
        pass
