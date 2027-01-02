# -*- coding: utf-8 -*-
"""アプリ自動連携 Step 1（PC 側）の試験: 紹介状 vouch・admin の印・ログイン切れの4状態（auth_state）。

    python -m unittest pc-remote/test_vouch_auth.py

本物の keys.json・auth_state.json・チャットには触らない（道・知らせ役・認証ファイルは全部差し替え）。
"""
import base64
import json
import os
import sys
import hashlib
import socket
import ssl
import tempfile
import threading
import time
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pc_remote as pr  # noqa: E402
from test_pc_remote import Client, FakeInj  # noqa: E402（偽のスマホ・偽の入力。TestCase は取り込まない）

os.environ.setdefault("PYTHONUTF8", "1")

KEY = bytes(range(32))
OTHER = bytes(range(1, 33))


class TmpCase(unittest.TestCase):
    """一時のフォルダと、記録の差し替え（記録に秘密が出ないことを後で grep する）。"""

    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.addCleanup(self.d.cleanup)
        self.logs = []
        orig = pr.log
        pr.log = self.logs.append
        self.addCleanup(lambda: setattr(pr, "log", orig))

    def p(self, name):
        return os.path.join(self.d.name, name)


class AdminKeysTest(TmpCase):
    """A-3: keys.json の "admin": true を読み・書き直しても消さない。"""

    def test_roundtrip_keeps_admin(self):
        kp = self.p("keys.json")
        pr.save_keys({"f7": pr.Entry(KEY, None, None, None, True), "x7": pr.Entry(OTHER, None, None, None)}, kp)
        keys = pr.load_keys(kp)
        self.assertTrue(keys["f7"].admin)
        self.assertFalse(keys["x7"].admin)
        pr.save_keys(keys, kp)   # 書き直しても残る（revoke・qrsaved・pair はこの形で書き直す）
        self.assertTrue(pr.load_keys(kp)["f7"].admin)
        with open(kp, encoding="utf-8") as f:
            raw = json.load(f)
        self.assertIs(raw["f7"]["admin"], True)
        self.assertNotIn("admin", raw["x7"], "admin でない端末には書かない")

    def test_only_json_true_counts(self):
        kp = self.p("keys.json")
        with open(kp, "w", encoding="utf-8") as f:
            json.dump({"a": {"key": KEY.hex(), "admin": "true"}, "b": {"key": KEY.hex(), "admin": 1},
                       "c": {"key": KEY.hex(), "admin": True}, "d": KEY.hex()}, f)
        keys = pr.load_keys(kp)
        self.assertEqual({k: v.admin for k, v in keys.items()}, {"a": False, "b": False, "c": True, "d": False})

    def test_entry_positional_compat(self):
        e = pr.Entry(KEY, None, None, None)   # 既存の呼び方（4つ）
        self.assertFalse(e.admin)
        self.assertFalse(pr.Entry(KEY, "1.2.3.4", "S1").admin)
        self.assertTrue(e._replace(serial="S1", admin=True).admin)
        self.assertTrue(e._replace(admin=True)._replace(serial="S9").admin, "serial を替えても admin は残る")


SECRET = "SECRET-TOKEN-zzzzzzzzzzzzzzzz"   # 偽の秘密。どの出口（記録・auth_state.json・スマホへの行）にも出てはいけない


def jwt(exp_s, secret=SECRET):
    """署名の無い偽の JWT（2つ目に exp だけ）。"""
    def seg(o):
        return base64.urlsafe_b64encode(json.dumps(o).encode()).decode().rstrip("=")
    return "%s.%s.%s" % (seg({"alg": "none"}), seg({"exp": exp_s, "sub": secret}), "sig-" + secret)


