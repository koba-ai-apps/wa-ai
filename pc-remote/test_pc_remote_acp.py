# -*- coding: utf-8 -*-
"""以前の試験: ACP の担当を 1 つに（LiveAcp・起動の仕様の表 ACP_AGENTS・caps cliacp・cli kinds の行）。
表の形・色・引数／偽の ACP の CLI（testdata/fake_cli.py の qwen --acp ほか＝agy の真似を名前だけ替えた物）で、始める・一覧・許可のカード・
問いのカード・型とモデル（会話から覚えた表・session/set_model）・考え中に送る（サーバーが番の終わりまで預かる）・サーバーの預かり（srvq）・
もっと前を読む（cmore）・使用量（usage_update）まで通す。本物の CLI は起こさない。
Antigravity（gcli）の動きが変わらない事は、今までの試験（test_pc_remote.py の LiveCliTest・Agy183Test ほか・agyperm・cliask・srvq・orcasay）が見る。"""
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_cliask as A
import test_pc_remote_srvq as Q
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

unb64 = T.unb64
KEYS = ("kind", "name", "exe", "args", "env", "src", "color", "login", "modes", "ask_mode", "models", "usage", "more", "who",
        "auth_codes", "slash", "orch", "local", "skip")


def _lum(h):
    def f(c):
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)


def contrast(a, b):
    x, y = _lum(a), _lum(b)
    return (max(x, y) + 0.05) / (min(x, y) + 0.05)


def bare(kind):
    """__init__ を通らない担当（引数・型の見方だけを見る）。"""
    return object.__new__(pr.LIVE_CLASS[kind])


