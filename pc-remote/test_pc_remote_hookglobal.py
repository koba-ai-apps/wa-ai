"""試験: 利用者の settings.json の全体のフック（hookperm --global）。
鍵のファイル（本人だけ・書いてから入れ替え）・挨拶（サーバーが鍵を知っているか確かめてから問いを渡す）・サーバーが起こした会話の印（env）・
画面の無い実行・カードの番号（CLI の会話・アプリの会話）・この会話の間は許可の照らし・サーバーが居ない時・hookperm-install／uninstall・
サーバーの一覧の印とパネル。土台は test_pc_remote_hookperm.py。"""
import io
import json
import os
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_clisay as S
import test_pc_remote_hookperm as H

S1, S2, S3 = S.S1, S.S2, S.S3
APP = "aaaaaaaa-0000-4000-8000-00000000000a"
WRITE_Q, BASH_Q, wait_for = H.WRITE_Q, H.BASH_Q, H.wait_for


class GlobalRun:
    """全体のフックの型（hookperm_global_main）を別のスレッドで 1 回走らせる。"""

    def __init__(self, path, q, env=None):
        self.out, self.rc = io.StringIO(), None
        raw = json.dumps(q).encode("utf-8")
        self.t = threading.Thread(target=self._run, args=(path, raw, {} if env is None else env), daemon=True)
        self.t0 = time.monotonic()
        self.t.start()

    def _run(self, path, raw, env):
        self.rc = pr.hookperm_global_main(stdin=io.BytesIO(raw), stdout=self.out, env=env, path=path)
        self.took = time.monotonic() - self.t0

    def result(self, sec=15):
        self.t.join(sec)
        assert not self.t.is_alive(), "フックが終わらない"
        s = self.out.getvalue()
        return self.rc, (json.loads(s) if s else None)


class KeyFileTest(unittest.TestCase):
    def test_write_and_read(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "sub", pr.HOOKPERM_GLOBAL_FILE)
            pr.write_private(p, json.dumps({"v": 1, "port": 5, "kid": "a" * 16, "key": "k" * 43}).encode())
            self.assertEqual(pr.hookperm_global_read(p), (5, "a" * 16, "k" * 43))
            pr.write_private(p, json.dumps({"v": 1, "port": 6, "kid": "b" * 16, "key": "k" * 43}).encode())
            self.assertEqual(pr.hookperm_global_read(p)[:2], (6, "b" * 16), "書き直しは入れ替え")
            self.assertEqual([x for x in os.listdir(os.path.dirname(p)) if x.endswith(".tmp")], [], ".tmp を残さない")
            if pr.IS_WIN:
                acl = subprocess.run(["icacls", p], capture_output=True).stdout.decode("cp932", "replace")
                self.assertNotIn("(I)", acl, "置き場の権限を継がない")
                self.assertNotIn("CodexSandbox", acl)
                self.assertNotIn("Administrators", acl)
                self.assertEqual(len([ln for ln in acl.splitlines() if ":(" in ln]), 1, "本人だけ: " + acl)
            else:
                self.assertEqual(os.stat(p).st_mode & 0o777, 0o600)
            for bad in ({"v": 2, "port": 5, "kid": "a" * 16, "key": "k" * 43}, {"v": 1, "port": 0, "kid": "a" * 16, "key": "k" * 43},
                        {"v": 1, "port": 5, "kid": "A" * 16, "key": "k" * 43}, {"v": 1, "port": 5, "kid": "a" * 16, "key": "短い"},
                        {"v": 1, "port": "5", "kid": "a" * 16, "key": "k" * 43}, [1]):
                pr.write_private(p, json.dumps(bad).encode())
                self.assertIsNone(pr.hookperm_global_read(p), bad)
            pr.write_private(p, b"x" * (pr.HOOKPERM_GLOBAL_MAX + 1))
            self.assertIsNone(pr.hookperm_global_read(p), "大きすぎる")
            self.assertIsNone(pr.hookperm_global_read(os.path.join(d, "無い")))