class AuthLayer1Test(TmpCase):
    """B-3 層①: 認証ファイルの期限の数値だけで切れを見分ける（通信ゼロ・秘密は取り出さない）。"""

    NOW = 1_800_000_000   # 秒

    def setUp(self):
        super().setUp()
        self.now = [float(self.NOW)]
        self.env = {}
        self.dirs = {"claude": self.p("claude"), "codex": self.p("codex"), "gemini": self.p("gemini")}
        for d in self.dirs.values():
            os.makedirs(d)
        self.paths = {"claude": os.path.join(self.dirs["claude"], ".credentials.json"),
                      "codex": os.path.join(self.dirs["codex"], "auth.json"),
                      "gemini": os.path.join(self.dirs["gemini"], "oauth_creds.json")}
        self.st = pr.AuthState(path=self.p("auth_state.json"), clock=lambda: self.now[0], cred_path=lambda who: self.paths.get(who),
                               env=self.env)

    def put(self, who, obj, mtime=None):
        with open(self.paths[who], "w", encoding="utf-8") as f:
            f.write(obj if isinstance(obj, str) else json.dumps(obj))
        if mtime is not None:
            os.utime(self.paths[who], (mtime, mtime))

    def claude(self, exp_s, refresh=True, rexp_s=None, **kw):
        o = {"accessToken": SECRET, "expiresAt": int(exp_s * 1000)}
        if refresh:
            o["refreshToken"] = SECRET + "-r"
        if rexp_s is not None:
            o["refreshTokenExpiresAt"] = int(rexp_s * 1000)
        o.update(kw)
        return {"claudeAiOauth": o, "mcpOAuth": {}}

    def test_claude_expired_without_refresh_is_expired(self):
        self.put("claude", self.claude(self.NOW - 10, refresh=False), mtime=self.NOW - 100)
        self.assertTrue(self.st.expired("claude"))
        self.assertEqual(self.st.snapshot()["claude"]["reason"], "oauth_expired")
        self.assertTrue(self.st.snapshot()["claude"]["ever_logged_in"])

    def test_claude_expired_access_with_live_refresh_is_alive(self):
        self.put("claude", self.claude(self.NOW - 10, refresh=True), mtime=self.NOW - 100)   # CLI が自分で更新する
        self.assertFalse(self.st.expired("claude"))
        self.put("claude", self.claude(self.NOW - 10, refresh=True, rexp_s=self.NOW + 3600), mtime=self.NOW - 90)
        self.assertFalse(self.st.expired("claude"))

    def test_claude_refresh_token_itself_expired(self):
        self.put("claude", self.claude(self.NOW - 10, refresh=True, rexp_s=self.NOW - 1), mtime=self.NOW - 100)
        self.assertTrue(self.st.expired("claude"), "更新用の鍵の期限も切れた＝もう更新できない")

    def test_claude_future_is_alive(self):
        self.put("claude", self.claude(self.NOW + 3600, refresh=False), mtime=self.NOW - 100)
        self.assertFalse(self.st.expired("claude"))
        self.assertTrue(self.st.snapshot()["claude"]["ever_logged_in"])

    def test_time_passing_without_file_change_turns_expired(self):
        self.put("claude", self.claude(self.NOW + 60, refresh=False), mtime=self.NOW - 100)
        self.assertFalse(self.st.expired("claude"))
        self.now[0] = self.NOW + 120   # ファイルは同じ・時計だけ進む＝判定は毎回今の時刻で
        self.assertTrue(self.st.expired("claude"))

    def test_relogin_clears_by_mtime_and_numbers(self):
        self.put("claude", self.claude(self.NOW - 10, refresh=False), mtime=self.NOW - 100)
        self.assertTrue(self.st.expired("claude"))
        self.put("claude", self.claude(self.NOW + 7200, refresh=True), mtime=self.NOW - 5)   # 再ログイン
        self.assertFalse(self.st.expired("claude"))
        self.assertEqual(self.st.snapshot()["claude"]["reason"], "")

    def test_codex_jwt_exp_and_refresh(self):
        self.put("codex", {"OPENAI_API_KEY": None, "tokens": {"access_token": jwt(self.NOW - 5), "refresh_token": ""}}, mtime=self.NOW - 50)
        self.assertTrue(self.st.expired("codex"))
        self.put("codex", {"OPENAI_API_KEY": None, "tokens": {"access_token": jwt(self.NOW - 5), "refresh_token": SECRET}}, mtime=self.NOW - 40)
        self.assertFalse(self.st.expired("codex"), "更新用の鍵があれば生きている")
        self.put("codex", {"OPENAI_API_KEY": "sk-" + SECRET, "tokens": None}, mtime=self.NOW - 30)
        self.assertFalse(self.st.expired("codex"), "API の鍵の Codex は期限が無い")

    def test_gemini_expiry_date(self):
        self.put("gemini", {"access_token": SECRET, "expiry_date": (self.NOW - 1) * 1000}, mtime=self.NOW - 50)
        self.assertTrue(self.st.expired("gemini"))
        self.put("gemini", {"access_token": SECRET, "refresh_token": SECRET, "expiry_date": (self.NOW - 1) * 1000}, mtime=self.NOW - 40)
        self.assertFalse(self.st.expired("gemini"))

    def test_unreadable_is_not_expired(self):
        for body in ("{", "", "[]", "null", '{"claudeAiOauth": "x"}', '{"claudeAiOauth": {"expiresAt": "soon"}}'):
            self.put("claude", body, mtime=self.NOW - 10)
            self.assertFalse(self.st.expired("claude"), body)
        self.assertFalse(self.st.expired("codex"), "ファイルが無い＝証拠が無い（未ログインは agent_logged_in の役）")
        self.assertFalse(self.st.expired("agy"), "認証ファイルを知らない係は層①では切れにしない")

    def test_too_big_is_not_read(self):
        self.put("claude", "x" * (300 * 1024), mtime=self.NOW - 10)
        self.assertFalse(self.st.expired("claude"))

    def test_env_key_means_not_expired(self):
        self.put("claude", self.claude(self.NOW - 10, refresh=False), mtime=self.NOW - 100)
        self.env["ANTHROPIC_API_KEY"] = "sk-" + SECRET   # agent_env が落とす＝子の CLI には届かない＝数えない
        self.assertTrue(self.st.expired("claude"))
        self.env["CLAUDE_CODE_OAUTH_TOKEN"] = SECRET     # 子に届く環境変数の鍵で動く CLI は切れではない
        self.assertFalse(self.st.expired("claude"))

    def test_parse_only_when_file_changes(self):
        self.put("claude", self.claude(self.NOW + 3600, refresh=False), mtime=self.NOW - 100)
        calls = []
        orig = self.st._numbers
        self.st._numbers = lambda who, path: (calls.append(who), orig(who, path))[1]
        for _ in range(5):
            self.st.expired("claude")
        self.assertEqual(calls, ["claude"], "同じ (mtime, 大きさ) なら読み直さない")

    def test_state_file_has_no_secrets(self):
        self.put("claude", self.claude(self.NOW - 10, refresh=False), mtime=self.NOW - 100)
        self.put("codex", {"tokens": {"access_token": jwt(self.NOW - 5), "refresh_token": ""}}, mtime=self.NOW - 100)
        self.st.expired("claude")
        self.st.expired("codex")
        with open(self.p("auth_state.json"), encoding="utf-8") as f:
            text = f.read()
        self.assertNotIn("SECRET", text)
        self.assertNotIn("zzzz", text)
        data = json.loads(text)
        for who in ("claude", "codex"):
            for k, v in data[who].items():
                self.assertIsInstance(v, (bool, int, str), k)
                if isinstance(v, str):
                    self.assertLess(len(v), 24, "長い字（秘密かもしれない物）は書かない")
        self.assertNotIn("SECRET", " ".join(self.logs))

    def test_state_persists_and_broken_file_starts_empty(self):
        self.put("claude", self.claude(self.NOW - 10, refresh=False), mtime=self.NOW - 100)
        self.st.expired("claude")
        st2 = pr.AuthState(path=self.p("auth_state.json"), clock=lambda: self.now[0], cred_path=lambda who: self.paths.get(who), env={})
        self.assertTrue(st2.snapshot()["claude"]["ever_logged_in"])
        with open(self.p("auth_state.json"), "w", encoding="utf-8") as f:
            f.write("{broken")
        st3 = pr.AuthState(path=self.p("auth_state.json"), clock=lambda: self.now[0], cred_path=lambda who: self.paths.get(who), env={})
        self.assertFalse(st3.snapshot()["claude"]["expired"])


class AuthLayer23Test(AuthLayer1Test):
    """B-3 層②（実行時の印）・層③（軽い状態確認）。層①の道具立てを使い回す（層①の試験は親の分が走るので打ち消す）。"""

    def test_l2_mark_expired_and_ok(self):
        self.put("claude", self.claude(self.NOW + 3600, refresh=True), mtime=self.NOW - 100)
        self.assertFalse(self.st.expired("claude"))
        self.st.mark_expired("claude")
        self.assertTrue(self.st.expired("claude"))
        self.assertEqual(self.st.snapshot()["claude"]["reason"], "runtime_401")
        self.st.mark_ok("claude")
        self.assertFalse(self.st.expired("claude"))
        self.assertEqual(self.st.snapshot()["claude"]["last_ok_at"], self.NOW)

    def test_l2_cleared_by_newer_file(self):
        self.put("claude", self.claude(self.NOW + 3600, refresh=True), mtime=self.NOW - 100)
        self.st.mark_expired("claude")
        self.assertTrue(self.st.expired("claude"))
        self.put("claude", self.claude(self.NOW + 7200, refresh=True), mtime=self.NOW - 10)   # 再ログイン
        self.assertFalse(self.st.expired("claude"))

    def test_l2_not_cleared_by_l3_alive(self):
        self.put("claude", self.claude(self.NOW + 3600, refresh=True), mtime=self.NOW - 100)
        self.st.mark_expired("claude")
        self.st.mark_status("claude", True)
        self.assertTrue(self.st.expired("claude"), "サーバー側で失効した鍵は auth status が真と言う＝層②の切れは解かない")

    def test_l2_numbers_alive_does_not_clear_runtime(self):
        self.put("claude", self.claude(self.NOW + 3600, refresh=True), mtime=self.NOW - 100)
        self.st.mark_expired("claude")
        self.assertTrue(self.st.expired("claude"), "期限の数値が生きていても、実行で切れたと分かった物は戻さない")

    def test_l2_agy_without_files(self):
        self.assertFalse(self.st.expired("agy"))
        self.st.mark_expired("agy")
        self.assertTrue(self.st.expired("agy"))
        self.st.mark_ok("agy")
        self.assertFalse(self.st.expired("agy"))

    def test_l3_logged_out_needs_cred_file(self):
        self.st.mark_status("claude", False)   # ファイルが無い＝未ログイン（2）の役＝切れにしない
        self.assertFalse(self.st.snapshot()["claude"]["expired"])
        self.put("claude", self.claude(self.NOW + 3600, refresh=True), mtime=self.NOW - 100)
        self.st.mark_status("claude", False)
        self.assertTrue(self.st.expired("claude"))
        self.assertEqual(self.st.snapshot()["claude"]["reason"], "status_logged_out")
        self.st.mark_status("claude", None)    # 分からない＝何も変えない
        self.assertTrue(self.st.expired("claude"))
        self.st.mark_status("claude", True)    # 層③由来は層③の「ログイン中」で解ける
        self.assertFalse(self.st.expired("claude"))

    def test_l3_logged_in_sets_ever(self):
        self.st.mark_status("codex", True)
        self.assertTrue(self.st.snapshot()["codex"]["ever_logged_in"])


class FakeRun:
    def __init__(self, outs):
        self.outs, self.calls = outs, []

    def __call__(self, argv, **kw):
        self.calls.append((argv, kw))
        o = self.outs.get(os.path.basename(argv[0]).split(".")[0])
        if isinstance(o, Exception):
            raise o
        import types
        if isinstance(o, tuple):   # (標準出力, 標準エラー)
            return types.SimpleNamespace(returncode=0, stdout=o[0].encode(), stderr=o[1].encode())
        return types.SimpleNamespace(returncode=0, stdout=o if isinstance(o, bytes) else (o or "").encode(), stderr=b"")