class AcpTableTest(unittest.TestCase):
    """表（ACP_AGENTS）の形・色・担当の型・引数・Antigravity の行が今まで通りか。"""

    def test_rows(self):
        self.assertEqual(pr.ACP_AGENTS[0]["kind"], "gcli", "Antigravity が先頭（今まで通りの並び）")
        self.assertEqual(pr.LIVE_KINDS, ("ccli", "xcli") + tuple(s["kind"] for s in pr.ACP_AGENTS))
        self.assertEqual(pr.ACP_NEW_KINDS, pr.ACP_KINDS[1:])
        self.assertEqual(len(set(pr.ACP_KINDS)), len(pr.ACP_KINDS), "種類の名前は重ならない")
        self.assertEqual(len({s["src"] for s in pr.ACP_AGENTS}), len(pr.ACP_AGENTS), "係（色・絞り込み）も重ならない")
        for s in pr.ACP_AGENTS:
            k = s["kind"]
            self.assertEqual(tuple(sorted(s)), tuple(sorted(KEYS)), k)
            self.assertTrue(pr.ACP_KIND_RE.fullmatch(k), k)
            self.assertRegex(s["src"], r"\A[a-z]{1,12}\Z", "係は一覧の 6 つ目の欄の形（電話・PC 版が読む形）")
            self.assertTrue(s["name"] and s["exe"] and s["args"], k)
            self.assertIn("ask", s["modes"], k)
            self.assertLessEqual(set(s["modes"]), {"ask", "auto", "plan"}, k)
            self.assertIn(s["models"], ("agy", "session"), k)
            self.assertIn(s["usage"], ("agy", "acp", None), k)
            self.assertEqual(s["more"], "rec", "どれも受け口の記録＝もっと前を読める")
            self.assertNotIn("--dangerously-skip-permissions", s["args"], "全部許す旗は渡さない")
            self.assertFalse(any(x in ("--yolo", "-y", "yolo") for x in s["args"]), k)
            light, dark = s["color"]
            self.assertGreaterEqual(contrast(light, "FFFFFF"), 4.5, "%s の明るい画面の色" % k)
            self.assertGreaterEqual(contrast(dark, "121212"), 4.5, "%s の暗い画面の色" % k)
            cls = pr.LIVE_CLASS[k]
            self.assertTrue(issubclass(cls, pr.LiveAcp), k)
            self.assertIs(cls.spec, s, k)
            self.assertEqual(pr.AGENT_LABEL[k], s["name"] + " CLI")
            self.assertEqual(pr.LIVE_SRC[k], s["src"])
            self.assertEqual(pr.opts_empty(k)["perms"], ["ask"], "表が引けるまでは聞く型だけ")
            for p in ("ask", "auto", "plan"):
                self.assertEqual(pr.opts_perm_known(k, p), p in s["modes"], (k, p))

    def test_antigravity_row_is_the_old_values(self):
        s = pr.ACP_SPEC["gcli"]
        self.assertIs(pr.LIVE_CLASS["gcli"], pr.LiveAgy)
        self.assertEqual(pr.AGY_PERM_MODE, {"ask": "default", "auto": "auto", "plan": "plan"})
        self.assertEqual((pr.AGENT_LABEL["gcli"], pr.LIVE_SRC["gcli"], pr.LIVE_EXE["gcli"], pr.LOGIN_OF["gcli"]),
                         ("Antigravity CLI", "gemini", "agy", "agy"))
        self.assertEqual(bare("gcli").argv("C:/bin/agy"), ["C:/bin/agy", "acp"])
        with mock.patch.object(pr, "agent_env", lambda: {"PATH": "x"}):
            self.assertEqual(bare("gcli").child_env(), {"PATH": "x", "AGY_CLI_DISABLE_AUTO_UPDATE": "true"})
        self.assertEqual(bare("gcli").CFG_NONE, "このモデル・強さは今の Antigravity に無い＝止めました（PC の agy の表が変わったかもしれません・選び直してください）")
        self.assertEqual((s["models"], s["usage"], s["slash"], s["orch"]), ("agy", "agy", pr.SLASH_AGY_OK, True))
        self.assertEqual(pr.acp_perm_text({"title": "t", "rawInput": {"q": 1}}), 'other\t{"q": 1}\n―― agy の説明 ――\nt', "Antigravity は agy のまま")

    def test_argv_env_and_names(self):
        self.assertEqual(bare("curcli").argv("cursor-agent"), ["cursor-agent", "--disable-auto-update", "acp"])
        self.assertEqual(bare("qwencli").argv("qwen"), ["qwen", "--acp"])
        self.assertEqual(bare("opencli").argv("opencode"), ["opencode", "acp"])
        with mock.patch.object(pr, "agent_env", lambda: {"PATH": "x"}):
            self.assertEqual(bare("qwencli").child_env(), {"PATH": "x"})
        self.assertNotIn("gemcli", pr.ACP_SPEC, "Gemini CLI は表から外した（12/16・個人の Google アカウントでは使えず、ログイン待ちで止まる）")
        self.assertNotIn("gemcli", pr.LOGIN_OF, "表から足していた印だけが無い（Gemini の裏の会話の印 gemini は別の物＝残る）")
        self.assertEqual(pr.LOGIN_OF["gemini"], "gemini")
        self.assertNotIn("qwencli", pr.LOGIN_OF, "印が分からない係はログイン扱い")
        self.assertTrue(pr.agent_logged_in("qwencli"))
        self.assertIn("―― Qwen の説明 ――", pr.acp_perm_text({"title": "t", "rawInput": {"q": 1}}, "Qwen"))

    def test_auto_guard_uses_the_table(self):
        g = bare("goosecli")
        self.assertTrue(g._auto("smart_approve"), "表の auto の値（名前に auto が無くても）＝聞かずに走る型")
        self.assertTrue(g._auto("auto"))
        self.assertFalse(g._auto("approve"))
        a = bare("gcli")
        self.assertTrue(a._auto("auto") and a._auto("accept-edits"))
        self.assertFalse(a._auto("default") or a._auto("plan"))
        k = bare("kimicli")
        self.assertTrue(k._auto("yolo") and k._auto("auto"))

    def test_cli_kinds_line(self):
        p = pr.cli_kinds_line().split(" ")
        self.assertEqual(p[:2], ["cli", "kinds"])
        rows = [x.split(",") for x in p[2:]]
        self.assertEqual([r[0] for r in rows], list(pr.LIVE_KINDS), "並びは新しい会話の画面の並び")
        self.assertTrue(all(len(r) == 5 for r in rows))
        got = {r[0]: (unb64(r[1]), r[2], r[3], r[4]) for r in rows}
        self.assertNotIn("gemcli", got, "Gemini CLI の行は出さない")
        self.assertEqual(got["qwencli"], ("Qwen Code", "qwencli", "5B3CC4", "B9A6F5"))
        self.assertEqual(got["gcli"][:2], ("Antigravity", "gemini"))
        self.assertEqual(got["ccli"][:2], ("Claude", "claude"))
        self.assertTrue(all(len(c) == 6 and int(c, 16) >= 0 for r in rows for c in r[3:]))

    def test_exe_lookup(self):
        with tempfile.TemporaryDirectory() as d:
            found = {"gemini": "C:/npm/gemini.cmd", "kimi": "C:/x/kimi.exe", "cursor-agent": "C:/Users/x/shim/cursor-agent.exe",
                     "qwen": "C:\\Users\\x\\AppData\\Local\\Microsoft\\WindowsApps\\qwen.exe"}
            ag = pr.Agents(root=os.path.join(d, "a"), which=found.get)
            self.assertIsNone(ag.exe("gemcli"), "PATH に gemini があっても表に無い種類は出さない")
            self.assertEqual(ag.exe("kimicli"), "C:/x/kimi.exe")
            self.assertIsNone(ag.exe("opencli"), "PATH に無い＝出さない")
            self.assertIsNone(ag.exe("qwencli"), "ストアのアプリの呼び出し口は使わない（今まで通り）")
            self.assertEqual(ag.exe("curcli"), "C:/Users/x/shim/cursor-agent.exe")
            with mock.patch.dict(pr.ACP_SPEC["curcli"], {"skip": ("/shim/",)}):
                self.assertIsNone(ag.exe("curcli"), "使わない道の印")
            av = ag.live_available()
            self.assertEqual([k for k in pr.LIVE_KINDS if av.get(k)], ["curcli", "kimicli"])
            self.assertEqual(set(av), {"ccli", "xcli", "gcli", "curcli", "kimicli"}, "表の新しい種類は PATH にある物だけ載せる")

    def test_dirs_and_sessions_lines_only_for_cliacp(self):
        kinds = {k: True for k in pr.LIVE_KINDS}
        kinds["qwencli"] = 2
        dirs = [("作業", "C:/w")]
        self.assertEqual(pr.cli_dirs_line(kinds, dirs, agy=True).split(" ")[2], "ccli,xcli,gcli", "言わない電話には今まで通り")
        self.assertEqual(pr.cli_dirs_line(kinds, dirs, agy=True, login=True, acp=True).split(" ")[2],
                         "ccli,xcli,gcli,curcli,qwencli!,opencli,goosecli,kimicli")
        lid = "local_12345678-0000-4000-8000-00000000ac01"
        card = {"lid": lid, "title": "x", "cli": ["t"], "starred": False, "archived": False, "last": 1, "agent": "kimicli", "tid": "t",
                "busy": False, "live": True}
        self.assertNotIn(lid, pr.sessions_line([card], [], 10 ** 13, v2=11))
        item = [x for x in pr.sessions_line([card], [], 10 ** 13, v2=11, acp=True).split(" ")[1:] if x.startswith(lid)][0].split(",")
        self.assertEqual((item[3], item[5]), ("al", "kimicli"), "印 a・l・係は表の src")


