# -*- coding: utf-8 -*-
"""以前の試験: 使用量を公式の道に聞く（Claude＝制御の要求 get_usage・Codex＝app-server の account/rateLimits/read）。
偽の CLI（testdata/fake_usage.py）で、送る頼みが決めた物だけ・答えの読み・失敗の代わり（今までの読みへ戻る）・枠の名前・間の延ばし・記録・UsageSource との競り合い。
本物の claude・codex は打たない。手元で（pc-remote の中で）: python -m unittest test_pc_remote_usage"""
import inspect
import json
import os
import sys
import tempfile
import unittest
from unittest import mock

import pc_remote as pr
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

FAKE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "fake_usage.py")
R2100 = 4102531200000   # 2100-01-02 00:00 UTC（ms）
R2100_5H = 4102462800000


class FakeBase(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.log = os.path.join(self.dir.name, "calls.jsonl")
        self.wd = os.path.join(self.dir.name, "wd")
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    def mode(self, m):
        p = mock.patch.dict(os.environ, {"FAKE_USAGE_MODE": m, "FAKE_USAGE_LOG": self.log})
        p.start()
        self.addCleanup(p.stop)

    def calls(self):
        if not os.path.exists(self.log):
            return []
        with open(self.log, encoding="utf-8") as f:
            return [json.loads(x) for x in f if x.strip()]

    # ---- Claude
    def claude(self, mode="ok", timeout=20, find=True):
        self.mode(mode)
        import subprocess

        def popen(argv, cwd=None, env=None):
            return subprocess.Popen([sys.executable, FAKE, "claude"] + list(argv[1:]), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                    stderr=subprocess.DEVNULL, cwd=cwd, env=env)
        return pr.claude_usage_fetch(find=(lambda: "claude") if find else (lambda: None), popen=popen, workdir=self.wd, timeout=timeout)

    # ---- Codex
    def codex(self, mode="ok", timeout=20):
        self.mode(mode)
        return pr.codex_usage_fetch(find=lambda: [sys.executable, FAKE, "codex"], workdir=self.wd, timeout=timeout, fresh=lambda: True)


class ClaudeFetchTest(FakeBase):
    def test_ok_sends_only_get_usage(self):
        kind, wins = self.claude()
        self.assertEqual(kind, "ok")
        self.assertEqual(wins, [("5時間", 41.6, R2100_5H), ("週", 65.5, R2100), ("Fable（週）", 3.2, R2100)],
                         "5 時間・週・モデルごとの週（名前は電話の Model.winName と同じ短い日本語・utilization_precise を使う）")
        cs = self.calls()
        argv = cs[0]["argv"]
        sent = cs[1:]
        self.assertEqual(sent, [{"type": "control_request", "request_id": "usage", "request": {"subtype": "get_usage", "skip_behaviors": True}}],
                         "標準入力へ書くのは get_usage の制御の要求 1 つだけ（user の問い・initialize も送らない）")
        self.assertFalse([c for c in sent if c.get("type") == "user"], "問い（user のメッセージ）は 1 つも送らない")
        self.assertEqual(sent[0]["request"]["subtype"], pr.CLAUDE_USAGE_REQUESTS[0])
        for flag in ("-p", "--no-session-persistence", "--safe-mode", "--strict-mcp-config", "--disable-slash-commands"):
            self.assertIn(flag, argv)
        self.assertEqual(argv[argv.index("--input-format") + 1], "stream-json")
        self.assertEqual(argv[argv.index("--setting-sources") + 1], "project", "利用者の設定（フック・MCP）を読まない")
        self.assertIn("disableAllHooks", argv[argv.index("--settings") + 1])
        self.assertTrue(os.path.isdir(self.wd), "空の専用フォルダから起こす")

    def test_no_five_hour(self):
        """実機以前の答え: five_hour が null＝5 時間の枠は出さない（週だけ）。"""
        self.assertEqual(self.claude("nofive")[1], [("週", 65.5, R2100), ("Fable（週）", 3.2, R2100)])

    def test_failures_fall_back(self):
        self.assertEqual(self.claude("na"), ("na", None), "API の鍵・Bedrock＝枠が返らない")
        self.assertEqual(self.claude("login")[0], "signin")
        self.assertEqual(self.claude("error")[0], "fail")
        self.assertEqual(self.claude("crash")[0], "fail", "旗を知らない古い版などですぐ終わる")
        self.assertEqual(self.claude("silent", timeout=1.5), ("fail", "noanswer"), "答えないなら時間切れ（木ごと止める）")
        self.assertEqual(self.claude(find=False), ("none", None), "claude が無い")

    def test_windows_parse(self):
        w = pr.claude_usage_windows
        self.assertEqual(w({"rate_limits_available": True, "rate_limits": {"five_hour": {"utilization": 7, "resets_at": None}}}),
                         ("ok", [("5時間", 7.0, None)]), "utilization_precise が無ければ utilization・戻る時刻なし")
        self.assertEqual(w({"rate_limits_available": True, "rate_limits": {"five_hour": None, "seven_day": None}}), ("na", None))
        self.assertEqual(w({"rate_limits_available": False, "rate_limits": None}), ("na", None))
        self.assertEqual(w({"rate_limits": {"seven_day": {"utilization": "x"}, "seven_day_opus": {"utilization": True}}}), ("na", None), "数でない値は捨てる")
        self.assertEqual(w("x"), ("fail", "shape"))
        many = {"seven_day_opus": {"utilization": 1}, "seven_day_sonnet": {"utilization": 2},
                "model_scoped": [{"display_name": "M%d" % i, "utilization": i} for i in range(10)]}
        got = w({"rate_limits": many})[1]
        self.assertEqual([x[0] for x in got][:3], ["Opus（週）", "Sonnet（週）", "M0（週）"])
        self.assertLessEqual(len(got), pr.USAGE_MAX_WIN)
        self.assertTrue(all(len(n.encode("utf-8")) <= 48 for n, _, _ in w({"rate_limits": {"model_scoped": [{"display_name": "あ" * 30, "utilization": 1}]}})[1]))


class CodexFetchTest(FakeBase):
    def test_ok_sends_only_rate_limit_read(self):
        kind, wins = self.codex()
        self.assertEqual(kind, "ok")
        self.assertEqual(wins, [("Codex・5 時間", 13.0, 4102462800000), ("Codex・週", 2.0, R2100)], "名前は記録から読む時と同じ（Codex・5 時間／Codex・週）")
        cs = self.calls()
        self.assertEqual([c.get("method") for c in cs[1:]], ["initialize", "initialized", "account/rateLimits/read"],
                         "送るのは挨拶 2 つと account/rateLimits/read だけ（枠を動かす account/rateLimitResetCredit/consume 等は送らない）")
        self.assertEqual(cs[3]["params"], {"excludeResetCreditDetails": True})
        argv = cs[0]["argv"]
        self.assertEqual(argv[0], "app-server")
        self.assertNotIn('cli_auth_credentials_store="ephemeral"', argv, "使用量はログインの鍵（~/.codex）を読む＝ephemeral にしない")
        self.assertIn("features.plugins=false", argv)
        self.assertIn("features.apps=false", argv)

    def test_only_allowed_methods(self):
        """送ってよい頼みの表は 1 つだけ・枠を動かす頼みの名前が読み込む側のコードに無い。"""
        self.assertEqual(pr.CODEX_USAGE_METHODS, ("account/rateLimits/read",))
        self.assertEqual(pr.CLAUDE_USAGE_REQUESTS, ("get_usage",))
        src = inspect.getsource(pr.codex_usage_fetch) + inspect.getsource(pr.codex_rpc_windows) + inspect.getsource(pr.OfficialUsage)
        for bad in ("consume", "ResetCredit/", "sendAddCreditsNudgeEmail", "turn/start", "thread/"):
            self.assertNotIn(bad, src)
        # 本物の codex_rpc に渡る頼みは表の物だけ
        seen = []

        def rpc(exe, method, params, timeout, **kw):
            seen.append((method, kw.get("nokey")))
            return {"id": 2, "result": {"rateLimits": {"limitId": "codex", "primary": {"usedPercent": 1, "windowDurationMins": 300}}}}
        self.assertEqual(pr.codex_usage_fetch(find=lambda: "codex", rpc=rpc, workdir=self.wd, fresh=lambda: True)[0], "ok")
        self.assertEqual(seen, [("account/rateLimits/read", False)])

    def test_failures_fall_back(self):
        self.assertEqual(self.codex("login")[0], "signin")
        self.assertEqual(self.codex("unavail")[0], "na", "-32600 usageUnavailable＝今の記録の読みへ戻る")
        self.assertEqual(self.codex("old")[0], "na", "古い Codex（その頼みを知らない）")
        self.assertEqual(self.codex("error")[0], "fail")
        self.assertEqual(self.codex("crash")[0], "fail")
        self.assertEqual(self.codex("silent", timeout=1.5), ("fail", "timeout"))
        self.assertEqual(pr.codex_usage_fetch(find=lambda: None, workdir=self.wd), ("none", None), "codex が無い")

    def test_auth_refresh_guard(self):
        """Opus の: 鍵の更新の頃合いは app-server を起こさない（起こすと auth.json を書き換えてアプリのログインを切るおそれ）。"""
        import datetime
        called = []

        def rpc(exe, method, params, timeout, **kw):
            called.append(method)
            return {"id": 2, "result": {}}
        self.assertEqual(pr.codex_usage_fetch(find=lambda: "codex", rpc=rpc, workdir=self.wd, fresh=lambda: False, idle=lambda: False), ("na", None))
        self.assertEqual(called, [], "古い時は起こさない")
        pr.codex_usage_fetch(find=lambda: "codex", rpc=rpc, workdir=self.wd, fresh=lambda: False, idle=lambda: True)
        self.assertEqual(called, ["account/rateLimits/read"], "古くても、Codex が 1 つも動いていなければ聞く")
        f = os.path.join(self.dir.name, "auth.json")
        now = 1800000000.0

        def put(obj):
            with open(f, "w", encoding="utf-8") as fh:
                json.dump(obj, fh)
        iso = lambda sec: datetime.datetime.fromtimestamp(sec, datetime.timezone.utc).isoformat().replace("+00:00", "Z")
        put({"last_refresh": iso(now - 86400), "tokens": {"x": "y"}})
        self.assertTrue(pr.codex_auth_fresh(f, wall=lambda: now), "1 日前＝新しい")
        put({"last_refresh": "2026-12-12T13:51:16.588152400Z"})
        self.assertFalse(pr.codex_auth_fresh(f, wall=lambda: datetime.datetime(2026, 12, 20, tzinfo=datetime.timezone.utc).timestamp()), "8 日前・ナノ秒の形")
        self.assertTrue(pr.codex_auth_fresh(f, wall=lambda: datetime.datetime(2026, 12, 13, tzinfo=datetime.timezone.utc).timestamp()), "1 日前・ナノ秒の形")
        put({"tokens": {}})
        self.assertFalse(pr.codex_auth_fresh(f, wall=lambda: now), "時刻が無い＝起こさない")
        with open(f, "w", encoding="utf-8") as fh:
            fh.write("{broken")
        self.assertFalse(pr.codex_auth_fresh(f, wall=lambda: now), "壊れた＝起こさない")
        self.assertTrue(pr.codex_auth_fresh(os.path.join(self.dir.name, "none.json"), wall=lambda: now), "無い＝ログインしていない＝起こしてログインが要ると知る")

    def test_guard_reads_the_codex_folder_the_app_server_reads(self):
        """道を渡さない時は Codex の置き場（CODEX_HOME・無ければ ~/.codex）の auth.json（サーバーの置き場の下ではない）。"""
        now = 1800000000.0
        home = os.path.join(self.dir.name, "home")
        other = os.path.join(self.dir.name, "other")
        os.makedirs(os.path.join(home, ".codex"))
        os.makedirs(other)
        with open(os.path.join(home, ".codex", "auth.json"), "w", encoding="utf-8") as f:
            json.dump({"last_refresh": "2020-01-01T00:00:00Z"}, f)
        with mock.patch.dict(os.environ, {"USERPROFILE": home, "HOME": home, "PC_REMOTE_HOME": other}):
            os.environ.pop("CODEX_HOME", None)
            self.assertFalse(pr.codex_auth_fresh(wall=lambda: now), "~/.codex の鍵が古い＝起こさない")
            os.environ["CODEX_HOME"] = other
            self.assertTrue(pr.codex_auth_fresh(wall=lambda: now), "CODEX_HOME の方を見る（無い＝起こす）")

    def test_windows_parse(self):
        w = pr.codex_rpc_windows
        snap = {"limitId": "codex", "primary": {"usedPercent": 10, "windowDurationMins": 300, "resetsAt": 4102462800},
                "secondary": {"usedPercent": 3, "windowDurationMins": 10080, "resetsAt": 1}}
        self.assertEqual(w({"rateLimits": snap}), ("ok", [("Codex・5 時間", 10.0, 4102462800000), ("Codex・週", 3.0, None)]), "戻った枠の戻る時刻は出さない")
        other = {"limitId": "codex_other", "primary": {"usedPercent": 99, "windowDurationMins": 300}}
        self.assertEqual(w({"rateLimits": other, "rateLimitsByLimitId": {"codex": snap}})[1][0][1], 10.0, "別の枠なら codex の物を探す")
        self.assertEqual(w({"rateLimits": other}), ("na", None))
        self.assertEqual(w({"rateLimits": {"primary": {"usedPercent": "x"}, "secondary": None}}), ("na", None))
        self.assertEqual(w(None), ("na", None))
        self.assertEqual(w({"rateLimits": {"primary": {"usedPercent": 5}}})[1], [("Codex", 5.0, None)], "窓の長さが無ければ Codex")


class OfficialUsageTest(unittest.TestCase):
    def setUp(self):
        self.t = [1000.0]
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)
        self.results = []
        self.n = 0

    def make(self):
        def fetch():
            self.n += 1
            r = self.results.pop(0)
            if isinstance(r, Exception):
                raise r
            return r
        return pr.OfficialUsage("Claude", fetch, clock=lambda: self.t[0], wall=lambda: 1795000000.0)

    def test_ok_and_interval(self):
        u = self.make()
        self.results = [("ok", [("週", 5.0, None)]), ("ok", [("週", 6.0, None)])]
        self.assertIsNone(u.res)
        u.kick(wait=True)
        self.assertEqual(u.current(), (1795000000000, [("週", 5.0, None)]))
        self.t[0] += 299
        u.kick(wait=True)
        self.assertEqual(self.n, 1, "5 分の内は聞かない")
        self.t[0] += 2
        u.kick(wait=True)
        self.assertEqual(u.res[1], [("週", 6.0, None)])
        self.assertEqual(len([x for x in self.lines if "読めた" in x]), 1, "記録は状態が変わった時の 1 行だけ（読めた→読めたでは書かない）")

    def test_stale_result_is_not_used(self):
        u = self.make()
        self.results = [("ok", [("週", 5.0, None)])]
        u.kick(wait=True)
        self.assertIsNotNone(u.current())
        self.t[0] += pr.USAGE_OFF_STALE_S + 1
        self.assertIsNone(u.current(), "30 分より古い結果は使わない（今までの読みへ戻る・読み直しは別の糸）")

    def test_failure_backoff_and_pause(self):
        u = self.make()
        gaps = []
        self.results = [("fail", "a")] * 6
        for _ in range(5):
            before = self.n
            u.kick(wait=True)
            gaps.append(u.next_at - self.t[0])
            self.t[0] = u.next_at
            self.assertEqual(self.n, before + 1)
        self.assertEqual(gaps, [300, 600, 1200, 3600, 3600], "失敗が続いたら 5→10→20→60 分")
        self.results = [("ok", [("週", 1.0, None)]), ("signin", None)]
        u.kick(wait=True)
        self.assertEqual(u.fails, 0, "読めたら数え直す")
        self.t[0] = u.next_at
        u.kick(wait=True)
        self.assertEqual(u.next_at - self.t[0], pr.USAGE_OFF_PAUSE_S, "ログイン切れは 1 時間空ける")
        self.assertIsNone(u.res)
        self.assertEqual([x for x in self.lines if "ログインが要る" in x].__len__(), 1)

    def test_exception_does_not_stop_the_thread(self):
        u = self.make()
        self.results = [RuntimeError("secret-detail")]
        u.kick(wait=True)
        self.assertFalse(u.busy)
        self.assertEqual(u.fails, 1)
        self.assertTrue(any("RuntimeError" in x for x in self.lines))
        self.assertFalse(any("secret-detail" in x for x in self.lines), "記録に中身を書かない")

    def test_log_has_no_numbers_from_the_answer(self):
        u = self.make()
        self.results = [("ok", [("週", 65.5, 123)])]
        u.kick(wait=True)
        self.assertFalse(any("65.5" in x for x in self.lines))

    def test_none_does_not_pause(self):
        u = self.make()
        self.results = [("none", None)]
        u.kick(wait=True)
        self.assertEqual(u.next_at - self.t[0], u.every, "CLI が入っていない間は普通の間で見に行く（後で入れたら拾う）")