class AuthProbeTest(TmpCase):
    """層③: 出力を真偽だけにして捨てる・時間切れや変な出力は何も変えない・子の起こし方（5 秒・ウィンドウなし）。"""

    def setUp(self):
        super().setUp()
        self.p_claude = self.p("claude-creds.json")
        with open(self.p_claude, "w", encoding="utf-8") as f:
            f.write("{}")
        self.st = pr.AuthState(path=self.p("auth_state.json"), cred_path=lambda w: self.p_claude if w == "claude" else None, env={})

    def probe(self, outs):
        run = FakeRun(outs)
        pr.AuthProbe(self.st, runner=run, which=lambda n: "C:/bin/%s.exe" % n if n in ("claude", "codex") else None).probe_once()
        return run

    def test_claude_logged_out_then_in(self):
        info = '{"loggedIn": false, "email": "%s@example.com", "orgName": "%s"}' % (SECRET, SECRET)
        run = self.probe({"claude": info, "codex": "Logged in using ChatGPT\n"})
        self.assertTrue(self.st.snapshot()["claude"]["expired"])
        self.assertTrue(self.st.snapshot()["codex"]["ever_logged_in"])
        self.assertEqual([c[0][1:] for c in run.calls], [["auth", "status"], ["login", "status"]])
        self.assertEqual({c[1]["timeout"] for c in run.calls}, {pr.AUTH_PROBE_TIMEOUT_S})
        self.assertNotIn("SECRET", " ".join(self.logs), "出力の中身（メール・組織名）は記録に出さない")
        with open(self.p("auth_state.json"), encoding="utf-8") as f:
            self.assertNotIn("SECRET", f.read())
        self.probe({"claude": '{"loggedIn": true}'})
        self.assertFalse(self.st.snapshot()["claude"]["expired"], "層③由来は層③の「ログイン中」で解ける")

    def test_codex_writes_to_stderr(self):
        """codex login status は標準エラーへ書く。"""
        self.probe({"claude": "", "codex": ("", "Logged in using ChatGPT")})
        self.assertTrue(self.st.snapshot()["codex"]["ever_logged_in"])
        self.assertTrue(any("codex の状態確認＝ログイン中" in m for m in self.logs))

    def test_codex_not_logged_in(self):
        self.p_codex = self.p("auth.json")
        with open(self.p_codex, "w") as f:
            f.write("{}")
        self.st = pr.AuthState(path=self.p("a2.json"), cred_path=lambda w: self.p_codex if w == "codex" else None, env={})
        self.probe({"claude": "garbage", "codex": "Not logged in\n"})
        self.assertTrue(self.st.snapshot()["codex"]["expired"])
        self.assertFalse(self.st.snapshot()["claude"]["expired"])

    def test_failures_change_nothing(self):
        import subprocess
        for outs in ({"claude": subprocess.TimeoutExpired("claude", 5), "codex": FileNotFoundError("x")},
                     {"claude": "not json", "codex": ""}, {"claude": '{"loggedIn": "no"}', "codex": "weird"},
                     {"claude": "[]", "codex": "\n\n"}):
            self.probe(outs)
            self.assertEqual(self.st.snapshot()["claude"], pr.AuthState._blank(), outs)
            self.assertEqual(self.st.snapshot()["codex"], pr.AuthState._blank(), outs)

    def test_missing_cli_is_skipped(self):
        run = FakeRun({})
        pr.AuthProbe(self.st, runner=run, which=lambda n: None).probe_once()
        self.assertEqual(run.calls, [])
        run = FakeRun({})
        pr.AuthProbe(self.st, runner=run, which=lambda n: "C:/Users/x/AppData/Local/Microsoft/WindowsApps/%s.exe" % n).probe_once()
        self.assertEqual(run.calls, [], "ストアの呼び出し口は使わない")

    def test_loop_interval_and_stop(self):
        calls = []
        pr_ = pr.AuthProbe(self.st, runner=FakeRun({}), which=lambda n: None, interval=0.05)
        pr_.probe_once = lambda: calls.append(1)
        pr_.start()
        deadline = __import__("time").monotonic() + 3
        while len(calls) < 3 and __import__("time").monotonic() < deadline:
            __import__("time").sleep(0.01)
        pr_.stop()
        self.assertGreaterEqual(len(calls), 3)
        self.assertEqual(pr.AUTH_PROBE_S, 6 * 3600)


def b64k(k):
    return base64.urlsafe_b64encode(k).decode("ascii").rstrip("=")


class VouchCheckArgsTest(unittest.TestCase):
    """A-1: vouch・vouchok の形。"""

    def test_vouch_forms(self):
        k = b64k(KEY)
        self.assertEqual(pr.check_args("vouch", ["qabc123", k, "120"]), ("qabc123", KEY, 120))
        self.assertEqual(pr.check_args("vouch", ["qabcdef123456", k, "1"]), ("qabcdef123456", KEY, 1))
        for bad in (["qabc12", k, "121"], ["qabc123", k, "0"], ["qabc123", k, "-1"], ["qabc123", k, "1e2"], ["qabc123", k],
                    ["qabc123", k, "10", "x"], ["zabc123", k, "10"], ["qabc12", k, "10"], ["qABC123", k, "10"], ["qabcdef1234567", k, "10"],
                    ["qabc123", k[:-1], "10"], ["qabc123", k + "A", "10"], ["qabc123", "!" * 43, "10"]):
            with self.assertRaises(pr.Bad, msg=str(bad)):
                pr.check_args("vouch", bad)

    def test_vouchok_forms(self):
        self.assertEqual(pr.check_args("vouchok", ["qabc123", "0420"]), ("qabc123", "0420"))
        for bad in (["qabc123", "042"], ["qabc123", "04200"], ["qabc123", "04２0"], ["qabc123"], ["x", "0420"], ["qabc123", "0420", "1"]):
            with self.assertRaises(pr.Bad, msg=str(bad)):
                pr.check_args("vouchok", bad)

    def test_sessions_10(self):
        self.assertEqual(pr.check_args("sessions", ["10"]), (True, 10))
        self.assertEqual(pr.check_args("sessions", ["11"]), (True, 11))   # 物の塊
        self.assertEqual(pr.check_args("sessions", ["9"]), (True, 9))
        with self.assertRaises(pr.Bad):
            pr.check_args("sessions", ["12"])