class GlobalRoundTripTest(unittest.TestCase):
    """本物の口と全体のフックの型で行き来する。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.dir.name, pr.HOOKPERM_GLOBAL_FILE)
        self.st = [None, None]
        self.lid = {S1: "local_" + S1, S2: "local_" + APP}   # S2 はアプリの会話
        self.hp = pr.HookPerms(state=lambda sid: tuple(self.st), where=lambda sid: self.lid.get(sid), wait_s=5, tick=0.05)
        self.gkid = self.hp.start_global(self.path)
        self.assertTrue(self.gkid)

    def tearDown(self):
        for rid in list(self.hp.qs):
            self.hp.answer(self.hp.qs[rid]["lk"], rid, "reject_once")
        self.hp.sock.close()
        self.dir.cleanup()

    def ask(self, q=WRITE_Q, lk=S1, env=None):
        g = GlobalRun(self.path, q, env)
        return g, wait_for(lambda: self.hp.pending(lk))

    def test_allow_once(self):
        g, (rid, text, kinds) = self.ask()
        self.assertEqual(kinds, ["allow_once", "reject_once", "note"])
        self.assertTrue(self.hp.hooked(S1), "全体のフックで聞いた会話＝知らせ・選ぶ形の札の扱いは今のフックと同じ")
        self.assertEqual(self.hp.keys, {}, "会話ごとの鍵は作らない・結ばない")
        self.assertEqual(self.hp.answer(S1, rid, "allow_once"), "ok")
        self.assertEqual(g.result(), (0, {"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}}))

    def test_deny_with_note(self):
        g, (rid, _, _) = self.ask()
        self.assertEqual(self.hp.answer(S1, rid, "reject_once", "別のやり方で"), "ok")
        self.assertEqual(g.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "deny", "message": "別のやり方で", "interrupt": False})

    def test_app_conversation_uses_app_card(self):
        g, (rid, _, _) = self.ask(dict(WRITE_Q, session_id=S2), lk=APP)
        self.assertIsNone(self.hp.pending(S2), "アプリの会話はアプリの札の番号で引く")
        self.assertTrue(self.hp.has(APP, rid))
        self.assertEqual(self.hp.answer(S2, rid, "allow_once"), "gone")
        self.assertEqual(self.hp.answer(APP, rid, "allow_once"), "ok")
        self.assertEqual(g.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "allow"})

    def test_no_card_no_wait(self):
        with mock.patch.object(pr, "HOOKPERM_FIND_S", 0.3):
            g = GlobalRun(self.path, dict(WRITE_Q, session_id=S3))
            self.assertEqual(g.result(), (0, None), "札の無い会話（画面の無い実行等）は Wa-Ai に出さない")
        self.assertLess(g.took, 3)

    def test_found_after_wait(self):
        """始めたばかりの会話は claude agents --json に出るまで待つ（hurry で早めに引かせる）。"""
        hurried = []
        self.hp.hurry = lambda: hurried.append(1)
        g = GlobalRun(self.path, dict(WRITE_Q, session_id=S3))
        time.sleep(0.4)
        self.lid[S3] = "local_" + S3
        rid = wait_for(lambda: self.hp.pending(S3))[0]
        self.assertTrue(hurried)
        self.hp.answer(S3, rid, "allow_once")
        self.assertEqual(g.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "allow"})

    def test_launched_by_receiver_is_skipped(self):
        """サーバーが起こした会話（自分のフックがある）は二重に聞かない: env の印が今の鍵の番号・live・会話ごとの鍵と結んだ会話。"""
        for env in ({pr.HOOKPERM_ENV: self.gkid}, {pr.HOOKPERM_ENV: pr.HOOKPERM_ENV_LIVE}, {"CLAUDE_CODE_ENTRYPOINT": "sdk-cli"},
                    {"CLAUDE_CODE_ENTRYPOINT": "sdk-ts"}):
            g = GlobalRun(self.path, WRITE_Q, env)
            self.assertEqual(g.result(), (0, None), env)
            self.assertLess(g.took, 1)
        self.assertEqual(dict(self.hp.qs), {})
        kid, _ = self.hp.new_key()
        self.hp.bind(kid, S1)
        g = GlobalRun(self.path, WRITE_Q)
        self.assertEqual(g.result(), (0, None), "会話ごとの鍵と結んだ会話")
        self.assertEqual(dict(self.hp.qs), {})
        self.hp.drop_key(kid)
        g, (rid, _, _) = self.ask(env={pr.HOOKPERM_ENV: "f" * 16, "CLAUDE_CODE_ENTRYPOINT": "cli"})
        self.hp.answer(S1, rid, "allow_once")
        self.assertTrue(g.result()[1], "前の受け口が起こした会話（印が今の鍵でない＝自分のフックの鍵はもう無い）は全体のフックで聞く")

    def test_session_rules_are_narrow(self):
        """全体のフックの会話にはサーバーの --settings の deny が無い＝Bash・PowerShell・ファイルの道具の中身の無い規則は覚えない。"""
        g = GlobalRun(self.path, BASH_Q)
        rid, _, kinds = wait_for(lambda: self.hp.pending(S1))
        self.assertNotIn("allow_session", kinds, "Bash の規則は覚えない")
        self.hp.answer(S1, rid, "reject_once")
        g.result()
        sugg = [{"type": "addRules", "rules": [{"toolName": "Read"}, {"toolName": "Edit", "ruleContent": "src/**"},
                                               {"toolName": "mcp__x__y"}], "behavior": "allow", "destination": "localSettings"}]
        g = GlobalRun(self.path, dict(WRITE_Q, permission_suggestions=sugg))
        rid, text, kinds = wait_for(lambda: self.hp.pending(S1))
        self.assertIn("allow_session", kinds)
        self.assertTrue(text.endswith(pr.HOOKPERM_SHOW_HEAD + "Edit(src/**)\nmcp__x__y"), text)
        self.hp.answer(S1, rid, "allow_session")
        self.assertEqual(g.result()[1]["hookSpecificOutput"]["decision"]["updatedPermissions"], [
            {"type": "addRules", "rules": [{"toolName": "Edit", "ruleContent": "src/**"}, {"toolName": "mcp__x__y"}],
             "behavior": "allow", "destination": "session"}])

    def test_hook_filters_keyed_answer_narrowly(self):
        """鍵が合っても、全体のフックは Bash の規則・中身の無い Read を出さない（サーバーと同じ照らし）。"""
        ds = json.dumps({"behavior": "allow", "updatedPermissions": [
            {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test"}, {"toolName": "Read"},
                                           {"toolName": "Edit", "ruleContent": "a/**"}], "behavior": "allow"}]})
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        s.listen(1)
        _, kid, key = pr.hookperm_global_read(self.path)
        port = s.getsockname()[1]
        pr.write_private(self.path, json.dumps({"v": 1, "port": port, "kid": kid, "key": key}).encode())

        def fake():
            c, _ = s.accept()
            f = c.makefile("rb")
            h = json.loads(f.readline())
            c.sendall((json.dumps({"s": pr._hp_mac(key, "s", h["c"], "")}) + "\n").encode())
            o = json.loads(f.readline())
            c.sendall((json.dumps({"d": ds, "mac": pr._hp_mac(key, "a", o["n"], ds)}) + "\n").encode())
            c.close()
        threading.Thread(target=fake, daemon=True).start()
        d = GlobalRun(self.path, WRITE_Q).result()[1]["hookSpecificOutput"]["decision"]
        self.assertEqual(d, {"behavior": "allow", "updatedPermissions": [
            {"type": "addRules", "rules": [{"toolName": "Edit", "ruleContent": "a/**"}], "behavior": "allow", "destination": "session"}]})
        s.close()

    @unittest.skipUnless(sys.platform == "win32", "閉じた口の粘りを待たない確かめは Windows の時間が前提")
    def test_no_receiver_is_quick(self):
        self.hp.sock.close()
        g = GlobalRun(self.path, WRITE_Q)
        self.assertEqual(g.result(), (0, None), "受け口が居なければ何も出さない＝Claude の画面のまま")
        self.assertLess(g.took, pr.HOOKPERM_CONNECT_S + 1.5, "Windows の閉じた口の粘り（2 秒ほど）を待たない")
        os.remove(self.path)
        g = GlobalRun(self.path, WRITE_Q)
        self.assertEqual(g.result(), (0, None), "鍵のファイルが無い")

    def test_impostor_gets_no_question(self):
        """サーバーが止まった後に同じ番号の口を取った処理（鍵を知らない）には、挨拶だけで問い（道具の中身）を渡さない。"""
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        s.listen(1)
        _, kid, key = pr.hookperm_global_read(self.path)
        pr.write_private(self.path, json.dumps({"v": 1, "port": s.getsockname()[1], "kid": kid, "key": key}).encode())
        got = []

        def fake():
            c, _ = s.accept()
            f = c.makefile("rb")
            got.append(f.readline())
            c.sendall((json.dumps({"s": "0" * 64}) + "\n").encode())
            c.settimeout(3)
            try:
                got.append(f.readline())
            except OSError:
                pass
            c.close()
        t = threading.Thread(target=fake, daemon=True)
        t.start()
        self.assertEqual(GlobalRun(self.path, WRITE_Q).result(), (0, None))
        t.join(5)
        self.assertEqual(set(json.loads(got[0])), {"v", "kid", "c"}, "挨拶だけ")
        self.assertNotIn(b"a.txt", b"".join(got), "道具の中身は渡さない")
        self.assertEqual(got[1:], [b""], "問いを送らずに切る")
        s.close()

    def test_wrong_hello_or_key(self):
        _, kid, key = pr.hookperm_global_read(self.path)
        for k, y in (("f" * 16, key), (kid, "x" * 43)):
            pr.write_private(self.path, json.dumps({"v": 1, "port": self.hp.port, "kid": k, "key": y}).encode())
            self.assertEqual(GlobalRun(self.path, WRITE_Q).result(), (0, None), k)
        self.assertEqual(dict(self.hp.qs), {})
        # 全体の鍵は挨拶の後だけ・会話ごとの鍵の番号では挨拶できない
        self.assertEqual(H.HookRun(self.hp.port, kid, key, WRITE_Q).result(), (0, None), "挨拶なしの全体の鍵")
        ck, ckey = self.hp.new_key()
        pr.write_private(self.path, json.dumps({"v": 1, "port": self.hp.port, "kid": ck, "key": ckey}).encode())
        self.assertEqual(GlobalRun(self.path, WRITE_Q).result(), (0, None), "会話ごとの鍵で挨拶")
        self.assertEqual(dict(self.hp.qs), {})

    def test_restart_makes_new_key(self):
        old = pr.hookperm_global_read(self.path)
        hp2 = pr.HookPerms(where=lambda sid: "local_" + sid)
        try:
            hp2.start_global(self.path)
            new = pr.hookperm_global_read(self.path)
            self.assertNotEqual(old[1:], new[1:], "起こすたびに鍵を作り直す")
            self.assertEqual(new[0], hp2.port)
            self.assertEqual(hp2.mark(), new[1])
        finally:
            hp2.sock.close()

    def test_cannot_write_key_file(self):
        hp2 = pr.HookPerms()
        try:
            with mock.patch.object(pr, "write_private", side_effect=OSError("x")):
                self.assertIsNone(hp2.start_global(self.path))
            self.assertIsNone(hp2.mark(), "書けなければ全体のフックは使わない（起こす会話にも印を付けない）")
        finally:
            hp2.sock.close()

    def test_strict(self):
        g, (rid, _, _) = self.ask()
        self.assertEqual(self.hp.answer(S1, rid, "allow_once", strict=True), "stop", "止めるスイッチの間は許さない")
        self.assertEqual(self.hp.answer(S1, rid, "reject_once", strict=True), "ok")
        self.assertEqual(g.result()[1]["hookSpecificOutput"]["decision"]["behavior"], "deny")

    def test_state_only_for_background(self):
        """対話の会話・アプリの会話は claude agents --json に state が無い＝居ないとは見ない（今の様子で閉じない）。裏の会話は今まで通り。"""
        now = time.monotonic()
        self.st[:] = [now + 10, None]
        self.assertFalse(self.hp._elsewhere(S1, now, None, glob=True))
        self.assertTrue(self.hp._elsewhere(S1, now, None, glob=False), "会話ごとのフック（裏の会話だけ）は今まで通り")
        self.st[:] = [now + 10, "done"]
        self.assertTrue(self.hp._elsewhere(S1, now, None, glob=True))
        self.st[:] = [now + 10, "blocked"]
        self.assertFalse(self.hp._elsewhere(S1, now, None, glob=True))


ASK3_Q = dict(WRITE_Q, tool_name="AskUserQuestion", permission_suggestions=None,
              tool_input={"questions": [
                  {"question": "星とピンはどうしますか？", "header": "星とピン", "multiSelect": False,
                   "options": [{"label": "ピン留めに一本化", "description": "推奨"}, {"label": "別々に残す", "description": ""}]},
                  {"question": "出力は？", "header": "出力", "multiSelect": False, "options": [{"label": "PDF", "description": ""}, {"label": "Excel", "description": ""}]},
                  {"question": "付ける物は？", "header": "資料", "multiSelect": False, "options": [{"label": "地図", "description": ""}, {"label": "写真", "description": ""}]}]})


class GlobalAskNoDupTest(unittest.TestCase):
    """全体のフックで受けた Claude の問い（AskUserQuestion）は、choices-capture のフックも同じ問いを
    replies.json・choices.json に書く。スマホ・PC 版に出るカードは CliAsks の 1 枚だけ（replies のカード・choices の行は隠す）で、答えは CliAsks の道で返る。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.dir.name, pr.HOOKPERM_GLOBAL_FILE)
        self.asks = pr.CliAsks()
        self.hp = pr.HookPerms(where=lambda sid: "local_" + sid if sid == S1 else None, wait_s=5, tick=0.05, asks=self.asks)
        self.assertTrue(self.hp.start_global(self.path))
        card = {"id": 5, "session_id": S1, "title": "裏の会話", "kind": "ask", "question": "星とピンはどうしますか？", "options": ["ピン留めに一本化", "別々に残す"],
                "at": 10 ** 12, "questions": ASK3_Q["tool_input"]["questions"]}
        for name, body in (("choices.json", card), ("replies.json", {"v": 1, "items": [card]})):
            with open(os.path.join(self.dir.name, name), "w", encoding="utf-8") as f:
                json.dump(body, f)
        ns = type("NS", (), {})()
        ns.replies = pr.Replies(os.path.join(self.dir.name, "replies.json"), every=0)
        ns.choices = pr.Choices(os.path.join(self.dir.name, "choices.json"), every=0)
        ns.hookperm, ns.lock, ns.ask_steps, ns.sent_ok, ns.done, ns.cliasks, ns.sent = self.hp, threading.Lock(), {}, set(), None, self.asks, []
        ns.now_ms, ns._opt, ns._unlong = (lambda: 10 ** 12 + 5), (lambda k: "uia"), (lambda r: r)
        ns._hooked_ask = lambda r: pr.Server._hooked_ask(ns, r)
        ns._step = lambda r: pr.Server._step(ns, r)
        ns._send = lambda conn, line: ns.sent.append(line)
        self.ns = ns

    def tearDown(self):
        for rid in list(self.hp.qs):
            self.hp.answer(self.hp.qs[rid]["lk"], rid, "reject_once")
        self.hp.sock.close()
        self.dir.cleanup()

    def cards(self):
        """スマホ・PC 版へ今出る「選ぶ形の問い」のカード（replies の行の元）の数。"""
        return [r for r in pr.replies_live(pr.Server._shown_replies(self.ns), self.ns.now_ms()) if r["kind"] == "ask" and r["options"]]

    def test_one_card_and_one_answer_path(self):
        self.assertEqual(len(self.cards()), 1, "フックが問いを受ける前は replies.json の札（今まで通り）")
        g = GlobalRun(self.path, ASK3_Q)
        wait_for(lambda: self.asks.cards())
        got = self.cards()
        self.assertEqual([r["id"] >= pr.CLI_ASK_BASE for r in got], [True], "出る札は CliAsks の 1 枚だけ（replies.json の札は隠す）")
        self.assertEqual(got[0]["lid"], "local_" + S1)
        self.ns.sent.clear()
        pr.Server._tell_choices(self.ns, "c", b"k", "n", None)
        self.assertEqual([x.split(" ")[:3] for x in self.ns.sent], [["choices", "5", "none"]], "choices の行は none（PC 版はこの行から 2 枚目を作る）")
        self.assertIsNone(pr.Server._find(self.ns, 5), "古い画面が replies の札・choices の問いを押しても Claude の窓へ打たない")
        for i, want in enumerate(("ピン留めに一本化", "PDF", "写真")):   # 3 問を CliAsks の道で答える（1 問ずつ番号が進む）
            c, = self.asks.cards()
            self.assertEqual(len(self.cards()), 1, "何問目でも 1 枚")
            self.assertEqual(self.asks.answer(c["id"], c["options"].index(want), want), "ok")
        rc, out = g.result()
        self.assertEqual(rc, 0)
        self.assertEqual(out["hookSpecificOutput"]["decision"]["updatedInput"]["answers"],
                         {"星とピンはどうしますか？": "ピン留めに一本化", "出力は？": "PDF", "付ける物は？": "写真"})
        self.assertEqual(self.asks.cards(), [], "答えたら札は消える（もう片方の札も残らない）")


