# -*- coding: utf-8 -*-
"""何もしていない時の CPU（Antigravity のカードの見直し・見ている会話の見回り）を減らした所の試験。
① FileMemo: 変わっていないファイルは読み直さない・変わった時（同じ秒の中・同じ大きさ・置き換え・切り詰め・消えた・出来た）は必ず気づく。
② _under: 段にリンクが無い時の早道が、本当の道を引く形と同じ答えになる（置き場の外は今まで通り読まない）。
③ AntigravityCards: 覚えを使っても、書かれた物は次の見直しでカードに出る・静かな時は db も transcript も開かない。
④ 見ている会話の見回り 1 回で、カードを引くのは 1 回。
偽の置き場だけを使う（本物の ~/.gemini には触れない）。手元で（pc-remote の中で）: python -m unittest test_pc_remote_cpu"""
import json
import os
import sqlite3
import sys
import tempfile
import time
import unittest
from contextlib import closing
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401

A = "aaaaaaaa-0000-4000-8000-000000000001"
B = "aaaaaaaa-0000-4000-8000-000000000002"
OLD = 3600   # 覚えてよい古さ（SIG_QUIET_NS より前）


def age(path, sec=OLD):
    t = time.time_ns() - int(sec * 1e9)
    os.utime(path, ns=(t, t))
    return t


def junction(target, link):
    if sys.platform == "win32":
        import _winapi
        _winapi.CreateJunction(target, link)
    else:
        os.symlink(target, link, target_is_directory=True)