class VouchServerBase(TmpCase):
    """実サーバー（TLS なしの試験用）＋ VouchDesk ＋ 偽のスマホ。知らせは偽（本物の チャットには送らない）。"""

    F7, XK = bytes(range(10, 42)), bytes(range(20, 52))
    TEMP = bytes(range(60, 92))      # 紹介状の仮の鍵（新スマホが QR で受け取る）
    NEWK = bytes(range(100, 132))    # 新スマホの本鍵 K'

    def setUp(self):
        super().setUp()
        self.kpath = self.p("keys.json")
        pr.save_keys({"f7": pr.Entry(self.F7, None, None, None, True), "x7pro": pr.Entry(self.XK, None, None, None)}, self.kpath)
        self.srv = pr.Server(pr.Pad(FakeInj()), port=0, keys=pr.KeyCache(self.kpath), idle=5.0)
        self.events = []
        self.vd = pr.VouchDesk(self.srv.keys, path=self.kpath, phones=self.p("phones.json"), ppath=self.p("pending.json"),
                               notify=lambda kind, **kw: self.events.append((kind, kw)))
        self.srv.vouch = self.vd
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)

    def conn(self, dev, key):
        c = Client(self.srv.port, key=key, dev=dev)
        self.addCleanup(c.close)
        c.s.settimeout(8)
        return c

    def admin(self, dev="f7", key=None):
        c = self.conn(dev, key or self.F7)
        c.send("ping")
        return c

    def ask(self, c, cmd, prefix):
        """鍵の通った接続へ命令を送り、prefix で始まる署名つきの返事（本文）を返す。"""
        c.s.sendall((c.line(cmd) + "\n").encode())
        while True:
            r = c.f.readline().strip()
            self.assertTrue(r, "接続が閉じた")
            if r.startswith("ng"):
                return r
            body, mac = r.rsplit(" ", 1)
            self.assertEqual(pr.sign_reply(c.key, c.nonce, body), mac, r)
            if body.startswith(prefix):
                return body

    def vouch(self, c, dev="qa1b2c3", ttl=100, key=None):
        return self.ask(c, "vouch %s %s %d" % (dev, b64k(key or self.TEMP), ttl), "vouched")

    def phone(self, dev="qa1b2c3", code="0420", model="ZenFone 5", key=None):
        c = Client(self.srv.port, key=key or self.TEMP, dev=dev)
        self.addCleanup(c.close)
        c.s.settimeout(8)
        c.s.sendall((c.line("qrpair %s %s %s" % (self.NEWK.hex(), code, b64k(model.encode()))) + "\n").encode())
        return c

    def read_signed(self, c, key=None):
        r = c.f.readline().strip()
        if not r or r.startswith("ng"):
            return r
        body, mac = r.rsplit(" ", 1)
        self.assertEqual(pr.sign_reply(key or self.NEWK, c.nonce, body), mac, r)
        return body

    def wait_for(self, pred, s=3.0):
        end = time.monotonic() + s
        while time.monotonic() < end:
            if pred():
                return True
            time.sleep(0.02)
        return False

    def kinds(self):
        return [k for k, _ in self.events]


class VouchFlowTest(VouchServerBase):
    def test_full_flow(self):
        f7 = self.admin()
        self.assertEqual(self.vouch(f7), "vouched qa1b2c3 ok")
        ph = self.phone()
        self.assertEqual(self.read_signed(ph), "qrwait")
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 ok")
        body = self.read_signed(ph)
        self.assertRegex(body, r"^qrok zenfone-5")
        name = body.split()[1]
        self.assertNotIn(name, pr.load_keys(self.kpath), "電話が書いた知らせの前は書かない")
        ph.dev, ph.key = name, self.NEWK
        ph.s.sendall((ph.line("qrsaved") + "\n").encode())
        self.assertEqual(self.read_signed(ph), "qrdone")
        keys = pr.load_keys(self.kpath)
        self.assertEqual(keys[name].key, self.NEWK)
        self.assertFalse(keys[name].admin, "新端末は admin にならない")
        self.assertTrue(keys["f7"].admin, "出した admin の印は残る")
        self.assertNotIn("qa1b2c3", keys, "仮の名・仮の鍵は入れない")
        with open(self.p("phones.json"), encoding="utf-8") as f:
            ph_json = json.load(f)
        self.assertEqual((ph_json[name]["how"], ph_json[name]["by"]), ("vouch", "f7"))
        self.assertTrue(self.wait_for(lambda: "registered" in self.kinds()))
        self.assertEqual([e for e in self.events if e[0] == "registered"][0][1]["by"], "f7")
        c2 = self.conn(name, self.NEWK)   # 本当の鍵でふつうにつながる
        self.assertTrue(c2.send("ping").startswith("ok "))
        # 秘密は記録にも知らせにも出ない
        blob = " ".join(self.logs) + json.dumps(self.events, default=str)
        for secret in (self.TEMP.hex(), self.NEWK.hex(), b64k(self.TEMP), "0420"):
            self.assertNotIn(secret, blob)
        # 使い終わった紹介状へ後から名乗る＝ng used＋知らせ
        late = Client(self.srv.port, key=self.TEMP, dev="qa1b2c3")
        self.addCleanup(late.close)
        late.s.settimeout(8)
        late.s.sendall((late.line("qrpair %s 0420 %s" % (self.NEWK.hex(), b64k(b"X"))) + "\n").encode())
        self.assertEqual(late.f.readline().strip(), "ng used")
        self.assertTrue(self.wait_for(lambda: "late" in self.kinds()))

    def test_wrong_code_three_times_discards(self):
        f7 = self.admin()
        self.vouch(f7)
        ph = self.phone(code="0420")
        self.assertEqual(self.read_signed(ph), "qrwait")
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 1111", "vouchoked"), "vouchoked qa1b2c3 wrong 2")
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 2222", "vouchoked"), "vouchoked qa1b2c3 wrong 1")
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 3333", "vouchoked"), "vouchoked qa1b2c3 gone")
        self.assertEqual(self.read_signed(ph), "qrno")
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 gone", "合う番号でももう遅い")
        self.assertTrue(self.wait_for(lambda: "wrong" in self.kinds()))
        self.assertEqual([k for k in pr.load_keys(self.kpath)], ["f7", "x7pro"])

    def test_vouchok_before_claim_waits_and_is_not_kept(self):
        f7 = self.admin()
        self.vouch(f7)
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 wait")
        ph = self.phone(code="0420")
        self.assertEqual(self.read_signed(ph), "qrwait")
        time.sleep(0.5)
        self.assertEqual(self.vd.verdict(self.vd.offers["qa1b2c3"]["oid"], "0420"), "wait", "先に打った番号は預からない")

    def test_second_claim_discards_all(self):
        f7 = self.admin()
        self.vouch(f7)
        ph = self.phone(model="First")
        self.assertEqual(self.read_signed(ph), "qrwait")
        ph2 = self.phone(model="Second")
        self.assertEqual(ph2.f.readline().strip(), "ng used")
        self.assertTrue(self.wait_for(lambda: "used" in self.kinds()))
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 gone")
        self.assertEqual(self.read_signed(ph), "qrno")

    def test_expired_offer(self):
        clock = [1000.0]
        self.vd.clock = lambda: clock[0]
        f7 = self.admin()
        self.vouch(f7, ttl=30)
        clock[0] += 31
        ph = self.phone()
        self.assertEqual(ph.f.readline().strip(), "ng key", "名乗りの無いまま期限を過ぎた紹介状は使えない")

    def test_admin_revoked_before_save(self):
        f7 = self.admin()
        self.vouch(f7)
        ph = self.phone()
        self.assertEqual(self.read_signed(ph), "qrwait")
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 ok")
        body = self.read_signed(ph)
        name = body.split()[1]
        pr.save_keys({"f7": pr.Entry(self.F7, None, None, None, False), "x7pro": pr.Entry(self.XK, None, None, None)}, self.kpath)   # admin を外した
        ph.dev, ph.key = name, self.NEWK
        ph.s.sendall((ph.line("qrsaved") + "\n").encode())
        self.assertEqual(self.read_signed(ph), "qrno")
        self.assertNotIn(name, pr.load_keys(self.kpath))

    def test_name_taken_while_waiting(self):
        f7 = self.admin()
        self.vouch(f7)
        ph = self.phone(model="ZenFone 5")
        self.assertEqual(self.read_signed(ph), "qrwait")
        self.ask(f7, "vouchok qa1b2c3 0420", "vouchoked")
        name = self.read_signed(ph).split()[1]
        keys = pr.load_keys(self.kpath)
        keys[name] = pr.Entry(OTHER, None, None, None)   # 待つ間にほかで同じ名前が入った
        pr.save_keys(keys, self.kpath)
        ph.dev, ph.key = name, self.NEWK
        ph.s.sendall((ph.line("qrsaved") + "\n").encode())
        self.assertEqual(ph.f.readline().strip(), "", "待つ間に名前が取られた＝何も返さず閉じる")
        self.assertEqual(pr.load_keys(self.kpath)[name].key, OTHER, "上書きしない")