class SettingsMarkTest(unittest.TestCase):
    def test_marks(self):
        hook = ["C:/h/pc-remote-cmd.exe", "hookperm", "--port", "5", "--kid", "a" * 16, "--key", "k"]
        a = pr.cli_bg_argv("C:/x/claude.exe", "名前", "やって", hook=hook, mark="b" * 16)
        s = json.loads(a[a.index("--settings") + 1])
        self.assertEqual(s["env"], {pr.HOOKPERM_ENV: "b" * 16}, "起こした会話に印（全体のフックが二重に聞かない）")
        self.assertTrue(s["hooks"]["PermissionRequest"])
        a = pr.cli_bg_argv("C:/x/claude.exe", "名前", "やって", hook=hook)
        self.assertNotIn("env", json.loads(a[a.index("--settings") + 1]), "全体のフックが無ければ印も無い")
        a = pr.cli_bg_argv("C:/x/claude.exe", "名前", "やって", mark="b" * 16)
        self.assertNotIn("env", json.loads(a[a.index("--settings") + 1]), "フックを付けない会話は全体のフックで聞く")
        self.assertEqual(json.loads(pr.live_settings_arg("C:/x/claude.exe"))["env"], {pr.HOOKPERM_ENV: pr.HOOKPERM_ENV_LIVE},
                         "stream-json の会話（許可は stdio）")

    def test_global_cmd(self):
        with tempfile.TemporaryDirectory() as d:
            exe = os.path.join(d, "pc-remote.exe")
            self.assertIsNone(pr.hookperm_global_cmd(frozen=True, exe=exe))
            name = "pc-remote-cmd.exe" if pr.IS_WIN else "pc-remote-cmd"
            open(os.path.join(d, name), "w").close()
            self.assertEqual(pr.hookperm_global_cmd(frozen=True, exe=exe), [os.path.join(d, name), "hookperm", "--global"], "鍵は引数に書かない")


