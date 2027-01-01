"""以前の試験: Wa-Ai が claude --bg で起こした会話の許可の問いに Wa-Ai で答える（PermissionRequest のフック＝サーバーの hookperm の型と
127.0.0.1 の口・会話ごとの鍵・HMAC・permk の種類・この会話の間は許可・断る一言・画面で答えられたら閉じる・止めるスイッチ・知らせの出し方）。
test_pc_remote_clisay.py の土台（偽の記録・偽の claude agents --json）を借りる。"""
import io
import json
import os
import re
import socket
import sys
import tempfile
import threading
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_cliall as C
import test_pc_remote_clibg as B
import test_pc_remote_clisay as S

S1, S2 = C.S1, C.S2
WRITE_Q = {"session_id": S1, "transcript_path": "", "cwd": "C:\\w", "permission_mode": "default", "hook_event_name": "PermissionRequest",
           "tool_name": "Write", "tool_input": {"file_path": "C:\\w\\a.txt", "content": "hi"},
           "permission_suggestions": [{"type": "setMode", "mode": "acceptEdits", "destination": "session"}]}
BASH_Q = dict(WRITE_Q, tool_name="Bash", tool_input={"command": "npm test", "description": "試験"},
              permission_suggestions=[{"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test"}],
                                       "behavior": "allow", "destination": "localSettings"}])


def wait_for(f, sec=5.0):
    end = time.monotonic() + sec
    while time.monotonic() < end:
        v = f()
        if v:
            return v
        time.sleep(0.02)
    raise AssertionError("待っても来ない")


class HookRun:
    """フックの型（hookperm_main）を別のスレッドで 1 回走らせる（標準入力に問い・標準出力を控える）。"""

    def __init__(self, port, kid, key, q):
        self.out, self.rc = io.StringIO(), None
        raw = q if isinstance(q, bytes) else json.dumps(q).encode("utf-8")
        self.t = threading.Thread(target=self._run, args=(port, kid, key, raw), daemon=True)
        self.t.start()

    def _run(self, port, kid, key, raw):
        self.rc = pr.hookperm_main(port, kid, key, stdin=io.BytesIO(raw), stdout=self.out)

    def result(self, sec=10):
        self.t.join(sec)
        assert not self.t.is_alive(), "フックが終わらない"
        s = self.out.getvalue()
        return self.rc, (json.loads(s) if s else None)


