"""以前の試験: 会話の前の方を読む（caps cmore・cmore → cbo…・cme）。
記録を後ろから頁ずつ読む（行の切れ目・頁の切れ目・記録の頭）・通しが見始めと続いて変わらない・重い行（CONV_LINE_MAX）・読む量の上限と続き・
Claude・Codex・Antigravity（記録と db）・サーバーの命令（形・番の違い・BLE）。本物の記録・端末は使わない。"""
import base64
import json
import os
import sqlite3
import tempfile
import time
import unittest
from contextlib import closing
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）


def unb64(s):
    return base64.urlsafe_b64decode(s + "=" * (-len(s) % 4)).decode("utf-8")


def ts(i):
    return "2026-11-13T12:%02d:%02d.000Z" % (i // 60 % 60, i % 60)


def claude_log(n, extra=None):
    """n 個の発言（user と Claude を交互）の記録。extra＝{番号: その前に入れる行}。"""
    out = []
    for i in range(n):
        if extra and i in extra:
            out.append(extra[i])
        out.append(T.conv_line("user" if i % 2 == 0 else "assistant", "発言%d" % i, ts=ts(i)))
    return "".join(out)


class Watch:
    """サーバーの 1 会話分の流れ（_tell_one の読み・_conv_flush の通し）を真似る。"""

    def __init__(self, tail, path, gen=1):
        self.w = pr.conv_state()
        self.w.update(lid="local_x", gen=gen, started=True, tail=tail, path=path)
        pr.conv_more_reset(self.w)
        self.sent = []   # (通し, 種類, 字)

    def pump(self, rounds=8):
        for _ in range(rounds):
            reset, blocks, st = self.w["tail"].poll()
            t = self.w["tail"]
            if isinstance(t, pr.AntigravityTail) and blocks and len(t.bidx) == len(blocks):
                blocks = [pr.conv_at(b, (i, 0)) if i is not None else b for b, i in zip(blocks, t.bidx)]
            self.w["q"].extend(b for b in blocks if b[0] != "m")
        lines = []
        while self.w["q"]:
            pr.Server._conv_flush(lines.append, self.w, [100])
        for ln in lines:
            p = ln.split(" ")
            if p[0] == "cb":
                self.sent.append((int(p[2]), p[3], unb64(p[5])))

    def more(self, seq, n=80):
        return pr.conv_more(self.w, seq, n)

    def all_back(self, n=80, limit=200):
        """一番古い通しから cmore を top まで繰り返す → (読んだ全部, 回数)。"""
        got, low, calls = [], min(s for s, _, _ in self.sent), 0
        while calls < limit:
            calls += 1
            out, word = self.more(low, n)
            if out:
                got = [(s, k, t) for s, k, _, t in out] + got
                low = out[0][0]
            if word == "top":
                return got, calls
            self.assert_word(word)
        raise AssertionError("top に着かない")

    @staticmethod
    def assert_word(word):
        if word not in ("more", "top"):
            raise AssertionError(word)


class LinesBackTest(unittest.TestCase):
    """記録を後ろから頁ずつ読む（行の切れ目・頁の切れ目・記録の頭・長すぎる行・空の行）。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.p = os.path.join(self.dir.name, "a.jsonl")

    def tearDown(self):
        self.dir.cleanup()

    def back(self, data, end=None, line_max=10, page=4):
        with open(self.p, "wb") as f:
            f.write(data)
        with open(self.p, "rb") as f:
            return list(pr.conv_lines_back(f, len(data) if end is None else end, line_max, page))

    def test_every_page_size_gives_the_same_lines(self):
        data = b"aa\nbbbbb\n\ncc\nd\nxxxxxxxxxxxxxxxxxxxx\ne\n"
        want = []
        pos = 0
        for ln in data.split(b"\n")[:-1]:
            if ln:
                want.append((pos, ln if len(ln) <= 10 else None, len(ln)))
            pos += len(ln) + 1
        want.reverse()
        for page in (1, 2, 3, 5, 7, 64, 4096):
            self.assertEqual(self.back(data, page=page), want, page)

    def test_start_of_file_and_middle_end(self):
        data = b"one\ntwo\nthree\n"
        self.assertEqual(self.back(data, end=8, page=3), [(4, b"two", 3), (0, b"one", 3)], "end は行の頭＝その前の行から")
        self.assertEqual(self.back(data, end=0), [], "記録の頭＝何も無い")
        self.assertEqual(self.back(b"last-no-newline", page=4), [(0, None, 15)], "長すぎる行は中身を溜めない（長さだけ）")
        self.assertEqual(self.back(b"abc", line_max=10), [(0, b"abc", 3)], "改行の無い最後の行（書きかけ）もそのまま出す（json として読めず捨てられる）")

    def test_crlf_lines_are_still_json(self):
        data = (json.dumps({"a": 1}) + "\r\n" + json.dumps({"b": 2}) + "\r\n").encode()
        got = self.back(data, line_max=100, page=5)
        self.assertEqual([json.loads(x[1]) for x in got], [{"b": 2}, {"a": 1}])


class ConvMoreClaudeTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.p = os.path.join(self.dir.name, "c.jsonl")

    def tearDown(self):
        self.dir.cleanup()

    def put(self, s, mode="w"):
        with open(self.p, mode, encoding="utf-8", newline="") as f:
            f.write(s)

    def test_reads_back_to_the_start_with_continuous_numbers(self):
        self.put(claude_log(300))
        size = os.path.getsize(self.p)
        wt = Watch(pr.ConvTail(self.p, tail=size // 3), self.p)   # 見始めは後ろの 1/3 だけ（頭の切れた行を捨てる）
        wt.pump()
        self.assertEqual([s for s, _, _ in wt.sent], list(range(1, 81)), "見始めは 80 個・通しは 1 から")
        first = wt.sent[0][2]
        with mock.patch.object(pr, "CMORE_PAGE", 997):   # 頁の切れ目が行の途中に来る
            got, calls = wt.all_back(n=37)
        texts = [t for _, _, t in got] + [t for _, _, t in wt.sent]
        self.assertEqual(texts, ["発言%d" % i for i in range(300)], "前の方と見始めがつながる（抜け・重なり無し）")
        seqs = [s for s, _, _ in got] + [s for s, _, _ in wt.sent]
        self.assertEqual(seqs, list(range(80 - 299, 81)), "通しは続き（0, -1, -2 … と下へ）")
        self.assertEqual(first, "発言220")
        self.assertEqual([k for _, k, _ in got[:2]], ["u", "a"], "種類も見始めと同じ")
        self.assertEqual(wt.more(seqs[0], 80), ([], "top"), "記録の始めまで読んだ後は top（最初まで読みました）")

    def test_same_block_keeps_its_number_when_asked_again(self):
        """スマホが古い方を捨てた後（一番古い通しが大きい）でも、前の塊は前と同じ通しで送り直す。"""
        self.put(claude_log(200))
        wt = Watch(pr.ConvTail(self.p, tail=os.path.getsize(self.p) // 2), wt_path := self.p)
        wt.pump()
        a, _ = wt.more(1, 30)
        b, _ = wt.more(a[0][0], 30)
        again, word = wt.more(41, 50)   # スマホは 41 より前を捨てていた
        self.assertEqual(word, "more")
        want = {s: t for s, _, _, t in a + b}
        want.update({s: t for s, _, t in wt.sent})
        self.assertEqual([s for s, _, _, _ in again], list(range(41 - 50, 41)))
        for s, _, _, t in again:
            self.assertEqual(t, want[s], s)
        self.assertTrue(os.path.exists(wt_path))

    def test_several_blocks_in_one_line_split_by_the_first_80(self):
        """1 行に塊が 3 つ（文・道具・文）あり、見始めの 80 個の頭がその行の途中＝同じ行の前の塊も抜けずに読む。"""
        line3 = json.dumps({"type": "assistant", "timestamp": ts(1), "message": {"role": "assistant", "stop_reason": "end_turn", "content": [
            {"type": "text", "text": "前の文"}, {"type": "tool_use", "id": "x", "name": "Read", "input": {"file_path": "/a/b.md"}},
            {"type": "text", "text": "後の文"}]}}, ensure_ascii=False) + "\n"
        self.put(claude_log(10) + line3 + claude_log(78).replace("発言", "新"))
        wt = Watch(pr.ConvTail(self.p), self.p)
        wt.pump()
        self.assertEqual([t for _, _, t in wt.sent[:2]], ["Read\tb.md", "後の文"], "見始めの頭が行の途中（試験の前提）")
        got, _ = wt.all_back()
        self.assertEqual([t for _, _, t in got], ["発言%d" % i for i in range(10)] + ["前の文"])
        self.assertEqual([s for s, _, _ in got], list(range(-10, 1)))

    def test_huge_lines_are_skipped_but_image_messages_are_read(self):
        big_result = json.dumps({"type": "user", "timestamp": ts(3), "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "x", "content": "z" * (pr.CONV_LINE_MAX * 3)}]}}) + "\n"
        big_text = T.conv_line("user", "長い" * pr.CONV_LINE_MAX, ts=ts(4))
        img = json.dumps({"type": "user", "timestamp": ts(5), "message": {"role": "user", "content": [
            {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "A" * (pr.CONV_LINE_MAX * 2)}},
            {"type": "text", "text": "この絵"}]}}, ensure_ascii=False) + "\n"
        self.put(claude_log(3) + big_result + big_text + img + claude_log(90).replace("発言", "後"))
        wt = Watch(pr.ConvTail(self.p, tail=200), self.p)
        wt.pump()
        with mock.patch.object(pr, "CMORE_PAGE", 4096):
            got, _ = wt.all_back()
        texts = [t for _, _, t in got]
        self.assertIn("この絵\n［画像］", texts, "画像つきの user の発言は見始めと同じに読む")
        self.assertNotIn("長い" * 10, "".join(texts), "CONV_LINE_MAX を超える行は読み飛ばす（見始めと同じ）")
        self.assertEqual(texts[:3], ["発言0", "発言1", "発言2"])
        self.assertEqual(texts + [t for _, _, t in wt.sent], ["発言0", "発言1", "発言2", "この絵\n［画像］"] + ["後%d" % i for i in range(90)],
                         "初めから読んだ時と同じ並び（抜け・重なり無し）")

    def test_scan_limit_resumes_where_it_stopped(self):
        """読む量の上限（CMORE_SCAN）で止まったら more（0 件でも）・次の cmore は続きから（同じ所を読み直さない）。"""
        heavy = "".join(json.dumps({"type": "user", "timestamp": ts(1), "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "x", "content": "r" * 3000}]}}) + "\n" for _ in range(40))
        self.put(claude_log(2) + heavy + claude_log(80).replace("発言", "後"))
        wt = Watch(pr.ConvTail(self.p, tail=5000), self.p)
        wt.pump()
        reads = []
        real = pr.conv_lines_back

        def spy(f, end, *a, **k):
            reads.append(end)
            return real(f, end, *a, **k)
        with mock.patch.object(pr, "CMORE_SCAN", 20000), mock.patch.object(pr, "conv_lines_back", spy):
            got, calls = wt.all_back()
        self.assertEqual([t for _, _, t in got], ["発言0", "発言1"] + ["後%d" % i for i in range(80 - len(wt.sent))])
        self.assertGreater(calls, 3, "上限で何度かに分かれる")
        self.assertEqual(reads, sorted(reads, reverse=True), "読み始めは毎回前へ進む（同じ所を読み直さない）")

    def test_new_lines_after_the_first_read_are_not_taken_as_old(self):
        """見始めの後に足された行は前の方に混ぜない（流れの cb が送る）。"""
        self.put(claude_log(100))
        wt = Watch(pr.ConvTail(self.p), self.p)
        wt.pump()
        self.put(T.conv_line("user", "新しい", ts=ts(200)), "a")
        got, _ = wt.all_back()
        self.assertNotIn("新しい", [t for _, _, t in got])
        self.assertEqual(len(got), 20)

    def test_short_log_is_top_at_once(self):
        self.put(claude_log(5))
        wt = Watch(pr.ConvTail(self.p), self.p)
        wt.pump()
        self.assertEqual(wt.more(1), ([], "top"))


class ConvMoreCodexTest(unittest.TestCase):
    def test_codex_rollout(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "rollout-2026-12-13T00-00-00-12345678-1234-1234-1234-123456789abc.jsonl")
            with open(p, "w", encoding="utf-8") as f:
                for i in range(150):
                    kind = "user_message" if i % 2 == 0 else "agent_message"
                    f.write(json.dumps({"timestamp": ts(i), "type": "event_msg", "payload": {"type": kind, "message": "codex%d" % i}}) + "\n")
                    f.write(json.dumps({"timestamp": ts(i), "type": "turn_context", "payload": {"model": "gpt-5", "effort": "high"}}) + "\n")
            wt = Watch(pr.conv_tail({"src": "codex"}, p), p)
            wt.pump()
            got, _ = wt.all_back()
            self.assertEqual([t for _, _, t in got] + [t for _, _, t in wt.sent], ["codex%d" % i for i in range(150)])
            self.assertEqual([s for s, _, _ in got], list(range(-69, 1)))


class ConvMoreAntigravityTest(unittest.TestCase):
    def test_jsonl_transcript(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "transcript.jsonl")
            with open(p, "w", encoding="utf-8") as f:
                for i in range(130):
                    st = {"type": "USER_INPUT", "source": "USER_EXPLICIT", "content": "質問%d" % i} if i % 2 == 0 else \
                        {"type": "PLANNER_RESPONSE", "source": "MODEL", "content": "返事%d" % i}
                    st.update(step_index=i, created_at="2026-11-30T10:00:00Z")
                    f.write(json.dumps(st, ensure_ascii=False) + "\n")
            wt = Watch(pr.AntigravityTail(p), p)
            wt.pump()
            self.assertEqual(len(wt.sent), pr.CONV_KEEP)
            got, _ = wt.all_back(n=30)
            self.assertEqual([t for _, _, t in got] + [t for _, _, t in wt.sent],
                             [("質問%d" if i % 2 == 0 else "返事%d") % i for i in range(130)])
            self.assertEqual([s for s, _, _ in got], list(range(-49, 1)))

    def test_db(self):
        def varint(n):
            out = bytearray()
            while n >= 128:
                out.append((n & 127) | 128)
                n >>= 7
            return bytes(out) + bytes([n])

        def field(n, data):
            return varint(n * 8 + 2) + varint(len(data)) + data
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "conv.db")
            rows = []
            for i in range(200):
                if i % 2 == 0:
                    rows.append((i, 14, 0, b"\x08\x0e" + field(19, field(2, ("質問%d" % i).encode()))))
                else:
                    rows.append((i, 15, 0, b"\x08\x0f" + field(20, field(1, ("返事%d" % i).encode()))))
                if i % 10 == 0:
                    rows.append((1000 + i, 132, 0, b"tool"))
            with closing(sqlite3.connect(p)) as db, db:
                db.execute("CREATE TABLE steps (idx, step_type, step_format, step_payload)")
                db.executemany("INSERT INTO steps VALUES (?,?,?,?)", rows)
            wt = Watch(pr.AntigravityTail(p), p)
            wt.pump()
            got, _ = wt.all_back()
            self.assertEqual([t for _, _, t in got] + [t for _, _, t in wt.sent],
                             [("質問%d" if i % 2 == 0 else "返事%d") % i for i in range(200)])
            # 時刻は step の metadata から（0 だとスマホの未読が進まない）
            self.assertEqual({b[1] for b in pr.AntigravityTail(p).poll()[1]}, {0}, "時刻の列の無い版は 0 のまま")
            p2 = os.path.join(d, "conv2.db")
            sec = 1_798_000_000
            with closing(sqlite3.connect(p2)) as db, db:
                db.execute("CREATE TABLE steps (idx, step_type, step_format, metadata, step_payload)")
                db.executemany("INSERT INTO steps VALUES (?,?,?,?,?)",
                               [(i, k, f, field(1, b"\x08" + varint(sec + i)), b) for i, k, f, b in rows]
                               + [(500, 15, 0, field(1, b"\x08" + varint(sec + 500)), b"x" * (pr.AntigravityTail.MAX_STEP + 1))])
            t = pr.AntigravityTail(p2)
            bs = t.poll()[1]
            self.assertEqual([b[1] for b in bs], [(sec + i) * 1000 for i in t.bidx], "見始め（大きすぎて省いた塊も）")
            back = list(pr.agy_back(t, (t.bidx[0], 0), {}))
            self.assertEqual([b[2] for b in back], [(sec + b[0][0]) * 1000 for b in back], "前の方")
            self.assertTrue(back)


class CmoreServerTest(T.ConvServerBase):
    """サーバーの命令: caps・形・番の違い（gone）・cbo が古い順・最後に cme・BLE の道・記録に中身を書かない。"""

    def setUp(self):
        super().setUp()
        self.write(self.pa, claude_log(150), "w")

    def test_cmore_over_the_connection(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertIn(" cmore", c.caps)
        self.assertTrue(c.send("watch " + self.A).startswith("ok "))
        self.until(c, lambda x: x.startswith("cb ") and unb64(x.split(" ")[5]) == "発言149")
        gen = int(self.until(c, lambda x: x.startswith("conv ")).split(" ")[2])
        cbs = [x for x in c.conv if x.startswith("cb ")]
        self.assertEqual(len(cbs), pr.CONV_KEEP)
        self.assertTrue(c.send("cmore %s %d 1 50" % (self.A, gen)).startswith("ok "))
        end = self.until(c, lambda x: x.startswith("cme "))
        self.assertEqual(end, "cme %d 1 more" % gen)
        older = [x.split(" ") for x in c.conv if x.startswith("cbo ")]
        self.assertEqual([int(p[2]) for p in older], list(range(-49, 1)), "古い順・通しは 0 から下へ")
        self.assertEqual([unb64(p[5]) for p in older], ["発言%d" % i for i in range(20, 70)])
        self.assertTrue(all(p[1] == str(gen) for p in older))
        self.assertLess(c.conv.index([x for x in c.conv if x.startswith("cbo ")][-1]), c.conv.index(end), "cme は cbo の後")
        n = len(c.conv)
        self.assertTrue(c.send("cmore %s %d -49 80" % (self.A, gen)).startswith("ok "))
        self.until(c, lambda x: x == "cme %d -49 top" % gen)
        self.assertEqual([unb64(x.split(" ")[5]) for x in c.conv[n:] if x.startswith("cbo ")], ["発言%d" % i for i in range(20)])
        # 番が違う・見ていない会話＝gone（すぐ）
        self.assertTrue(c.send("cmore %s %d 1 5" % (self.A, gen + 7)).startswith("ok "))
        self.until(c, lambda x: x == "cme %d 1 gone" % (gen + 7))
        self.assertTrue(c.send("cmore %s %d 1 5" % (self.B, gen)).startswith("ok "))
        self.until(c, lambda x: x == "cme %d 1 gone" % gen)
        c.close()

    def test_bad_forms(self):
        for bad in ("cmore %s 1 1 0" % self.A, "cmore %s 1 1 81" % self.A, "cmore %s x 1 5" % self.A, "cmore local_x 1 1 5",
                    "cmore %s 1 1" % self.A, "cmore %s 1 1.5 5" % self.A):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send(bad).startswith("ng"), bad)
            c.close()
        self.assertEqual(pr.check_args("cmore", [self.A, "3", "-12", "80"]), (self.A, 3, -12, 80))

    def test_ble_has_no_cmore(self):
        self.assertNotIn(" cmore", self.srv.caps("ble"))
        self.assertIn(" cmore", self.srv.caps("usb"))

    def test_restart_drops_pending_and_index(self):
        cv = pr.conv_state()
        self.srv._set_watch(cv, [self.A], restart=True)
        conn = T._FakeConv()
        while not self.srv._cards_ready():
            time.sleep(0.01)
        for _ in range(20):
            self.srv._tell_conv(conn, T.KEY, "n" * 32, cv)
            time.sleep(0.03)
        w = cv["ws"][self.A]
        self.assertTrue(w["cpos"], "送った塊の位置を控えている")
        self.assertIsNone(self.srv._cmore(cv, "x7pro", self.A, w["gen"], 1, 10))
        self.assertEqual(len(w["hq"]), 11)
        self.write(self.pa, T.conv_line("user", "作り直し"), "w")   # 記録が短くなった＝始め直し
        w["at"] = -1e9
        for _ in range(10):
            self.srv._tell_conv(conn, T.KEY, "n" * 32, cv)
            time.sleep(0.03)
            w["at"] = -1e9
        self.assertEqual(w["cpos"], {1: w["cpos"][1]}, "前の番の控えは捨てた")
        self.assertEqual(w["hq"], [], "送りかけの前の塊も捨てた")

    def test_log_has_no_text(self):
        logged = []
        with mock.patch.object(pr, "log", logged.append):
            cv = pr.conv_state()
            self.srv._set_watch(cv, [self.A], restart=True)
            conn = T._FakeConv()
            while not self.srv._cards_ready():
                time.sleep(0.01)
            for _ in range(20):
                self.srv._tell_conv(conn, T.KEY, "n" * 32, cv)
                time.sleep(0.03)
            self.srv._cmore(cv, "x7pro", self.A, cv["ws"][self.A]["gen"], 1, 10)
        self.assertFalse([m for m in logged if "発言" in m], logged)


if __name__ == "__main__":
    unittest.main()