ORCA = {"matcher": "*", "hooks": [{"type": "command", "command": "C:\\Windows\\System32\\cmd.exe",
                                   "args": ["/d", "/c", "C:\\Users\\u\\.orca\\agent-hooks\\orca-agent-hook.exe", "claude", "PermissionRequest"],
                                   "timeout": 10}]}
CMD = ["C:\\Program Files\\pc-remote\\pc-remote-cmd.exe", "hookperm", "--global"]


class InstallTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.dir.name, "settings.json")
        self.base = {"env": {"A": "1"}, "permissions": {"deny": ["Bash(rm -rf:*)"]},
                     "hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "x"}]}], "PermissionRequest": [ORCA]},
                     "model": "opus"}
        with open(self.path, "w", encoding="utf-8-sig") as f:   # BOM 付きでも読める
            json.dump(self.base, f, indent=2, ensure_ascii=False)

    def tearDown(self):
        self.dir.cleanup()

    def load(self):
        with open(self.path, encoding="utf-8") as f:
            return json.load(f)

    def baks(self):
        return sorted(x for x in os.listdir(self.dir.name) if x.endswith(".bak"))

    def test_install_twice_and_uninstall(self):
        with open(self.path, "rb") as f:
            orig = f.read()
        self.assertEqual(pr.hookperm_install(True, self.path, CMD, stamp="1")[0], "added")
        d = self.load()
        self.assertEqual(d["hooks"]["PermissionRequest"], [ORCA, {"matcher": "*", "hooks": [
            {"type": "command", "command": CMD[0], "args": CMD[1:], "timeout": pr.HOOKPERM_HOOK_TIMEOUT_S}]}], "Orca のフックはそのまま・後ろに 1 本")
        self.assertEqual({k: v for k, v in d.items() if k != "hooks"}, {k: v for k, v in self.base.items() if k != "hooks"}, "ほかの欄は触らない")
        self.assertEqual(d["hooks"]["PreToolUse"], self.base["hooks"]["PreToolUse"])
        self.assertEqual(self.baks(), ["settings.json.hookperm-1.bak"])
        with open(os.path.join(self.dir.name, self.baks()[0]), "rb") as f:
            self.assertEqual(f.read(), orig, "前の控えは元のまま")
        self.assertEqual(pr.hookperm_install(True, self.path, CMD, stamp="2"), ("same", None), "2 回目は書かない")
        self.assertEqual(self.baks(), ["settings.json.hookperm-1.bak"])
        moved = ["D:\\pc-remote\\pc-remote-cmd.exe", "hookperm", "--global"]
        self.assertEqual(pr.hookperm_install(True, self.path, moved, stamp="3")[0], "updated")
        pr_hooks = self.load()["hooks"]["PermissionRequest"]
        self.assertEqual(len(pr_hooks), 2, "置き場が変わっても 1 本")
        self.assertEqual(pr_hooks[1]["hooks"][0]["command"], moved[0])
        self.assertEqual(pr.hookperm_install(False, self.path, stamp="4")[0], "removed")
        self.assertEqual(self.load(), self.base, "外せば元の中身")
        self.assertEqual(pr.hookperm_install(False, self.path, stamp="5"), ("none", None))
        self.assertEqual(self.baks(), ["settings.json.hookperm-%s.bak" % i for i in "134"])

    def test_shared_group_keeps_others(self):
        """自分のフックが他のフックと同じ塊にあっても、自分の物だけを抜く。"""
        mine = {"type": "command", "command": "C:/py/python.exe", "args": ["C:/w/pc-remote/pc_remote.py", "hookperm", "--global"]}
        self.base["hooks"]["PermissionRequest"] = [{"matcher": "*", "hooks": [ORCA["hooks"][0], mine]}]
        with open(self.path, "w", encoding="utf-8") as f:
            json.dump(self.base, f)
        self.assertEqual(pr.hookperm_install(False, self.path, stamp="1")[0], "removed")
        self.assertEqual(self.load()["hooks"]["PermissionRequest"], [ORCA])
        not_mine = dict(mine, args=["C:/w/other.py", "hookperm", "--global"])
        self.assertFalse(pr._hp_ours(not_mine), "名前の違う命令は他人の物")
        self.assertFalse(pr._hp_ours(dict(mine, args=["C:/w/pc-remote/pc_remote.py", "hookperm", "--port", "5"])), "会話ごとのフック")

    def test_new_file_and_bad_files(self):
        os.remove(self.path)
        self.assertEqual(pr.hookperm_install(True, self.path, CMD), ("added", None), "無ければ作る（控えは無い）")
        self.assertEqual(list(self.load()), ["hooks"])
        self.assertEqual(pr.hookperm_install(False, self.path, stamp="1")[0], "removed")
        self.assertEqual(self.load(), {}, "空になった hooks は消す")
        for bad in ("{ 壊れた", "[1]", json.dumps({"hooks": []}), json.dumps({"hooks": {"PermissionRequest": {}}})):
            with open(self.path, "w", encoding="utf-8") as f:
                f.write(bad)
            with self.assertRaises(ValueError):
                pr.hookperm_install(True, self.path, CMD)
            with open(self.path, encoding="utf-8") as f:
                self.assertEqual(f.read(), bad, "読めない・形が違う時は書かない")
        with open(self.path, "w", encoding="utf-8") as f:
            f.write("{}")
        with mock.patch.object(pr, "hookperm_global_cmd", lambda: None), self.assertRaises(ValueError):
            pr.hookperm_install(True, self.path)

    def test_cli(self):
        out = io.StringIO()
        with mock.patch("sys.stdout", out):
            with mock.patch.object(pr, "hookperm_global_cmd", lambda: CMD):
                self.assertFalse(pr.main(["hookperm-install", "--settings", self.path]))
            self.assertFalse(pr.main(["hookperm-uninstall", "--settings", self.path]))
        said = out.getvalue()
        self.assertIn("足しました", said)
        self.assertIn("前の控え", said)
        self.assertIn("外しました", said)
        with open(self.path, "w", encoding="utf-8") as f:
            f.write("{ 壊れた")
        with mock.patch("sys.stdout", io.StringIO()):
            self.assertEqual(pr.main(["hookperm-install", "--settings", self.path]), 1)