class AcpOptsTest(unittest.TestCase):
    """表を引く口の無い ACP の担当の選択肢の表（会話を開いた答えから覚える）。"""

    QWEN = {"sessionId": "s1",
            "modes": {"currentModeId": "default", "availableModes": [{"id": i, "name": i} for i in ("default", "auto-edit", "auto", "plan", "yolo")]},
            "configOptions": [
                {"id": "model", "category": "model", "type": "select", "currentValue": "qwen3-coder",
                 "options": [{"value": "qwen3-coder", "name": "Qwen3 Coder"}, {"group": "g", "name": "G", "options": [{"value": "qwen3-max", "name": "Qwen3 Max"}]},
                             {"value": "BAD VALUE", "name": "x"}]},
                {"id": "effort", "category": "thought_level", "type": "select", "currentValue": "high",
                 "options": [{"value": "low", "name": "Low"}, {"value": "high", "name": "High"}]}]}

    def test_config_options(self):
        t = pr.acp_opts_table(pr.ACP_SPEC["qwencli"], self.QWEN)
        self.assertEqual(t["def_model"], "qwen3-coder")
        self.assertEqual([(m["id"], m["name"], m["efforts"], m["def_effort"]) for m in t["models"]],
                         [("qwen3-coder", "Qwen3 Coder", ["low", "high"], "high"), ("qwen3-max", "Qwen3 Max", [], None)],
                         "強さは今のモデルにだけ・形の合わない値は捨てる")
        self.assertEqual(t["perms"], ["ask", "auto", "plan"])
        no_auto = dict(pr.ACP_SPEC["qwencli"], modes={"ask": "default", "plan": "plan"})
        self.assertEqual(pr.acp_opts_table(no_auto, self.QWEN)["perms"], ["ask", "plan"], "表に auto の無い係は ask と plan だけ")

    def test_models_only_and_nothing(self):
        r = {"models": {"currentModelId": "b", "availableModels": [{"modelId": "a", "name": "A"}, {"modelId": "b", "name": "B"}]},
             "modes": {"currentModeId": "default", "availableModes": [{"id": "default"}]}}
        t = pr.acp_opts_table(pr.ACP_SPEC["kimicli"], r)
        self.assertEqual((t["def_model"], [m["id"] for m in t["models"]], t["perms"]), ("b", ["a", "b"], ["ask"]))
        self.assertIsNone(pr.acp_opts_table(pr.ACP_SPEC["kimicli"], {"sessionId": "s"}))
        self.assertIsNone(pr.acp_opts_table(pr.ACP_SPEC["kimicli"], None))

    def test_agents_learn(self):
        with tempfile.TemporaryDirectory() as d:
            ag = pr.Agents(root=os.path.join(d, "a"), which=lambda k: "C:/bin/" + k)
            self.assertEqual(ag.opts_get("qwencli"), {"models": [], "def_model": None, "perms": ["ask"]}, "会話を開くまでは表なし")
            self.assertFalse(ag.opts_ok("qwencli", "qwen3-coder", "-", "ask"))
            ag.acp_learn("qwencli", self.QWEN)
            self.assertEqual(ag.opts_get("qwencli")["def_model"], "qwen3-coder")
            self.assertTrue(ag.opts_ok("qwencli", "qwen3-max", "-", "auto"))
            self.assertTrue(ag.opts_ok("qwencli", "-", "low", "plan"), "既定のモデルの強さ")
            self.assertFalse(ag.opts_ok("qwencli", "qwen3-max", "high", "ask"), "ほかのモデルの強さは分からない＝選べない")
            ag.acp_learn("qwencli", {"sessionId": "s"})
            self.assertEqual(ag.opts_get("qwencli")["def_model"], "qwen3-coder", "読めない答えでは前の表のまま")
            ag.acp_learn("gcli", self.QWEN)
            self.assertNotIn("gcli", ag.opts, "Antigravity は今まで通り agy models の表")