class SourceTest(FakeBase):
    def app(self, t_ms, fh, sd):
        d = os.path.join(self.dir.name, "app")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "plan-usage-history.json"), "w", encoding="utf-8") as f:
            json.dump({"samples": [{"t": t_ms, "u": {"fh": fh, "sd": sd}}]}, f)
        return [d]

    def test_sdk_wins_when_newer_and_line_shape_is_unchanged(self):
        dirs = self.app(1000, 90, 80)
        wins = [("5時間", 41.6, R2100_5H), ("週", 65.5, R2100)]
        s = pr.UsageSource(urls=(), tmp=None, app_dirs=dirs, claude=lambda: (5000, wins), clock=lambda: 0)
        s.kick(wait=True)
        self.assertEqual(s.line()[0], "usage 5000 l %s,41.6,%d %s,65.5,%d" % (pr.label_b64("5時間"), R2100_5H, pr.label_b64("週"), R2100),
                         "行の形は今までと同じ（元の字 l・名前 b64・%・戻る ms）")
        self.assertEqual(s.line(usage2=True)[0], "usage2 5000:l:%s,41.6,%d:%s,65.5,%d - -" % (
            pr.label_b64("5時間"), R2100_5H, pr.label_b64("週"), R2100))

    def test_sdk_does_not_revive_old_five_hour_from_other_sources(self):
        """公式の道が一番新しい＝今ない 5 時間の枠を古い元（配布サーバー）から足さない。"""
        feed = {"at": 4.0, "windows": [{"label": "5-hour limit", "percentUsed": 90, "resetsAt": 5.0}]}
        s = pr.UsageSource(urls=("u",), tmp=None, app_dirs=[], get=lambda u: feed, claude=lambda: (5000, [("週", 65.5, None)]), clock=lambda: 0)
        s.kick(wait=True)
        self.assertEqual(s.line()[0], "usage 5000 l %s,65.5,-" % pr.label_b64("週"))

    def test_older_sdk_loses_to_newer_record(self):
        dirs = self.app(9000, 12, 34)
        s = pr.UsageSource(urls=(), tmp=None, app_dirs=dirs, claude=lambda: (5000, [("週", 65.5, None)]), clock=lambda: 0)
        s.kick(wait=True)
        self.assertTrue(s.line()[0].startswith("usage 9000 l "), "新しい物が勝つ（今の決め）")

    def test_sdk_none_or_empty_uses_old_sources(self):
        dirs = self.app(1000, 90, 80)
        for c in (lambda: None, lambda: (5000, [])):
            s = pr.UsageSource(urls=(), tmp=None, app_dirs=dirs, claude=c, clock=lambda: 0)
            s.kick(wait=True)
            self.assertTrue(s.line()[0].startswith("usage 1000 l "))
        s = pr.UsageSource(urls=(), tmp=None, app_dirs=dirs, claude=None, clock=lambda: 0)
        s.kick(wait=True)
        self.assertTrue(s.line()[0].startswith("usage 1000 l "))

    def test_codex_newer_wins(self):
        off = mock.Mock()
        off.current.return_value = (7000, [("Codex・5 時間", 13.0, 5)])
        with mock.patch.object(pr, "codex_usage", return_value=(6000, [("Codex・週", 1.0, None)])):
            self.assertEqual(pr.codex_usage_best("r", off), (7000, [("Codex・5 時間", 13.0, 5)]))
        with mock.patch.object(pr, "codex_usage", return_value=(8000, [("Codex・週", 1.0, None)])):
            self.assertEqual(pr.codex_usage_best("r", off), (8000, [("Codex・週", 1.0, None)]), "記録の方が新しければ記録")
        with mock.patch.object(pr, "codex_usage", return_value=None):
            self.assertEqual(pr.codex_usage_best("r", off)[0], 7000, "置き場が無くても公式の道が読めれば出す")
        off.current.return_value = None
        with mock.patch.object(pr, "codex_usage", return_value=(6000, [("x", 1.0, None)])):
            self.assertEqual(pr.codex_usage_best("r", off), (6000, [("x", 1.0, None)]), "公式の道が取れなければ今の記録の読み")
        with mock.patch.object(pr, "codex_usage", return_value=[]):
            self.assertEqual(pr.codex_usage_best("r", None), [])

    def test_configured_usage_switches(self):
        with mock.patch.object(pr.OfficialUsage, "kick"):
            d = pr.configured_usage({})
            self.assertIsNotNone(d.claude)
            self.assertEqual(d.claude(), None)
            off = pr.configured_usage({"claude_usage_sdk": False, "codex_usage_rpc": False})
            self.assertIsNone(off.claude, "config の claude_usage_sdk:false で切る")
            with mock.patch.object(pr, "codex_usage", return_value=(1, [])) as cu, mock.patch.object(pr, "codex_usage_best") as best:
                self.assertEqual(off.codex(), (1, []))
                best.assert_not_called()
                cu.assert_called_once_with(pr.codex_root(), with_at=True)
            with mock.patch.object(pr, "codex_usage", return_value=(1, [])), mock.patch.object(pr, "codex_usage_best", return_value=(2, [])) as best:
                self.assertEqual(d.codex(), (2, []))
                self.assertIsInstance(best.call_args.args[1], pr.OfficialUsage)
            only = pr.configured_usage({"codex_usage_rpc": False})
            self.assertIsNotNone(only.claude)
        self.assertIsNone(pr.configured_usage({"conv_native": False}).claude, "conv_native:false は今までどおり記録だけ")
        self.assertIsNone(pr.configured_usage({"usage": False}))

    def test_real_fetch_through_source(self):
        """偽の CLI 2 つ → UsageSource の行（Claude・Codex とも公式の道の値・usage2 の形は今までと同じ）。"""
        self.mode("ok")
        import subprocess

        def popen(argv, cwd=None, env=None):
            return subprocess.Popen([sys.executable, FAKE, "claude"] + list(argv[1:]), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                    stderr=subprocess.DEVNULL, cwd=cwd, env=env)
        cl = pr.OfficialUsage("Claude", lambda: pr.claude_usage_fetch(find=lambda: "claude", popen=popen, workdir=self.wd))
        cx = pr.OfficialUsage("Codex", lambda: pr.codex_usage_fetch(find=lambda: [sys.executable, FAKE, "codex"], workdir=self.wd, fresh=lambda: True))
        cl.kick(wait=True)
        cx.kick(wait=True)
        empty = os.path.join(self.dir.name, "nocodex")
        s = pr.UsageSource(urls=(), tmp=None, app_dirs=[], claude=cl.current, codex=lambda: pr.codex_usage_best(empty, cx), clock=lambda: 0)
        s.kick(wait=True)
        parts = s.line(usage2=True)[0].split(" ")
        self.assertEqual(len(parts), 4)
        groups = [g.split(":") for g in parts[1:3]]
        self.assertEqual([g[1] for g in groups], ["l", "l"])
        legacy = s.line()[0].split(" ")
        self.assertEqual(legacy[2], "l")
        self.assertLessEqual(len(legacy) - 3, pr.USAGE_PHONE_WIN, "旧 usage の枠は 7 つまで（古い電話が行ごと捨てない）")
        self.assertEqual(parts[2].split(":")[0], str(cx.res[0]))


if __name__ == "__main__":
    unittest.main()