class HookCliTest(unittest.TestCase):
    def run_hook(self, args, home, q=WRITE_Q):
        env = dict(os.environ, PC_REMOTE_HOME=home)
        env.pop("CLAUDE_CODE_ENTRYPOINT", None)
        env.pop(pr.HOOKPERM_ENV, None)
        t = time.monotonic()
        r = subprocess.run([sys.executable, pr.__file__, "hookperm"] + args, input=json.dumps(q).encode(), capture_output=True, timeout=60, env=env)
        return r.returncode, r.stdout, time.monotonic() - t

    def test_never_exits_2(self):
        """PermissionRequest のフックの 2 は「断る」＝形の違う引数でも 0 で何も出さない。"""
        with tempfile.TemporaryDirectory() as d:
            for args in (["--bogus"], ["--port", "x", "--kid", "a", "--key", "b"], [], ["--global", "--more"]):
                self.assertEqual(self.run_hook(args, d)[:2], (0, b""), args)

    def test_global_without_receiver(self):
        with tempfile.TemporaryDirectory() as d:
            rc, out, took = self.run_hook(["--global"], d)
            self.assertEqual((rc, out), (0, b""), "鍵のファイルが無い")
            s = socket.socket()
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
            s.close()
            pr.write_private(os.path.join(d, pr.HOOKPERM_GLOBAL_FILE), json.dumps({"v": 1, "port": port, "kid": "a" * 16, "key": "k" * 43}).encode())
            rc, out, took = self.run_hook(["--global"], d)
            self.assertEqual((rc, out), (0, b""), "受け口が居ない（止まった）")


