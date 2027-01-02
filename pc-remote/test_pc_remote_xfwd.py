# -*- coding: utf-8 -*-
"""会話どうしのやり取り・段1「転送」（caps xfwd・版は上げない）の試験: 「cfwd <送り元 lid> <送り先 lid> <字 b64url>」を受け、
頭に 1 行の印「[Wa-Ai: 会話「<題>」から転送]」を付けて今の _csay の道へ渡し、訳を「cfwdd <送り元> <送り先> <訳>」で返す。
形の検査・caps・印（題が無い時・長い時・切る時）・送り先の種類ごとに _csay へ渡る・same・nocan・考え中は預かる（queued）・権限で denied・
記録に中身が出ない。test_pc_remote.py の道具を借りる。"""
import os
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）


class XFile:
    """サーバーの行のうち cfwdd を読み（署名を確かめて fw へ）、ほかの行を試験の Client へ渡す。"""

    def __init__(self, c, f):
        self.c, self.f = c, f

    def readline(self):
        while True:
            r = self.f.readline()
            s = r.strip()
            if s.startswith("cfwdd "):
                body, mac = s.rsplit(" ", 1)
                assert pr.sign_reply(self.c.key, self.c.nonce, body) == mac, s
                self.c.fw = getattr(self.c, "fw", []) + [body]
                continue
            if s.startswith(("q ", "qn ", "qed ")):   # サーバーの預かりの行（srvq 1 を言った後に来る）は読み捨てる
                continue
            return r

    def close(self):
        self.f.close()


def client(port, key=T.KEY, dev="x7pro"):
    c = T.Client(port, key=key, dev=dev)
    c.f = XFile(c, c.f)
    return c