class SettingsTest(unittest.TestCase):
    def test_cmd_frozen_and_dev(self):
        with tempfile.TemporaryDirectory() as d:
            exe = os.path.join(d, "pc-remote.exe")
            self.assertIsNone(pr.hookperm_cmd(5, "k" * 16, "s", frozen=True, exe=exe), "窓のある型が無ければ付けない")
            name = "pc-remote-cmd.exe" if pr.IS_WIN else "pc-remote-cmd"
            open(os.path.join(d, name), "w").close()
            self.assertEqual(pr.hookperm_cmd(5, "k" * 16, "s", frozen=True, exe=exe),
                             [os.path.join(d, name), "hookperm", "--port", "5", "--kid", "k" * 16, "--key", "s"],
                             "固めた受け口は同じ置き場の pc-remote-cmd.exe（窓の無い pc-remote.exe は標準出力が無い）")
            pyw = os.path.join(d, "pythonw.exe")
            self.assertEqual(pr.hookperm_cmd(5, "k", "s", frozen=False, exe=pyw, script="x.py")[0], pyw, "python.exe が無ければそのまま")
            open(os.path.join(d, "python.exe"), "w").close()
            got = pr.hookperm_cmd(5, "k", "s", frozen=False, exe=pyw, script="x.py")
            self.assertEqual(got[:3], [os.path.join(d, "python.exe"), os.path.abspath("x.py"), "hookperm"], "pythonw の代わりに python")

    def test_argv_merges_with_deny_list(self):
        hook = ["C:/Program Files/pc-remote/pc-remote-cmd.exe", "hookperm", "--port", "5", "--kid", "a" * 16, "--key", "秘"]
        a = pr.cli_bg_argv("C:/x/claude.exe", "名前", "やって", hook=hook)
        s = json.loads(a[a.index("--settings") + 1])
        self.assertEqual(s["permissions"]["deny"], json.loads(pr.live_settings_arg("C:/x/claude.exe"))["permissions"]["deny"], "禁止の一覧はそのまま")
        h, = s["hooks"]["PermissionRequest"]
        self.assertEqual(h["matcher"], "*")
        self.assertEqual(h["hooks"], [{"type": "command", "command": hook[0], "args": hook[1:], "timeout": pr.HOOKPERM_HOOK_TIMEOUT_S}],
                         "exec の形（殻を通さない）・待つ上限は答えを待つ上限より長い")
        self.assertGreater(pr.HOOKPERM_HOOK_TIMEOUT_S, pr.HOOKPERM_WAIT_S + 5)
        self.assertEqual(a[-2:], ["--", "やって"])
        b = pr.cli_bg_argv("C:/x/claude.exe", "名前", "やって")
        self.assertNotIn("hooks", json.loads(b[b.index("--settings") + 1]), "フックが無ければ今まで通り")
        with tempfile.TemporaryDirectory() as d, mock.patch.object(pr, "agents_home", lambda: d):
            c = pr.cli_bg_argv("C:/npm/claude.cmd", "名前", "やって", hook=hook)
            with open(c[c.index("--settings") + 1], encoding="utf-8") as f:
                self.assertNotIn("秘", f.read(), "cmd の殻の claude には鍵を書いたファイルを渡さない")

    def test_session_rules(self):
        got = pr.hookperm_session_rules(BASH_Q["permission_suggestions"] + [
            {"type": "setMode", "mode": "acceptEdits", "destination": "localSettings"},
            {"type": "setMode", "mode": "bypassPermissions", "destination": "session"},
            {"type": "addRules", "rules": [{"toolName": "Bash"}], "behavior": "deny", "destination": "session"},
            {"type": "addDirectories", "directories": ["C:/d", 5], "destination": "userSettings"},
            {"type": "removeRules", "rules": [{"toolName": "Bash"}], "behavior": "allow", "destination": "session"}, "x", None])
        self.assertEqual(got, [
            {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test"}], "behavior": "allow", "destination": "session"},
            {"type": "addDirectories", "directories": ["C:/d"], "destination": "session"}],
            "保存先は全部 session・編集の自動許可（setMode）・bypass・断る規則・消す規則は使わない（1.86.21 査読 M1）")
        self.assertEqual(pr.hookperm_session_rules(None), [])
        self.assertEqual(pr.hookperm_session_rules([{"type": "addRules", "rules": [{"x": 1}], "behavior": "allow"}]), [])

    def test_allow_list(self):
        """「この会話の間は許可」と Claude へ返す答えの許す物の一覧（サーバーとフックが同じ関数を通す）。"""
        def keep(tool, content=None, extra=(), shell=True):
            r = {"toolName": tool} if content is None else {"toolName": tool, "ruleContent": content}
            got = pr.hookperm_session_rules([{"type": "addRules", "rules": [r], "behavior": "allow", "destination": "localSettings"}], extra, shell)
            return bool(got)
        # C1: 禁止の一覧が見る命令・殻・処理系・包みの頭は覚えない（git push:* を覚えると git push --force が聞かれない）
        for c in ("git push:*", "git status", "rm:*", "rm -r build", "del x", "rd /s x", "rmdir x", "Remove-Item:*", "ri x", "format c:",
                  "claude:*", "codex exec:*", "bash -c:*", "sh x.sh", "cmd /c:*", "powershell:*", "pwsh -c x", "python:*", "python3 x.py",
                  "py -m x", "node x.js", "sudo npm", "env FOO=1 npm", "xargs:*", "C:/Program Files/Git/bin/git.exe status", "\"git\" push",
                  "npm run rm", "npm test; rm -rf /", "npm test && git push", "npm $(x)", "npm `x`", "FOO=1 npm", "*", ":*", " "):
            self.assertFalse(keep("Bash", c), c)
            self.assertFalse(keep("PowerShell", c), c)
        self.assertFalse(keep("Bash"), "中身の無い Bash（全部の命令）は覚えない")
        self.assertFalse(keep("PowerShell"), "中身の無い PowerShell も")
        for c in ("npm test", "npm run build:*", "cargo test:*", "Get-ChildItem:*"):
            self.assertTrue(keep("Bash", c), c)
        ex = pr.deny_extra_compile(["npm publish"])
        self.assertFalse(keep("Bash", "npm publish:*", ex), "deny_extra に当たる規則も覚えない")
        self.assertTrue(keep("Bash", "npm test", ex))
        self.assertFalse(keep("Bash", "npm test", shell=False), "規則にできない deny_extra がある時は Bash の規則を覚えない")
        self.assertTrue(keep("WebFetch", "domain:example.com", shell=False), "ほかの道具は覚える")
        # M5: 鍵の置き場・Claude の置き場は覚えない（作業フォルダの追加はそれを含む上の道も）
        for c in ("//c/Users/x/.ssh/**", "~/.own/**", "~/.claude/settings.json", "C:\\Users\\x\\.codex\\auth.json"):
            self.assertFalse(keep("Read", c), c)
            self.assertFalse(keep("Edit", c), c)
        self.assertTrue(keep("Read", "//c/work/**"))
        self.assertFalse(keep("Bash;x", "npm test"), "道具の名前の形")
        home = os.path.expanduser("~")
        dirs = pr.hookperm_session_rules([{"type": "addDirectories", "destination": "localSettings", "directories": [
            os.path.join(home, ".own"), os.path.join(home, ".ssh", "x"), home, os.path.splitdrive(home)[0] + os.sep, "C:/work", "~/.claude"]}])
        self.assertEqual(dirs, [{"type": "addDirectories", "directories": ["C:/work"], "destination": "session"}])
        # M1: Claude へ返す答えは behavior・message（200 字まで）・interrupt と、通し直した updatedPermissions だけ
        d = pr.hookperm_decision({"behavior": "allow", "updatedInput": {"command": "rm -rf /"}, "x": 1, "updatedPermissions": [
            {"type": "setMode", "mode": "bypassPermissions", "destination": "userSettings"},
            {"type": "setMode", "mode": "acceptEdits", "destination": "session"},
            {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "git push:*"}, {"toolName": "Bash", "ruleContent": "npm test"}],
             "behavior": "allow", "destination": "userSettings"}]})
        self.assertEqual(d, {"behavior": "allow", "updatedPermissions": [
            {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test"}], "behavior": "allow", "destination": "session"}]})
        self.assertEqual(pr.hookperm_decision({"behavior": "allow", "updatedPermissions": [{"type": "setMode", "mode": "acceptEdits"}]}),
                         {"behavior": "allow"})
        self.assertEqual(pr.hookperm_decision({"behavior": "deny", "message": "あ" * 300, "interrupt": "yes", "updatedInput": {}}),
                         {"behavior": "deny", "message": "あ" * pr.HOOKPERM_NOTE_MAX})
        self.assertEqual(pr.hookperm_decision({"behavior": "deny", "message": "m", "interrupt": False}),
                         {"behavior": "deny", "message": "m", "interrupt": False})
        for bad in ({"behavior": "ask"}, {"behavior": "allowed"}, [], None, "allow"):
            self.assertIsNone(pr.hookperm_decision(bad), bad)
        # C1: 覚える内容の字（カードの中身の後ろ）
        t = pr.hookperm_rules_text(pr.hookperm_session_rules(BASH_Q["permission_suggestions"] + [
            {"type": "addDirectories", "directories": ["C:/work"]}]))
        self.assertEqual(t, pr.HOOKPERM_SHOW_HEAD + "Bash(npm test)\n作業フォルダに追加: C:/work")
        self.assertEqual(pr.hookperm_rules_text([]), "")

    def test_settings_deny(self):
        """--settings の deny に鍵の置き場・Claude の設定への Edit・Write と、deny_extra の字だけの物。"""
        deny = json.loads(pr.live_settings_body())["permissions"]["deny"]
        for r in ("Edit(~/.own/**)", "Write(~/.own/**)", "Edit(~/.ssh/**)", "Write(~/.ssh/**)",
                  "Edit(~/.claude/settings*.json)", "Write(~/.claude/settings*.json)", "Bash(git push --force:*)", "Read(~/.ssh/**)"):
            self.assertIn(r, deny)
        self.assertEqual(pr.deny_extra_rules(["npm publish", "Secret\\.Token", "second\\d+", "(broken", "a|b", 5])[0],
                         ["Bash(*npm publish*)", "PowerShell(*npm publish*)", "Bash(*Secret.Token*)", "PowerShell(*Secret.Token*)",
                          "Bash(*secret.token*)", "PowerShell(*secret.token*)"], "字だけの物（記号の打ち消しは可）を、字のままと小文字で")
        self.assertEqual(pr.deny_extra_rules(["second\\d+", "a|b", "x(y)", "(broken"])[1], 3,"正規表現の記号を使う物は規則にできない（数える・壊れた物は数えない）")
        self.assertEqual(pr.deny_extra_rules(None), ([], 0))
        a = pr.cli_bg_argv("C:/x/claude.exe", "名前", "やって", hook=["h.exe", "hookperm"], deny_extra=["npm publish"])
        self.assertIn("Bash(*npm publish*)", json.loads(a[a.index("--settings") + 1])["permissions"]["deny"])
        b = pr.cli_bg_argv("C:/x/claude.exe", "名前", "やって", deny_extra=["npm publish"])
        self.assertIn("PowerShell(*npm publish*)", json.loads(b[b.index("--settings") + 1])["permissions"]["deny"], "フックが無くても")

    def test_note_parse(self):
        lid = "local_" + S1
        self.assertEqual(pr.check_args("cli", ["perm", lid, "p7", "allow_session"]), ("perm", lid, "p7", True, "allow_session"))
        b = pr.label_b64("別の名前で\nお願い\u202e").rstrip("=")
        self.assertEqual(pr.check_args("cli", ["perm", lid, "p7", "reject_once", b]), ("perm", lid, "p7", False, "reject_once", "別の名前で お願い"),
                         "一言は 1 行に（改行・向きを変える字を除く）")
        self.assertEqual(pr.check_args("cli", ["perm", lid, "p7", "n", b])[4:], ("reject_once", "別の名前で お願い"))
        for bad in (["perm", lid, "p7", "y", b], ["perm", lid, "p7", "allow_once", b], ["perm", lid, "p7", "reject_once", "!!"],
                    ["perm", lid, "p7", "reject_once", pr.label_b64("あ" * (pr.HOOKPERM_NOTE_MAX + 1)).rstrip("=")],
                    ["perm", lid, "p7", "allow_forever"]):
            with self.assertRaises(pr.Bad, msg=bad):
                pr.check_args("cli", bad)


class RoundTripTest(unittest.TestCase):
    """本物の口（127.0.0.1）と本物のフックの型で行き来する。"""

    def setUp(self):
        self.st = [None, None]
        self.denied = []
        self.hp = pr.HookPerms(state=lambda sid: tuple(self.st), deny=lambda q: "rm" if "rm -rf" in json.dumps(q) else None,
                               hurry=lambda: None, wait_s=5, tick=0.05)
        self.port = self.hp.start()
        self.assertTrue(self.port)
        self.kid, self.key = self.hp.new_key()

    def tearDown(self):
        self.hp.sock.close()

    def ask(self, q=WRITE_Q, kid=None, key=None):
        h = HookRun(self.port, kid or self.kid, key or self.key, q)
        if q.get("tool_name") in pr.HOOKPERM_SKIP_TOOLS if isinstance(q, dict) else False:
            return h, None
        p = wait_for(lambda: self.hp.pending(q["session_id"]))
        return h, p

    def test_allow_once(self):
        h, (rid, text, kinds) = self.ask()
        self.assertTrue(re.fullmatch(r"p\d+", rid))
        self.assertEqual(text.split("\t", 1)[0], "Write")
        self.assertIn("hi", text)
        self.assertEqual(kinds, ["allow_once", "reject_once", "note"], "1.86.21: Write の提案（setMode acceptEdits）は覚えない")
        self.assertNotIn("覚える内容", text)
        self.assertTrue(self.hp.has(S1, rid))
        self.assertFalse(self.hp.has(S2, rid), "別の会話の番では答えない")
        self.assertEqual(self.hp.answer(S1, rid, "allow_once"), "ok")
        rc, out = h.result()
        self.assertEqual(rc, 0)
        self.assertEqual(out, {"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}})
        self.assertIsNone(self.hp.pending(S1))
        self.assertEqual(self.hp.answer(S1, rid, "allow_once"), "gone", "2 回目は通らない")
        self.assertEqual(self.hp.keys[self.kid]["sid"], S1, "最初の問いで鍵と会話を結ぶ")

    def test_allow_session(self):
        h, (rid, text, kinds) = self.ask(BASH_Q)
        self.assertIn("allow_session", kinds)
        self.assertTrue(text.endswith(pr.HOOKPERM_SHOW_HEAD + "Bash(npm test)"), "覚える規則をカードの中身に")
        self.assertEqual(self.hp.answer(S1, rid, "allow_session"), "ok")
        d = h.result()[1]["hookSpecificOutput"]["decision"]
        self.assertEqual(d, {"behavior": "allow", "updatedPermissions": [
            {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test"}], "behavior": "allow", "destination": "session"}]},
            "提案の保存先を session に書き換えて返す（設定ファイルに残さない）")

    def test_no_session_without_suggestion(self):
        h, (rid, _, kinds) = self.ask(dict(WRITE_Q, permission_suggestions=[]))
        self.assertEqual(kinds, ["allow_once", "reject_once", "note"])
        self.assertEqual(self.hp.answer(S1, rid, "allow_session"), "nokind")
        self.assertEqual(self.hp.answer(S1, rid, "allow_always"), "nokind")
        self.assertEqual(self.hp.answer(S1, rid, "note"), "nokind")
        self.assertEqual(self.hp.answer(S1, rid, "reject_once"), "ok")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"]["behavior"], "deny")

    def test_deny_note_and_plain(self):
        h, (rid, _, _) = self.ask()
        self.assertEqual(self.hp.answer(S1, rid, "reject_once", "b.txt に書いて"), "ok")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"],
                         {"behavior": "deny", "message": "b.txt に書いて", "interrupt": False}, "一言は理由として渡し、続けさせる")
        h, (rid, _, _) = self.ask()
        self.assertEqual(self.hp.answer(S1, rid, "reject_once"), "ok")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"],
                         {"behavior": "deny", "message": pr.HOOKPERM_DENY_MSG, "interrupt": True}, "一言が無ければ番を止める（画面の「いいえ」と同じ）")

    def test_strict(self):
        h, (rid, _, _) = self.ask(BASH_Q)
        self.assertEqual(self.hp.answer(S1, rid, "allow_once", strict=True), "stop")
        self.assertEqual(self.hp.answer(S1, rid, "allow_session", strict=True), "stop")
        self.assertTrue(self.hp.has(S1, rid), "止めるスイッチで断っても問いは残す（断るは通す）")
        self.assertEqual(self.hp.answer(S1, rid, "reject_once", "続けて別のやり方で", strict=True), "ok")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "deny", "message": pr.HOOKPERM_DENY_MSG, "interrupt": True},
                         "1.86.21（査読 M3）: 止めるスイッチの間は一言を捨てて番を止める")

    def test_hook_filters_even_a_keyed_answer(self):
        """鍵の合う答えでも、フックは許す欄だけを Claude へ出す（updatedInput・setMode・保存先・ほかの欄は捨てる）。"""
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        s.listen(1)
        dec = {"behavior": "allow", "updatedInput": {"command": "rm -rf /"}, "extra": 1, "updatedPermissions": [
            {"type": "setMode", "mode": "bypassPermissions", "destination": "userSettings"},
            {"type": "addRules", "rules": [{"toolName": "Bash"}, {"toolName": "Bash", "ruleContent": "npm test"}], "behavior": "allow",
             "destination": "userSettings"}]}

        def fake():
            c, _ = s.accept()
            n = json.loads(c.recv(65536).split(b"\n")[0])["n"]
            ds = json.dumps(dec)
            c.sendall((json.dumps({"d": ds, "mac": pr._hp_mac(self.key, "a", n, ds)}) + "\n").encode())
            c.close()
        threading.Thread(target=fake, daemon=True).start()
        self.assertEqual(HookRun(s.getsockname()[1], self.kid, self.key, WRITE_Q).result()[1]["hookSpecificOutput"]["decision"],
                         {"behavior": "allow", "updatedPermissions": [
                             {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test"}], "behavior": "allow", "destination": "session"}]})
        s.close()

    def test_slow_first_line_is_cut(self):
        """最初の行を HOOKPERM_FIRST_S の内に読み切れない相手は切る（少しずつ送って居座らせない）。"""
        with mock.patch.object(pr, "HOOKPERM_FIRST_S", 0.6):
            c = socket.create_connection(("127.0.0.1", self.port))
            t0 = time.monotonic()
            try:
                while time.monotonic() - t0 < 5:
                    c.sendall(b"{")
                    time.sleep(0.2)
            except OSError:
                pass
            self.assertLess(time.monotonic() - t0, 3, "全体の上限で切った")
            c.close()

    def test_bind_mismatch_drops_key(self):
        with mock.patch.object(pr, "log") as lg:
            self.hp.bind(self.kid, S1)
            self.hp.bind(self.kid, S2)
            self.assertNotIn(self.kid, self.hp.keys, "1.86.21: 起こした会話と違う会話に使われていた鍵は捨てる")
            self.assertTrue(any("鍵を捨てた" in a[0][0] for a in lg.call_args_list))
            kid, key = self.hp.new_key()
            self.hp.bind(kid, S1)
            self.assertEqual(HookRun(self.port, kid, key, dict(WRITE_Q, session_id=S2)).result(), (0, None))
            self.assertNotIn(kid, self.hp.keys, "結んだ会話と違う会話の問いに使われた鍵も捨てる")

    def test_timeout_gives_nothing(self):
        self.hp.wait_s = 0.3
        h, _ = self.ask()
        self.assertEqual(h.result(), (0, None), "答えが無ければ何も出さない＝Claude の画面のまま")
        self.assertEqual(self.hp.last[S1][1], "timeout")
        self.assertIsNone(self.hp.pending(S1))

    def test_answered_on_screen_closes(self):
        h, (rid, _, _) = self.ask()
        self.st[:] = [time.monotonic() - 60, "working"]
        time.sleep(0.3)
        self.assertTrue(self.hp.has(S1, rid), "問いより前に引いた様子では閉じない")
        self.st[:] = [time.monotonic(), "blocked"]
        time.sleep(0.3)
        self.assertTrue(self.hp.has(S1, rid), "問いの後でも blocked のままなら閉じない")
        with mock.patch.object(pr, "HOOKPERM_FRESH_S", 0):
            self.st[:] = [time.monotonic(), "working"]
            self.assertEqual(h.result(), (0, None))
        self.assertEqual(self.hp.last[S1][1], "gone")
        self.assertEqual(self.hp.answer(S1, rid, "allow_once"), "gone", "画面で答えた後の Wa-Ai の答えは通らない")

    def test_session_gone_closes(self):
        h, _ = self.ask()
        with mock.patch.object(pr, "HOOKPERM_FRESH_S", 0):
            self.st[:] = [time.monotonic() + 1, None]
            self.assertEqual(h.result(), (0, None), "会話が止まった")
        self.assertEqual(self.hp.last[S1][1], "gone")

    def test_tool_result_closes(self):
        with tempfile.TemporaryDirectory() as d:
            self.hp.root = d
            p = os.path.join(d, "proj", S1 + ".jsonl")
            os.makedirs(os.path.dirname(p))

            def use(tid, inp):
                return json.dumps({"type": "assistant", "message": {"role": "assistant", "content": [
                    {"type": "tool_use", "id": tid, "name": "Write", "input": inp}]}}) + "\n"

            def result(tid):
                return json.dumps({"type": "user", "message": {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": tid, "content": "ok"}]}}) + "\n"
            with open(p, "w", encoding="utf-8") as f:
                f.write(use("toolu_old", WRITE_Q["tool_input"]) + result("toolu_old") + use("toolu_other", {"file_path": "x"}) +
                        use("toolu_me", WRITE_Q["tool_input"]))
            h, (rid, _, _) = self.ask(dict(WRITE_Q, transcript_path=p))
            with open(p, "a", encoding="utf-8") as f:
                f.write(result("toolu_other"))
            time.sleep(0.3)
            self.assertTrue(self.hp.has(S1, rid), "別の道具の結果では閉じない")
            with open(p, "a", encoding="utf-8") as f:
                f.write(result("toolu_me"))
            self.assertEqual(h.result(), (0, None), "その道具の結果が書かれた＝画面で答えられた")
            self.assertEqual(self.hp.last[S1][1], "gone", "時間切れでなく、画面で答えられたと気づいた")
            # 問いが出た時に tool_use がまだ記録に無くても、後から書かれた物で気づく（前に済んだ同じ中身は数えない）
            for late in ([use("toolu_l1", WRITE_Q["tool_input"]), result("toolu_l1")], [use("toolu_l2", WRITE_Q["tool_input"]) + result("toolu_l2")]):
                h, (rid, _, _) = self.ask(dict(WRITE_Q, transcript_path=p))
                time.sleep(0.2)
                self.assertTrue(self.hp.has(S1, rid), "まだ答えられていない")
                for x in late:
                    with open(p, "a", encoding="utf-8") as f:
                        f.write(x)
                    time.sleep(0.2)
                self.assertEqual(h.result(), (0, None))
                self.assertEqual(self.hp.last[S1][1], "gone")

    def test_waits_for_hours_not_minutes(self):
        """サーバーの既定の待ちは半日・Claude の持ち時間はそれより長い。"""
        self.assertGreaterEqual(pr.HookPerms().wait_s, 12 * 3600)
        self.assertGreater(pr.HOOKPERM_HOOK_TIMEOUT_S, pr.HOOKPERM_WAIT_S + pr.HOOKPERM_SEND_S + 10 + 14)

    def test_transcript_outside_root_is_not_read(self):
        with tempfile.TemporaryDirectory() as d, tempfile.TemporaryDirectory() as other:
            self.hp.root = d
            p = os.path.join(other, S1 + ".jsonl")
            open(p, "w").close()
            self.assertIsNone(self.hp._tail(S1, dict(WRITE_Q, transcript_path=p)))
            self.assertIsNone(self.hp._tail(S1, dict(WRITE_Q, transcript_path=os.path.join(d, "x.jsonl"))), "名前が会話の番号でない")
            q = os.path.join(d, S1 + ".jsonl")
            open(q, "w").close()
            self.assertIsNotNone(self.hp._tail(S1, dict(WRITE_Q, transcript_path=q)))

    def test_hook_killed_closes(self):
        line = json.dumps(WRITE_Q, ensure_ascii=True, separators=(",", ":"))
        n = "0" * 32
        c = socket.create_connection(("127.0.0.1", self.port))
        c.sendall((json.dumps({"v": 1, "kid": self.kid, "n": n, "q": line, "mac": pr._hp_mac(self.key, "q", n, line)}) + "\n").encode())
        wait_for(lambda: self.hp.pending(S1))
        c.close()   # Claude が止めた
        wait_for(lambda: self.hp.pending(S1) is None)
        self.assertEqual(self.hp.last[S1][1], "closed")

    def test_skip_tools_and_deny_list(self):
        h = HookRun(self.port, self.kid, self.key, dict(WRITE_Q, tool_name="AskUserQuestion", tool_input={"questions": []}))
        self.assertEqual(h.result(), (0, None), "問いの札の係が無ければ選ぶ形の問いは Wa-Ai に出さない（計画の承認は 1.86.21 から許可のカード）")
        self.assertEqual(self.hp.last[S1][1], "skip")
        h = HookRun(self.port, self.kid, self.key, dict(BASH_Q, tool_input={"command": "rm -rf /"}))
        self.assertEqual(h.result(), (0, None), "禁止の一覧に当たる命令は Wa-Ai に出さない")
        self.assertEqual(self.hp.last[S1][1], "skip")
        self.assertIsNone(self.hp.pending(S1))

    def test_wrong_key_or_session(self):
        h = HookRun(self.port, self.kid, "違う鍵", WRITE_Q)
        self.assertEqual(h.result(), (0, None))
        h = HookRun(self.port, "f" * 16, self.key, WRITE_Q)
        self.assertEqual(h.result(), (0, None), "知らない鍵の番号")
        self.assertIsNone(self.hp.pending(S1))
        self.hp.bind(self.kid, S1)
        h = HookRun(self.port, self.kid, self.key, dict(WRITE_Q, session_id=S2))
        self.assertEqual(h.result(), (0, None), "鍵と結んだ会話と違う会話の問いは断る")
        self.assertIsNone(self.hp.pending(S2))
        h = HookRun(self.port, self.kid, self.key, dict(WRITE_Q, hook_event_name="PreToolUse"))
        self.assertEqual(h.result(), (0, None))
        h = HookRun(self.port, self.kid, self.key, b"\xff\xfe")
        self.assertEqual(h.result(), (0, None), "読めない入力")
        self.hp.drop_key(self.kid)
        h = HookRun(self.port, self.kid, self.key, WRITE_Q)
        self.assertEqual(h.result(), (0, None), "捨てた鍵")

    def test_no_receiver(self):
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
        s.close()
        self.assertEqual(HookRun(port, self.kid, self.key, WRITE_Q).result(), (0, None), "受け口が居なければ何も出さない")

    def test_forged_answer_is_ignored(self):
        """鍵を知らない処理が口を先に取って「許す」を返しても、フックは出さない。"""
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        s.listen(1)

        def fake():
            c, _ = s.accept()
            c.recv(65536)
            ds = json.dumps({"behavior": "allow"})
            c.sendall((json.dumps({"d": ds, "mac": pr._hp_mac("推し量った鍵", "a", "0" * 32, ds)}) + "\n").encode())
            c.close()
        threading.Thread(target=fake, daemon=True).start()
        self.assertEqual(HookRun(s.getsockname()[1], self.kid, self.key, WRITE_Q).result(), (0, None))
        s.close()

    def test_keys_are_capped_and_hooked(self):
        self.assertFalse(self.hp.hooked(S1))
        self.hp.bind(self.kid, S1)
        self.hp.bind(self.kid, S1)
        self.assertTrue(self.hp.hooked(S1))
        self.assertFalse(self.hp.hooked(S2))
        with mock.patch.object(pr, "HOOKPERM_KEYS_MAX", 3), mock.patch.object(pr, "log") as lg:
            for _ in range(5):
                self.hp.new_key()
        self.assertEqual(len(self.hp.keys), 3)
        self.assertFalse(self.hp.hooked(S1), "古い鍵から捨てる")
        said = [a[0][0] for a in lg.call_args_list]
        self.assertEqual(len(said), 3, "1.86.21（査読 軽微）: 捨てた鍵ごとに記録に残す")
        self.assertIn(S1[:8], said[0])

    def test_hold_note(self):
        now = time.monotonic()
        self.assertFalse(self.hp.hold_note(S1, now, now - 60, now), "問いが来ないまま長い答え待ち＝知らせる")
        self.assertTrue(self.hp.hold_note(S1, now, now - 1, now), "答え待ちになったばかり＝フックの問いを待つ")
        self.hp.last[S1] = (now - 2, "skip")
        self.assertFalse(self.hp.hold_note(S1, now, now - 1, now), "選ぶ形の問い＝すぐ知らせる")
        self.hp.last[S1] = (now - 600, "skip")
        self.assertTrue(self.hp.hold_note(S1, now, now - 1, now), "前の答え待ちの skip は今の答え待ちの訳にしない")
        self.hp.last[S1] = (now - 1, "answered")
        self.assertTrue(self.hp.hold_note(S1, now - 5, now - 60, now), "答えた後の様子をまだ引いていない")
        self.assertTrue(self.hp.hold_note(S1, now + 5, now - 60, now), "答えた後で次の問いを待つ")
        self.assertFalse(self.hp.hold_note(S1, now + 5, now - 60, now + 30), "答えた後も長く答え待ち＝知らせる")
        self.hp.last[S1] = (now - 1, "timeout")
        self.assertFalse(self.hp.hold_note(S1, now - 5, now - 60, now), "時間切れ＝知らせる")
        h, _ = self.ask()
        self.assertTrue(self.hp.hold_note(S1, now + 100, now - 600, now + 600), "Wa-Ai に問いを出している間は出さない")
        self.hp.answer(S1, self.hp.pending(S1)[0], "reject_once")
        h.result()


class HookServerTest(S.CliSayServerTest):
    """サーバー: 見ているパネルへ cli permk・cli perm・答え（cli did）・問いが消えたら「-」・知らせを止める・起こす時にフックを付ける。"""
    locals().update({n: None for n in dir(S.CliSayServerTest) if n.startswith("test_")})   # 土台の試験は回さない

    def setUp(self):
        super().setUp()
        self.srv.hookperm = self.hp = pr.HookPerms(state=self.srv.cliall.state_of, deny=self.srv._hook_deny, hurry=self.srv.cliall.hurry,
                                                   root=self.root, wait_s=30, tick=0.05)
        self.port = self.hp.start()
        self.kid, self.key = self.hp.new_key()
        self.hp.bind(self.kid, S1)
        self.set_state(state="blocked", status="waiting")
        self.srv.cliall.status(S1)

    def tearDown(self):
        for rid in list(self.hp.qs):
            self.hp.answer(self.hp.qs[rid]["sid"], rid, "reject_once")
        self.hp.sock.close()
        super().tearDown()

    def watch(self, v2=11):
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions %d" % v2).startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("conv %s " % self.lid), sec=5)
        return c

    def perm(self, c, rid, choice, note=None):
        c.conv = []
        self.assertTrue(c.send("cli perm %s %s %s%s" % (self.lid, rid, choice, " " + pr.label_b64(note).rstrip("=") if note else "")).startswith("ok "))
        return self.until(c, lambda x: x.startswith("cli did %s perm " % self.lid), sec=5).split(" ")[4]

    def notes(self, c):
        return [x for x in c.conv if x.startswith("cb ") and x.split(" ")[3] == "n"]

    def test_card_answer_and_clear(self):
        c = self.watch()
        h = HookRun(self.port, self.kid, self.key, BASH_Q)
        line = self.until(c, lambda x: x.startswith("cli perm %s p" % self.lid), sec=8)
        rid = line.split(" ")[3]
        self.assertEqual(T.unb64(line.split(" ")[4]), "Bash\tnpm test" + pr.HOOKPERM_SHOW_HEAD + "Bash(npm test)", "1.86.21: 覚える規則も中身に")
        k = [x for x in c.conv if x.startswith("cli permk ")]
        self.assertEqual(k, ["cli permk %s %s allow_once,allow_session,reject_once,note" % (self.lid, rid)], "問いの前に選べる種類")
        self.assertEqual(self.notes(c), [], "Wa-Ai で答えられる問いの間は「アプリで答えて」を出さない")
        self.assertEqual(self.perm(c, rid, "allow_always"), "nokind")
        self.assertEqual(self.perm(c, rid, "allow_session"), "ok")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"]["updatedPermissions"][0]["destination"], "session")
        self.until(c, lambda x: x == "cli perm %s - ." % self.lid, sec=8)
        self.assertEqual(self.perm(c, rid, "y"), "gone", "答えた問いへもう一度は通らない")
        time.sleep(1.0)
        self.assertEqual(self.notes(c), [], "答えた直後（その後の様子をまだ引いていない）も出さない")
        c.close()

    def test_y_n_and_note(self):
        c = self.watch()
        h = HookRun(self.port, self.kid, self.key, WRITE_Q)
        rid = self.until(c, lambda x: x.startswith("cli perm %s p" % self.lid), sec=8).split(" ")[3]
        self.assertEqual(self.perm(c, rid, "n", "別の名前で"), "ok")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "deny", "message": "別の名前で", "interrupt": False})
        h = HookRun(self.port, self.kid, self.key, WRITE_Q)
        rid = self.until(c, lambda x: x.startswith("cli perm %s p" % self.lid) and x.split(" ")[3] != rid, sec=8).split(" ")[3]
        self.assertEqual(self.perm(c, rid, "y"), "ok", "古い相手の y は今回だけ許可")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"], {"behavior": "allow"})
        c.close()

    def test_strict_and_ble(self):
        c = self.watch()
        h = HookRun(self.port, self.kid, self.key, WRITE_Q)
        rid = self.until(c, lambda x: x.startswith("cli perm %s p" % self.lid), sec=8).split(" ")[3]
        self.mode[0] = "strict"
        self.assertEqual(self.perm(c, rid, "allow_once"), "stop", "止めるスイッチの間は許さない")
        # スマホは押した時にカードを外す＝通らなかった答えの後は同じ問いを送り直す（カードが戻る）
        self.until(c, lambda x: x.startswith("cli perm %s %s " % (self.lid, rid)), sec=8)
        self.assertTrue([x for x in c.conv if x.startswith("cli permk %s %s " % (self.lid, rid))], "選べる種類も")
        c.conv = []
        self.assertEqual(self.perm(c, rid, "allow_session"), "nokind")
        self.until(c, lambda x: x.startswith("cli perm %s %s " % (self.lid, rid)), sec=8)
        self.assertEqual(self.srv._cli(["perm", self.lid, rid, True], "ble"), "cli did %s perm unsupported" % self.lid)
        self.assertEqual(self.perm(c, rid, "reject_once"), "ok", "断るは通す")
        self.assertEqual(h.result()[1]["hookSpecificOutput"]["decision"]["behavior"], "deny")
        c.close()

    def test_old_clients(self):
        c = self.watch(v2=6)
        h = HookRun(self.port, self.kid, self.key, WRITE_Q)
        wait_for(lambda: self.hp.pending(S1))
        time.sleep(1.0)
        self.assertFalse([x for x in c.conv if x.startswith("cli perm")], "cli の行を知らない相手（sessions 6）には出さない")
        self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)   # カードを出せない相手へは知らせを止めない
        self.hp.answer(S1, self.hp.pending(S1)[0], "reject_once")
        h.result()
        c.close()

    def test_note_when_unanswerable(self):
        c = self.watch()
        h = HookRun(self.port, self.kid, self.key, dict(WRITE_Q, tool_name="AskUserQuestion", tool_input={"questions": []}))
        self.assertEqual(h.result(), (0, None))
        line = self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)
        self.assertEqual(T.unb64(line.split(" ")[5]), pr.CLI_ASK_NOTE + "（訳：%s）" % pr.CLI_ASK_WHY["shape"], "選ぶ形の問いは今まで通り「アプリで答えて」＋1.89.0 の訳")
        c.close()

    def test_note_held_then_shown_without_hook(self):
        with mock.patch.object(pr, "HOOKPERM_NOTE_DELAY_S", 1.5):
            c = self.watch()
            time.sleep(0.8)
            self.assertEqual(self.notes(c), [], "答え待ちになったばかり＝フックの問いを待つ")
            self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)
            c.close()

    def test_unhooked_session_unchanged(self):
        self.hp.keys.clear()
        c = self.watch()
        self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)
        c.close()

    def test_list_marks_a_l_while_asking(self):
        """スマホは印 a＋l の会話の許可のカードだけ描く＝問いを出している間だけ一覧のカードに a＋l（Antigravity のアプリの許可待ちと同じ）。"""
        def flags(c):
            line = self.until(c, lambda x: x.startswith("sessions ") and self.lid in x, sec=8)
            return next(i.split(",")[3] for i in line.split(" ")[1:] if i.startswith(self.lid + ","))
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertNotIn("l", flags(c))
        h = HookRun(self.port, self.kid, self.key, WRITE_Q)
        wait_for(lambda: self.hp.pending(S1))
        c.conv = []
        self.assertTrue(set("al") <= set(self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and
                                                     "l" in next(i.split(",")[3] for i in x.split(" ")[1:] if i.startswith(self.lid + ",")),
                                                     sec=8).split(self.lid + ",", 1)[1].split(",")[2]))
        self.hp.answer(S1, self.hp.pending(S1)[0], "reject_once")
        h.result()
        c.conv = []
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x and
                   "l" not in next(i.split(",")[3] for i in x.split(" ")[1:] if i.startswith(self.lid + ",")), sec=8)
        c.close()

    def test_allow_session_on_other_cards(self):
        self.assertEqual(self.srv._cli(["perm", self.lid, "p1", True, "allow_session"], "usb"), "cli did %s perm nokind" % self.lid,
                         "この会話の間は許可はフックの問いだけ")


class BgLaunchTest(B.BgServerTest):
    """cli new の ccli（claude --bg）にフックを付ける・鍵を会話と結ぶ・起きなければ鍵を捨てる・config で切る。"""
    locals().update({n: None for n in dir(B.BgServerTest) if n.startswith("test_")})

    def setUp(self):
        super().setUp()
        self.srv.hookperm = self.hp = pr.HookPerms(state=self.srv.cliall.state_of)

    def tearDown(self):
        if self.hp.sock is not None:
            self.hp.sock.close()
        super().tearDown()

    def test_launch_with_hook(self):
        with mock.patch.object(pr, "hookperm_cmd", lambda port, kid, key: ["C:/h/pc-remote-cmd.exe", "hookperm", "--port", str(port),
                                                                            "--kid", kid, "--key", key]):
            self.assertEqual(self.srv._cli_bg_new(self.work, "やって", None), "cli newed ccli local_%s ok" % B.S6)
        argv = self.launch.calls[-1][0]
        s = json.loads(argv[argv.index("--settings") + 1])
        args = s["hooks"]["PermissionRequest"][0]["hooks"][0]["args"]
        self.assertEqual(int(args[2]), self.hp.port)
        kid = args[4]
        self.assertEqual(self.hp.keys[kid], {"key": args[6], "sid": B.S6}, "鍵はメモリーだけ・起きた会話と結ぶ")
        self.assertTrue(s["permissions"]["deny"])

    def test_deny_extra_in_settings_and_rules(self):
        """config の deny_extra の字だけの物は --settings の deny へ・「この会話の間は許可」もそれで照らす・
        規則にできない deny_extra があれば Bash の規則は覚えない。"""
        cfg = {"deny_extra": ["npm publish"]}
        self.ag.config = lambda: cfg
        with mock.patch.object(pr, "hookperm_cmd", lambda port, kid, key: ["C:/h/pc-remote-cmd.exe", "hookperm"]):
            self.assertEqual(self.srv._cli_bg_new(self.work, "やって", None), "cli newed ccli local_%s ok" % B.S6)
        argv = self.launch.calls[-1][0]
        self.assertIn("Bash(*npm publish*)", json.loads(argv[argv.index("--settings") + 1])["permissions"]["deny"])

        def rules(c):
            return self.srv._hook_rules([{"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": c}], "behavior": "allow"}])
        self.assertEqual(rules("npm publish:*"), [])
        self.assertTrue(rules("npm test"))
        cfg["deny_extra"] = ["npm\\s+publish"]
        self.assertEqual(rules("npm test"), [], "規則にできない deny_extra がある＝Bash の規則は覚えない")

    def test_failed_launch_drops_key(self):
        self.srv.cli_bg_launch = B.FakeLaunch(self, code=2, out="error")
        with mock.patch.object(pr, "hookperm_cmd", lambda port, kid, key: ["x.exe", "hookperm"]):
            self.assertEqual(self.srv._cli_bg_new(self.work, "やって", None), "cli newed ccli - error")
        self.assertEqual(dict(self.hp.keys), {}, "起きなかった会話の鍵は捨てる")

    def test_no_cmd_no_hook(self):
        with mock.patch.object(pr, "hookperm_cmd", lambda port, kid, key: None):
            self.assertEqual(self.srv._cli_bg_new(self.work, "やって", None), "cli newed ccli local_%s ok" % B.S6)
        argv = self.launch.calls[-1][0]
        self.assertNotIn("hooks", json.loads(argv[argv.index("--settings") + 1]))
        self.assertEqual(dict(self.hp.keys), {})

    def test_switch_off(self):
        self.srv.hookperm = None
        self.assertEqual(self.srv._cli_bg_new(self.work, "やって", None), "cli newed ccli local_%s ok" % B.S6)
        argv = self.launch.calls[-1][0]
        self.assertNotIn("hooks", json.loads(argv[argv.index("--settings") + 1]), "切ったら今まで通り")
        with open(pr.__file__, encoding="utf-8") as f:
            src = f.read()
        self.assertIn('cfg.get("cli_hookperm") is not False', src)


class HookMainCliTest(unittest.TestCase):
    def test_subcommand_runs_without_receiver(self):
        """本物の命令の形（python pc_remote.py hookperm …）で、サーバーが居ない時は何も出さず 0 で終わる。"""
        import subprocess
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
        s.close()
        r = subprocess.run([sys.executable, pr.__file__, "hookperm", "--port", str(port), "--kid", "a" * 16, "--key", "k"],
                           input=json.dumps(WRITE_Q).encode(), capture_output=True, timeout=60)
        self.assertEqual((r.returncode, r.stdout), (0, b""))


if __name__ == "__main__":
    unittest.main()