class GlobalServerTest(S.CliSayServerTest):
    """サーバー: 全体のフックの問いを CLI の会話のパネル・アプリの会話のパネルへ出す・一覧の印 a＋l・カードの番号の引き方。"""
    locals().update({n: None for n in dir(S.CliSayServerTest) if n.startswith("test_")})

    def setUp(self):
        super().setUp()
        self.kdir = tempfile.TemporaryDirectory()
        self.kpath = os.path.join(self.kdir.name, pr.HOOKPERM_GLOBAL_FILE)
        self.srv.hookperm = self.hp = pr.HookPerms(state=self.srv.cliall.state_of, deny=self.srv._hook_deny, hurry=self.srv.cliall.hurry,
                                                   root=self.root, wait_s=30, tick=0.05, where=self.srv._hook_where)
        self.assertTrue(self.hp.start_global(self.kpath))
        self.set_state(state="blocked", status="waiting")
        self.srv.cliall.status(S1)

    def tearDown(self):
        for rid in list(self.hp.qs):
            self.hp.answer(self.hp.qs[rid]["lk"], rid, "reject_once")
        self.hp.sock.close()
        self.kdir.cleanup()
        super().tearDown()

    def test_where(self):
        with mock.patch.object(pr, "ccd_local_id", lambda sid: "local_" + APP if sid == S2 else None):
            self.assertEqual(self.srv._hook_where(S1), "local_" + S1, "claude agents --json に居る CLI の会話")
            self.assertEqual(self.srv._hook_where(S2), "local_" + APP, "アプリの会話")
            self.assertEqual(self.srv._hook_where(S3), "local_" + S3, "覚えに無ければその場で引き直す（対話の会話）")
            n = len(self.calls)
            self.assertIsNone(self.srv._hook_where("99999999-0000-4000-8000-000000000009"))
            self.assertEqual(len(self.calls), n + 1)

    def test_cli_card_and_answer(self):
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("conv %s " % self.lid), sec=5)
        g = GlobalRun(self.kpath, WRITE_Q)
        line = self.until(c, lambda x: x.startswith("cli perm %s p" % self.lid), sec=8)
        rid = line.split(" ")[3]
        self.assertEqual(T.unb64(line.split(" ")[4]).split("\t")[0], "Write")
        c.conv = []
        self.assertTrue(c.send("cli perm %s %s allow_once" % (self.lid, rid)).startswith("ok "))
        self.assertEqual(self.until(c, lambda x: x.startswith("cli did %s perm " % self.lid), sec=5).split(" ")[4], "ok")
        self.assertEqual(g.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "allow"})
        c.close()

    def test_app_card_marked_and_answered(self):
        app = "local_" + APP
        with mock.patch.object(pr, "ccd_local_id", lambda sid: app if sid == S2 else None):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send("sessions 11").startswith("ok "))
            g = GlobalRun(self.kpath, dict(WRITE_Q, session_id=S2))
            rid = wait_for(lambda: self.hp.pending(APP))[0]

            def flags(x):
                return next((i.split(",")[3] for i in x.split(" ")[1:] if i.startswith(app + ",")), "")
            self.until(c, lambda x: x.startswith("sessions ") and set("al") <= set(flags(x)), sec=8)
            self.assertTrue(c.send("cli perm %s %s allow_once" % (app, rid)).startswith("ok "))
            self.assertEqual(self.until(c, lambda x: x.startswith("cli did %s perm " % app), sec=5).split(" ")[4], "ok")
            self.assertEqual(g.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "allow"})
            c.close()


if __name__ == "__main__":
    unittest.main()