class AcpUnitTest(unittest.TestCase):
    """担当の on に本物の形の行を渡す（問いのカード・使用量・型の守り・断る訳）。"""

    def setUp(self):
        self.ag = A.FakeAg()
        self.ag.side = []
        self.ag.side_usage = lambda tid, n, w: self.ag.side.append((n, w))
        self.s = A.live(pr.LIVE_CLASS["qwencli"], self.ag, nid=10, calls={}, session="agy-s", waiting=[], tools={}, msg="", msg_id=None)

    def test_elicit_card_has_the_agent_name(self):
        self.s.on({"jsonrpc": "2.0", "id": "1", "method": "elicitation/create", "params": A.AGY_ELICIT})
        c, = self.ag.asks.cards()
        self.assertEqual((c["title"], c["question"]), ("Qwen Code の質問", "好きな色は？"))
        self.assertEqual(self.ag.asks.answer(c["id"], 0, "赤"), "ok")
        self.assertEqual(self.s.out[-1]["result"], {"action": "accept", "content": {"q1": "1"}})

    def test_usage_update_goes_to_the_side(self):
        upd = {"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "agy-s", "update": {"sessionUpdate": "usage_update", "used": 500, "size": 1000}}}
        self.s.on(upd)
        self.s.on(dict(upd, params={"sessionId": "agy-s", "update": {"sessionUpdate": "usage_update", "used": True, "size": 1}}))
        self.assertEqual(self.ag.side, [(500, 1000)], "形の違う値は読まない")
        g = A.live(pr.LiveAgy, self.ag, nid=10, calls={}, session="agy-s", waiting=[], tools={}, msg="", msg_id=None)
        g.on(upd)
        self.assertEqual(self.ag.side, [(500, 1000)], "Antigravity は今まで通り（アカウントの窓だけ）")
        self.assertEqual(pr.side_kind({"agent": "qwencli"}), "xlive")
        self.assertEqual(pr.side_kind({"agent": "gcli"}), "agyrec", "Antigravity は 1.89.0 から記録の入力量を出す（窓は無い）")

    def test_login_dialect_and_names(self):
        self.assertEqual(self.s._why({"code": 401, "message": "x"}, "turn"), "Qwen Code が断った（turn）", "表に方言の番号が無ければ 401 でもログイン扱いにしない")
        with mock.patch.dict(pr.ACP_SPEC["qwencli"], {"auth_codes": (401,)}):
            self.assertEqual(self.s._why({"code": 401, "message": "x"}, "turn"), pr.AGENT_LOGIN_ERR, "表の方言の番号＝ログイン")
            self.assertEqual(self.s._why({"code": 500, "message": "x"}, "turn"), "Qwen Code が断った（turn）")
        g = A.live(pr.LiveAgy, self.ag)
        self.assertEqual(g._why({"code": 401, "message": "x"}, "turn"), "Antigravity が断った（turn）", "Antigravity は今まで通り字で見る")

    def test_start_mode_switch_prefers_the_table_ask(self):
        s = A.live(pr.LIVE_CLASS["goosecli"], self.ag, nid=10, calls={}, session=None, waiting=[], tools={}, msg="", msg_id=None,
                   mode_names={}, mode_logged=True, want_mode=None, setup="new", cfg_todo=[], cfg_cur=("", ""), pending_sid=None)
        modes = {"modes": {"currentModeId": "auto", "availableModes": [{"id": i, "name": i} for i in ("auto", "smart_approve", "chat", "approve")]}}
        self.assertTrue(s._modes(modes, "ses-1"))
        self.assertEqual((s.out[-1]["method"], s.out[-1]["params"]), ("session/set_mode", {"sessionId": "ses-1", "modeId": "approve"}),
                         "Goose の既定（auto）で始まった＝表の聞く型 approve へ（名前で選ぶと chat を選んでしまう）")


class AcpServerBase(T.ConvServerBase):
    """サーバーの往復の土台（試験は持たない）: 偽の Qwen Code・Kimi（qwen --acp・kimi --acp）が PATH にあるサーバー。"""

    def setUp(self):
        super().setUp()
        self.work = os.path.join(self.dir.name, "作業")
        os.makedirs(self.work)
        self.popens = []

        def popen(argv, cwd=None, env=None):
            env = dict(env or os.environ)
            env["FAKE_PROJ"] = self.proj
            self.popens.append((list(argv), cwd, {k: env.get(k) for k in ("NO_BROWSER", "AGY_CLI_DISABLE_AUTO_UPDATE")}))
            return subprocess.Popen([sys.executable, T.FAKE_CLI, os.path.basename(argv[0])] + list(argv[1:]), stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=cwd, env=env)
        self.have = {"claude", "codex", "agy", "gemini", "qwen"}   # gemini は表に無い＝PATH にあっても出ない
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k if k in self.have else None,
                            runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                            conv_root=os.path.dirname(self.proj), popen=popen, login=lambda kind: True)   # この PC のログインの印は見ない
        self.srv.agents = self.ag
        self.srv.cards = pr.ConvCards(self.srv.cards, self.ag)
        self.srv._cli_dirs = lambda: [("作業", self.work)]
        self.ag.asks = self.srv.cliasks
        reap = mock.patch.object(pr, "LIVE_REAP_S", 3600)
        reap.start()
        self.addCleanup(reap.stop)
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    def tearDown(self):
        self.ag.live_close_all()
        super().tearDown()

    start = T.LiveCliTest.start
    perm = T.LiveCliTest.perm
    idle = T.LiveCliTest.idle

    def acp_client(self, sv="11", make=None):
        c = (make or T.Client)(self.srv.port)
        c.send("ping")
        self.assertIn(" cliacp", c.caps)
        self.assertTrue(c.send("cliacp 1").startswith("ok "))   # 一覧を頼む前に言う（cli dirs の最初の行から表の種類が入る）
        self.until(c, lambda x: x.startswith("cli kinds "))
        self.assertTrue(c.send("sessions " + sv).startswith("ok "))
        return c

    def start_acp(self, c, kind, text, opt=None):
        if opt is None:
            return self.start(c, kind, text)
        self.assertTrue(c.send("cli new2 %s %s %s %s" % (kind, pr.label_b64(self.work), " ".join(opt), pr.label_b64(text))).startswith("ok "))
        got = self.until(c, lambda x: x.startswith("cli newed %s " % kind), 5).split(" ")
        self.assertEqual(got[4], "ok", got)
        return got[3]

    def cb(self, c, text, sec=8):
        return self.until(c, lambda x: x.startswith("cb ") and unb64(x.split(" ")[5]) == text, sec)

    def calls(self, name):
        with open(os.path.join(self.proj, name + "-calls.txt"), encoding="utf-8") as f:
            return [json.loads(x) for x in f if x.strip()]


