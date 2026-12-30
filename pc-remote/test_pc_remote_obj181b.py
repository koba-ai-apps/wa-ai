"""試験。test_pc_remote.py の道具（偽の記録・ホーム・Client）を借りる。"""
import io
import json
import os
import tempfile
import threading
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T


class HeavyLimit181bTest(unittest.TestCase):
    """重い行を読み直して開くのは接続のスレッドの上＝上限を 8MB に下げた。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.dir.name, "x.jsonl")

    def tearDown(self):
        self.dir.cleanup()

    def poll_all(self, t):
        blocks = []
        for _ in range(30):
            blocks += t.poll()[1]
            if t.pos >= os.path.getsize(self.path):
                break
        return blocks

    def test_limit_value(self):
        self.assertEqual(pr.OBJ_LINE_MAX, 8 * 1024 * 1024)

    def test_line_over_the_limit_is_not_opened(self):
        l = T.o_user_img(os.urandom(6_500_000))
        self.assertGreater(len(l), pr.OBJ_LINE_MAX)
        with open(self.path, "w", encoding="utf-8") as f:
            f.write(l + T.conv_line("user", "次の発言"))
        t = pr.ConvTail(self.path, tail=32 * 1024 * 1024)
        t.obj_on = True
        blocks = self.poll_all(t)
        self.assertEqual([b for b in blocks if b[0] in ("o", "O")], [], "上限を超える重い行は物にしない（接続の糸で開かない）")
        self.assertEqual([b[2] for b in blocks if b[0] == "u"], ["次の発言"])

    def test_line_under_the_limit_is_opened(self):
        l = T.o_tool_img(T.o_png(1200, 1200, noise=True))   # 数 MB の重い行
        self.assertGreater(len(l), pr.CONV_LINE_MAX)
        self.assertLess(len(l), pr.OBJ_LINE_MAX)
        with open(self.path, "w", encoding="utf-8") as f:
            f.write(l)
        t = pr.ConvTail(self.path, tail=32 * 1024 * 1024)
        t.obj_on = True
        self.assertEqual(len([b for b in self.poll_all(t) if b[0] == "o"]), 1)


class Shrink181bTest(unittest.TestCase):
    """縮める時の記憶。JPEG は draft・ほかは reducing_gap・画素の上限は 4000 万。"""

    def test_pixel_limit_is_40m(self):
        self.assertEqual(pr.MAX_IMAGE_PIXELS, 40_000_000)
        from PIL import Image
        b = io.BytesIO()
        Image.new("RGB", (6500, 6500), (1, 2, 3)).save(b, "PNG")   # 4225 万画素（中身は同じ色で小さい）
        with self.assertRaises(pr.ObjErr) as c:
            pr.obj_image(b.getvalue(), "big.png")
        self.assertEqual(c.exception.word, "big")

    def test_jpeg_uses_draft(self):
        from PIL import Image, JpegImagePlugin
        im = Image.frombytes("RGB", (2400, 1800), os.urandom(2400 * 1800 * 3))
        b = io.BytesIO()
        im.save(b, "JPEG", quality=95)
        real = JpegImagePlugin.JpegImageFile.draft
        calls = []

        def spy(self, mode, size):
            calls.append((mode, size))
            return real(self, mode, size)
        with mock.patch.object(JpegImagePlugin.JpegImageFile, "draft", spy), mock.patch.object(pr, "OBJ_LONG", 600), \
                mock.patch.object(pr, "OBJ_IMG_MAX", 300_000):
            data, name = pr.obj_image(b.getvalue(), "p.jpg")
        self.assertEqual(calls, [("RGB", (600, 600))])
        out = Image.open(io.BytesIO(data))
        self.assertEqual((out.format, name), ("JPEG", "p.jpg"))
        self.assertLessEqual(max(out.size), 600)
        self.assertLessEqual(len(data), 300_000)

    def test_png_uses_reducing_gap(self):
        from PIL import Image
        b = io.BytesIO()
        Image.frombytes("RGB", (900, 700), os.urandom(900 * 700 * 3)).save(b, "PNG")
        seen = []
        real = Image.Image.resize

        def spy(self, size, resample=None, box=None, reducing_gap=None):
            seen.append(reducing_gap)
            return real(self, size, resample, box, reducing_gap)
        with mock.patch.object(Image.Image, "resize", spy), mock.patch.object(pr, "OBJ_LONG", 300), mock.patch.object(pr, "OBJ_IMG_MAX", 200_000):
            data, _ = pr.obj_image(b.getvalue(), "p.png")
        self.assertTrue(seen and all(g == 2.0 for g in seen), seen)
        self.assertLessEqual(max(Image.open(io.BytesIO(data)).size), 300)


class HardLink181bTest(T.ObjsHome, unittest.TestCase):
    """ハードリンクの実体（nlink>1）は出さない。"""

    def setUp(self):
        self.setUpHome()
        self.store = pr.ObjStore()
        self.lid = "local_0000000a-0000-4000-8000-00000000000a"
        self.card = {"lid": self.lid, "cwd": self.proj}

    def tearDown(self):
        self.tearDownHome()

    def reg(self, p):
        return self.store.register(self.lid, {"k": "f", "ms": 1, "path": p, "cwd": "", "mode": "cwd"}, self.card, None, self.home)

    def test_hard_link_is_denied_but_single_file_is_fine(self):
        a = self.write("a.md", b"x")
        self.assertTrue(self.reg(a)[0])
        outside = self.write("o.md", b"SECRET", base=os.path.join(self.home, "outside"))
        link = os.path.join(self.proj, "h.md")
        try:
            os.link(outside, link)
        except OSError:
            self.skipTest("ハードリンクを作れない")
        with self.assertRaises(pr.ObjErr) as c:
            pr.obj_read(link, 1000)
        self.assertEqual(c.exception.word, "deny")
        # 控えた後にハードリンクにされても取る時に断る
        oid = self.reg(a)[0]
        os.link(a, os.path.join(self.proj, "a2.md"))
        with self.assertRaises(pr.ObjErr) as c:
            self.store.load(self.lid, oid, self.card, None, self.home)
        self.assertEqual(c.exception.word, "deny")


class Timeout181bTest(T.ObjsHome, unittest.TestCase):
    """timeout の後も用意のスレッドは枠を持つ＝記録に 1 行（枠の数だけ・名前も道も書かない）・終われば枠が戻る。"""

    SID = "77777777-0000-4000-8000-000000000007"

    def setUp(self):
        self.setUpHome()
        self.root = os.path.join(self.home, "projects")
        os.makedirs(os.path.join(self.root, "p"))
        self.mdp = self.write("walrus_notes.md", b"hello")
        self.jl = os.path.join(self.root, "p", self.SID + ".jsonl")
        with open(self.jl, "w", encoding="utf-8") as f:
            f.write(T.o_write_use(self.mdp, cwd=self.proj) + T.o_write_res(cwd=self.proj) + T.conv_line(text="終わりです長めにしておく"))
        self.logs = []
        self.lp = mock.patch.object(pr, "log", lambda m: self.logs.append(m))
        self.lp.start()
        self.srv = pr.Server(pr.Pad(pr.NullInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=3.0,
                             cards=pr.CliCards(root=self.root, which=lambda k: None, every=0),
                             fronter=lambda lid: ("cli", []), conv_say=False,
                             agent_scan=lambda: {"claude": True, "codex": True, "gemini": False, "gcli": True})
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.lid = "local_" + self.SID

    def tearDown(self):
        self.srv.close()
        self.lp.stop()
        self.tearDownHome()

    def got(self, c, pred, sec=4.0):
        end = time.time() + sec
        while time.time() < end:
            c.send("ping")
            hit = [x for x in getattr(c, "conv", []) if pred(x)]
            if hit:
                return hit
            time.sleep(0.05)
        self.fail("来ない（%r）" % (getattr(c, "conv", None),))

    def test_timeout_logs_slots_and_frees_them_later(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        c.send("sessions 11")
        c.send("watch " + self.lid)
        row = self.got(c, lambda x: x.startswith("co "))[0].split(" ")
        gate, real = threading.Event(), pr.ObjStore.load

        def slow(store, *a, **k):
            gate.wait(10)
            return real(store, *a, **k)
        with mock.patch.object(pr.ObjStore, "load", slow), mock.patch.object(pr, "OBJ_WORK_S", 0.3):
            c.send("oget %s %s" % (self.lid, row[4]))
            self.assertEqual(self.got(c, lambda y: y.startswith("oerr "))[0], "oerr %s %s timeout" % (self.lid, row[4]))
            self.assertEqual(self.srv.obj_active, 1, "timeout の後も用意の糸は枠を持っている")
            line = [m for m in self.logs if "timeout" in m]
            self.assertEqual(len(line), 1)
            self.assertIn("用意中の枠 1/%d" % pr.OBJ_WORKERS, line[0])
            for secret in ("walrus", "notes", "projects", os.path.basename(self.home)):
                self.assertNotIn(secret, line[0])
            gate.set()
            end = time.time() + 3
            while self.srv.obj_active and time.time() < end:
                time.sleep(0.02)
        self.assertEqual(self.srv.obj_active, 0, "用意が終われば枠が戻る")
        c.close()


# ---- 節（物の順番）: co の通しを、その物が生まれた場所に合わせる
class ObjMerge186Test(unittest.TestCase):
    """obj_merge: 物を「生まれた step の位置」へ混ぜる（塊の順は変えない・同じ step の塊の後ろ・分からない物は最後）。"""

    B = [("u", 0, "a"), ("a", 0, "b"), ("a", 0, "c"), ("a", 0, "d")]
    IDX = [0, 5, 10, 20]

    def names(self, out):
        return [x[2] for x in out]

    def test_inserted_at_step(self):
        ex = [(7, ("o", 1, "m7")), (10, ("o", 2, "m10")), (3, ("o", 3, "m3"))]
        self.assertEqual(self.names(pr.obj_merge(self.B, self.IDX, ex)), ["a", "m3", "b", "m7", "c", "m10", "d"],
                         "step が小さい順・同じ step の塊（10 の c）の後ろ")

    def test_before_first_and_after_last_and_unknown(self):
        ex = [(-1, ("o", 1, "old")), (99, ("o", 2, "new")), (None, ("o", 3, "unk"))]
        self.assertEqual(self.names(pr.obj_merge(self.B, self.IDX, ex)), ["old", "a", "b", "c", "d", "new", "unk"])

    def test_same_step_keeps_given_order(self):
        ex = [(7, ("o", 1, "x")), (7, ("o", 2, "y"))]
        self.assertEqual(self.names(pr.obj_merge(self.B, self.IDX, ex)), ["a", "b", "x", "y", "c", "d"])

    def test_no_block_order_change_and_no_extras(self):
        self.assertEqual(pr.obj_merge(self.B, self.IDX, []), self.B)
        self.assertEqual(self.names(pr.obj_merge([], None, [(2, ("o", 0, "x")), (1, ("o", 0, "y"))])), ["y", "x"])

    def test_missing_idx_means_end(self):
        ex = [(7, ("o", 1, "m7"))]
        self.assertEqual(self.names(pr.obj_merge(self.B, None, ex)), ["a", "b", "c", "d", "m7"], "塊の step が分からなければ最後（今まで通り）")
        # 途中の None は 1 つ前の塊の step を引き継ぐ（省略の印の行など）
        self.assertEqual(self.names(pr.obj_merge(self.B, [0, None, 10, 20], [(7, ("o", 1, "m7"))])), ["a", "b", "m7", "c", "d"])


def agy_step(i, typ="PLANNER_RESPONSE", src="MODEL", at=0, **kw):
    t = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(1_800_000_000 + at))
    d = {"step_index": i, "source": src, "type": typ, "status": "DONE", "created_at": t}
    d.update(kw)
    return json.dumps(d, ensure_ascii=False) + "\n"


class AgyPlace186Test(T.ObjsHome, unittest.TestCase):
    """AgyObjs の step の決め方: media＝ファイル名・直下の成果物＝db の道具の結果 → 記録の書く道具 → 更新時刻に一番近い step。決めたら変えない。"""

    SID = "12345678-1234-4321-8765-123456789abc"

    def setUp(self):
        self.setUpHome()
        self.root = os.path.join(self.home, "agy")
        self.brain = os.path.join(self.root, "brain", self.SID)
        self.log = os.path.join(self.brain, ".system_generated", "logs", "transcript.jsonl")
        os.makedirs(os.path.dirname(self.log))
        self.dbp = os.path.join(self.root, "conversations", self.SID + ".db")
        os.makedirs(os.path.dirname(self.dbp))

    def tearDown(self):
        self.tearDownHome()

    def make_db(self, rows):
        import sqlite3
        from contextlib import closing
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("CREATE TABLE steps (idx integer PRIMARY KEY, step_type integer, step_format integer DEFAULT 0, metadata blob, step_payload blob)")
            db.executemany("INSERT INTO steps (idx, step_type, metadata, step_payload) VALUES (?,?,?,?)", rows)

    @staticmethod
    def meta(sec):
        """metadata の 1 番＝Timestamp{1: 秒}（protobuf）。"""
        inner = b"\x08" + bytes([0x80 | (sec & 0x7f), 0x80 | ((sec >> 7) & 0x7f), 0x80 | ((sec >> 14) & 0x7f), 0x80 | ((sec >> 21) & 0x7f), (sec >> 28) & 0x0f])
        return b"\x0a" + bytes([len(inner)]) + inner

    def test_db_hit_is_first_tool_result_step_and_ignores_other_types(self):
        uri = ("file:///C:/Users/x/.gemini/antigravity/brain/%s/" % self.SID).encode()
        self.make_db([(1, 15, b"", b"plan: will write " + uri + b"report.md"),            # 計画の文（道具の結果ではない）
                      (4, 132, b"", b"call_1 " + uri + b"report.md"),                     # 書いた結果（一番早い道具の結果）
                      (9, 132, b"", b"call_2 Applied 2 edits in C:\\Users\\x\\brain\\" + self.SID.encode() + b"\\report.md"),
                      (6, 132, b"", b"call_3 C:\\Users\\x\\" + self.SID.encode() + b"\\other.html")])
        for n in ("report.md", "other.html", "nothing.png"):
            self.write(n, b"x", base=self.brain)
        ao = pr.AgyObjs(self.brain, dbpath=self.dbp, clock=lambda: 0.0)
        by = {os.path.basename(d["path"]): d["step"] for d in ao.scan()}
        self.assertEqual((by["report.md"], by["other.html"]), (4, 6))
        self.assertIsNone(by["nothing.png"], "名前がどこにも出ず、時刻の手がかりも無い物は None（最後）")

    def test_media_step_from_file_name_then_transcript(self):
        media = ".system_generated/logs/media/"
        self.write(media + "step_137_media_0.jpg", b"j", base=self.brain)
        self.write(media + "odd.png", b"p", base=self.brain)
        with open(self.log, "w", encoding="utf-8") as f:
            f.write(agy_step(40, "GENERIC", media=[{"mime_type": "image/jpeg", "uri": "file:///C:/o/step_137_media_0.jpg"}])
                    + agy_step(41, "GENERIC", media=[{"mime_type": "image/png", "uri": "file:///C:/o/odd.png"}]))
        by = {os.path.basename(d["path"]): d["step"] for d in pr.AgyObjs(self.brain, clock=lambda: 0.0).scan()}
        self.assertEqual(by, {"step_137_media_0.jpg": 137, "odd.png": 41}, "名前に step があればそれ・無ければ記録の step_index")

    def test_transcript_write_tool_only(self):
        self.write("a.md", b"x", base=self.brain)
        self.write("b.md", b"x", base=self.brain)
        with open(self.log, "w", encoding="utf-8") as f:
            f.write(agy_step(2, tool_calls=[{"name": "read_file", "args": {"Path": "\"C:\\\\x\\\\brain\\\\a.md\""}}])
                    + agy_step(5, tool_calls=[{"name": "write_file", "args": {"Path": "\"C:\\\\x\\\\brain\\\\a.md\""}}])
                    + agy_step(8, tool_calls=[{"name": "edit_file", "args": {"Path": "\"C:/x/brain/b.md\""}}]))
        by = {os.path.basename(d["path"]): d["step"] for d in pr.AgyObjs(self.brain, clock=lambda: 0.0).scan()}
        self.assertEqual(by, {"a.md": 5, "b.md": 8}, "読むだけの道具は数えない・書く道具の一番早い step")

    def test_mtime_nearest_step_from_db_and_transcript(self):
        p = self.write("c.png", b"x", base=self.brain)
        os.utime(p, (1_800_000_100, 1_800_000_100))
        self.make_db([(i, 15, self.meta(1_800_000_000 + i * 10), b"") for i in range(0, 30)])
        ao = pr.AgyObjs(self.brain, dbpath=self.dbp, clock=lambda: 0.0)
        self.assertEqual([d["step"] for d in ao.scan()], [10], "db の metadata の時刻（秒）で 100 秒目に一番近い step")
        os.remove(self.dbp)
        with open(self.log, "w", encoding="utf-8") as f:
            f.write("".join(agy_step(i, at=i * 10) for i in range(0, 30)))
        self.assertEqual([d["step"] for d in pr.AgyObjs(self.brain, clock=lambda: 0.0).scan()], [10], "db が無ければ記録の created_at")
        self.assertEqual([d["step"] for d in pr.AgyObjs(self.brain, clock=lambda: 0.0).scan()], [10])

    def test_unknown_stays_none_and_decided_position_is_kept(self):
        self.write("x.md", b"x", base=self.brain)
        ao = pr.AgyObjs(self.brain, dbpath=self.dbp, clock=lambda: 0.0)   # db も記録も無い
        self.assertEqual([d["step"] for d in ao.scan()], [None], "分からなければ None（最後）")
        uri = ("file:///C:/x/brain/%s/" % self.SID).encode()
        self.make_db([(3, 132, b"", b"r " + uri + b"y.md"), (8, 132, b"", b"r " + uri + b"y.md")])
        self.write("y.md", b"yy", base=self.brain)
        ao.at = -1e9
        got = {os.path.basename(d["path"]): d["step"] for d in ao.scan()}
        self.assertEqual(got["y.md"], 3)
        # 後から同じ名前の結果が増えても・書き換わっても・始め直しても、一度決めた位置は動かない
        import sqlite3
        from contextlib import closing
        with closing(sqlite3.connect(self.dbp)) as db, db:
            db.execute("DELETE FROM steps WHERE idx = 3")
        self.write("y.md", b"yyyy", base=self.brain)
        ao.at = -1e9
        self.assertEqual([d["step"] for d in ao.scan() if d["path"].endswith("y.md")], [3])
        ao.reset()
        self.assertEqual({os.path.basename(d["path"]): d["step"] for d in ao.scan()}["y.md"], 3, "始め直しでも同じ")


class AgyOrderServer186Test(T.ObjsHome, unittest.TestCase):
    """サーバーを通して: co の通しが、Antigravity の会話の中のその物の位置（media＝step・成果物＝書いた step）に入る。"""

    SID = "12345678-1234-4321-8765-123456789abc"

    def setUp(self):
        import sqlite3
        from contextlib import closing
        self.setUpHome()
        self.root = os.path.join(self.home, "agy")
        self.brain = os.path.join(self.root, "brain", self.SID)
        self.log = os.path.join(self.brain, ".system_generated", "logs", "transcript.jsonl")
        os.makedirs(os.path.dirname(self.log))
        self.png = T.o_png(30, 20, (5, 90, 200))
        self.write("shot.png", self.png, base=self.brain)
        self.write("plan.md", "# 計画\n".encode("utf-8"), base=self.brain)
        self.write(".system_generated/logs/media/step_3_media_0.jpg", b"\xff\xd8not-real-jpeg", base=self.brain)
        wr = lambda n: [{"name": "write_file", "args": {"Path": "\"C:\\\\x\\\\brain\\\\%s\"" % n}}]
        self.steps = [agy_step(0, "USER_INPUT", "USER_EXPLICIT", at=0, content="進めて"),
                      agy_step(1, at=1, content="一つ目の返事"),
                      agy_step(2, at=2, content="", tool_calls=wr("plan.md")),
                      agy_step(3, "GENERIC", at=3, content="c", media=[{"mime_type": "image/jpeg", "uri": "file:///C:/o/step_3_media_0.jpg"}]),
                      agy_step(4, at=4, content="", tool_calls=wr("shot.png")),
                      agy_step(5, at=5, content="二つ目の返事")]
        with open(self.log, "w", encoding="utf-8") as f:
            f.write("".join(self.steps))
        with closing(sqlite3.connect(os.path.join(self.root, "conversation_summaries.db"))) as db, db:
            db.execute("""CREATE TABLE conversation_summaries (conversation_id, title, last_modified_time, parent_conversation_id,
                nesting_depth, step_count, status, not_fully_idle, killed)""")
            db.execute("INSERT INTO conversation_summaries VALUES (?,?,?,?,?,?,?,?,?)",
                       (self.SID, "成果物", time.strftime("%Y-%m-%d %H:%M:%S+00:00", time.gmtime(time.time() - 30)), "", 0, 6, "CASCADE_RUN_STATUS_IDLE", 0, 0))
        natives = pr.NativeCards([pr.AntigravityCards(root=self.root, every=0)])
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=3.0,
                             cards=pr.CcdCards(dirs=lambda: [], every=0), natives=natives, title_check=lambda: "warn")
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.lid = "local_" + self.SID

    def tearDown(self):
        self.srv.close()
        self.tearDownHome()

    got = T.ObjsServer181Test.got
    settle = T.ObjsServer181Test.settle

    def order(self, c):
        """最後の番（conv … start の番）の行を、通しの順に ["cb 字" | "co 名前"] で。"""
        gen = max(int(x.split(" ")[1]) for x in c.conv if x.startswith(("cb ", "co ")))
        rows = [x.split(" ") for x in c.conv if x.startswith(("cb ", "co ")) and int(x.split(" ")[1]) == gen]
        rows.sort(key=lambda r: int(r[2]))
        return [("cb " + T.unb64(r[5])) if r[0] == "cb" else ("co " + T.unb64(r[7])) for r in rows]

    def test_objects_sit_where_they_were_born(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        c.send("sessions 11")
        self.got(c, lambda x: x.startswith("sessions ") and self.lid in x)
        c.send("watch " + self.lid)
        self.got(c, lambda x: x.startswith("cb ") and T.unb64(x.split(" ")[5]) == "二つ目の返事")
        self.settle(c)
        want = ["cb 進めて", "cb 一つ目の返事", "co plan.md", "co step_3_media_0.jpg", "co shot.png", "cb 二つ目の返事"]
        self.assertEqual(self.order(c), want, "media は step 3・成果物は書いた step（2・4）の位置＝最後に固まらない")
        # 会話が進んでパネルが組み直されても、同じ物は同じ場所（後ろへ置き直さない）
        with open(self.log, "a", encoding="utf-8") as f:
            f.write(agy_step(6, at=6, content="三つ目の返事"))
        self.got(c, lambda x: x.startswith("cb ") and T.unb64(x.split(" ")[5]) == "三つ目の返事")
        self.settle(c)
        self.assertEqual(self.order(c), want + ["cb 三つ目の返事"])
        # 新しい成果物は、書いた step（7）の位置＝その時の最後
        self.write("later.html", b"<p>x</p>", base=self.brain)
        with open(self.log, "a", encoding="utf-8") as f:
            f.write(agy_step(7, at=7, content="", tool_calls=[{"name": "write_file", "args": {"Path": "\"C:/x/brain/later.html\""}}]))
        self.got(c, lambda x: x.startswith("co ") and T.unb64(x.split(" ")[7]) == "later.html", sec=6.0)
        self.settle(c)
        self.assertEqual(self.order(c)[:-1], want + ["cb 三つ目の返事"])
        self.assertEqual(self.order(c)[-1], "co later.html")
        c.close()
        d = T.Client(self.srv.port)
        d.send("ping")
        d.send("sessions 10")
        self.got(d, lambda x: x.startswith("sessions ") and self.lid in x)
        d.send("watch " + self.lid)
        self.got(d, lambda x: x.startswith("cb "))
        self.settle(d)
        self.assertEqual([x for x in d.conv if x.startswith("co ")], [], "古い相手には今まで通り何も来ない")
        d.close()


class ClaudeOrder186Test(unittest.TestCase):
    """Claude の記録: 貼った画像・道具の結果の画像・書いたファイルは、その記録の行の位置に出る（最後に固まらない）。"""

    def test_objects_follow_their_lines(self):
        d = tempfile.TemporaryDirectory()
        try:
            wp = os.path.join(d.name, "memo.md")
            path = os.path.join(d.name, "x.jsonl")
            with open(path, "w", encoding="utf-8") as f:
                f.write(T.conv_line("user", "最初", ts="2026-12-11T01:00:00.000Z")
                        + T.o_user_img(T.o_png(), text="この絵", ts="2026-12-11T01:01:00.000Z")
                        + T.conv_line(text="返事その一", ts="2026-12-11T01:02:00.000Z")
                        + T.o_write_use(wp, ts="2026-12-11T01:03:00.000Z") + T.o_write_res(ts="2026-12-11T01:04:00.000Z")
                        + T.conv_line(text="返事その二", ts="2026-12-11T01:05:00.000Z")
                        + T.o_tool_img(T.o_png(), ts="2026-12-11T01:06:00.000Z")
                        + T.conv_line(text="返事その三", ts="2026-12-11T01:07:00.000Z"))
            t = pr.ConvTail(path)
            t.obj_on = True
            _, blocks, _ = t.poll()
            self.assertEqual([b[0] if b[0] != "o" else "o" + b[2]["k"] for b in blocks],
                             ["u", "u", "oj", "a", "t", "of", "a", "oj", "a"], "貼った絵・書いたファイル・道具の結果の絵は、その行の位置")
            self.assertEqual([b[2] for b in blocks if b[0] == "a"], ["返事その一", "返事その二", "返事その三"])
        finally:
            d.cleanup()


if __name__ == "__main__":
    unittest.main()