class VouchGateTest(VouchServerBase):
    def caps_on_wire(self, dev, key):
        """鍵の通った最初の ok の後に来る caps の行（署名つき）を読んで返す。"""
        c = self.conn(dev, key)
        c.s.sendall((c.line("ping") + "\n").encode())
        while True:
            r = c.f.readline().strip()
            self.assertTrue(r, "接続が閉じた")
            body, mac = r.rsplit(" ", 1)
            self.assertEqual(pr.sign_reply(c.key, c.nonce, body), mac, r)
            if body.startswith("caps "):
                return body.split()

    def test_vouchadm_only_for_admin_device(self):
        """caps の vouchadm は admin の端末の接続にだけ。admin でない端末・名乗り前・BLE には出さない。"""
        self.assertIn("vouchadm", self.caps_on_wire("f7", self.F7))
        self.assertIn("vouch", self.caps_on_wire("f7", self.F7), "vouch の印は今までどおり")
        x7 = self.caps_on_wire("x7pro", self.XK)
        self.assertNotIn("vouchadm", x7)
        self.assertIn("vouch", x7, "admin でない端末にも vouch の印は今までどおり（古い電話への害なし）")
        self.assertNotIn(" vouchadm", self.srv.caps("usb"), "名乗り前（dev なし）には出さない")
        self.assertNotIn(" vouchadm", self.srv.caps("usb", "nobody"), "keys に無い名前には出さない")
        self.assertNotIn(" vouchadm", self.srv.caps("ble", "f7"), "BLE の道は vouch ごと出さない")
        self.assertIn(" vouchadm", self.srv.caps("wifi", "f7"))

    def test_vouchadm_follows_admin_flag_off(self):
        keys = pr.load_keys(self.kpath)
        keys["f7"] = pr.Entry(self.F7, None, None, None, False)   # admin を外した
        pr.save_keys(keys, self.kpath)
        self.assertNotIn("vouchadm", self.caps_on_wire("f7", self.F7))
        # 印が無くても出す側の判定は今までどおり（偽のスマホが印を無視して送っても noadmin）
        self.assertEqual(self.vouch(self.admin("f7", self.F7)), "vouched qa1b2c3 noadmin")
        self.assertTrue(self.wait_for(lambda: "nonadmin" in self.kinds()), "印に依らず PC は警告も出す")

    def test_non_admin_refused_and_reported(self):
        x7 = self.admin("x7pro", self.XK)
        self.assertEqual(self.vouch(x7), "vouched qa1b2c3 noadmin")
        self.assertEqual(self.ask(x7, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 noadmin")
        self.assertEqual(self.vd.offers, {})
        self.assertTrue(self.wait_for(lambda: "nonadmin" in self.kinds()))
        self.assertNotIn("qa1b2c3", pr.load_keys(self.kpath))

    def test_pc_client_admin_cannot_vouch(self):
        """PC 版の鍵（"kind": "pc"）は admin を付けても vouch・vouchok は noadmin・印 vouchadm も無い。"""
        keys = pr.load_keys(self.kpath)
        keys["tactpc"] = pr.Entry(OTHER, None, None, None, True, "pc")
        pr.save_keys(keys, self.kpath)
        self.assertNotIn("vouchadm", self.caps_on_wire("tactpc", OTHER))
        pc = self.admin("tactpc", OTHER)
        self.assertEqual(self.vouch(pc), "vouched qa1b2c3 noadmin")
        self.assertEqual(self.ask(pc, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 noadmin")
        self.assertEqual(self.vd.offers, {})
        self.assertTrue(self.wait_for(lambda: "nonadmin" in self.kinds()))

    def test_may_save_refuses_pc_client_admin(self):
        """紹介状を出した後に出した名前が PC 版の admin の鍵に替わっていたら確定しない（may_save が偽＝qrno）。"""
        f7 = self.admin()
        self.vouch(f7)
        ph = self.phone()
        self.assertEqual(self.read_signed(ph), "qrwait")
        self.assertEqual(self.ask(f7, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 ok")
        name = self.read_signed(ph).split()[1]
        oid = self.vd.offers["qa1b2c3"]["oid"]
        self.assertTrue(self.vd.may_save(oid), "電話の admin のままなら確定してよい")
        keys = pr.load_keys(self.kpath)
        keys["f7"] = pr.Entry(self.F7, None, None, None, True, "pc")   # admin のまま PC 版の鍵に
        pr.save_keys(keys, self.kpath)
        self.assertFalse(self.vd.may_save(oid), "PC 版の admin では紹介状を確定させない")
        ph.dev, ph.key = name, self.NEWK
        ph.s.sendall((ph.line("qrsaved") + "\n").encode())
        self.assertEqual(self.read_signed(ph), "qrno")
        self.assertNotIn(name, pr.load_keys(self.kpath))

    def test_other_admin_cannot_confirm(self):
        keys = pr.load_keys(self.kpath)
        keys["g8"] = pr.Entry(OTHER, None, None, None, True)
        pr.save_keys(keys, self.kpath)
        f7, g8 = self.admin(), self.admin("g8", OTHER)
        self.vouch(f7)
        ph = self.phone()
        self.assertEqual(self.read_signed(ph), "qrwait")
        self.assertEqual(self.ask(g8, "vouchok qa1b2c3 0420", "vouchoked"), "vouchoked qa1b2c3 noadmin", "出した admin だけが番号を送れる")

    def test_taken_full_rate(self):
        keys = pr.load_keys(self.kpath)
        keys["qabcdef"] = pr.Entry(OTHER, None, None, None)
        pr.save_keys(keys, self.kpath)
        f7 = self.admin()
        self.assertEqual(self.vouch(f7, "qabcdef"), "vouched qabcdef taken", "keys にある名前")
        self.assertEqual(self.vouch(f7, "qa00001"), "vouched qa00001 ok")
        self.assertEqual(self.vouch(f7, "qa00001"), "vouched qa00001 taken", "預かり中の名前")
        pr_path = self.p("pending.json")
        with open(pr_path, "w", encoding="utf-8") as f:
            json.dump({"qa9e0d1": {"key": "00" * 32, "addr": None, "until": time.time() + 600}}, f)
        self.assertEqual(self.vouch(f7, "qa9e0d1"), "vouched qa9e0d1 taken", "保留の名前")
        for i in range(2, 5):
            self.assertEqual(self.vouch(f7, "qa0000%d" % i), "vouched qa0000%d ok" % i)
        self.assertEqual(self.vouch(f7, "qa00005"), "vouched qa00005 full", "同時 4 件まで")

    def test_rate_limit(self):
        clock = [1000.0]
        self.vd.clock = lambda: clock[0]
        f7 = self.admin()
        for i in range(8):
            self.assertEqual(self.vouch(f7, "qb%05d" % i, ttl=1), "vouched qb%05d ok" % i)
            clock[0] += 2   # 期限が切れる＝同時の数では詰まらない
        self.assertEqual(self.vouch(f7, "qb99999"), "vouched qb99999 full", "10 分に 8 件まで")
        clock[0] += 700
        self.assertEqual(self.vouch(f7, "qb99998"), "vouched qb99998 ok")

    def test_bad_form_closes(self):
        f7 = self.admin()
        r = self.ask(f7, "vouch qa1b2c3 %s 121" % b64k(self.TEMP), "vouched")
        self.assertTrue(r.startswith("ng"), r)

    def test_off_and_route(self):
        f7 = self.admin()
        self.srv.vouch = None
        self.assertEqual(self.vouch(f7), "vouched qa1b2c3 off")
        self.assertNotIn(" vouch", self.srv.caps("usb"))
        self.srv.vouch = self.vd
        self.assertIn(" vouch", self.srv.caps("usb"))
        self.assertNotIn(" vouch", self.srv.caps("ble"))
        self.assertEqual(self.srv._vouch("vouch", "f7", "ble", ("qa1b2c3", self.TEMP, 10)), "route")

    def test_temp_key_must_match(self):
        f7 = self.admin()
        self.vouch(f7)
        ph = self.phone(key=OTHER)   # 仮の鍵が違う
        self.assertTrue(ph.f.readline().strip().startswith("ng"))
        self.assertEqual(self.vd.offers["qa1b2c3"]["claim"], None)

    def test_vouch_log_has_no_key(self):
        f7 = self.admin()
        self.vouch(f7)
        blob = " ".join(self.logs)
        self.assertNotIn(self.TEMP.hex(), blob)
        self.assertNotIn(b64k(self.TEMP), blob)
        self.assertIn("qa1b2c3", blob)


class NotifierTest(TmpCase):
    def setUp(self):
        super().setUp()
        self.sent, self.toasts = [], []
        self.now = [100.0]
        self.n = pr.Notifier({}, send=lambda *a: self.sent.append(a), toast=lambda *a: self.toasts.append(a), clock=lambda: self.now[0], pc="加工")

    def drain(self):
        end = time.monotonic() + 3
        while time.monotonic() < end and (self.n.q.unfinished_tasks if False else not self.n.q.empty()):
            time.sleep(0.01)
        time.sleep(0.1)

    def test_registered_goes_to_chat_and_toast_without_secrets(self):
        self.n("registered", name="zenfone-5", model="ZenFone 5", by="f7", where="Wi-Fi 192.0.2.6")
        self.drain()
        self.assertEqual(len(self.sent), 1)
        self.assertEqual(self.sent[0][0], "ok")
        self.assertIn("zenfone-5", self.sent[0][2])
        self.assertIn("f7", self.sent[0][2])
        self.assertEqual(len(self.toasts), 1)

    def test_warn_is_throttled_per_kind(self):
        for _ in range(5):
            self.n("nonadmin", by="x7pro", where="USB")
        self.n("used", model="A", where="USB")
        self.drain()
        self.assertEqual(sorted(a[1] for a in self.sent), sorted(["Wa-Ai 紹介状を断った", "Wa-Ai 紹介状に2台目"]))
        self.now[0] += 601
        self.n("nonadmin", by="x7pro", where="USB")
        self.drain()
        self.assertEqual(len(self.sent), 3)

    def test_registered_not_throttled(self):
        for i in range(3):
            self.n("registered", name="n%d" % i, model="m", by="f7", where="w")
        self.drain()
        self.assertEqual(len(self.sent), 3)

    def test_failures_do_not_raise_or_leak(self):
        def boom(*a):
            raise OSError("webhook=%s" % SECRET)
        n = pr.Notifier({}, send=boom, toast=boom, clock=lambda: 0.0)
        n("registered", name="n", model="m", by="f7", where="w")
        end = time.monotonic() + 2
        while time.monotonic() < end and not any("送れなかった" in m for m in self.logs):
            time.sleep(0.02)
        self.assertTrue(any("送れなかった（OSError）" in m for m in self.logs))
        self.assertNotIn("SECRET", " ".join(self.logs), "例外の文は記録に出さない（型名だけ）")

    def test_queue_overflow_drops(self):
        gate = threading.Event()
        n = pr.Notifier({}, send=lambda *a: gate.wait(5), clock=lambda: 0.0)
        for i in range(pr.NOTIFY_QUEUE_MAX + 6):
            n("registered", name="n%d" % i, model="m", by="f7", where="w")
        self.assertTrue(any("あふれた" in m for m in self.logs))
        gate.set()

    def test_can_chat_needs_files(self):
        n = pr.Notifier({"notify": {"python": sys.executable, "slack_notify": self.p("none.py")}})
        self.assertFalse(n.can_slack())


class AuthTtlAndStabilityTest(AuthLayer1Test):
    """層②の切れは 6 時間で外れる・層①は同じファイルの間にばたつかない。"""

    def test_runtime_expiry_times_out(self):
        self.put("claude", self.claude(self.NOW + 99999, refresh=True), mtime=self.NOW - 100)
        self.st.mark_expired("claude")
        self.assertTrue(self.st.expired("claude"))
        self.now[0] = self.NOW + pr.AUTH_RUNTIME_TTL_S - 1
        self.assertTrue(self.st.expired("claude"))
        self.now[0] = self.NOW + pr.AUTH_RUNTIME_TTL_S + 1
        self.assertFalse(self.st.expired("claude"), "広い字の誤検知で永久に灰色にしない")
        self.st.mark_expired("agy")
        self.assertTrue(self.st.expired("agy"))
        self.now[0] += pr.AUTH_RUNTIME_TTL_S + 1
        self.assertFalse(self.st.expired("agy"), "認証ファイルが無い係（agy）も外れる")

    def test_status_expiry_has_no_ttl(self):
        self.put("claude", self.claude(self.NOW + 99999, refresh=True), mtime=self.NOW - 100)
        self.st.mark_status("claude", False)
        self.now[0] += pr.AUTH_RUNTIME_TTL_S * 3
        self.assertTrue(self.st.expired("claude"), "層③の切れは層③の「ログイン中」か再ログインで外れる")

    def test_no_flapping_on_same_file(self):
        self.put("claude", self.claude(self.NOW - 10, refresh=False), mtime=self.NOW - 100)
        seq = []
        for i in range(6):
            self.now[0] += 60
            seq.append(self.st.expired("claude"))
        self.assertEqual(seq, [True] * 6)

    def test_save_happens_outside_lock(self):
        held = []
        orig = pr._write_json

        def spy(obj, path):
            held.append(self.st.lock.locked())
            return orig(obj, path)
        pr._write_json = spy
        self.addCleanup(lambda: setattr(pr, "_write_json", orig))
        self.st.mark_expired("agy")
        self.assertEqual(held, [False], "ファイルへ書くのは錠の外")

    def test_huge_numbers_do_not_crash(self):
        self.put("claude", '{"claudeAiOauth": {"expiresAt": Infinity, "refreshToken": "x"}}', mtime=self.NOW - 100)
        self.assertFalse(self.st.expired("claude"))
        self.put("claude", '{"claudeAiOauth": {"expiresAt": 1e300, "refreshTokenExpiresAt": -5}}', mtime=self.NOW - 90)
        self.assertFalse(self.st.expired("claude"))


class LiveHookTest(TmpCase):
    """層②の差し込み口: LiveCli.done・Agents._run が auth_note を呼ぶ（AUTH が無ければ何もしない）。"""

    def setUp(self):
        super().setUp()
        self.st = pr.AuthState(path=self.p("auth_state.json"), cred_path=lambda w: None, env={})
        old = pr.AUTH
        pr.AUTH = self.st
        self.addCleanup(lambda: setattr(pr, "AUTH", old))

    def test_auth_note_and_helpers(self):
        pr.auth_note("claude", True)
        self.assertTrue(pr.auth_expired("claude"))
        self.assertTrue(pr.auth_expired("ccli"), "Claude の CLI の会話も同じ係")
        self.assertFalse(pr.auth_expired("codex"))
        pr.auth_note("ccli", False)
        self.assertFalse(pr.auth_expired("claude"))
        pr.auth_note("local", True)   # 知らない種類は何もしない
        pr.auth_note(None, True)
        pr.AUTH = None
        self.assertFalse(pr.auth_expired("claude"), "AUTH が無ければ偽（試験・Linux の読むだけの受け口）")
        pr.auth_note("claude", True)

    def test_livecli_done_marks(self):
        class Fake(pr.LiveCli):
            def __init__(s):
                s.ag = types_ns(lock=threading.Lock(), threads={"t1": {"kind": "xcli"}}, mono=time.monotonic)
                s.tid, s.busy, s.draft, s.failed, s.note, s.stopping, s.used = "t1", True, "", False, "", False, 0
        import types
        types_ns = types.SimpleNamespace
        f = Fake()
        f.done(pr.AGENT_LOGIN_ERR)
        self.assertTrue(pr.auth_expired("codex"))
        f2 = Fake()
        f2.done("")
        self.assertFalse(pr.auth_expired("codex"), "成功で終われば生きている")
        f3 = Fake()
        f3.done(pr.AGENT_LOGIN_ERR)
        f4 = Fake()
        f4.stopping = True
        f4.done("")
        self.assertTrue(pr.auth_expired("codex"), "止めた番は成功に数えない")
        f5 = Fake()
        f5.done("CLI が止まった（1）")
        self.assertTrue(pr.auth_expired("codex"), "ほかの失敗では変えない")


class Audit4Test(TmpCase):
    """軽微4件（gcli の監視・pair し直しで admin が落ちない・Python の版の並び）。"""

    def test_login_sig_watches_gcli(self):
        gone = set()
        ag = pr.Agents(root=self.p("agents"), which=lambda k: "C:/fake/" + k, runner=lambda *a, **k: None,
                       http=lambda *a, **k: (_ for _ in ()).throw(OSError("no llm")),
                       login=lambda k: True, expired=lambda k: k in gone)
        before = ag.login_sig()
        gone.add("gcli")
        self.assertNotEqual(ag.login_sig(), before, "gcli（Antigravity）がログイン切れ（3）になったら印が変わる＝agents の行を送り直す")
        self.assertIn(3, ag.login_sig())
        gone.clear()
        self.assertEqual(ag.login_sig(), before)

    def test_pair_again_keeps_admin(self):
        kp, pp = self.p("keys.json"), self.p("pending.json")
        pr.save_keys({"f7": pr.Entry(KEY, "192.0.2.9", None, None, True), "x7": pr.Entry(OTHER, None, None, None)}, kp)
        self.assertTrue(pr.keep_admin(pr.load_keys(kp), "f7"))
        self.assertFalse(pr.keep_admin(pr.load_keys(kp), "x7"), "admin でなければ付けない")
        self.assertFalse(pr.keep_admin(pr.load_keys(kp), "newone"), "新しい名前には付けない")
        now = [1000.0]
        runner = lambda *a, **k: (0, json.dumps([{"alias": "Wi-Fi", "ip": ["192.0.2.5"], "name": "x", "category": "Private", "gw": None, "gwmac": None}]))
        pr.pair_export("f7", None, "pc-charlie", runner=runner, pin="a" * 64, ppath=pp, clock=lambda: now[0], pc_addr="192.0.2.5", ts_addr="100.1.2.3")
        pr.pair_commit("f7", kp, pp, clock=lambda: now[0] + 5)
        ent = pr.load_keys(kp)["f7"]
        self.assertTrue(ent.admin, "同じ名前を pair し直しても admin は残る（落ちると vouch が noadmin＝誤報）")
        self.assertNotEqual(ent.key, KEY, "鍵は新しくなっている")
        pr.pair_export("x7", None, "pc-charlie", runner=runner, pin="a" * 64, ppath=pp, clock=lambda: now[0], pc_addr="192.0.2.5", ts_addr="100.1.2.3")
        pr.pair_commit("x7", kp, pp, clock=lambda: now[0] + 5)
        self.assertFalse(pr.load_keys(kp)["x7"].admin)

    def test_chat_python_is_newest_version(self):
        # ビルドした公開のビルドは環境変数の LOCALAPPDATA を見ない（利用者のホームから組み立てる）＝ホームごと一時の所へ
        base = os.path.join(self.d.name, "AppData", "Local", "Python")
        p = mock.patch.object(pr, "user_profile", lambda: self.d.name)
        p.start()
        self.addCleanup(p.stop)
        for v in ("pythoncore-3.9-64", "pythoncore-3.14-64", "pythoncore-3.12-64"):
            os.makedirs(os.path.join(base, v))
            open(os.path.join(base, v, "python.exe"), "w").close()
        sn = self.p("slack_notify.py")
        open(sn, "w").close()
        old = os.environ.get("LOCALAPPDATA")
        os.environ["LOCALAPPDATA"] = os.path.join(self.d.name, "AppData", "Local")
        old_frozen = pr.FROZEN
        pr.FROZEN = True   # サーバーの python を使わず、Python の置き場から探す道
        old_script, pr.pcr_defaults.SLACK_SCRIPT = pr.pcr_defaults.SLACK_SCRIPT, sn   # 公開のビルドは config の道を使わない＝台本は組みの値で
        try:
            n = pr.Notifier({"notify": {"slack_notify": sn}}, send=lambda *a: None)
            py, _ = n.slack_paths()
        finally:
            pr.pcr_defaults.SLACK_SCRIPT = old_script
            pr.FROZEN = old_frozen
            if old is None:
                os.environ.pop("LOCALAPPDATA", None)
            else:
                os.environ["LOCALAPPDATA"] = old
        self.assertIn("pythoncore-3.14-64", py.replace("\\", "/"), "文字順の 3.9 でなく版の数で一番新しい 3.14")
        self.assertEqual(pr._py_ver_key("x/pythoncore-3.9-64/python.exe") < pr._py_ver_key("x/pythoncore-3.14-64/python.exe"), True)


class AdminCliTest(TmpCase):
    """CLI admin・list・書き直しで admin が消えない。"""

    def run_cli(self, *argv):
        import contextlib
        import io
        buf = io.StringIO()
        old = os.environ.get("PC_REMOTE_HOME")
        os.environ["PC_REMOTE_HOME"] = self.d.name
        try:
            with contextlib.redirect_stdout(buf):
                rc = pr.main(list(argv))
        finally:
            if old is None:
                os.environ.pop("PC_REMOTE_HOME", None)
            else:
                os.environ["PC_REMOTE_HOME"] = old
        return rc, buf.getvalue()

    def test_admin_on_off_list_revoke(self):
        kp = self.p("keys.json")
        pr.save_keys({"f7": pr.Entry(KEY, None, None, None), "x7": pr.Entry(OTHER, None, None, None)}, kp)
        rc, out = self.run_cli("admin", "f7", "on")
        self.assertEqual(rc, 0)
        self.assertTrue(pr.load_keys(kp)["f7"].admin)
        self.assertFalse(pr.load_keys(kp)["x7"].admin)
        _, out = self.run_cli("list")
        self.assertIn("f7", out)
        self.assertEqual([ln for ln in out.splitlines() if "[admin]" in ln][0].split()[0], "f7")
        self.run_cli("revoke", "x7")
        self.assertTrue(pr.load_keys(kp)["f7"].admin, "ほかの端末の revoke で書き直しても admin は残る")
        self.run_cli("set-bt", "f7", "AA:BB:CC:DD:EE:FF")
        self.assertTrue(pr.load_keys(kp)["f7"].admin, "set-bt の書き直しでも残る")
        self.run_cli("admin", "f7", "off")
        self.assertFalse(pr.load_keys(kp)["f7"].admin)
        with self.assertRaises(SystemExit):
            self.run_cli("admin", "nobody", "on")


class TlsClient(Client):
    """本物の TLS 1.3（偽のサーバーの自己署名の証明書・値で固定）で話す偽のスマホ。"""

    def __init__(self, port, key, dev, pin):
        raw = socket.create_connection(("127.0.0.1", port), timeout=5)
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE
        ctx.minimum_version = ssl.TLSVersion.TLSv1_3
        self.s = ctx.wrap_socket(raw)
        assert hashlib.sha256(self.s.getpeercert(binary_form=True)).hexdigest() == pin, "証明書の値が違う"
        self.f = self.s.makefile("r", encoding="utf-8")
        first = self.f.readline().split()
        assert first[0] == "nonce"
        self.nonce = first[1]
        self.key, self.dev, self.seq = key, dev, 0


@unittest.skipUnless(pr.openssl_path(), "openssl が無い（証明書を作れない）")
class FakeServerTest(TmpCase):
    """dev_fake_server（Gemini が Android の試験に使う偽のサーバー）を TLS で一周: vouch→新スマホの登録・agents の 3・状態の入れ替え。"""

    def setUp(self):
        super().setUp()
        import dev_fake_server as fs
        self.fs = fs
        old = os.environ.get("PC_REMOTE_HOME")
        self.addCleanup(lambda: os.environ.pop("PC_REMOTE_HOME", None) if old is None else os.environ.__setitem__("PC_REMOTE_HOME", old))
        self.out = []
        self.srv, self.states, self.info = fs.build(self.p("home"), 0, "127.0.0.1", fs.parse_states("claude=3,codex=1,gemini=2,agy=1"), out=self.out.append)
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)
        self.admin_key = bytes.fromhex(self.info["admin"]["key"])

    def tls(self, dev, key):
        c = TlsClient(self.srv.port, key, dev, self.info["pin"])
        self.addCleanup(c.close)
        c.s.settimeout(8)
        return c

    def ask(self, c, cmd, prefix):
        c.s.sendall((c.line(cmd) + "\n").encode())
        for _ in range(40):
            r = c.f.readline().strip()
            body, mac = r.rsplit(" ", 1)
            self.assertEqual(pr.sign_reply(c.key, c.nonce, body), mac, r)
            if body.startswith(prefix):
                return body
        self.fail("来ない " + prefix)

    def test_vouch_over_tls_and_agents(self):
        f7 = self.tls("fake-admin", self.admin_key)
        self.assertEqual(self.ask(f7, "ping", "ok "), "ok %d" % f7.seq)
        self.assertEqual(self.ask(f7, "ping", "caps ") if False else self.ask(f7, "ping", "ok "), "ok %d" % f7.seq)
        temp, newk = bytes(range(60, 92)), bytes(range(100, 132))
        self.assertEqual(self.ask(f7, "vouch qf00d01 %s 100" % b64k(temp), "vouched"), "vouched qf00d01 ok")
        ph = self.tls("qf00d01", temp)
        ph.s.sendall((ph.line("qrpair %s 0420 %s" % (newk.hex(), b64k(b"Phone A X7 Pro"))) + "\n").encode())

        def signed():
            r = ph.f.readline().strip()
            body, mac = r.rsplit(" ", 1)
            self.assertEqual(pr.sign_reply(newk, ph.nonce, body), mac, r)
            return body
        self.assertEqual(signed(), "qrwait")
        self.assertEqual(self.ask(f7, "vouchok qf00d01 0420", "vouchoked"), "vouchoked qf00d01 ok")
        name = signed().split()[1]
        self.assertEqual(name, "phone-a-x7-pro")
        ph.dev, ph.key = name, newk
        ph.s.sendall((ph.line("qrsaved") + "\n").encode())
        self.assertEqual(signed(), "qrdone")
        end = time.monotonic() + 3   # 知らせは qrdone を送った後に積まれる＝待つ
        while time.monotonic() < end and not any(o.startswith("NOTIFY registered") for o in self.out):
            time.sleep(0.02)
        self.assertTrue(any(o.startswith("NOTIFY registered") for o in self.out))
        self.assertNotIn(newk.hex(), json.dumps(self.out))
        # 登録した新スマホで、v10 として agents（ログイン切れ＝3）を読む
        new = self.tls(name, newk)
        self.ask(new, "sessions 10", "ok ")
        self.assertEqual(self.ask(new, "agents", "agents "), "agents claude,3 gemini,2 codex,1 local,0")
        self.states["claude"] = 1
        self.assertEqual(self.ask(new, "agents", "agents "), "agents claude,1 gemini,2 codex,1 local,0")

    def test_non_admin_phone_cannot_vouch(self):
        ph = self.tls("fake-phone", bytes.fromhex(self.info["phone"]["key"]))
        self.assertEqual(self.ask(ph, "vouch qf00d02 %s 60" % b64k(bytes(range(60, 92))), "vouched"), "vouched qf00d02 noadmin")
        self.assertTrue(any(o.startswith("NOTIFY nonadmin") for o in self.out))


class VouchExtraTest(VouchServerBase):
    """足りないと言われた分。"""

    def test_name_taken_by_qr_offer_and_spent_name(self):
        qr = pr.QrDesk(lambda: {"wifi": "192.0.2.6"}, self.srv.port, lambda: "ab" * 32, ("pc-bravo", "加工"),
                       spawn=lambda msg, on: type("W", (), {"send": lambda s, m: None, "close": lambda s: None})(),
                       req_path=self.p("qr-req.json"), path=self.kpath)
        self.srv.qr = qr
        o = qr.request()
        f7 = self.admin()
        self.assertEqual(self.vouch(f7, o["dev"]), "vouched %s taken" % o["dev"], "QR の申し出の仮の名")
        # 使い終わった名前（名乗りが 2 本目で捨てられた物）は ttl の間 taken
        self.vouch(f7, "qa00001")
        ph = self.phone(dev="qa00001")
        self.assertEqual(self.read_signed(ph), "qrwait")
        ph2 = self.phone(dev="qa00001")
        self.assertEqual(ph2.f.readline().strip(), "ng used")
        self.assertEqual(self.vouch(f7, "qa00001"), "vouched qa00001 taken")

    def test_no_code_after_claim_times_out(self):
        clock = [1000.0]
        self.vd.clock = lambda: clock[0]
        f7 = self.admin()
        self.vouch(f7)
        ph = self.phone()
        self.assertEqual(self.read_signed(ph), "qrwait")
        clock[0] += pr.QR_WAIT_S + 1
        self.assertEqual(self.read_signed(ph), "qrno")

    def test_may_save_false_when_admin_row_vanishes(self):
        f7 = self.admin()
        self.vouch(f7)
        oid = self.vd.offers["qa1b2c3"]["oid"]
        self.assertTrue(self.vd.may_save(oid))
        pr.save_keys({"x7pro": pr.Entry(self.XK, None, None, None)}, self.kpath)   # admin の行ごと消えた（revoke）
        self.assertFalse(self.vd.may_save(oid))
        self.assertFalse(self.vd.may_save("nonexistent"))

    def test_dropped_by_disconnect_is_not_remembered(self):
        f7 = self.admin()
        self.vouch(f7)
        ph = self.phone()
        self.assertEqual(self.read_signed(ph), "qrwait")
        ph.close()
        self.assertTrue(self.wait_for(lambda: "qa1b2c3" not in self.vd.offers or self.vd.offers["qa1b2c3"]["state"] == "gone"))
        ph3 = self.phone()
        self.assertEqual(ph3.f.readline().strip(), "ng key", "電話の切れで捨てた紹介状は後の名乗りを疑わない（誤報にしない）")
        self.assertNotIn("late", self.kinds())


class SessionsLineV10Test(unittest.TestCase):
    def test_v10_same_as_v9(self):
        cards = [{"lid": "local_1", "title": "t", "last": 5, "starred": False, "cli": [], "agent": "ccli", "live": True, "src": None, "ro": False},
                 {"lid": "local_2", "title": "u", "last": 4, "starred": False, "cli": [], "agent": "gcli", "live": True, "src": None, "ro": False}]
        self.assertEqual(pr.sessions_line(cards, [], now_ms=10, v2=10, files=True, say=None),
                         pr.sessions_line(cards, [], now_ms=10, v2=9, files=True, say=None), "10 は 9 の上位互換（印 l・gcli）")
        flags = [it.split(",")[3] for it in pr.sessions_line(cards, [], now_ms=10, v2=10, files=True, say=None).split(" ")[1:]]
        self.assertTrue(all("l" in f for f in flags), flags)
        self.assertNotEqual(pr.sessions_line(cards, [], now_ms=10, v2=6, files=True, say=None),
                            pr.sessions_line(cards, [], now_ms=10, v2=10, files=True, say=None), "6 の電話には CLI の会話の印 l を付けない")


if __name__ == "__main__":
    unittest.main()