class AcpFlowTest(AcpServerBase):
    """サーバーの往復: 始める・一覧・許可のカード・考え中に送る・使用量・止める・続き・表を覚える・選んで始める・途中でモデルを替える・前の方を読む。"""

    def test_caps_kinds_and_old_connections(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertEqual(self.until(c, lambda x: x.startswith("cli dirs ")).split(" ")[2], "ccli,xcli,gcli", "cliacp を言わない端末には今まで通り")
        self.assertTrue(c.send("cli new qwencli %s %s" % (pr.label_b64(self.work), pr.label_b64("x"))).startswith("ok "))
        self.until(c, lambda x: x == "cli newed qwencli - none")
        c.close()
        c = self.acp_client()
        line = [x for x in c.conv if x.startswith("cli kinds ")][0]
        self.assertEqual(line, pr.cli_kinds_line())
        self.assertEqual(self.until(c, lambda x: x.startswith("cli dirs ")).split(" ")[2], "ccli,xcli,gcli,qwencli",
                         "PATH にある CLI だけ・並びは表の並び（PATH に gemini があっても表に無い＝出ない）")
        self.assertTrue(c.send("cli dirs").startswith("ok "))
        self.assertEqual(self.until(c, lambda x: x.startswith("cli dirs ") and "qwencli" in x).split(" ")[2], "ccli,xcli,gcli,qwencli")
        c.close()
        for bad in ("cliacp", "cliacp 2", "cliacp 1 1"):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send(bad).startswith("ng "), bad)
            c.close()

    def test_acp_flow(self):
        c = self.acp_client()
        lid = self.start(c, "qwencli", "こんにちは")
        tid = lid[len("local_"):]
        argv, cwd, env = self.popens[-1]
        self.assertEqual((argv, cwd, env["NO_BROWSER"], env["AGY_CLI_DISABLE_AUTO_UPDATE"]),
                         (["C:/bin/qwen", "--acp"], self.work, None, None))
        self.assertTrue(c.send("watch " + lid).startswith("ok "))
        self.cb(c, "こんにちは")
        self.cb(c, "アンチグラビティの答え")
        self.idle(lid)
        line = self.until(c, lambda x: x.startswith("sessions ") and lid in x)
        item = [x for x in line.split(" ")[1:] if x.startswith(lid)][0].split(",")
        self.assertEqual(item[5], "qwencli")
        # 許可のカード（選び肢の種類も）＝今までの cli perm の形・中身の名前は Qwen
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("道具を使って"))).startswith("ok "))
        rid, text = self.perm(c, lid)
        self.assertEqual(text, "shell\tdir /b\n―― 場所 ――\nC:/w\n―― Qwen の説明 ――\n一覧を出す")
        self.until(c, lambda x: x == "cli permk %s %s allow_once,allow_always,reject_once" % (lid, rid))
        self.assertTrue(c.send("cli perm %s %s y" % (lid, rid)).startswith("ok "))
        self.cb(c, "命令はao")
        self.idle(lid)
        # 考え中に送る＝サーバーが番の終わりまで預かる（later）→ 番の終わりに送る
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("ゆっくり考えて"))).startswith("ok "))
        self.until(c, lambda x: x == "csaid %s ok ." % lid)
        self.until(c, lambda x: x.startswith("cli draft %s " % lid) and x.split(" ")[3] != "." and unb64(x.split(" ")[3]) == "ゆっくり", 5)
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("二つ目"))).startswith("ok "))
        self.until(c, lambda x: x == "csaid %s later ." % lid)
        self.cb(c, "二つ目", 10)
        self.idle(lid)
        # 使用量（usage_update）は右のサイドバーの元へ
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("使用量は"))).startswith("ok "))
        self.cb(c, "使用量を言いました")
        self.assertEqual(self.ag.side_view(tid)["usage"], (12345, 200000))
        # 止める
        self.idle(lid)
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("長く考えて"))).startswith("ok "))
        self.perm(c, lid)
        self.assertTrue(c.send("cli stop " + lid).startswith("ok "))
        self.until(c, lambda x: x == "cli did %s stop ok" % lid)
        self.cb(c, "[Request interrupted by user]")
        self.idle(lid)
        # 閉じた後は同じ会話の続き（session/resume）・記録に中身を書かない
        sid = self.ag.threads[tid]["resume"]
        self.assertTrue(sid and sid.startswith("ses-"))
        s = self.ag.live[tid]
        s.close()
        end = time.time() + 5
        while s.alive and time.time() < end:
            time.sleep(0.05)
        self.ag.live_reap()
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("続けて"))).startswith("ok "))
        self.cb(c, "続けて")
        self.idle(lid)
        self.assertIn(("session/resume", sid), [(x["method"], (x["params"] or {}).get("sessionId")) for x in self.calls("qwen")])
        self.assertFalse(any("こんにちは" in x or "二つ目" in x for x in self.lines), "記録に中身を書かない")
        c.close()

    def test_qwen_learns_the_table_and_starts_with_choices(self):
        os.environ["FAKE_AGY_FULL"] = "1"
        self.addCleanup(os.environ.pop, "FAKE_AGY_FULL", None)
        c = self.acp_client()
        self.assertTrue(c.send("cli opts qwencli").startswith("ok "))
        t = T.opts_json(self.until(c, lambda x: x.startswith("cli opts qwencli ")))
        self.assertEqual((t["models"], t["perms"]), ([], ["ask"]), "会話を開くまで表なし")
        lid = self.start(c, "qwencli", "こんにちは")
        self.idle(lid)
        # 会話を開いた答え（configOptions の model・thought_level・mode）から表を覚え、頼んだ接続へ送り直す
        t = T.opts_json(self.until(c, lambda x: x.startswith("cli opts qwencli ") and T.opts_json(x)["models"], 6))
        self.assertEqual(t["def_model"], "gemini-4-neon")
        self.assertEqual(t["perms"], ["ask", "auto", "plan"])
        self.assertEqual(t["models"][0]["efforts"], ["low", "medium", "high", "xhigh"])
        # 選んで始める（モデル・強さ・型 plan）＝set_config_option で入れてから使い始める
        lid2 = self.start_acp(c, "qwencli", "いまの設定は", ("gemini-4-neon", "low", "plan"))
        self.assertTrue(c.send("watch " + lid2).startswith("ok "))
        self.cb(c, "設定 モデル=gemini-4-neon 強さ=low 型=plan")
        self.idle(lid2)
        # 会話の途中でモデルを替える（cmany の cmset2）＝次の文から（起こし直して session/resume の後に入れる）
        self.assertTrue(c.send("cmset2 %s gemini-4-carbon -" % lid2).startswith("ok "))
        self.until(c, lambda x: x.startswith("cmsaid %s " % lid2) and x.split(" ")[2] == "ok", 5)
        s = self.ag.live[lid2[len("local_"):]]
        end = time.time() + 5
        while s.alive and time.time() < end:   # 替えた＝処理を閉じる（閉じ終わるまでの csay は busy）
            time.sleep(0.05)
        self.assertTrue(c.send("csay %s %s" % (lid2, pr.label_b64("いまの設定は"))).startswith("ok "))
        self.cb(c, "設定 モデル=gemini-4-carbon 強さ=high 型=plan", 10)
        c.close()

    def test_models_only_cli_uses_set_model(self):
        os.environ["FAKE_AGY_FULL"] = "1"
        os.environ["FAKE_ACP_MODELS"] = "1"
        self.addCleanup(os.environ.pop, "FAKE_AGY_FULL", None)
        self.addCleanup(os.environ.pop, "FAKE_ACP_MODELS", None)
        c = self.acp_client()
        lid = self.start(c, "qwencli", "こんにちは")
        self.idle(lid)
        t = self.ag.opts_get("qwencli")
        self.assertEqual(([m["id"] for m in t["models"]][:2], t["perms"]), (["gemini-4-neon", "gemini-4-carbon"], ["ask", "auto", "plan"]))
        lid2 = self.start_acp(c, "qwencli", "いまの設定は", ("gemini-4-carbon", "-", "ask"))
        self.assertTrue(c.send("watch " + lid2).startswith("ok "))
        self.cb(c, "設定 モデル=gemini-4-carbon 強さ=high 型=default")
        self.assertIn("session/set_model", [x["method"] for x in self.calls("qwen")])
        c.close()

    def test_cmore_reads_the_receivers_record(self):
        tid = "12345678-0000-4000-8000-00000000ac02"
        os.makedirs(self.ag.root, exist_ok=True)
        with open(os.path.join(self.ag.root, tid + ".jsonl"), "w", encoding="utf-8") as f:
            for i in range(120):
                f.write(pr.agent_line("user" if i % 2 == 0 else "assistant", "発言%d" % i))
        self.ag.threads[tid] = {"kind": "qwencli", "title": "古い会話", "created": 1, "last": 2, "resume": None, "error": "", "cwd": self.work,
                                "model": "-", "effort": "-", "perm": "ask"}
        lid = "local_" + tid
        c = self.acp_client()
        self.assertTrue(c.send("watch " + lid).startswith("ok "))
        self.cb(c, "発言119")
        gen = int(self.until(c, lambda x: x.startswith("conv ")).split(" ")[2])
        self.assertTrue(c.send("cmore %s %d 1 80" % (lid, gen)).startswith("ok "))
        self.until(c, lambda x: x == "cme %d 1 top" % gen)
        older = [unb64(x.split(" ")[5]) for x in c.conv if x.startswith("cbo ")]
        self.assertEqual(older, ["発言%d" % i for i in range(120 - pr.CONV_KEEP)], "ACP の係の会話も前の方を読める（受け口の記録）")
        c.close()