class XfwdPureTest(unittest.TestCase):
    """印と文の組み立て（xfwd_text）。"""

    LID = "local_0000000a-0000-4000-8000-00000000000a"

    def test_mark_line_and_body(self):
        self.assertEqual(pr.xfwd_text("会話A", self.LID, "本文\n二行目"), "[Wa-Ai: 会話「会話A」から転送]\n> 本文\n> 二行目")

    def test_no_title_uses_head_8_of_lid(self):
        for t in ("", None, " \n\t "):
            self.assertEqual(pr.xfwd_text(t, self.LID, "x"), "[Wa-Ai: 会話「0000000a」から転送]\n> x")

    def test_title_is_one_line_and_clean(self):
        got = pr.xfwd_text("題\nの\x00中\u200b身", self.LID, "x")
        self.assertEqual(got.split("\n")[0], "[Wa-Ai: 会話「題 の 中 身」から転送]")
        self.assertFalse(pr.say_unsafe(got))

    def test_long_title_is_cut(self):
        got = pr.xfwd_text("あ" * 100, self.LID, "x")
        self.assertEqual(got.split("\n")[0], "[Wa-Ai: 会話「%s…」から転送]" % ("あ" * pr.XFWD_TITLE_MAX))

    def test_cut_body_to_say_max_with_ellipsis(self):
        got = pr.xfwd_text("会話A", self.LID, "あ" * 1000)
        self.assertLessEqual(len(got.encode("utf-16-le")) // 2, pr.SAY_MAX)
        self.assertTrue(got.startswith("[Wa-Ai: 会話「会話A」から転送]\n"))
        self.assertTrue(got.endswith("あ…"))
        # ちょうど収まる時は切らない
        head = "[Wa-Ai: 会話「会話A」から転送]\n"
        fit = "い" * (pr.SAY_MAX - len(head) - 2)   # 引用の「> 」が付いた後の長さで数える
        self.assertEqual(pr.xfwd_text("会話A", self.LID, fit), head + "> " + fit)
        self.assertEqual(pr.xfwd_build("会話A", self.LID, fit), (head + "> " + fit, False))
        self.assertEqual(pr.xfwd_build("会話A", self.LID, fit + "い")[1], True, "引用を付けて 1 字あふれたら切った印")

    def test_cut_does_not_split_surrogate_pair(self):
        got = pr.xfwd_text("会話A", self.LID, "😀" * 600)   # 1 つ＝UTF-16 の 2 字
        self.assertLessEqual(len(got.encode("utf-16-le")) // 2, pr.SAY_MAX)
        self.assertTrue(got.endswith("😀…"))
        got.encode("utf-8")   # 半端なペアがあれば落ちる

    def test_every_line_is_quoted(self):
        """各行の頭に「> 」（空の行は「>」）＝見出し・パス・@・! の行頭が関所に当たらない。印の行はそのまま。"""
        got = pr.xfwd_text("会話A", self.LID, "# 見出し\n/path/x\n\n@a\n!b\n  字下げ")
        self.assertEqual(got, "[Wa-Ai: 会話「会話A」から転送]\n> # 見出し\n> /path/x\n>\n> @a\n> !b\n>   字下げ")
        self.assertFalse(pr.cli_say_unsafe(got))
        self.assertFalse(pr.say_unsafe(got))

    def test_title_cannot_break_the_mark(self):
        got = pr.xfwd_text("題」と[括弧]", self.LID, "x")
        self.assertEqual(got.split("\n")[0], "[Wa-Ai: 会話「題』と[括弧］」から転送]")
        self.assertEqual(got.count("]"), 1, "閉じの ] は印の 1 つだけ")
        self.assertEqual(got.count("」"), 1)

    def test_build_reports_cut(self):
        self.assertFalse(pr.xfwd_build("会話A", self.LID, "短い")[1])
        body, cut = pr.xfwd_build("会話A", self.LID, "あ" * 1000)
        self.assertTrue(cut)
        self.assertLessEqual(pr._u16(body), pr.SAY_MAX)


class XfwdServerTest(T.ConvServerBase):
    """サーバー: caps・形・印・_csay への受け渡し・same・nocan・queued・denied・記録。"""

    def setUp(self):
        super().setUp()
        self.calls = []
        self.res = "ok"
        self.logs = []
        self._log = pr.log
        pr.log = self.logs.append

    def tearDown(self):
        pr.log = self._log
        super().tearDown()

    def fake_csay(self, lid, text, check_only=False, route=None, hold=True, queue=False):
        self.calls.append({"lid": lid, "text": text, "route": route, "hold": hold, "queue": queue})
        return self.res

    def fwd(self, c, src, dst, text, sec=3.0):
        """cfwd を送り、その cfwdd の本文を返す。"""
        n = len(getattr(c, "fw", []))
        self.assertTrue(c.send("cfwd %s %s %s" % (src, dst, pr.label_b64(text))).startswith("ok "))
        end = time.time() + sec
        while time.time() < end:
            got = getattr(c, "fw", [])
            if len(got) > n:
                self.assertEqual(len(got), n + 1, "訳は 1 回だけ")
                return got[-1]
            time.sleep(0.05)
            c.send("ping")
        self.fail("cfwdd が来ない")

    def test_caps(self):
        c = client(self.srv.port)
        c.send("ping")
        self.assertIn(" convsay xfwd", c.caps)
        c.close()

    def test_caps_absent_when_say_is_off(self):
        self.srv.conv_say = False
        c = client(self.srv.port)
        c.send("ping")
        self.assertNotIn("xfwd", c.caps, "打たない受け口は xfwd を言わない（convsay と同じ条件）")
        c.close()

    def test_bad_form_is_cut(self):
        good = pr.label_b64("x")
        for cmd in ("cfwd %s %s" % (self.A, self.B),                                  # 字が無い
                    "cfwd %s %s %s %s" % (self.A, self.B, good, "b"),                  # 余計な欄
                    "cfwd nolid %s %s" % (self.B, good),                              # 送り元の形
                    "cfwd %s nolid %s" % (self.A, good),                              # 送り先の形
                    "cfwd %s %s !!!" % (self.A, self.B),                              # base64url でない
                    "cfwd %s %s %s" % (self.A, self.B, pr.label_b64("あ" * (pr.SAY_MAX + 1))),   # 上限超え
                    "cfwd %s %s ." % (self.A, self.B)):                               # 空
            c = client(self.srv.port)
            self.assertEqual(c.send(cmd), "ng form", cmd)
            c.close()
        self.assertEqual(self.calls, [])

    def test_exact_limit_passes_form(self):
        with mock.patch.object(self.srv, "_csay", self.fake_csay):
            c = client(self.srv.port)
            self.assertEqual(self.fwd(c, self.A, self.B, "あ" * pr.SAY_MAX), "cfwdd %s %s cut" % (self.A, self.B), "送ったが末尾を切った＝cut")
            c.close()
        # 印・引用込みで SAY_MAX を超える分は本文を切って送る
        self.assertEqual(len(self.calls), 1)
        self.assertLessEqual(len(self.calls[0]["text"].encode("utf-16-le")) // 2, pr.SAY_MAX)
        self.assertTrue(self.calls[0]["text"].endswith("…"))

    def test_goes_to_csay_with_mark(self):
        with mock.patch.object(self.srv, "_csay", self.fake_csay):
            c = client(self.srv.port)
            self.assertEqual(self.fwd(c, self.A, self.B, "こんにちは\n二行目"), "cfwdd %s %s ok" % (self.A, self.B))
            c.close()
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(self.calls[0]["lid"], self.B)
        self.assertEqual(self.calls[0]["text"], "[Wa-Ai: 会話「会話A」から転送]\n> こんにちは\n> 二行目", "送る中身は印＋引用した本文（送り元の題）")
        self.assertIn(self.calls[0]["route"], ("usb", "wifi"), "接続の道を _csay へ渡す（BLE でない）")

    def test_title_falls_back_to_lid_head_when_unknown(self):
        ghost = "local_deadbeef-0000-4000-8000-000000000001"
        with mock.patch.object(self.srv, "_csay", self.fake_csay):
            c = client(self.srv.port)
            self.assertEqual(self.fwd(c, ghost, self.B, "本文"), "cfwdd %s %s ok" % (ghost, self.B))
            c.close()
        self.assertEqual(self.calls[0]["text"], "[Wa-Ai: 会話「deadbeef」から転送]\n> 本文")

    def test_same_conversation_is_refused(self):
        with mock.patch.object(self.srv, "_csay", self.fake_csay):
            c = client(self.srv.port)
            self.assertEqual(self.fwd(c, self.A, self.A, "x"), "cfwdd %s %s same" % (self.A, self.A))
            c.close()
        self.assertEqual(self.calls, [], "送らない")

    def test_csay_words_pass_through(self):
        ghost = "local_deadbeef-0000-4000-8000-000000000002"
        c = client(self.srv.port)
        self.assertEqual(self.fwd(c, self.A, ghost, "x"), "cfwdd %s %s gone" % (self.A, ghost), "送り先の札が無い＝csay と同じ gone")
        with mock.patch.object(self.srv, "_csay", self.fake_csay):
            for word in ("unsafe", "stop", "running", "noadd"):
                self.res = word
                self.assertEqual(self.fwd(c, self.A, self.B, "x"), "cfwdd %s %s %s" % (self.A, self.B, word))
        c.close()

    def test_nocan_when_target_cannot_send(self):
        card = self.srv.cards.find(self.B)
        self.assertTrue(self.srv._xfwd_can_send(card, "wifi"), "Claude のアプリの会話は send がある")
        self.assertFalse(self.srv._xfwd_can_send(dict(card, ro=True, src="codex"), "wifi"), "読むだけの会話は send が無い")
        c = client(self.srv.port)
        with mock.patch.object(self.srv, "_csay", self.fake_csay), mock.patch.object(self.srv, "_xfwd_can_send", return_value=False):
            self.assertEqual(self.fwd(c, self.A, self.B, "x"), "cfwdd %s %s nocan" % (self.A, self.B))
        self.assertEqual(self.calls, [], "送らない")
        c.close()

    def test_busy_target_is_held_by_the_server_queue(self):
        self.srv.srvq_start(pr.SrvQueue(os.path.join(self.dir.name, "home", "srvq.json")), pump=False)
        c = client(self.srv.port)
        self.res = "running"
        with mock.patch.object(self.srv, "_csay", self.fake_csay):
            # srvq 1 を言わない接続は預からない（csay と同じ＝考え中の語のまま）
            self.assertEqual(self.fwd(c, self.A, self.B, "一つ目"), "cfwdd %s %s running" % (self.A, self.B))
            self.assertEqual((self.calls[-1]["hold"], self.calls[-1]["queue"]), (True, False))
            self.assertTrue(c.send("srvq 1").startswith("ok "))
            self.assertEqual(self.fwd(c, self.A, self.B, "二つ目"), "cfwdd %s %s queued" % (self.A, self.B))
            self.assertEqual((self.calls[-1]["hold"], self.calls[-1]["queue"]), (False, True), "預かる送り（_csay の道は csay と同じ）")
        self.assertTrue(self.srv.srvq.pending(self.B))
        items = self.srv.srvq.items if hasattr(self.srv.srvq, "items") else []
        texts = [x["text"] for x in items if x.get("lid") == self.B]
        self.assertEqual(texts, ["[Wa-Ai: 会話「会話A」から転送]\n> 二つ目"], "預かる文にも印が付いている")
        # 預かりが残る会話への次の転送は _csay を通さず後ろへ並べる（csay と同じ順を守る）
        n = len(self.calls)
        with mock.patch.object(self.srv, "_csay", self.fake_csay):
            self.assertEqual(self.fwd(c, self.A, self.B, "三つ目"), "cfwdd %s %s queued" % (self.A, self.B))
        self.assertEqual(len(self.calls), n)
        c.close()

    def test_one_forward_at_a_time_per_device(self):
        """端末ごとに同時に 1 本まで: 走っている間の次の cfwd は busy・終わればまた送れる（ほかの端末は止めない）。"""
        gate = __import__("threading").Event()

        def slow_csay(lid, text, check_only=False, route=None, hold=True, queue=False):
            self.calls.append({"lid": lid, "text": text})
            gate.wait(5)
            return "ok"
        c = client(self.srv.port)
        try:
            with mock.patch.object(self.srv, "_csay", slow_csay):
                self.assertTrue(c.send("cfwd %s %s %s" % (self.A, self.B, pr.label_b64("一つ目"))).startswith("ok "))
                end = time.time() + 3
                while time.time() < end and not self.calls:
                    time.sleep(0.02)
                self.assertEqual(len(self.calls), 1)
                self.assertEqual(self.fwd(c, self.A, self.B, "二つ目"), "cfwdd %s %s busy" % (self.A, self.B))
                self.assertEqual(len(self.calls), 1, "走っている間は 2 本目の糸を作らない")
                gate.set()
                end = time.time() + 3
                while time.time() < end and self.srv.xfwd_run:
                    time.sleep(0.02)
                self.assertEqual(self.srv.xfwd_run, set())
                end = time.time() + 3
                while time.time() < end and len(getattr(c, "fw", [])) < 2:   # 1 本目の訳（busy の後に来る）
                    time.sleep(0.05)
                    c.send("ping")
                self.assertEqual(c.fw, ["cfwdd %s %s busy" % (self.A, self.B), "cfwdd %s %s ok" % (self.A, self.B)])
                self.assertEqual(self.fwd(c, self.A, self.B, "三つ目"), "cfwdd %s %s ok" % (self.A, self.B), "終われば次を送れる")
        finally:
            gate.set()
            c.close()

    def test_denied_by_the_same_gate_as_csay(self):
        c = client(self.srv.port)
        with mock.patch.object(self.srv, "_csay", self.fake_csay), mock.patch.object(self.srv, "_may_say", return_value=False):
            self.assertEqual(self.fwd(c, self.A, self.B, "x"), "cfwdd %s %s denied" % (self.A, self.B))
            self.assertEqual(self.fwd(c, self.A, self.A, "x"), "cfwdd %s %s denied" % (self.A, self.A), "権限が先")
        self.assertEqual(self.calls, [])
        c.close()
        self.assertFalse(self.srv._may_say("x7pro", "ble"), "BLE の道は csay と同じく通さない")
        self.assertFalse(self.srv._may_say(None, "wifi"))
        self.assertTrue(self.srv._may_say("x7pro", "wifi"))

    def test_log_has_no_body(self):
        secret = "ひみつの本文ZZZ"
        with mock.patch.object(self.srv, "_csay", self.fake_csay):
            c = client(self.srv.port)
            self.fwd(c, self.A, self.B, secret)
            c.close()
        got = [x for x in self.logs if x.startswith("転送:")]
        self.assertEqual(got, ["転送: x7pro %s… → %s… %d字 ok" % (self.A[:14], self.B[:14], len(secret))])
        self.assertFalse(any("ZZZ" in x or "会話A" in x for x in self.logs), "記録に中身・題を書かない")


class XfwdRealPathTest(T.ConvServerBase):
    """_csay を偽にせず、Claude のアプリの会話（カードの担当 say）まで届く（印込みの文・送り先の目印はその会話の記録から）。"""

    def setUp(self):
        super().setUp()
        self.write(self.pa, T.conv_line(text="Aの会話の最後の返事です"))
        self.write(self.pb, T.conv_line(text="Bの会話の最後の返事です"))
        self.calls = []
        self.srv.sayer = self.say
        self._log = pr.log
        pr.log = lambda m: None

    def tearDown(self):
        pr.log = self._log
        super().tearDown()

    def say(self, target, text, check, send, back=False):
        self.calls.append((target, text, check))
        return "ok", []

    def test_reaches_the_say_path_with_mark(self):
        c = client(self.srv.port)
        self.assertTrue(c.send("cfwd %s %s %s" % (self.A, self.B, pr.label_b64("転送する返事"))).startswith("ok "))
        end = time.time() + 3
        while time.time() < end and not getattr(c, "fw", []):
            time.sleep(0.05)
            c.send("ping")
        self.assertEqual(getattr(c, "fw", []), ["cfwdd %s %s ok" % (self.A, self.B)])
        self.assertEqual(self.calls, [(self.B, "[Wa-Ai: 会話「会話A」から転送]\n> 転送する返事", "Bの会話の最後の返事です")])
        self.assertEqual(self.srv.release_due, set(), "仮の端末名を残さない")
        self.assertEqual([x for x in self.srv.csaid if x[0].startswith(pr.XFWD_DEV)], [], "仮の端末名の訳を残さない")
        c.close()

    # ---- 1: AI の返事の行頭（# の見出し・/ のパス・@・!）が、種類ごとの関所（_csay）で断られない（引用にして送る）
    BODY = "# 見出し\n/path/to/x を直した\n@担当 に確認\n!注意\n\n  字下げ"
    QUOTED = "[Wa-Ai: 会話「会話A」から転送]\n> # 見出し\n> /path/to/x を直した\n> @担当 に確認\n> !注意\n>\n>   字下げ"

    def route_card(self, card):
        """送り先のカードを 1 枚足す（Claude のアプリのカードはそのまま）。_csay・関所は本物・最後の送り（_srvq_go）だけ取り出して偽にする。"""
        real = self.srv.cards
        self.srv.cards = types.SimpleNamespace(live=lambda: real.live() + [card], find=lambda lid: card if lid == card["lid"] else real.find(lid))
        self.srv.clisay_ok = lambda route: route != "ble"
        self.sent = []
        self.srv._srvq_go = lambda code, back=False, dev=None: self.sent.append(code) or "ok"

    def fwd_to(self, dst, text):
        c = client(self.srv.port)
        self.assertTrue(c.send("cfwd %s %s %s" % (self.A, dst, pr.label_b64(text))).startswith("ok "))
        end = time.time() + 3
        while time.time() < end and not getattr(c, "fw", []):
            time.sleep(0.05)
            c.send("ping")
        got = getattr(c, "fw", [])
        c.close()
        self.assertEqual(len(got), 1, got)
        return got[0].split(" ")[3]

    def test_cli_bg_conversation_accepts_headings_and_paths(self):
        """CLI の裏の会話（cliall＋bg）へ: 見出し・パス入りでも unsafe にならず、改行を保った引用が clisay の担当へ渡る。"""
        sid = "11111111-2222-4333-8444-555555555555"
        lid = "local_" + sid
        path = os.path.join(self.dir.name, "bg.jsonl")
        self.write(path, T.conv_line(text="裏の会話の最後の返事です"), "w")
        self.route_card({"lid": lid, "title": "裏の会話", "cli": [sid], "starred": False, "archived": False, "last": 5, "ro": True,
                         "cliall": True, "bg": True, "say": True, "file": path})
        self.srv.clisay = types.SimpleNamespace(pcterm_on=lambda s: False, take=lambda s: True, drop=lambda s: None,
                                             close=lambda: None, close_all=lambda: None)
        self.assertEqual(self.fwd_to(lid, self.BODY), "ok")
        self.assertEqual(len(self.sent), 1)
        code = self.sent[0]
        self.assertEqual(code[:3], ("clisay", lid, sid))
        self.assertEqual(code[3], pr.cli_say_nl(self.QUOTED), "改行は保つ（caps clisaynl2・各行の頭の「>」も残る）")
        self.assertEqual(code[3], "[Wa-Ai: 会話「会話A」から転送]\n> # 見出し\n> /path/to/x を直した\n> @担当 に確認\n> !注意\n>\n>   字下げ")
        # 引用にしない文は、同じ関所で断られる（直す前の不具合の再現）
        self.assertEqual(self.srv._csay(lid, "# 見出し\n/path/to/x", route="wifi"), "unsafe")

    def test_codex_conversation_accepts_headings_and_paths(self):
        tid = "22222222-2222-4333-8444-555555555555"
        lid = "local_" + tid
        path = os.path.join(self.dir.name, "codex.jsonl")
        self.write(path, "", "w")
        self.route_card({"lid": lid, "title": "Codex の会話", "cli": [tid], "starred": False, "archived": False, "last": 5, "ro": True,
                         "src": "codex", "kind": "vscode", "file": path})
        self.srv.codex = types.SimpleNamespace(ready=lambda: True)
        with mock.patch.object(pr, "codex_state", lambda p: "idle"):
            self.assertEqual(self.fwd_to(lid, self.BODY), "ok")
        self.assertEqual(self.sent, [("codexsay", lid, tid, self.QUOTED, path)])

    def test_antigravity_conversation_accepts_headings_and_paths(self):
        sid = "33333333-2222-4333-8444-555555555555"
        lid = "local_" + sid
        self.route_card({"lid": lid, "title": "Antigravity・点検", "cli": [sid], "starred": False, "archived": False, "last": 5, "ro": True,
                         "src": "gemini"})
        self.srv.agy_sayer = lambda *a, **k: ("ok", [])
        with mock.patch.object(pr.sys, "platform", "win32"):
            self.assertEqual(self.fwd_to(lid, self.BODY), "ok")
        self.assertEqual(self.sent, [("agysay", lid, sid, self.QUOTED, "Antigravity・点検")])

    def test_cut_is_reported_on_the_real_path(self):
        c = client(self.srv.port)
        self.assertTrue(c.send("cfwd %s %s %s" % (self.A, self.B, pr.label_b64("あ" * pr.SAY_MAX))).startswith("ok "))
        end = time.time() + 3
        while time.time() < end and not getattr(c, "fw", []):
            time.sleep(0.05)
            c.send("ping")
        self.assertEqual(getattr(c, "fw", []), ["cfwdd %s %s cut" % (self.A, self.B)])
        self.assertLessEqual(pr._u16(self.calls[0][1]), pr.SAY_MAX)
        self.assertTrue(self.calls[0][1].endswith("…"))
        c.close()


if __name__ == "__main__":
    unittest.main()