class FileMemoTest(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.p = os.path.join(d.name, "a.txt")
        self.memo, self.reads = pr.FileMemo(), 0

    def write(self, s, mode="w"):
        with open(self.p, mode, encoding="utf-8") as f:
            f.write(s)

    def get(self):
        def read():
            self.reads += 1
            try:
                with open(self.p, encoding="utf-8") as f:
                    return f.read(), True
            except FileNotFoundError:
                return None, True
            except OSError:
                return "?", False
        return self.memo.get("k", pr.FileMemo.stats(self.p), read)

    def quiet(self, s):
        self.write(s)
        age(self.p)
        self.assertEqual(self.get(), s)

    def test_unchanged_file_is_read_once(self):
        self.quiet("aaaa")
        for _ in range(5):
            self.assertEqual(self.get(), "aaaa")
        self.assertEqual(self.reads, 1)

    def test_rewrite_in_the_same_tick_with_the_same_size_is_seen(self):
        """同じ時刻の刻みの中で 2 回書かれ、その間に読んだ（大きさ・更新時刻・番号が全部同じ）＝書かれたばかりの物は覚えないので気づく。"""
        self.write("aaaa")
        st = os.stat(self.p)
        self.assertEqual(self.get(), "aaaa")
        with open(self.p, "r+", encoding="utf-8") as f:
            f.write("bbbb")
        os.utime(self.p, ns=(st.st_atime_ns, st.st_mtime_ns))
        now = os.stat(self.p)
        self.assertEqual((now.st_size, now.st_mtime_ns, now.st_ino), (st.st_size, st.st_mtime_ns, st.st_ino))
        self.assertEqual(self.get(), "bbbb")

    def test_same_size_rewrite_of_a_remembered_file_is_seen(self):
        self.quiet("aaaa")
        self.write("bbbb")
        self.assertEqual(self.get(), "bbbb")

    def test_same_size_rewrite_through_a_handle_kept_open_is_seen(self):
        """書き手が開いたまま（閉じずに）同じ大きさで書き換えても更新時刻は見える。"""
        self.quiet("aaaa")
        with open(self.p, "r+b", buffering=0) as f:
            f.write(b"bbbb")
            self.assertEqual(self.get(), "bbbb")

    def test_replace_by_rename_with_the_same_size_and_time_is_seen(self):
        self.quiet("aaaa")
        keep = os.stat(self.p).st_mtime_ns
        q = self.p + ".tmp"
        with open(q, "w", encoding="utf-8") as f:
            f.write("bbbb")
        os.utime(q, ns=(keep, keep))
        os.replace(q, self.p)
        self.assertEqual(os.stat(self.p).st_mtime_ns, keep)
        self.assertEqual(self.get(), "bbbb")

    def test_truncate_with_the_same_time_is_seen(self):
        self.quiet("aaaa")
        keep = os.stat(self.p).st_mtime_ns
        with open(self.p, "r+b") as f:
            f.truncate(2)
        os.utime(self.p, ns=(keep, keep))
        self.assertEqual(self.get(), "aa")

    def test_gone_and_back(self):
        self.assertIsNone(self.get())
        self.quiet("aaaa")
        os.remove(self.p)
        self.assertIsNone(self.get())
        self.quiet("aaaa")

    def test_future_time_and_failed_reads_are_not_remembered(self):
        self.write("aaaa")
        age(self.p, -3600)
        self.get()
        self.get()
        self.assertEqual(self.reads, 2, "時計がずれている（先の時刻）＝毎回読む")
        age(self.p)
        n = []
        for _ in range(2):
            self.memo.get("bad", pr.FileMemo.stats(self.p), lambda: (n.append(1), False))
        self.assertEqual(len(n), 2, "読めなかった結果は覚えない")

    def test_sweep_drops_what_was_not_used(self):
        self.quiet("aaaa")
        self.memo.sweep()
        self.assertEqual(list(self.memo.got), ["k"])
        self.memo.sweep()
        self.assertEqual(self.memo.got, {}, "使わなくなった覚えは残さない（増え続けない）")


class UnderTest(unittest.TestCase):
    @staticmethod
    def slow(path, root):
        with mock.patch.object(pr, "_plain_below", lambda p, r: False):
            return pr._under(path, root)

    def test_shortcut_gives_the_same_answer_as_the_real_path(self):
        with tempfile.TemporaryDirectory() as d:
            root, out = os.path.join(d, "root"), os.path.join(d, "out")
            for x in (os.path.join(root, "a", "b"), os.path.join(out, "a")):
                os.makedirs(x)
                with open(os.path.join(x, "f"), "w") as f:
                    f.write("x")
            junction(out, os.path.join(root, "to_out"))
            junction(os.path.join(root, "a"), os.path.join(root, "to_in"))
            junction(out, os.path.join(root, "a", "deep"))
            want = {("a", "b", "f"): True, ("a", "b"): True, ("to_out", "a", "f"): False, ("to_out",): False, ("to_in", "b", "f"): True,
                    ("a", "deep", "a", "f"): False, ("a", "no", "such"): True, ("..", "out", "a", "f"): False, ("a", "..", "..", "out"): False,
                    ("a", ".", "b"): True, (): False}
            for parts, ok in want.items():
                p = os.path.join(root, *parts)
                with self.subTest(parts):
                    self.assertEqual(pr._under(p, root), ok)
                    self.assertEqual(self.slow(p, root), ok)
            self.assertFalse(pr._under(os.path.join(root + "2", "x"), root), "名前の頭が同じだけの隣のフォルダ")
            self.assertTrue(pr._plain_below(os.path.join(root, "a", "b", "f"), root), "ふつうの道は早道で済む")
            junction(root, os.path.join(d, "root_link"))   # 置き場そのものがリンク＝その先が置き場
            self.assertTrue(pr._under(os.path.join(d, "root_link", "a", "b", "f"), os.path.join(d, "root_link")))


class AgyMemoTest(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root = os.path.join(d.name, "agy")
        self.out = os.path.join(d.name, "out")
        os.makedirs(os.path.join(self.root, "conversations"))
        self.sdb = os.path.join(self.root, "conversation_summaries.db")
        self.sql("""CREATE TABLE conversation_summaries (conversation_id text, title text, step_count integer, last_modified_time text,
                    status text, parent_conversation_id text, nesting_depth integer, not_fully_idle numeric, killed numeric, workspace_uris text)""")
        self.src = pr.AntigravityCards(root=self.root, every=0, days=10 ** 6)
        self.opened = []
        real = pr._agy_db
        p = mock.patch.object(pr, "_agy_db", lambda path: (self.opened.append(os.path.basename(path)), real(path))[1])
        p.start()
        self.addCleanup(p.stop)

    def sql(self, q, *args):
        with closing(sqlite3.connect(self.sdb)) as db, db:
            db.execute(q, args)

    def row(self, sid, title, status="CASCADE_RUN_STATUS_IDLE"):
        self.sql("INSERT INTO conversation_summaries VALUES (?,?,5,'2026-12-20 00:00:00.000000+00:00',?,'',0,0,0,'')", sid, title, status)
        with closing(sqlite3.connect(self.body(sid))) as c, c:
            c.execute("CREATE TABLE steps (idx INTEGER, metadata BLOB)")

    def body(self, sid):
        return os.path.join(self.root, "conversations", sid + ".db")

    def brain(self, sid, text, base=None):
        p = os.path.join(base or os.path.join(self.root, "brain", sid), ".system_generated", "logs", "transcript.jsonl")
        os.makedirs(os.path.dirname(p), exist_ok=True)
        self.put(p, text)
        return p

    @staticmethod
    def put(p, text, mode="w"):
        with open(p, mode, encoding="utf-8") as f:
            f.write(json.dumps({"type": "USER_INPUT", "source": "USER_EXPLICIT", "created_at": "2026-12-20T00:00:00Z", "content": text}) + "\n")

    def calm(self):
        """全部のファイルを静かな（古い）物にする＝覚えてよい。"""
        for d, _, fs in os.walk(self.root):
            for f in fs:
                age(os.path.join(d, f))

    def titles(self):
        return {c["lid"][len("local_"):]: c["title"] for c in self.src.live()}

    def test_quiet_store_opens_nothing_again(self):
        self.row(A, "行の題")
        self.brain(B, "頭の文")
        with closing(sqlite3.connect(self.body(B))) as c, c:
            c.execute("CREATE TABLE steps (idx INTEGER, metadata BLOB)")
        self.calm()
        first = self.src.live()
        self.src.live()   # 作った時刻を読んだ次の回に、db が開けた事を覚える
        self.opened.clear()
        with mock.patch.object(self.src, "_brain_read", side_effect=AssertionError("読み直した")):
            for _ in range(3):
                self.assertEqual(self.src.live(), first)
        self.assertEqual(self.opened, [], "変わっていない間は db を開かない")

    def test_running_conversation_is_opened_every_time(self):
        """動いている会話は書き手が db を排他で押さえ得る＝開けるかを毎回見る（今まで通り）。"""
        self.row(A, "行の題", status=pr.AGY_RUNNING)
        self.calm()
        self.src.live()
        self.src.live()
        self.opened.clear()
        self.src.live()
        self.assertIn(A + ".db", self.opened)

    def test_summary_change_is_seen_at_the_next_look(self):
        self.row(A, "題いち")
        self.calm()
        self.assertEqual(self.titles(), {A: "Antigravity・題いち"})
        size = os.path.getsize(self.sdb)
        self.sql("UPDATE conversation_summaries SET title='題にー'")   # 同じ大きさのまま
        self.assertEqual(os.path.getsize(self.sdb), size)
        self.assertEqual(self.titles(), {A: "Antigravity・題にー"})
        self.sql("UPDATE conversation_summaries SET title='題さん'")   # 続けてすぐ（同じ秒）
        self.assertEqual(self.titles(), {A: "Antigravity・題さん"})

    def test_summary_change_in_wal_by_a_writer_that_stays_open_is_seen(self):
        self.row(A, "題いち")
        with closing(sqlite3.connect(self.sdb)) as w:
            w.execute("PRAGMA journal_mode=WAL")
            w.execute("UPDATE conversation_summaries SET title='題にー'")
            w.commit()
            self.calm()
            self.assertEqual(self.titles(), {A: "Antigravity・題にー"})
            for t in ("題さん", "題よん"):
                w.execute("UPDATE conversation_summaries SET title=?", (t,))
                w.commit()
                self.assertEqual(self.titles(), {A: "Antigravity・" + t})
            w.execute("UPDATE conversation_summaries SET status=?", (pr.AGY_RUNNING,))
            w.commit()
            now = time.time()
            os.utime(self.body(A), (now, now))   # 心拍
            self.assertTrue(self.src.live()[0]["busy"], "動き始めも次の見直しで")

    def test_transcript_changes_are_seen(self):
        p = self.brain(A, "一番目の文")
        with closing(sqlite3.connect(self.body(A))) as c, c:
            c.execute("CREATE TABLE steps (idx INTEGER, metadata BLOB)")
        self.calm()
        self.assertEqual(self.titles(), {A: "Antigravity・一番目の文"})
        self.assertEqual(self.titles(), {A: "Antigravity・一番目の文"})
        size, keep = os.path.getsize(p), os.stat(p).st_mtime_ns
        self.put(p, "二番目の文")   # 同じ大きさ
        self.assertEqual(os.path.getsize(p), size)
        self.assertEqual(self.titles(), {A: "Antigravity・二番目の文"})
        self.calm()
        self.titles()
        self.put(p + ".tmp", "三番目の文")   # 置き換え（大きさも更新時刻も同じ）
        keep = os.stat(p).st_mtime_ns
        os.utime(p + ".tmp", ns=(keep, keep))
        os.replace(p + ".tmp", p)
        self.assertEqual(self.titles(), {A: "Antigravity・三番目の文"})
        self.calm()
        self.titles()
        with open(p, "r+b") as f:   # 切り詰め＝頭の行が壊れた＝カードにしない（今まで通り）
            f.truncate(10)
        self.assertEqual(self.titles(), {})
        self.put(p, "四番目の文")
        self.assertEqual(self.titles(), {A: "Antigravity・四番目の文"})

    def test_body_removed_or_broken_is_seen(self):
        self.row(A, "題いち")
        self.calm()
        self.titles()
        self.titles()
        with open(self.body(A), "r+b") as f:   # 壊れた db＝開けない
            f.write(b"x" * 100)
        self.assertEqual(self.titles(), {}, "開けなくなった db は札から外れる")
        self.sql("DELETE FROM conversation_summaries")
        self.row(B, "題にー")
        self.calm()
        self.assertEqual(set(self.titles()), {B})
        os.remove(self.body(B))
        self.assertEqual(self.titles(), {}, "db が消えた")
        self.titles()
        self.assertEqual([k for k in self.src.memo.got if k[0] == "db"], [], "消えた会話の覚えは残さない")

    def test_transcript_through_a_junction_to_the_outside_is_never_read(self):
        with closing(sqlite3.connect(self.body(A))) as c, c:
            c.execute("CREATE TABLE steps (idx INTEGER, metadata BLOB)")
        self.brain(A, "置き場の外の文", base=self.out)
        os.makedirs(os.path.join(self.root, "brain", A))
        junction(os.path.join(self.out, ".system_generated"), os.path.join(self.root, "brain", A, ".system_generated"))
        for _ in range(3):
            self.assertEqual(self.titles(), {})
        os.rmdir(os.path.join(self.root, "brain", A, ".system_generated")) if sys.platform == "win32" else \
            os.remove(os.path.join(self.root, "brain", A, ".system_generated"))
        self.brain(A, "中の文")
        self.calm()
        self.assertEqual(self.titles(), {A: "Antigravity・中の文"})
        self.titles()
        os.rename(os.path.join(self.root, "brain", A), os.path.join(self.root, "brain", "old"))   # 覚えた後に、よその物へ差し替わった
        os.makedirs(os.path.join(self.root, "brain", A))
        junction(os.path.join(self.out, ".system_generated"), os.path.join(self.root, "brain", A, ".system_generated"))
        self.assertEqual(self.titles(), {})


class OneFindPerLookTest(T.ConvServerBase):
    def test_a_look_at_a_watched_conversation_finds_the_card_once(self):
        c = T.Client(self.srv.port)
        self.addCleanup(c.close)
        self.assertTrue(c.send("watch " + self.A).startswith("ok "))
        self.until(c, lambda x: x.startswith("cmp "))
        self.assertTrue(any(x.startswith("cm ") for x in c.conv))
        self.assertTrue(any(x.startswith("cmt ") for x in c.conv))
        looks, finds = [], []
        find, how = self.srv.cards.find, self.srv._cm_how_of
        with mock.patch.object(self.srv.cards, "find", lambda lid: (finds.append(lid), find(lid))[1]), \
                mock.patch.object(self.srv, "_cm_how_of", lambda card, peek=False: (looks.append(1), how(card, peek))[1]):
            end = time.time() + 2.2
            while time.time() < end:
                c.send("ping")
                time.sleep(0.05)
        self.assertGreaterEqual(len(looks), 3, "0.5 秒ごとの見回りは今まで通り")
        self.assertLessEqual(len(finds), len(looks) + 1, "見回り 1 回で 1 回（＋5 秒ごとの引き直し）")


if __name__ == "__main__":
    unittest.main()