class AcpSrvqTest(AcpServerBase):
    """サーバーの預かり（srvq）: 許可の答え待ちの ACP の担当の会話へ送った文はサーバーが預かり、番の終わりに送る。"""

    def setUp(self):
        super().setUp()
        gap = mock.patch.multiple(pr, SRVQ_GAP_S=0.0, SRVQ_RETRY_S=0.0)   # 区切りは試験が _srvq_tick で回す
        gap.start()
        self.addCleanup(gap.stop)
        self.srv.srvq_start(pr.SrvQueue(os.path.join(self.dir.name, "home", "srvq.json")), pump=False)

    def test_queue_while_asking(self):
        c = self.acp_client(make=Q.client)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        lid = self.start(c, "qwencli", "道具を使って")
        self.assertTrue(c.send("watch " + lid).startswith("ok "))
        rid, _ = self.perm(c, lid)
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("預けた文"))).startswith("ok "))
        self.until(c, lambda x: x == "csaid %s queued ." % lid)
        self.srv._srvq_tick()
        self.assertTrue(c.send("cli perm %s %s y" % (lid, rid)).startswith("ok "))
        self.cb(c, "命令はao")
        self.idle(lid)
        self.srv._srvq_tick()
        self.cb(c, "預けた文")
        self.cb(c, "アンチグラビティの答え")
        c.close()

    def test_now_asks_to_confirm_then_stops_and_sends(self):
        """今すぐ（qnow）は ACP の会話では止めずに confirm（端末が「作業を止めて送ります」と確かめる）・確かめた後の qstop で止めて送る。"""
        c = self.acp_client(make=Q.client)
        self.assertTrue(c.send("srvq 1").startswith("ok "))
        lid = self.start(c, "qwencli", "こんにちは")
        self.assertTrue(c.send("watch " + lid).startswith("ok "))
        self.cb(c, "アンチグラビティの答え")
        self.idle(lid)
        c.conv = []
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("ゆっくり考えて"))).startswith("ok "))
        self.until(c, lambda x: x == "csaid %s ok ." % lid)
        self.until(c, lambda x: x.startswith("cli draft %s " % lid) and x.split(" ")[3] != "." and unb64(x.split(" ")[3]) == "ゆっくり", 5)
        self.assertTrue(c.send("csay %s %s" % (lid, pr.label_b64("止めて送りたい"))).startswith("ok "))
        self.until(c, lambda x: x == "csaid %s queued ." % lid)
        iid = self.until(c, lambda x: x.startswith("qn %s " % lid) and x.split(" ")[2] != "-").split(" ")[2]
        self.until(c, lambda x: x.startswith("q %s %s wait " % (lid, iid)) and x.split(" ")[6] == "1")   # ボタンは出る（押すと確かめる）
        self.assertTrue(c.send("qnow " + iid).startswith("ok "))
        self.until(c, lambda x: x == "qed %s confirm" % iid)
        self.assertEqual([x["method"] for x in self.calls("qwen") if x["method"] == "session/cancel"], [], "確かめる前は止めない")
        self.assertEqual(len(self.srv.srvq.snapshot()[lid]), 1, "預かりのまま")
        self.assertTrue(c.send("qstop " + iid).startswith("ok "))
        self.until(c, lambda x: x == "qed %s ok" % iid)
        self.assertEqual(self.srv.srvq.snapshot(), {}, "止めて送る文は会話の処理へ渡った")
        self.cb(c, "止めて送りたい", 10)
        self.cb(c, "アンチグラビティの答え", 10)
        self.idle(lid)
        methods = [x["method"] for x in self.calls("qwen") if x["method"] in ("session/cancel", "session/prompt")]
        self.assertEqual(methods[-3:], ["session/prompt", "session/cancel", "session/prompt"], "止めてから、止めた番の終わりで次の番")
        self.assertFalse(any("止めて送りたい" in x for x in self.lines), "記録に中身を書かない")
        c.close()


if __name__ == "__main__":
    unittest.main()
