# -*- coding: utf-8 -*-
"""以前の試験: 手で分けるプロジェクト（caps proj・projects.json・「proj <n> new|ren|up|down|del|move|moveto」「projs get」・
projs begin/end・pj・pjx・pa・projd の行・一覧の件数・日数の上限の外・番号が変わった会話の引き継ぎ・seen と 90 日の捨て・can の語 proj）。
計画の正は（6・7 章）。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_proj"""
import json
import os
import tempfile
import threading
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_cliall as C
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

NOW = 1_800_000_000_000        # 試験の「今」（ms）
DAY = 86400 * 1000


def lid(n):
    return "local_%08x-0000-4000-8000-%012x" % (n, n)


def sid(n):
    return lid(n)[len("local_"):]


def card(n, **kw):
    """sessions_line が読むカードの最小の形（新しい方が n が小さい）。"""
    d = {"lid": lid(n), "title": "会話%d" % n, "cli": [sid(n)], "starred": False, "last": NOW - n * 1000, "busy": False}
    d.update(kw)
    return d


def b(name):
    return pr.proj_b64(name)


def rb(path):
    with open(path, "rb") as f:
        return f.read()


def rt(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


class Clock:
    def __init__(self):
        self.t = NOW / 1000.0

    def wall(self):
        return self.t

    def step(self, days):
        self.t += days * 86400


class StoreBase(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.path = os.path.join(self.dir.name, "pc-remote", "projects.json")
        self.ck = Clock()
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    def store(self):
        return pr.ProjStore(self.path, wall=self.ck.wall)

    def read(self):
        with open(self.path, encoding="utf-8") as f:
            return json.load(f)

    def bads(self):
        """壊れたファイルの控え（projects.json.bad-<日時>）の道の一覧（古い順）。"""
        d = os.path.dirname(self.path)
        return [os.path.join(d, x) for x in sorted(os.listdir(d)) if x.startswith("projects.json.bad")] if os.path.isdir(d) else []

    def raw(self, obj):
        os.makedirs(os.path.dirname(self.path), exist_ok=True)
        with open(self.path, "w", encoding="utf-8", newline="\n") as f:
            f.write(obj if isinstance(obj, str) else json.dumps(obj))


class NameTest(unittest.TestCase):
    """名前の確かめ（スマホの ListGroup.clean と同じ掃除・1〜40 字・制御・書式の字は断る）。"""

    def test_clean_is_a_port_of_listgroup_clean(self):
        self.assertEqual(pr.lg_clean("  Koto  "), "Koto")
        self.assertEqual(pr.lg_clean("a\u200bb\n c "), "ab c", "書式の字（幅のない字）・制御の字を消し、前後の空白を落とす")
        self.assertEqual(pr.lg_clean("x\u2028y\u2029z"), "xyz", "行・段落の区切り")
        self.assertEqual(pr.lg_clean("a\u202eb"), "ab", "向きを変える字（Cf）")
        self.assertEqual(pr.lg_clean("a\u0378b"), "ab", "割り当てのない字")
        self.assertEqual(pr.lg_clean("あいうえお", 3), "あいう", "字数で切る")
        self.assertEqual(pr.lg_clean("𠮷" * 5, 3), "𠮷" * 3, "コードポイントで数える")

    def test_name_rules(self):
        self.assertEqual(pr.proj_name(b("Koto")), "Koto")
        self.assertEqual(pr.proj_name(b("  前後の空白  ")), "前後の空白", "前後の空白は落とす")
        self.assertEqual(pr.proj_name(b("あ" * 40)), "あ" * 40)
        self.assertEqual(pr.proj_name(b("𠮷" * 40)), "𠮷" * 40, "UTF-16 では 80 でも 40 字")
        for bad in ("", "   ", "あ" * 41, "𠮷" * 41, "a\nb", "a\tb", "a\x00b", "a\u200bb", "a\u202eb", "a\u2028b", "a\u0378b", "\x7f"):
            self.assertIsNone(pr.proj_name(b(bad)), repr(bad))
        for tok in ("", "!!!", "a b", "あ", "/w==", "gA", None, 5):   # b64 の形・UTF-8 の外れ
            self.assertIsNone(pr.proj_name(tok), repr(tok))

    def test_same_name_key(self):
        self.assertEqual(pr.proj_key(" ABC "), pr.proj_key("abc"))
        self.assertNotEqual(pr.proj_key("abc"), pr.proj_key("abd"))


class StoreFileTest(StoreBase):
    def test_nothing_is_written_until_something_changes(self):
        s = self.store()
        self.assertTrue(s.ok)
        self.assertFalse(os.path.exists(self.path))
        self.assertEqual((s.ver, s.snapshot()[1:]), (0, ([], {})))

    def test_roundtrip_and_format(self):
        s = self.store()
        w, a = s.new(b("Koto"))
        self.assertEqual(w, "ok")
        self.assertRegex(a, r"^[0-9a-f]{8}$")
        self.assertEqual(s.move(lid(1), a, card(1)), ("ok", a))
        data = self.read()
        self.assertEqual((data["v"], data["ver"]), (1, 2))
        self.assertEqual(data["projects"], [{"id": a, "name": "Koto", "order": 0}])
        self.assertEqual(data["assign"][lid(1)]["p"], a)
        self.assertEqual(data["assign"][lid(1)]["cli"], [sid(1)])
        self.assertIsInstance(data["assign"][lid(1)]["seen"], int)
        s2 = self.store()
        self.assertEqual(s2.snapshot(), s.snapshot(), "起こし直しても残る")
        self.assertEqual(s2.assign, s.assign)
        self.assertEqual(s2.ver, 2)

    def test_write_goes_through_a_temp_file_and_replace(self):
        """一時のファイルへ書いてから置き換える＝置き換えの瞬間、元のファイルはまだ前の全部が読める・一時のファイルは残さない。"""
        s = self.store()
        s.new(b("前"))
        before = rb(self.path)
        seen = []
        real = os.replace

        def spy(src, dst, *a, **k):
            seen.append((src != dst, os.path.dirname(src) == os.path.dirname(dst), rb(dst) == before, json.loads(rt(src))["ver"]))
            return real(src, dst, *a, **k)
        with mock.patch("os.replace", spy):
            s.new(b("後"))
        self.assertEqual(seen, [(True, True, True, 2)])
        self.assertEqual(os.listdir(os.path.dirname(self.path)), ["projects.json"], "一時のファイルを残さない")

    def test_write_failure_keeps_memory_and_the_old_file(self):
        s = self.store()
        s.new(b("前"))
        before = rb(self.path)
        with mock.patch.object(pr, "_write_json", side_effect=OSError("disk")):
            self.assertEqual(s.new(b("後"))[0], "ok")
            self.assertEqual(s.new(b("後2"))[0], "ok")
        self.assertEqual(rb(self.path), before, "書けなかった間は前のファイルのまま")
        self.assertEqual(len(s.projects), 3, "受け口が動いている間は覚えている")
        self.assertEqual(sum("書けない" in x for x in self.lines), 1, "同じ型の失敗は 1 回だけ記録")
        s.new(b("後3"))
        self.assertEqual(len(self.read()["projects"]), 4, "書ける時にまとめて書く")

    def test_corrupt_files_move_to_bad_and_start_empty(self):
        good = {"v": 1, "ver": 3, "projects": [{"id": "aaaaaaaa", "name": "x", "order": 0}], "assign": {}}
        cases = {
            "not json": "{壊れた",
            "list": "[]",
            "empty": "",
            "no v": {"ver": 1, "projects": [], "assign": {}},
            "projects not list": dict(good, projects={}),
            "dup name": dict(good, projects=[{"id": "aaaaaaaa", "name": "x", "order": 0}, {"id": "bbbbbbbb", "name": " X ", "order": 1}]),
            "dup id": dict(good, projects=[{"id": "aaaaaaaa", "name": "x", "order": 0}, {"id": "aaaaaaaa", "name": "y", "order": 1}]),
            "control name": dict(good, projects=[{"id": "aaaaaaaa", "name": "a\nb", "order": 0}]),
            "long name": dict(good, projects=[{"id": "aaaaaaaa", "name": "あ" * 41, "order": 0}]),
            "bool order": dict(good, projects=[{"id": "aaaaaaaa", "name": "x", "order": True}]),
            "dangling assign": dict(good, assign={lid(1): {"p": "zzzzzzzz", "cli": [], "seen": 1}}),
            "bad lid": dict(good, assign={"../x": {"p": "aaaaaaaa", "cli": [], "seen": 1}}),
            "bad cli": dict(good, assign={lid(1): {"p": "aaaaaaaa", "cli": ["a b"], "seen": 1}}),
            "no seen": dict(good, assign={lid(1): {"p": "aaaaaaaa", "cli": []}}),
            "too many projects": dict(good, projects=[{"id": "%08x" % i, "name": "p%d" % i, "order": i} for i in range(pr.PROJ_MAX + 1)]),
            "too many assign": dict(good, assign={lid(i): {"p": "aaaaaaaa", "cli": [], "seen": 1} for i in range(pr.PROJ_ASSIGN_MAX + 1)}),
        }
        for name, obj in cases.items():
            self.raw(obj)
            was = rb(self.path)
            s = self.store()
            self.assertTrue(s.ok, name)
            self.assertEqual((s.ver, s.snapshot()[1:]), (0, ([], {})), name)
            self.assertFalse(os.path.exists(self.path), name)
            self.assertEqual([rb(x) for x in self.bads()], [was], "中身は消さず .bad-<日時> へ移す: " + name)
            self.assertEqual(s.new(b("新しい"))[0], "ok", name)
            self.assertEqual(self.read()["v"], 1)
            os.remove(self.path)
            os.remove(self.bads()[0])
        self.raw(good)
        s = self.store()
        self.assertTrue(s.ok and s.ver == 3 and len(s.projects) == 1, "正しいファイルは読む")

    def test_reading_checks_only_shape_and_length_not_the_unicode_class(self):
        """Python の版で Unicode の分類が替わっても、新しい字を含む名前 1 つでファイル全体が .bad へ移らない。"""
        unassigned = "\u0378"   # 割り当てのない字（Cn）＝lg_clean は消す字
        self.assertEqual(pr.lg_clean("a" + unassigned), "a")
        self.raw({"v": 1, "ver": 4, "projects": [{"id": "aaaaaaaa", "name": "新" + unassigned + "字", "order": 0},
                                                   {"id": "bbbbbbbb", "name": "旗\u200b", "order": 1}], "assign": {}})
        s = self.store()
        self.assertTrue(os.path.exists(self.path), ".bad へ移さない")
        self.assertEqual(self.bads(), [])
        self.assertEqual((s.ver, [v["name"] for _, v in s._sorted()]), (4, ["新" + unassigned + "字", "旗\u200b"]))
        # 形と長さは今まで通り断る（制御の字・行の区切り・前後の空白・長さ）
        good = {"id": "cccccccc", "order": 0}
        for bad in ("a\tb", "a\nb", "a\u2028b", "a\u2029b", " a", "a ", "", "あ" * 41):
            self.raw({"v": 1, "ver": 1, "projects": [dict(good, name=bad)], "assign": {}})
            self.assertEqual(self.store().projects, {}, repr(bad))
            self.assertEqual(len(self.bads()), 1, repr(bad))
            os.remove(self.bads()[0])
        # 新しく作る・名前を変える時の確かめはそのまま
        self.assertIsNone(pr.proj_name(b("a" + unassigned)))
        s2 = self.store()
        self.assertEqual(s2.new(b("a" + unassigned)), ("bad", None))

    def test_unknown_version_is_left_alone_and_unavailable(self):
        body = '{"v":2,"ver":9,"projects":"新しい形","assign":null}'
        self.raw(body)
        s = self.store()
        self.assertFalse(s.ok)
        for call in (lambda: s.new(b("x")), lambda: s.rename("aaaaaaaa", b("x")), lambda: s.shift("aaaaaaaa", 1), lambda: s.delete("aaaaaaaa"),
                     lambda: s.move(lid(1), None, card(1)), lambda: s.moveto(lid(1), b("x"), card(1))):
            self.assertEqual(call(), ("bad", None))
        self.assertFalse(s.carry(lid(1), lid(2)))
        self.assertEqual(s.touch([card(1)], NOW, 1e9), 0)
        self.assertEqual(rt(self.path), body, "触らない（読むだけ・書かない・.bad へも移さない）")
        self.assertEqual(self.bads(), [])
        self.assertEqual(os.listdir(os.path.dirname(self.path)), ["projects.json"])
        self.raw('{"v":0,"ver":0,"projects":[],"assign":{}}')
        self.assertFalse(self.store().ok, "知らない版は 2 に限らない")

    def test_a_transient_read_error_is_not_corruption_and_never_overwrites(self):
        """読む時の一時的な OSError（共有違反・ウイルス対策が掴む等）は壊れたと見ない＝読まない・書かない・proj を言わない・元のファイルはそのまま。"""
        good = {"v": 1, "ver": 3, "projects": [{"id": "aaaaaaaa", "name": "x", "order": 0}], "assign": {}}
        self.raw(good)
        was = rb(self.path)
        with mock.patch("builtins.open", side_effect=PermissionError(13, "共有違反")):
            s = self.store()
        self.assertFalse(s.ok)
        self.assertEqual(rb(self.path), was, "元のファイルは残る")
        self.assertEqual(self.bads(), [])
        for call in (lambda: s.new(b("y")), lambda: s.move(lid(1), None, card(1))):
            self.assertEqual(call(), ("bad", None))
        self.assertEqual(s.touch([card(1)], NOW, 1e9), 0)
        self.assertEqual(rb(self.path), was, "操作しても上書きしない")
        self.assertEqual(os.listdir(os.path.dirname(self.path)), ["projects.json"])
        s2 = self.store()   # 次の起動（読める）では読み直す
        self.assertTrue(s2.ok and s2.ver == 3 and len(s2.projects) == 1)

    def test_a_failed_move_to_bad_keeps_the_file_and_stays_unavailable(self):
        self.raw("{壊れた")
        was = rb(self.path)
        with mock.patch("pc_remote.os.replace", side_effect=PermissionError(13, "共有違反")):
            s = self.store()
        self.assertFalse(s.ok, "移せなかったら空から始めない")
        self.assertEqual(rb(self.path), was)
        self.assertEqual(s.new(b("y")), ("bad", None))
        self.assertEqual(rb(self.path), was, "次の操作で元を空で上書きしない")
        self.assertTrue(any("移せない" in x for x in self.lines))
        s2 = self.store()   # 次の起動で移せれば空から
        self.assertTrue(s2.ok)
        self.assertEqual([rb(x) for x in self.bads()], [was])

    def test_bad_files_are_never_overwritten_and_only_the_newest_are_kept(self):
        bodies = []
        for i in range(pr.PROJ_BAD_KEEP + 2):
            body = "{壊れた%d" % i
            bodies.append(body.encode("utf-8"))
            self.raw(body)
            self.assertTrue(self.store().ok)
            if i < 2:
                self.assertEqual([rb(x) for x in self.bads()], bodies, "同じ秒に壊れても前の控えを上書きしない")
            self.ck.step(0)   # 同じ秒のまま
        self.assertEqual([rb(x) for x in self.bads()], bodies[-pr.PROJ_BAD_KEEP:], "新しい物だけ残す")
        self.ck.step(1)
        self.raw("{別の日")
        self.assertTrue(self.store().ok)
        self.assertEqual(len(self.bads()), pr.PROJ_BAD_KEEP)
        self.assertEqual(rb(self.bads()[-1]), "{別の日".encode("utf-8"))

    def test_logs_never_carry_names(self):
        s = self.store()
        s.new(b("秘密の名前"))
        s._bad("x")
        text = "\n".join(self.lines)
        self.assertNotIn("秘密の名前", text)


class StoreCommandTest(StoreBase):
    def test_new_rename_same_and_limits(self):
        s = self.store()
        w, a = s.new(b("Koto"))
        self.assertEqual(s.new(b(" koto ")), ("same", a), "大文字小文字・前後の空白は区別しない（その番号を返す）")
        self.assertEqual(s.ver, 1, "同じ名前は変えない")
        w, c = s.new(b("つむぎ"))
        self.assertEqual(s.rename(c, b("KOTO")), ("same", a))
        self.assertEqual(s.rename(a, b("KOTO")), ("ok", a), "自分の名前の大文字小文字を替えるのは通る")
        self.assertEqual(s.projects[a]["name"], "KOTO")
        self.assertEqual(s.rename(a, b("KOTO")), ("ok", a))
        self.assertEqual(s.ver, 3, "変わらない名前の変更は版を上げない")
        self.assertEqual(s.rename("deadbeef", b("x")), ("gone", None))
        self.assertEqual(s.rename(a, b("a\nb")), ("bad", None))
        self.assertEqual(s.rename(a, "!!!"), ("bad", None))
        self.assertEqual(s.new("!!!"), ("bad", None))
        self.assertEqual(s.new(b("")), ("bad", None))

    def test_project_limit(self):
        s = self.store()
        for i in range(pr.PROJ_MAX):
            self.assertEqual(s.new(b("p%d" % i))[0], "ok")
        self.assertEqual(s.new(b("あふれ")), ("limit", None))
        self.assertEqual(s.moveto(lid(1), b("あふれ2"), card(1)), ("limit", None))
        self.assertEqual(s.new(b("P0")), ("same", s._by_name("p0")), "上限でも同じ名前は same")
        self.assertEqual(len(self.read()["projects"]), pr.PROJ_MAX)
        self.assertEqual(s.moveto(lid(1), b("p5"), card(1))[0], "ok", "上限でも既にある名前へは入れられる")

    def test_assignment_limit(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.assign = {lid(i): {"p": a, "cli": [], "seen": NOW} for i in range(10, 10 + pr.PROJ_ASSIGN_MAX)}
        ver = s.ver
        self.assertEqual(s.move(lid(1), a, card(1)), ("limit", None))
        self.assertEqual(s.moveto(lid(1), b("A"), card(1)), ("limit", None))
        self.assertEqual(s.new(b("B"), lid(1), card(1)), ("limit", None), "作るのも入れるのもやめる（半端に作らない）")
        self.assertEqual(len(s.projects), 1)
        self.assertEqual(s.move(lid(10), a, card(10)), ("ok", a), "入っている会話の移し替えは上限に関わらない")
        self.assertEqual(s.ver, ver, "どれも版を上げていない")

    def test_order_up_down(self):
        s = self.store()
        ids = [s.new(b(n))[1] for n in "ABC"]
        self.assertEqual([s.projects[i]["order"] for i in ids], [0, 1, 2])
        self.assertEqual(s.shift(ids[2], -1), ("ok", ids[2]))
        self.assertEqual([k for k, _ in s._sorted()], [ids[0], ids[2], ids[1]])
        v = s.ver
        self.assertEqual(s.shift(ids[0], -1), ("ok", ids[0]), "端なら何もしない")
        self.assertEqual(s.shift(ids[1], 1), ("ok", ids[1]))
        self.assertEqual(s.ver, v, "何も変わらなければ版は上がらない")
        self.assertEqual(s.shift(ids[0], 1), ("ok", ids[0]))
        self.assertEqual([k for k, _ in s._sorted()], [ids[2], ids[0], ids[1]])
        self.assertEqual(s.shift("deadbeef", 1), ("gone", None))
        ops = s.log[-1][1]
        self.assertEqual([o[0] for o in ops], ["pj", "pj"], "入れ替えた 2 つの順だけ送る")
        # 順が重なっている（手で書き換えた）ファイルは位置で振り直す
        s.projects[ids[0]]["order"] = s.projects[ids[1]]["order"]
        self.assertEqual(s.shift(ids[1], -1)[0], "ok")
        self.assertEqual(sorted(v["order"] for v in s.projects.values()), [0, 1, 2])

    def test_two_connections_pressing_at_once_do_not_break_the_order(self):
        s = self.store()
        ids = [s.new(b(n))[1] for n in "ABCD"]
        out = []

        def press(i, step):
            for _ in range(20):
                out.append(s.shift(ids[i], step)[0])
        ts = [threading.Thread(target=press, args=(i, st)) for i, st in ((0, 1), (3, -1), (1, 1), (2, -1))]
        [t.start() for t in ts]
        [t.join() for t in ts]
        self.assertEqual(set(out), {"ok"})
        self.assertEqual(sorted(v["order"] for v in s.projects.values()), [0, 1, 2, 3], "順は 0〜3 のまま重ならない")
        self.assertEqual(self.store().snapshot(), s.snapshot())

    def test_move_and_unclassify(self):
        s = self.store()
        _, a = s.new(b("A"))
        _, c = s.new(b("B"))
        v = s.ver
        self.assertEqual(s.move(lid(1), a, None), ("gone", None), "札も割り当てもない会話")
        self.assertEqual(s.move(lid(1), "deadbeef", card(1)), ("gone", None))
        self.assertEqual(s.move(lid(1), a, card(1)), ("ok", a))
        self.assertEqual(s.log[-1], (v + 1, [("pa", lid(1), a)]))
        self.assertEqual(s.move(lid(1), a, card(1)), ("ok", a))
        self.assertEqual(s.ver, v + 1, "同じ所への移しは版を上げない")
        self.assertEqual(s.move(lid(1), c, None), ("ok", c), "入っている会話は札が一覧から消えていても移せる")
        self.assertEqual(s.project_of(lid(1)), c, "会話は 1 つのプロジェクトにだけ入る")
        self.assertEqual(s.move(lid(1), None, None), ("ok", None))
        self.assertIsNone(s.project_of(lid(1)))
        self.assertEqual(s.log[-1][1], [("pa", lid(1), None)])
        v = s.ver
        self.assertEqual(s.move(lid(1), None, card(1)), ("ok", None), "入っていない会話を未分類へ戻すのは何も変えない")
        self.assertEqual(s.ver, v)
        self.assertEqual(s.move(lid(9), None, None), ("gone", None))

    def test_new_with_lid_creates_and_assigns_in_one_version(self):
        s = self.store()
        w, a = s.new(b("Koto"), lid(3), card(3))
        self.assertEqual((w, s.ver, s.project_of(lid(3))), ("ok", 1, a))
        self.assertEqual(s.log[-1], (1, [("pj", a, 0, "Koto"), ("pa", lid(3), a)]))
        self.assertEqual(s.new(b("X"), lid(4), None), ("gone", None), "札が無い会話")
        self.assertEqual(len(s.projects), 1)
        self.assertEqual(s.new(b("koto"), lid(5), card(5)), ("same", a), "同じ名前＝入れない")
        self.assertIsNone(s.project_of(lid(5)))

    def test_moveto_creates_when_missing(self):
        s = self.store()
        w, a = s.moveto(lid(1), b("Koto"), card(1))
        self.assertEqual((w, s.ver), ("ok", 1))
        self.assertEqual(s.log[-1][1], [("pj", a, 0, "Koto"), ("pa", lid(1), a)])
        self.assertEqual(s.moveto(lid(2), b(" KOTO "), card(2)), ("ok", a), "あれば作らず入れる")
        self.assertEqual(len(s.projects), 1)
        self.assertEqual(s.log[-1][1], [("pa", lid(2), a)])
        self.assertEqual(s.moveto(lid(3), b("a\nb"), card(3)), ("bad", None))
        self.assertEqual(s.moveto(lid(4), b("Y"), None), ("gone", None))
        self.assertEqual(len(s.projects), 1, "断った時は作らない")

    def test_delete_returns_conversations_to_unclassified(self):
        s = self.store()
        _, a = s.new(b("A"))
        _, c = s.new(b("B"))
        s.move(lid(1), a, card(1))
        s.move(lid(2), a, card(2))
        s.move(lid(3), c, card(3))
        v = s.ver
        self.assertEqual(s.delete("deadbeef"), ("gone", None))
        self.assertEqual(s.delete(a), ("ok", a))
        self.assertEqual(s.ver, v + 1)
        self.assertEqual(s.log[-1][1][0], ("pjx", a))
        self.assertEqual(sorted(o[1] for o in s.log[-1][1][1:]), sorted([lid(1), lid(2)]))
        self.assertTrue(all(o[0] == "pa" and o[2] is None for o in s.log[-1][1][1:]))
        self.assertEqual(s.snapshot()[2], {lid(3): c})
        self.assertEqual(self.read()["assign"].keys(), {lid(3)})

    def test_every_change_bumps_the_version_by_exactly_one_and_diffs_follow(self):
        s = self.store()
        self.assertEqual(s.diff_since(0), [])
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1))
        s.rename(a, b("A2"))
        s.delete(a)
        self.assertEqual(s.ver, 4)
        d = s.diff_since(1)
        self.assertEqual([v for v, _ in d], [2, 3, 4])
        self.assertEqual(s.diff_since(4), [])
        self.assertEqual([v for v, _ in s.diff_since(0)], [1, 2, 3, 4])
        self.assertIsNone(s.diff_since(5), "版が先（受け口が戻った）なら全部送り直す")
        for i in range(pr.PROJ_LOG_KEEP + 5):
            s.rename(s.new(b("n%d" % i))[1], b("m%d" % i))
        self.assertIsNone(s.diff_since(0), "控えが切れたら全部送り直す")
        self.assertIsNotNone(s.diff_since(s.ver - 3))
        s2 = self.store()
        self.assertEqual(s2.ver, s.ver, "版は起こし直しても戻らない")
        self.assertIsNone(s2.diff_since(s.ver - 1), "控えは覚えない＝起こし直した後は全部送り直す")


class CarryOverTest(StoreBase):
    def test_inherits_by_overlapping_cli(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1, cli=["S1", "S2"]))
        v = s.ver
        # Claude のアプリのカードをしまうと CLI のカード（別の番号・cli が重なる）が出る
        n = s.touch([card(2, cli=["S2"])], NOW, 1000.0)
        self.assertEqual((n, s.project_of(lid(2)), s.ver), (1, a, v + 1))
        self.assertEqual(s.log[-1][1], [("pa", lid(2), a)])
        self.assertEqual(s.assign[lid(2)]["cli"], ["S2"])
        self.assertEqual(s.touch([card(2, cli=["S2"])], NOW, 2000.0), 0, "2 回目は何も変えない")
        self.assertEqual(s.ver, v + 1)
        self.assertEqual(self.store().project_of(lid(2)), a, "書いてある")

    def test_unarchive_keeps_the_original_record(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1, cli=["S1"]))
        s.touch([card(2, cli=["S1"])], NOW, 1.0)
        s.touch([card(1, cli=["S1"])], NOW, 10.0)   # 戻すと元のカード（自分の割り当てがある）
        self.assertEqual((s.project_of(lid(1)), s.project_of(lid(2))), (a, a))

    def test_does_not_override_or_inherit_without_overlap(self):
        s = self.store()
        _, a = s.new(b("A"))
        _, c = s.new(b("B"))
        s.move(lid(1), a, card(1, cli=["S1"]))
        s.move(lid(2), c, card(2, cli=["S2"]))
        s.touch([card(3, cli=["S3"]), card(4, cli=[]), card(5)], NOW, 1.0)
        self.assertEqual((s.project_of(lid(3)), s.project_of(lid(4)), s.project_of(lid(5))), (None, None, None))
        s.touch([card(2, cli=["S1", "S2"])], NOW, 10.0)
        self.assertEqual(s.project_of(lid(2)), c, "自分の割り当てがある札は引き継ぎで替えない")

    def test_newest_seen_wins_when_cli_overlaps_two_records(self):
        s = self.store()
        _, a = s.new(b("A"))
        _, c = s.new(b("B"))
        s.move(lid(1), a, card(1, cli=["S1"]))
        s.move(lid(2), c, card(2, cli=["S2"]))
        s.assign[lid(1)]["seen"] = NOW - 5 * DAY
        s.touch([card(3, cli=["S1", "S2"])], NOW, 1.0)
        self.assertEqual(s.project_of(lid(3)), c)

    def test_explicit_move_follows_the_same_conversation(self):
        """同じ会話の別の番号の割り当ては一緒に動く・外す時も一緒に（戻した時に前の番号の割り当てが生き返らない）。"""
        s = self.store()
        _, a = s.new(b("A"))
        _, c = s.new(b("B"))
        s.move(lid(1), a, card(1, cli=["S1"]))
        s.touch([card(2, cli=["S1"])], NOW, 1.0)
        s.move(lid(2), c, card(2, cli=["S1"]))
        self.assertEqual((s.project_of(lid(1)), s.project_of(lid(2))), (c, c))
        s.move(lid(2), None, card(2, cli=["S1"]))
        self.assertEqual(s.snapshot()[2], {}, "外すと別の番号の割り当ても外れる＝引き継ぎで戻ってこない")
        s.touch([card(2, cli=["S1"])], NOW, 100.0)
        self.assertEqual(s.snapshot()[2], {})

    def test_respects_assignment_limit(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1, cli=["S1"]))
        s.assign.update({lid(i): {"p": a, "cli": [], "seen": NOW} for i in range(100, 100 + pr.PROJ_ASSIGN_MAX - 1)})
        self.assertEqual(len(s.assign), pr.PROJ_ASSIGN_MAX)
        self.assertEqual(s.touch([card(2, cli=["S1"])], NOW, 1.0), 0)
        self.assertIsNone(s.project_of(lid(2)))

    def test_copy_carries_the_assignment(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1))
        v = s.ver
        self.assertTrue(s.carry(lid(1), lid(7), [sid(7)]))
        self.assertEqual((s.project_of(lid(7)), s.ver, s.assign[lid(7)]["cli"]), (a, v + 1, [sid(7)]))
        self.assertEqual(s.log[-1][1], [("pa", lid(7), a)])
        self.assertFalse(s.carry(lid(1), lid(7)), "写しが入っていれば何もしない")
        self.assertFalse(s.carry(lid(9), lid(8)), "元が入っていなければ何もしない")
        self.assertIsNone(s.project_of(lid(8)))
        self.assertEqual(s.project_of(lid(1)), a, "元の割り当ては残る")

    def test_resume_copy_path_carries_or_skips(self):
        """_cli_resume_for が語 copy を返す時: 写しの番号が引ければ割り当てを写し、引けなければ写さない（記録に 1 行）。"""
        s = self.store()
        _, a = s.new(b("A"))
        src = "6" * 8 + "-0000-4000-8000-000000000006"
        src_lid = "local_" + src
        s.move(src_lid, a, card(6, lid=src_lid, cli=[src]))
        work = os.path.join(self.dir.name, "作業")
        os.makedirs(work)
        copy_sid = "90a26749-0000-4000-8000-000000000001"
        finds = []

        def make(find):
            fake = types.SimpleNamespace(
                cli_bg_lock=threading.Lock(), _strict_now=lambda: False, proj=s, clisay=types.SimpleNamespace(drop=lambda x: None),
                cliall=types.SimpleNamespace(status=lambda x: (True, None), find_short=find, expect=lambda *a: None),
                agents=types.SimpleNamespace(exe=lambda k: "claude"), cli_bg_launch=lambda argv, cwd: (0, "backgrounded · 90a26749 · x\n"),
                csaid=[], _recent_write=lambda p: False)
            fake._csaid_put = lambda dev, l, word: fake.csaid.append((dev, l, word))
            fake._proj_ok = lambda: True
            fake._proj_carry = lambda l, short: pr.Server._proj_carry(fake, l, short)
            return fake
        fake = make(lambda short: finds.append(short) or copy_sid)
        pr.Server._cli_resume_for(fake, "x7pro", src_lid, src, "続きを", work, "題")
        self.assertEqual(fake.csaid, [("x7pro", src_lid, "copy")], "訳 copy は番号を引く間待たない")
        end = time.time() + 3
        while time.time() < end and s.project_of("local_" + copy_sid) is None:
            time.sleep(0.02)
        self.assertEqual(finds, ["90a26749"])
        self.assertEqual(s.project_of("local_" + copy_sid), a, "写しにも同じ割り当て")
        self.assertEqual(s.project_of(src_lid), a)
        # 引けない時（find_short が None）は写さない
        s.delete(a)
        _, a2 = s.new(b("B"))
        s.move(src_lid, a2, card(6, lid=src_lid, cli=[src]))
        fake = make(lambda short: None)
        pr.Server._cli_resume_for(fake, "x7pro", src_lid, src, "続きを", work, "題")
        end = time.time() + 2
        while time.time() < end and not any("写しの番号が引けない" in x for x in self.lines):
            time.sleep(0.02)
        self.assertTrue(any("写しの番号が引けない" in x for x in self.lines))
        self.assertEqual(s.snapshot()[2], {src_lid: a2})
        # 元がプロジェクトに入っていなければ探しにも行かない
        s.move(src_lid, None, None)
        fake = make(lambda short: self.fail("探さない"))
        pr.Server._cli_resume_for(fake, "x7pro", src_lid, src, "続きを", work, "題")
        self.assertEqual(fake.csaid[-1][2], "copy")


class PinTest(StoreBase):
    """ピン留め＝番号の決まった 1 つの群。"""
    L1, L2 = "local_00000000-0000-4000-8000-0000000000a1", "local_00000000-0000-4000-8000-0000000000a2"

    def test_pin_and_unpin_goes_back(self):
        s = self.store()
        _, a = s.new(b("仕事"), self.L1, {"cli": []})
        self.assertEqual(s.pin(self.L1, True, {"cli": []}), ("ok", "pin"))
        self.assertEqual([x[0] for x in s.snapshot()[1]], ["pin", a], "ピン留めはいつも一番上")
        s = self.store()   # 起こし直しても戻り先を覚えている
        self.assertEqual(s.pin(self.L1, False), ("ok", a))
        self.assertNotIn("pin", s.projects, "空になった群は消える")
        self.assertEqual(s.pin(self.L2, True, {"cli": []}), ("ok", "pin"))
        self.assertEqual(s.pin(self.L2, False), ("ok", None), "元が未分類なら未分類へ")
        ver = s.ver
        self.assertEqual(s.pin(self.L2, False, {"cli": []}), ("ok", None))
        self.assertEqual(s.ver, ver, "変わらない頼みは版を上げない")
        self.assertEqual(s.pin(self.L2, True), ("gone", None), "札の無い会話")

    def test_moving_out_or_losing_the_old_project_forgets_the_way_back(self):
        s = self.store()
        _, a = s.new(b("仕事"), self.L1, {"cli": []})
        _, c = s.new(b("別"))
        s.pin(self.L1, True)
        s.move(self.L1, c)
        self.assertNotIn("back", s.assign[self.L1])
        self.assertNotIn("pin", s.projects)
        s.pin(self.L1, True)
        s.delete(c)
        self.assertEqual(s.pin(self.L1, False), ("ok", None), "戻り先が消えていれば未分類へ")
        s.move(self.L1, a, {"cli": []})
        s.pin(self.L1, True)
        s.delete("pin")
        self.assertEqual(s.project_of(self.L1), a, "ピン留めの群を消したら元のプロジェクトへ")

    def test_the_hand_made_group_of_that_name_becomes_the_pin_group(self):
        self.raw({"v": 1, "ver": 7, "projects": [{"id": "aaaaaaaa", "name": "仕事", "order": 0}, {"id": "bbbbbbbb", "name": "ピン留め", "order": 1}],
                  "assign": {self.L1: {"p": "bbbbbbbb", "cli": [], "seen": 5}, self.L2: {"p": "aaaaaaaa", "cli": [], "seen": 5}}})
        s = self.store()
        self.assertEqual((s.project_of(self.L1), s.project_of(self.L2)), ("pin", "aaaaaaaa"))
        self.assertEqual([x[0] for x in s.snapshot()[1]], ["pin", "aaaaaaaa"])
        self.assertEqual(self.store().ver, s.ver, "移すのは 1 回だけ")
        # 名前で入れる古い端末・アーカイブからの戻しも同じ群へ
        self.assertEqual(s.moveto(self.L2, b("ピン留め")), ("ok", "pin"))
        self.assertEqual(s.rename("pin", b("x")), ("bad", None))
        self.assertEqual(s.rename("aaaaaaaa", b("ピン留め")), ("bad", None))

    def test_swap_moves_the_place(self):
        s = self.store()
        _, a = s.new(b("仕事"), self.L1, {"cli": []})
        s.pin(self.L1, True)
        self.assertTrue(s.swap(self.L1, self.L2, ["x"]))
        self.assertIsNone(s.project_of(self.L1))
        self.assertEqual(s.pin(self.L2, False), ("ok", a), "戻り先も移る")
        self.assertFalse(s.swap(self.L1, self.L2), "旧が入っていない")

    def test_parse(self):
        self.assertEqual(pr.check_args("proj", ["3", "pin", self.L1]), (3, "pin", self.L1))
        self.assertEqual(pr.check_args("proj", ["3", "unpin", self.L1]), (3, "unpin", self.L1))
        with self.assertRaises(pr.Bad):
            pr.check_args("proj", ["3", "pin", "x"])


class SwapServerTest(unittest.TestCase):
    """同じ名前の新しい会話ができて旧が止まったら場所を入れ替える。"""
    OLD, NEW, OTH = ("0000000%d-0000-4000-8000-000000000001" % i for i in (1, 2, 3))

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.srv = types.SimpleNamespace()
        self.run = {self.NEW: {"started": 9990000}}
        self.srv._swap_wait, self.srv._swap_lock = {}, threading.Lock()
        self.srv.cliall = types.SimpleNamespace(got_at=1.0, run_fail=0, run_now=lambda: dict(self.run))
        self.proj = self.srv.proj = pr.ProjStore(os.path.join(self.dir.name, "projects.json"))
        self.arch = self.srv.arch = pr.ArchStore(os.path.join(self.dir.name, "archived.json"))
        self.srv._arch_ok = lambda: True
        _, self.pid = self.proj.new(b("仕事"), "local_" + self.OLD, {"cli": [self.OLD]})
        self.cards = [self.card(self.OLD), self.card(self.NEW)]

    def card(self, sid, name="⌨️ 開発", cwd="C:/w", **kw):
        return dict({"lid": "local_" + sid, "cliall": True, "rawname": name, "cwd": cwd, "cli": [sid], "last": 10000000, "created": 99999999}, **kw)   # 止まったカードの created は当てにならない（本物で確かめた）

    def go(self, *at):
        for t in at:
            pr.Server._proj_swap(self.srv, self.cards, t)
        return self.proj.project_of("local_" + self.OLD), self.proj.project_of("local_" + self.NEW)

    def test_swaps_after_the_old_one_has_stopped_for_a_while(self):
        self.assertEqual(self.go(0.0, 30.0), (self.pid, None), "すぐには替えない（起こし直しかもしれない）")
        self.assertEqual(self.go(61.0), (None, self.pid))
        self.assertIn("local_" + self.OLD, self.arch.lids(), "旧はアーカイブ（戻せる）")

    def test_the_wait_starts_over_when_the_old_one_comes_back(self):
        self.go(0.0)
        self.run[self.OLD] = {}
        self.go(30.0)
        del self.run[self.OLD]
        self.assertEqual(self.go(70.0), (self.pid, None))
        self.assertEqual(self.go(131.0), (None, self.pid))

    def test_the_wait_starts_over_when_the_new_one_changes(self):
        self.go(0.0)
        self.cards[1], self.run = self.card(self.OTH), {self.OTH: {"started": 9995000}}
        self.go(55.0, 70.0)
        self.assertIsNone(self.proj.project_of("local_" + self.OTH), "相手が替わったら計り直す")
        self.go(116.0)
        self.assertEqual(self.proj.project_of("local_" + self.OTH), self.pid)
        self.assertFalse(self.srv._swap_lock.locked())

    def test_does_nothing_when_it_is_not_clearly_a_handoff(self):
        keep = (self.pid, None)
        self.cards[1] = self.card(self.NEW, name="別の名前")
        self.assertEqual(self.go(0.0, 100.0), keep, "名前が違う")
        self.cards[1] = self.card(self.NEW, cwd="C:/other")
        self.assertEqual(self.go(200.0, 300.0), keep, "作業フォルダが違う")
        self.cards[1] = self.card(self.NEW)
        self.run[self.NEW] = {"started": 500}
        self.assertEqual(self.go(310.0, 390.0), keep, "ずっと前からある会話へは移さない")
        self.run[self.NEW] = {"started": 9990000}
        self.cards = [self.card(self.OLD, cwd=""), self.card(self.NEW, cwd="")]
        self.assertEqual(self.go(391.0, 470.0), keep, "作業フォルダが分からない")
        self.cards = [self.card(self.OLD), self.card(self.NEW)]
        self.cards.append(self.card(self.OTH))
        self.run[self.OTH] = {"started": 9995000}
        self.assertEqual(self.go(480.0, 550.0), keep, "同じ名前で動いている会話が 2 本＝どちらか分からない")
        self.cards.pop()
        self.srv.cliall.run_fail = 1
        self.assertEqual(self.go(600.0, 700.0), keep, "動いているか分からない")
        self.srv.cliall.run_fail = 0
        self.proj.new(b("別"), "local_" + self.NEW, {"cli": [self.NEW]})
        self.go(800.0, 900.0)
        self.assertEqual(self.proj.project_of("local_" + self.OLD), self.pid, "新しい会話を手でもう入れていれば触らない")


class PruneTest(StoreBase):
    def test_seen_is_written_at_most_once_a_day_per_conversation(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1))
        saves = []
        real = s._save
        s._save = lambda: saves.append(1) or real()
        t0 = s.assign[lid(1)]["seen"]
        for i, hours in enumerate((1, 12, 23)):
            self.assertEqual(s.touch([card(1)], t0 + hours * 3600 * 1000, 100.0 * (i + 1)), 0)
        self.assertEqual((saves, s.assign[lid(1)]["seen"]), ([], t0), "1 日たたないうちは書かない")
        s.touch([card(1)], t0 + DAY, 1000.0)
        self.assertEqual((len(saves), s.assign[lid(1)]["seen"]), (1, t0 + DAY))
        s.touch([card(1)], t0 + DAY + 3600 * 1000, 2000.0)
        self.assertEqual(len(saves), 1)
        self.assertEqual(self.read()["assign"][lid(1)]["seen"], t0 + DAY)

    def test_touch_is_thinned(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1))
        t0 = s.assign[lid(1)]["seen"]
        self.assertEqual(s.touch([card(1)], t0 + 2 * DAY, 1.0), 0)
        self.assertEqual(s.assign[lid(1)]["seen"], t0 + 2 * DAY)
        self.assertEqual(s.touch([card(1)], t0 + 5 * DAY, 1.0 + pr.PROJ_TOUCH_S - 0.1), 0)
        self.assertEqual(s.assign[lid(1)]["seen"], t0 + 2 * DAY, "PROJ_TOUCH_S の内は見直さない")
        s.touch([card(1)], t0 + 5 * DAY, 1.0 + pr.PROJ_TOUCH_S + 0.1)
        self.assertEqual(s.assign[lid(1)]["seen"], t0 + 5 * DAY)

    def test_ninety_days_unseen_is_dropped_only_after_a_list_was_read(self):
        s = self.store()
        _, a = s.new(b("A"))
        for n in (1, 2, 3):
            s.move(lid(n), a, card(n))
        old = s.assign[lid(1)]["seen"]
        s.assign[lid(1)]["seen"] = old - 91 * DAY   # 見えない
        s.assign[lid(2)]["seen"] = old - 89 * DAY   # 89 日（まだ）
        s.assign[lid(3)]["seen"] = old - 200 * DAY   # 古いが今は見えている
        s._save()
        # 読み込み・命令・書き込みでは捨てない（一覧が 1 度も読めていない）
        s2 = self.store()
        s2.new(b("B"))
        s2.rename(a, b("A2"))
        self.assertFalse(s2.listed)
        self.assertEqual(set(s2.assign), {lid(1), lid(2), lid(3)}, "一覧が読めるまでは捨てない")
        self.assertEqual(set(self.store().assign), {lid(1), lid(2), lid(3)})
        # 一覧が読めた回（見えているカードの seen は先に新しくなる）
        s2.touch([card(3)], old, 5.0)
        self.assertTrue(s2.listed)
        self.assertEqual(set(s2.assign), {lid(2), lid(3)}, "91 日見えない割り当てだけ捨てる・見えている会話は古くても残る")
        self.assertEqual(set(self.read()["assign"]), {lid(2), lid(3)})
        self.assertEqual(s2.assign[lid(3)]["seen"], old, "見えた日で seen を新しく")
        self.assertEqual(len(s2.projects), 2, "プロジェクトは捨てない")
        self.assertTrue(any("捨てた" in x for x in self.lines))
        self.assertFalse(any("会話%d" % n in x for n in (1, 2, 3) for x in self.lines))

    def test_dropped_assignment_makes_no_version_bump(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1))
        s.assign[lid(1)]["seen"] -= 120 * DAY
        v = s.ver
        s.touch([card(2)], NOW, 5.0)
        self.assertEqual((s.ver, s.assign), (v, {}), "見えない割り当ては一覧のどの接続にも居ない＝差の行は要らない")

    def test_nothing_is_dropped_before_the_card_sources_have_read_or_while_cards_are_empty(self):
        s = self.store()
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1))
        s.assign[lid(1)]["seen"] -= 120 * DAY
        s.touch([card(2)], NOW, 1.0, ready=False)   # カードの源の初回の読みがまだ（途中のカード）
        self.assertEqual((s.listed, set(s.assign)), (False, {lid(1)}), "読みが済むまでは一覧が読めた事にしない・捨てない")
        s.touch([], NOW, 10.0)   # カードが空（読めていない・失敗）
        self.assertEqual((s.listed, set(s.assign)), (False, {lid(1)}), "札が空の間は捨てない")
        self.assertTrue(rt(self.path).count(lid(1)) == 1)
        s.touch([card(2)], NOW, 20.0)
        self.assertEqual((s.listed, set(s.assign)), (True, set()), "読みが済み札がある回から捨てる")
        # 一度読めた後にカードが空の回は、また捨てない
        s.move(lid(3), a, card(3))
        s.assign[lid(3)]["seen"] -= 120 * DAY
        s.touch([], NOW, 30.0)
        self.assertEqual(set(s.assign), {lid(3)})


# ---- 一覧の件数・日数の上限の外

def run_list(cards, v2=11, keep=None, **kw):
    picked = []
    line = pr.sessions_line(cards, [], NOW, v2=v2, picked=picked, keep=keep, **kw)
    return [c["lid"] for c in picked], line


class ListCapTest(unittest.TestCase):
    def test_claude_group_cap_and_keep(self):
        cards = [card(n) for n in range(1, 41)]
        base, _ = run_list(cards)
        self.assertEqual(len(base), pr.CONV_LIST)
        keep = {lid(35), lid(38)}
        got, line = run_list(cards, keep=keep)
        self.assertEqual(len(got), pr.CONV_LIST + 2, "入れた古い会話は数に入れず足す")
        self.assertTrue(keep <= set(got) and set(base) <= set(got))
        self.assertEqual([x.split(",")[0] for x in line.split(" ")[1:]], got, "一覧の行と picked は同じ並び（新しい順）")
        self.assertEqual(got, sorted(got, key=lambda l: int(l[6:14], 16)), "新しい順（n が小さい順）")

    def test_assigned_cards_never_use_the_slots_of_the_unassigned(self):
        cards = [card(n) for n in range(1, 41)]
        base, _ = run_list(cards)
        got, _ = run_list(cards, keep={lid(1), lid(2)})
        self.assertEqual(len(got), pr.CONV_LIST + 2, "入れた会話は枠を使わない＝入れていない会話は今まで通り 24 本（入れた新しい会話の分だけ後ろへ押し出さない）")
        self.assertEqual(got, [lid(n) for n in range(1, 27)])
        self.assertTrue(set(base) <= set(got))

    def test_native_group_cap_and_keep(self):
        cards = [card(n, src="codex", ro=True, file="x") for n in range(1, 21)]
        base, _ = run_list(cards)
        self.assertEqual(len(base), pr.NATIVE_LIST)
        got, _ = run_list(cards, keep={lid(19)})
        self.assertEqual(len(got), pr.NATIVE_LIST + 1)
        self.assertIn(lid(19), got)
        cards = [card(n, src="gemini", ro=True, file="x") for n in range(1, 21)]
        self.assertIn(lid(20), run_list(cards, keep={lid(20)})[0], "Antigravity も")

    def test_cli_all_group_cap_and_keep(self):
        cards = [card(n, cliall=True, ro=True, run=False) for n in range(1, 31)]
        base, _ = run_list(cards)
        self.assertEqual(len(base), pr.CLI_ALL_LIST)
        got, _ = run_list(cards, keep={lid(29), lid(30)})
        self.assertEqual(len(got), pr.CLI_ALL_LIST + 2)
        self.assertTrue({lid(29), lid(30)} <= set(got))

    def test_sessions_max_trimming_and_keep(self):
        busy = [card(n, busy=True) for n in range(1, 81)]   # 動いているカードは件数の外＝SESSIONS_MAX で切られる
        old = [card(n) for n in range(100, 112)]
        got, _ = run_list(busy + old)
        self.assertEqual(len(got), pr.SESSIONS_MAX)
        keep = {lid(n) for n in range(100, 106)}
        got, _ = run_list(busy + old, keep=keep)
        self.assertEqual(len(got), pr.SESSIONS_MAX + 6, "入れた会話は SESSIONS_MAX の外")
        self.assertTrue(keep <= set(got))

    def test_extra_limit_is_200_newest_first_busy_first(self):
        cards = [card(n) for n in range(1, 401)]
        keep = {lid(n) for n in range(100, 400)}   # 300 本入れた
        got, _ = run_list(cards, keep=keep)
        extra = [x for x in got if x in keep]
        self.assertEqual(len(extra), pr.PROJ_EXTRA_MAX)
        self.assertEqual(len(got), pr.CONV_LIST + pr.PROJ_EXTRA_MAX)
        self.assertEqual(sorted(int(x[6:14], 16) for x in extra), list(range(100, 100 + pr.PROJ_EXTRA_MAX)), "新しい方から 200 本")
        cards2 = cards[:] + [card(1000, busy=True)]
        keep2 = keep | {lid(1000)}
        got2, _ = run_list(cards2, keep=keep2)
        self.assertIn(lid(1000), got2, "動いている札は先に入る（古くても）")
        self.assertEqual(len([x for x in got2 if x in keep2]), pr.PROJ_EXTRA_MAX)

    def test_keep_is_ignored_for_old_phones_and_mixed_groups(self):
        cards = [card(n) for n in range(1, 41)]
        for v2 in (False, 1, 2, 3):
            got, _ = run_list(cards, v2=v2, keep={lid(39)})
            self.assertEqual(len(got), pr.CONV_LIST, "sessions 4 より前の電話は今まで通り（上限を越えると一覧ごと捨てられる）")
            self.assertNotIn(lid(39), got)
        mixed = [card(1), card(2, src="codex", ro=True, file="x"), card(3, cliall=True, ro=True), card(4, agent="gcli", live=True, tid=sid(4))]
        got, _ = run_list(mixed, v2=7, keep={lid(4)})
        self.assertNotIn(lid(4), got, "その電話に並べない種類の札（sessions 8 より前の Antigravity CLI）は入れていても並べない")
        got, _ = run_list(mixed, v2=8, keep={lid(4)})
        self.assertIn(lid(4), got)
        flags = {}
        run_list(mixed, v2=11, keep={lid(2), lid(3)}, flags_out=flags)
        self.assertEqual(set(flags), {lid(n) for n in (1, 2, 3, 4)}, "足した札にも印（flags_out）が付く")

    def test_cli_all_pick_keep_exempts_the_day_cap(self):
        old = card(1, cliall=True, run=False, last=NOW - 40 * DAY)
        new = card(2, cliall=True, run=False, last=NOW - 1000)
        app = card(3)
        self.assertEqual([c["lid"] for c in pr.cli_all_pick([old, new, app], 7, NOW)], [lid(2), lid(3)])
        self.assertEqual([c["lid"] for c in pr.cli_all_pick([old, new, app], 7, NOW, keep={lid(1)})], [lid(1), lid(2), lid(3)])
        self.assertEqual([c["lid"] for c in pr.cli_all_pick([old, new, app], 0, NOW, keep={lid(1)})], [lid(1), lid(3)], "0 日（動いている物だけ）でも入れた会話は残る")
        self.assertEqual([c["lid"] for c in pr.cli_all_pick([old, new, app], 0, NOW, keep=None)], [lid(3)])


# ---- サーバーの往復

class StubCards:
    ready = True

    def __init__(self):
        self.cards = []

    def live(self):
        return sorted(self.cards, key=lambda c: (-c["last"], c["lid"]))

    def find(self, l):
        return next((c for c in self.cards if c["lid"] == l), None)


class ProjServerBase(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.stub = StubCards()
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)
        for name, val in (("CONV_LIST_S", 0.1), ("PROJ_TOUCH_S", 0.0)):
            p = mock.patch.object(pr, name, val)
            p.start()
            self.addCleanup(p.stop)
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY, "f7": T.OTHER}, idle=3.0, cards=self.stub, conv_root=self.dir.name)
        self.store = self.srv.proj = pr.ProjStore(os.path.join(self.dir.name, "projects.json"))
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)
        self.clients = []

    def client(self, other=False, proj=True, sessions="11"):
        c = T.Client(self.srv.port, key=T.OTHER, dev="f7") if other else T.Client(self.srv.port)
        self.clients.append(c)
        self.addCleanup(c.close)
        c.send("ping")
        if sessions:
            self.assertTrue(c.send("sessions " + sessions).startswith("ok "))
        if proj:
            self.assertTrue(c.send("proj 1").startswith("ok "))
        return c

    def lines_of(self, c, *prefix):
        return [x for x in getattr(c, "proj_in", []) if x.startswith(prefix or ("",))]

    def wait(self, c, cond, sec=3.0):
        end = time.time() + sec
        while time.time() < end:
            c.send("ping")
            got = [x for x in getattr(c, "proj_in", []) if cond(x)]
            if got:
                return got[-1]
            time.sleep(0.03)
        self.fail("来ない（%r）" % (getattr(c, "proj_in", None),))

    def settle(self, c, sec=0.6):
        end = time.time() + sec
        while time.time() < end:
            c.send("ping")
            time.sleep(0.03)

    def sessions_lids(self, c):
        end = time.time() + 3
        last = None
        while time.time() < end:
            c.send("ping")
            ss = [x for x in getattr(c, "conv", []) if x.startswith("sessions ")]
            if ss and ss[-1] != last:
                last = ss[-1]
                break
            time.sleep(0.03)
        return [x.split(",")[0] for x in (last or "sessions -").split(" ")[1:]] if last else []

    def wait_list(self, c, cond, sec=3.0):
        """最新の sessions の行の会話の番号が cond を満たすまで待ち、その並びを返す。"""
        end = time.time() + sec
        got = []
        while time.time() < end:
            c.send("ping")
            ss = [x for x in getattr(c, "conv", []) if x.startswith("sessions ")]
            got = [x.split(",")[0] for x in ss[-1].split(" ")[1:]] if ss and ss[-1] != "sessions -" else []
            if cond(got):
                return got
            time.sleep(0.03)
        self.fail("一覧が合わない（%r）" % (got,))

    def cmd(self, c, n, rest):
        r = c.send("proj %d %s" % (n, rest))
        self.assertTrue(r.startswith("ok "), r)
        return self.wait(c, lambda x: x.startswith("projd %d " % n))

    @staticmethod
    def parse_pj(line):
        p = line.split(" ")
        return {"id": p[1], "order": int(p[2]), "name": T.unb64(p[3]), "ver": int(p[4]) if len(p) > 4 else None}


class ProjWireTest(ProjServerBase):
    def test_caps_word(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertRegex(c.caps + " ", r" proj ")
        c.close()
        for name, val in (("None", None), ("unknown version", "v2")):
            if val == "v2":
                path = os.path.join(self.dir.name, "v2.json")
                with open(path, "w", encoding="utf-8") as f:
                    f.write('{"v":2}')
                self.srv.proj = pr.ProjStore(path)
                self.assertFalse(self.srv.proj.ok)
            else:
                self.srv.proj = None
            c = T.Client(self.srv.port)
            c.send("ping")
            self.assertNotRegex(c.caps + " ", r" proj ", name)
            c.close()

    def test_full_send_on_connect_has_pa_only_for_the_conversations_in_the_list(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        _, p2 = st.new(b("つむぎ"))
        for n in (1, 2, 3):
            self.stub.cards.append(card(n))
        st.move(lid(1), p1, card(1))
        st.move(lid(2), p2, card(2))
        st.move(lid(99), p1, card(99))   # 一覧に出ていない会話
        c = self.client(sessions="11", proj=False)
        self.sessions_lids(c)
        self.assertTrue(c.send("proj 1").startswith("ok "))
        self.wait(c, lambda x: x.startswith("projs end"))
        got = self.lines_of(c)
        self.assertEqual(got[0], "projs begin %d" % st.ver)
        self.assertEqual(got[-1], "projs end %d" % st.ver)
        self.assertEqual([self.parse_pj(x)["name"] for x in got if x.startswith("pj ")], ["Koto", "つむぎ"])
        self.assertTrue(all(self.parse_pj(x)["ver"] is None for x in got if x.startswith("pj ")), "全部の送りの pj に版は付けない")
        self.assertEqual(sorted(x for x in got if x.startswith("pa ")), sorted(["pa %s %s" % (lid(1), p1), "pa %s %s" % (lid(2), p2)]),
                         "pa は一覧に出している会話の割り当てだけ（入れていない会話・一覧に無い会話は送らない）")
        self.assertEqual(got.index("projs end %d" % st.ver), len(got) - 1)
        self.assertTrue(all(len(x) <= 6000 for x in got))
        self.assertEqual(self.parse_pj(got[1])["order"], 0)

    def test_proj_before_sessions_sends_pa_with_the_list(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        self.stub.cards += [card(1), card(2)]
        st.move(lid(2), p1, card(2))
        c = self.client(sessions=None)
        self.wait(c, lambda x: x.startswith("projs end"))
        self.assertEqual(self.lines_of(c, "pa "), [], "一覧がまだ無い＝割り当ての行は一覧と一緒に")
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertEqual(self.wait(c, lambda x: x.startswith("pa ")), "pa %s %s" % (lid(2), p1))
        self.assertEqual(self.parse_pj_count(c), 1, "pj は 1 回だけ")

    def parse_pj_count(self, c):
        return len(self.lines_of(c, "pj "))

    def test_no_lines_without_opt_in_and_nothing_extra_in_the_list(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        for n in range(1, 41):
            self.stub.cards.append(card(n))
        st.move(lid(40), p1, card(40))
        old = self.client(proj=False)
        self.assertEqual(len(self.sessions_lids(old)), pr.CONV_LIST)
        self.cmd(self.client(other=True), 1, "new %s" % b("別"))
        self.settle(old)
        self.assertEqual(self.lines_of(old), [], "proj 1 を言わない接続には何も送らない")
        self.assertEqual(old.send("proj 0").split(" ")[0], "ok")
        self.assertEqual(len(self.sessions_lids(old)), pr.CONV_LIST, "言わない接続の一覧は今まで通り（件数の上限の外を足さない）")

    def test_cap_bypass_over_the_wire_and_go_back_when_unassigned(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        for n in range(1, 41):
            self.stub.cards.append(card(n))
        for n in (38, 39, 40):
            st.move(lid(n), p1, card(n))
        c = self.client()
        end = time.time() + 3
        got = []
        while time.time() < end and len(got) != pr.CONV_LIST + 3:
            c.send("ping")
            ss = [x for x in getattr(c, "conv", []) if x.startswith("sessions ")]
            got = [x.split(",")[0] for x in ss[-1].split(" ")[1:]] if ss else []
            time.sleep(0.03)
        self.assertEqual(len(got), pr.CONV_LIST + 3)
        self.assertTrue({lid(38), lid(39), lid(40)} <= set(got), "古くてもプロジェクトの中に出る")
        self.wait(c, lambda x: x.startswith("pa %s " % lid(40)))
        self.assertEqual(sorted(x for x in self.lines_of(c, "pa ")), sorted("pa %s %s" % (lid(n), p1) for n in (38, 39, 40)))
        r = self.cmd(c, 5, "move %s -" % lid(40))
        self.assertEqual(r, "projd 5 ok")
        self.wait(c, lambda x: x == "pa %s - %d" % (lid(40), st.ver))
        end = time.time() + 3
        while time.time() < end and len(got) != pr.CONV_LIST + 2:
            c.send("ping")
            ss = [x for x in getattr(c, "conv", []) if x.startswith("sessions ")]
            got = [x.split(",")[0] for x in ss[-1].split(" ")[1:]]
            time.sleep(0.03)
        self.assertNotIn(lid(40), got, "未分類へ戻すと上限の外から外れる")

    def test_commands_and_replies(self):
        st = self.store
        self.stub.cards += [card(1), card(2)]
        c = self.client()
        self.wait(c, lambda x: x.startswith("projs end"))
        n0 = len(self.lines_of(c))
        # new
        r = self.cmd(c, 1, "new %s" % b("Koto"))
        pid = r.split(" ")[3]
        self.assertEqual(r, "projd 1 ok %s" % pid)
        allp = self.lines_of(c)[n0:]
        self.assertEqual(allp[0], "pj %s 0 %s 1" % (pid, b("Koto")), "差の pj は版つき・projd より前")
        self.assertEqual(allp[-1], r)
        # same
        self.assertEqual(self.cmd(c, 2, "new %s" % b(" koto ")), "projd 2 same %s" % pid)
        # new with lid -> creates and assigns, one version
        r = self.cmd(c, 3, "new %s %s" % (b("つむぎ"), lid(1)))
        pid2 = r.split(" ")[3]
        self.assertEqual(st.ver, 2)
        self.assertEqual(self.lines_of(c)[-3:-1], ["pj %s 1 %s 2" % (pid2, b("つむぎ")), "pa %s %s 2" % (lid(1), pid2)])
        # ren
        self.assertEqual(self.cmd(c, 4, "ren %s %s" % (pid, b("Tact2"))), "projd 4 ok %s" % pid)
        self.assertIn("pj %s 0 %s 3" % (pid, b("Tact2")), self.lines_of(c))
        self.assertEqual(self.cmd(c, 5, "ren %s %s" % (pid, b("つむぎ"))), "projd 5 same %s" % pid2)
        # move / moveto
        self.assertEqual(self.cmd(c, 6, "move %s %s" % (lid(2), pid)), "projd 6 ok %s" % pid)
        self.assertIn("pa %s %s 4" % (lid(2), pid), self.lines_of(c))
        self.assertEqual(self.cmd(c, 7, "moveto %s %s" % (lid(2), b("新しい群"))).split(" ")[:3], ["projd", "7", "ok"])
        # up / down
        self.assertEqual(self.cmd(c, 8, "up %s" % pid2), "projd 8 ok %s" % pid2)
        self.assertEqual(self.cmd(c, 9, "down %s" % pid2), "projd 9 ok %s" % pid2)
        # del
        v = st.ver
        self.assertEqual(self.cmd(c, 10, "del %s" % pid2), "projd 10 ok %s" % pid2)
        self.assertIn("pjx %s %d" % (pid2, v + 1), self.lines_of(c))
        self.assertIn("pa %s - %d" % (lid(1), v + 1), self.lines_of(c), "中の会話は未分類へ戻る（pa -）")
        self.assertIsNone(st.project_of(lid(1)))
        # versions rise one by one and every line is signed (T.Client checks the signature) and short
        vers = []
        for x in self.lines_of(c):
            p = x.split(" ")
            if (p[0], len(p)) in (("pj", 5), ("pjx", 3), ("pa", 4)):
                vers.append(int(p[-1]))
        self.assertEqual(vers, sorted(vers))
        self.assertEqual(sorted(set(vers)), list(range(1, st.ver + 1)), "版は 1 つずつ上がり、飛ばない")
        self.assertTrue(all(len(x) <= 6000 for x in self.lines_of(c)))

    def test_error_words_and_the_connection_survives(self):
        self.stub.cards += [card(1)]
        c = self.client()
        self.assertEqual(self.cmd(c, 1, "new !!!"), "projd 1 bad")
        self.assertEqual(self.cmd(c, 2, "new %s" % b("a\nb")), "projd 2 bad")
        self.assertEqual(self.cmd(c, 3, "new %s" % b("あ" * 41)), "projd 3 bad")
        self.assertEqual(self.cmd(c, 4, "ren deadbeef %s" % b("x")), "projd 4 gone")
        self.assertEqual(self.cmd(c, 5, "up deadbeef"), "projd 5 gone")
        self.assertEqual(self.cmd(c, 6, "down deadbeef"), "projd 6 gone")
        self.assertEqual(self.cmd(c, 7, "del deadbeef"), "projd 7 gone")
        self.assertEqual(self.cmd(c, 8, "move %s deadbeef" % lid(1)), "projd 8 gone")
        self.assertEqual(self.cmd(c, 9, "move %s -" % lid(77)), "projd 9 gone", "札の無い会話")
        self.assertEqual(self.cmd(c, 10, "new %s %s" % (b("X"), lid(77))), "projd 10 gone")
        self.assertEqual(self.cmd(c, 11, "moveto %s %s" % (lid(77), b("X"))), "projd 11 gone")
        self.assertEqual(self.cmd(c, 12, "moveto %s !!!" % lid(1)), "projd 12 bad")
        self.assertEqual(self.store.ver, 0, "断った命令は何も変えない")
        for i in range(pr.PROJ_MAX):
            self.store.new(b("p%d" % i))
        self.assertEqual(self.cmd(c, 13, "new %s" % b("あふれ")), "projd 13 limit")
        # 形の外は今まで通り接続ごと断る
        c2 = T.Client(self.srv.port)
        self.assertTrue(c2.send("ping").startswith("ok "))
        self.assertTrue(c2.send("proj 1 new").startswith("ng") or c2.closed_soon(1.0))
        c2.close()

    def test_old_receiver_words_do_not_exist_without_the_store(self):
        self.srv.proj = None
        c = self.client()
        self.settle(c, 0.4)
        self.assertEqual(self.lines_of(c), [], "ProjStore が無ければ proj 1 を言っても何も来ない")
        r = self.cmd(c, 1, "new %s" % b("x"))
        self.assertEqual(r, "projd 1 bad")
        self.assertEqual(self.cmd(c, 2, "move %s -" % lid(1)), "projd 2 bad")

    def test_unknown_version_file_is_never_touched_over_the_wire(self):
        path = os.path.join(self.dir.name, "v2.json")
        with open(path, "w", encoding="utf-8") as f:
            f.write('{"v":2}')
        self.srv.proj = pr.ProjStore(path)
        c = self.client()
        self.assertEqual(self.cmd(c, 1, "new %s" % b("x")), "projd 1 bad")
        self.settle(c, 0.4)
        self.assertEqual(self.lines_of(c, "pj ", "projs "), [])
        self.assertEqual(rt(path), '{"v":2}')

    def test_two_connections_see_each_others_changes_quickly(self):
        st = self.store
        self.stub.cards += [card(1), card(2)]
        a = self.client()
        b2 = self.client(other=True)
        self.wait(a, lambda x: x.startswith("projs end"))
        self.wait(b2, lambda x: x.startswith("projs end"))
        t0 = time.time()
        r = self.cmd(a, 1, "new %s" % b("Koto"))
        pid = r.split(" ")[3]
        got = self.wait(b2, lambda x: x.startswith("pj "))
        self.assertLess(time.time() - t0, 1.0, "同じ網の内で 1 秒以内（見回りの 2 秒を待たない）")
        self.assertEqual(got, "pj %s 0 %s 1" % (pid, b("Koto")))
        self.assertEqual(self.cmd(b2, 1, "move %s %s" % (lid(2), pid)), "projd 1 ok %s" % pid)
        t0 = time.time()
        self.assertEqual(self.wait(a, lambda x: x.startswith("pa ")), "pa %s %s 2" % (lid(2), pid))
        self.assertLess(time.time() - t0, 1.0)
        self.assertEqual(self.cmd(a, 2, "up %s" % pid), "projd 2 ok %s" % pid)
        self.assertEqual(st.ver, 2, "並べ替えで変わらなければ版は上がらない")
        # 同時に押しても壊れない
        r = self.cmd(a, 3, "new %s" % b("B"))
        pid_b = r.split(" ")[3]
        errs = []

        def press(c, n0, verb):
            try:
                for i in range(6):
                    c.send("proj %d %s %s" % (n0 + i, verb, pid_b))
            except Exception as e:   # noqa: BLE001
                errs.append(e)
        ts = [threading.Thread(target=press, args=(a, 100, "up")), threading.Thread(target=press, args=(b2, 200, "down"))]
        [t.start() for t in ts]
        [t.join() for t in ts]
        self.assertEqual(errs, [])
        self.assertEqual(sorted(v["order"] for v in st.projects.values()), [0, 1])
        self.settle(a)
        self.settle(b2)
        # どちらの端末も同じ最後の並びを読める
        def last_order(c):
            m = {}
            for x in self.lines_of(c, "pj "):
                p = self.parse_pj(x)
                m[p["id"]] = p["order"]
            return m
        self.assertEqual(last_order(a), last_order(b2))
        self.assertEqual(last_order(a), {k: v["order"] for k, v in st.projects.items()})

    def test_projs_get_resends_everything(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        self.stub.cards += [card(1)]
        st.move(lid(1), p1, card(1))
        c = self.client()
        self.wait(c, lambda x: x.startswith("pa "))
        n = len(self.lines_of(c, "projs begin"))
        self.assertTrue(c.send("projs get").startswith("ok "))
        end = time.time() + 3
        while time.time() < end and len(self.lines_of(c, "projs end")) < n + 1:
            c.send("ping")
            time.sleep(0.03)
        again = self.lines_of(c)
        i = len(again) - 1 - again[::-1].index("projs begin %d" % st.ver)
        self.assertEqual(again[i:], ["projs begin %d" % st.ver, "pj %s 0 %s" % (p1, b("Koto")), "pa %s %s" % (lid(1), p1), "projs end %d" % st.ver],
                         "つなぎ直しと同じ全部（一覧に出している会話の pa つき）")
        c2 = self.client(proj=False)
        self.assertTrue(c2.send("projs get").startswith("ok "))
        self.settle(c2, 0.3)
        self.assertEqual(self.lines_of(c2), [], "proj 1 を言わない接続へは送らない")

    def test_version_gap_falls_back_to_a_full_send(self):
        """接続が追いつけない（控えが切れた）時は差ではなく全部を送り直す。"""
        st = self.store
        self.stub.cards += [card(1)]
        c = self.client()
        self.wait(c, lambda x: x.startswith("projs end"))
        n = len(self.lines_of(c, "projs begin"))
        with st.lock:   # 接続の見回りが割り込まない間に、控えより多く変える
            for i in range(pr.PROJ_LOG_KEEP + 3):
                st.new(b("x%d" % i))
        end = time.time() + 3
        while time.time() < end and len(self.lines_of(c, "projs begin")) < n + 1:
            c.send("ping")
            time.sleep(0.03)
        self.assertEqual(len(self.lines_of(c, "projs begin")), n + 1)
        got = self.lines_of(c)
        tail = got[got.index("projs begin %d" % st.ver):]
        self.assertEqual(len([x for x in tail if x.startswith("pj ")]), pr.PROJ_LOG_KEEP + 3)

    def test_a_change_made_while_not_listed_arrives_with_the_list(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        c = self.client()
        self.wait(c, lambda x: x.startswith("projs end"))
        st.move(lid(5), p1, card(5))   # 一覧に無い会話の割り当て
        self.assertEqual(self.wait(c, lambda x: x.startswith("pa ")), "pa %s %s 2" % (lid(5), p1),
                         "その版の行が 1 本も無くなる版は、一覧に無い会話の pa も版つきで送る（版が飛ばない）")
        self.stub.cards.append(card(5))   # 一覧に新しく出る
        self.assertEqual(self.wait(c, lambda x: x.startswith("pa ") and x == "pa %s %s" % (lid(5), p1)), "pa %s %s" % (lid(5), p1),
                         "新しく出た会話の pa は一覧と一緒（版なし＝一覧に無い間の pa は覚えにしない）")

    def test_versions_never_skip_on_one_connection_when_a_version_has_only_unlisted_assignments(self):
        """一覧に無い会話の pa だけの版でも、その接続へ版つきの行が届く＝次の差の行で端末が版の飛びと見て全部を取り直さない
        （_put が同じ会話の別の番号を一緒に動かす版・touch の引き継ぎの版・未分類へ戻す版も同じ）。"""
        st = self.store
        _, p1 = st.new(b("Koto"))
        self.stub.cards.append(card(1))
        c = self.client()
        self.wait(c, lambda x: x.startswith("projs end"))
        first = st.ver
        st.move(lid(5), p1, card(5))                                # 一覧に無い会話
        _, p2 = st.new(b("つむぎ"))                                 # 行が届く版
        st.move(lid(8), p1, card(8, cli=["S8"]))                    # 一覧に無い
        st.move(lid(9), p2, card(9, cli=["S8"]))                    # 同じ会話の別の番号＝lid 8 も一緒に動く（pa が 2 本の版）
        st.touch([card(10, cli=["S8"])], NOW, time.monotonic())     # 番号が変わった会話の引き継ぎ（lid 10 は一覧に無い）
        st.move(lid(5), None, None)                                 # 未分類へ戻す
        last = st.ver
        self.assertEqual(last, first + 6)
        self.wait(c, lambda x: x.split(" ")[-1] == str(last) and x.split(" ")[0] in ("pa", "pj", "pjx"))
        self.settle(c, 0.4)
        got = self.lines_of(c)
        vers = []
        for x in got[got.index("projs end %d" % first) + 1:]:
            p = x.split(" ")
            if (p[0] == "pj" and len(p) == 5) or (p[0] == "pa" and len(p) == 4) or (p[0] == "pjx" and len(p) == 3):
                vers.append(int(p[-1]))
        self.assertEqual(sorted(set(vers)), list(range(first + 1, last + 1)), "どの版も届く（飛びが無い）")
        self.assertEqual(len(self.lines_of(c, "projs begin")), 1, "全部の取り直しは起きない")
        self.assertIn("pa %s %s %d" % (lid(8), p2, first + 4), got, "前に知らせた会話（lid 8）が移る行は同じ版で届く")
        # lid 9 はこの接続へ 1 度も知らせていない一覧外の会話＝lid 8 の行がある版では絞る（一覧に出た時に版なしで送る）
        self.assertNotIn("pa %s %s %d" % (lid(9), p2, first + 4), got)

    def test_a_removal_reaches_an_unlisted_card_the_phone_was_told_about(self):
        """軽-2: 一覧に無い会話 X へ送った「pa X p」は、後の版で外れる時（同じ番号の会話 Y を未分類へ戻して X も一緒に外れる版）も、
        Y の行があるからと絞って落とさず「pa X - 版」を送る＝端末が X を p に出し続けない。"""
        st = self.store
        _, p1 = st.new(b("Koto"))
        self.stub.cards.append(card(1, cli=["S5"]))   # Y（一覧にある）
        c = self.client()
        self.wait(c, lambda x: x.startswith("projs end"))
        st.move(lid(5), p1, card(5, cli=["S5"]))      # X（この接続の一覧に無い）だけの版
        self.wait(c, lambda x: x == "pa %s %s 2" % (lid(5), p1))
        # Y（同じ cli の番号の会話）は、サーバーの見直し（touch）の引き継ぎで同じプロジェクトに入る
        self.wait(c, lambda x: x.startswith("pa %s %s " % (lid(1), p1)))
        st.move(lid(1), None, None)                   # Y を戻す＝[pa Y -, pa X -]
        ver = st.ver
        self.wait(c, lambda x: x == "pa %s - %d" % (lid(1), ver))
        self.settle(c, 0.4)
        self.assertIn("pa %s - %d" % (lid(5), ver), self.lines_of(c), "X の外れも届く")
        self.stub.cards.append(card(5, cli=["S5"]))   # X が一覧に出る
        self.settle(c, 0.5)
        last = [x for x in self.lines_of(c) if x.startswith("pa %s " % lid(5))][-1]
        self.assertEqual(last.split(" ")[2], "-", "最後の X の割り当ては外れ")
        self.assertEqual(len(self.lines_of(c, "projs begin")), 1)

    def test_a_move_to_another_project_reaches_an_unlisted_card_the_phone_was_told_about(self):
        """軽-2 の続き: 外れだけでなく、別のプロジェクトへ移る版（同じ番号の会話 Y を移して X も一緒に移る）でも「pa X q 版」を送る。"""
        st = self.store
        _, p1 = st.new(b("Koto"))
        _, p2 = st.new(b("Camera"))
        self.stub.cards.append(card(1, cli=["S5"]))   # Y（一覧にある）
        c = self.client()
        self.wait(c, lambda x: x.startswith("projs end"))
        st.move(lid(5), p1, card(5, cli=["S5"]))      # X（この接続の一覧に無い）だけの版
        self.wait(c, lambda x: x.startswith("pa %s %s " % (lid(5), p1)))
        self.wait(c, lambda x: x.startswith("pa %s %s " % (lid(1), p1)))
        st.move(lid(1), p2, card(1, cli=["S5"]))      # Y を p2 へ＝X も一緒に移る
        ver = st.ver
        self.wait(c, lambda x: x == "pa %s %s %d" % (lid(1), p2, ver))
        self.settle(c, 0.4)
        last = [x for x in self.lines_of(c) if x.startswith("pa %s " % lid(5))][-1]
        self.assertEqual(st.project_of(lid(5)), p2, "受け口では X も p2 へ移った")
        self.assertEqual(last.split(" ")[2], p2, "端末に届いた X の最後の割り当ても p2")
        self.assertEqual(len(self.lines_of(c, "projs begin")), 1)

    def test_an_assignment_changed_on_the_other_connection_reaches_only_listed_cards(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        self.stub.cards += [card(1)]
        st.move(lid(88), p1, card(88))   # 一覧に無い会話（この接続へは 1 度も送っていない）
        a = self.client()
        b2 = self.client(other=True)
        self.wait(a, lambda x: x.startswith("projs end"))
        self.wait(b2, lambda x: x.startswith("projs end"))
        st.move(lid(1), p1, card(1))
        self.wait(a, lambda x: x.startswith("pa %s" % lid(1)))
        self.wait(b2, lambda x: x.startswith("pa %s" % lid(1)))
        with st.lock:   # 1 つの版に、一覧に出ている会話と出ていない会話の pa を一緒に（pjx＋pa 2 本）
            ver = st.ver
            st.delete(p1)
        self.wait(a, lambda x: x == "pa %s - %d" % (lid(1), ver + 1))
        self.wait(b2, lambda x: x == "pa %s - %d" % (lid(1), ver + 1))
        self.settle(a)
        self.assertEqual(self.lines_of(a, "pa %s - " % lid(88)), [], "ほかの行が届く版では、一覧に無い会話の pa は送らない")

    def test_cap_bypass_is_per_connection_and_old_connection_unaffected_by_other(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        for n in range(1, 41):
            self.stub.cards.append(card(n))
        st.move(lid(40), p1, card(40))
        new = self.client()
        old = self.client(other=True, proj=False)
        self.wait(new, lambda x: x.startswith("pa %s " % lid(40)))
        self.assertIn(lid(40), self.wait_list(new, lambda g: lid(40) in g))
        self.assertNotIn(lid(40), self.wait_list(old, lambda g: len(g) > 0))

    def test_inherit_reaches_connections_when_the_card_number_changes(self):
        """Claude のアプリのカードをしまうと CLI のカード（別の番号・cli が重なる）が出る＝同じプロジェクトで出て、全接続へ pa が届く。"""
        st = self.store
        _, p1 = st.new(b("Koto"))
        self.stub.cards += [card(1, cli=["S1"])]
        st.move(lid(1), p1, card(1, cli=["S1"]))
        c = self.client()
        self.wait(c, lambda x: x.startswith("pa %s" % lid(1)))
        self.stub.cards[:] = [card(2, cli=["S1"], cliall=True, ro=True)]   # しまった・CLI のカードとして出る
        got = self.wait(c, lambda x: x.startswith("pa %s" % lid(2)))
        self.assertEqual(got, "pa %s %s %d" % (lid(2), p1, st.ver))
        self.assertEqual(st.project_of(lid(2)), p1)
        self.stub.cards[:] = [card(1, cli=["S1"])]   # 戻した
        self.assertEqual(st.project_of(lid(1)), p1)

    def test_day_cap_does_not_hide_an_assigned_old_cli_card(self):
        st = self.store
        _, p1 = st.new(b("Koto"))
        old = card(1, cliall=True, ro=True, run=False, last=int(time.time() * 1000) - 40 * DAY)
        self.stub.cards += [old, card(2)]
        st.move(lid(1), p1, old)
        self.srv.cliall = object()   # CLI の会話の担当があるサーバー（日数の絞りが動く）
        self.addCleanup(setattr, self.srv, "cliall", None)
        c = self.client()
        self.wait_list(c, lambda g: lid(1) in g)   # 日数の外でもプロジェクトの中に出る
        o = self.client(other=True, proj=False)
        self.assertNotIn(lid(1), self.sessions_lids(o))

    def test_every_line_is_signed_and_no_name_in_the_log(self):
        c = self.client()
        self.stub.cards += [card(1)]
        self.cmd(c, 1, "new %s" % b("秘密の名前"))
        self.cmd(c, 2, "ren %s %s" % (self.lines_of(c, "pj ")[0].split(" ")[1], b("秘密の名前2")))
        self.assertFalse(any("秘密" in x for x in self.lines), "記録（ログ）にプロジェクトの名前を書かない")
        self.assertTrue(any("プロジェクト:" in x for x in self.lines))
        self.assertFalse(any(lid(1) in x for x in self.lines if x.startswith("プロジェクト")))

    def test_can_word_proj_goes_to_every_listed_card_when_the_receiver_says_proj(self):
        self.stub.cards += [card(1), card(2, src="codex", ro=True, file="x"), card(3, cliall=True, ro=True)]
        flags = {}
        pr.sessions_line(self.stub.cards, [], NOW, v2=11, flags_out=flags, bmark=False)
        for cd in self.stub.cards:
            self.assertIn("proj", self.srv._can_words(cd, flags[cd["lid"]]), cd["lid"])
        self.srv.proj = None
        for cd in self.stub.cards:
            self.assertNotIn("proj", self.srv._can_words(cd, flags[cd["lid"]]))
        self.assertEqual(pr.can_line("local_x", {"proj", "send"}), "can local_x send,proj")


class ParseTest(unittest.TestCase):
    def test_check_args(self):
        L, N, P = lid(1), b("Koto"), "0123abcd"
        self.assertEqual(pr.check_args("proj", ["1"]), (True,))
        self.assertEqual(pr.check_args("proj", ["0"]), (False,))
        self.assertEqual(pr.check_args("proj", ["7", "new", N]), (7, "new", N, None))
        self.assertEqual(pr.check_args("proj", ["7", "new", N, L]), (7, "new", N, L))
        self.assertEqual(pr.check_args("proj", ["7", "ren", P, N]), (7, "ren", P, N))
        for v in ("up", "down", "del"):
            self.assertEqual(pr.check_args("proj", ["7", v, P]), (7, v, P))
        self.assertEqual(pr.check_args("proj", ["7", "move", L, P]), (7, "move", L, P))
        self.assertEqual(pr.check_args("proj", ["7", "move", L, "-"]), (7, "move", L, None))
        self.assertEqual(pr.check_args("proj", ["7", "moveto", L, N]), (7, "moveto", L, N))
        self.assertEqual(pr.check_args("projs", ["get"]), ())
        for cmd, a in (("proj", []), ("proj", ["2"]), ("proj", ["x", "new", N]), ("proj", ["1234567890", "new", N]), ("proj", ["7", "new"]),
                       ("proj", ["7", "new", N, "lid"]), ("proj", ["7", "new", N, L, "x"]), ("proj", ["7", "ren", P]), ("proj", ["7", "up"]),
                       ("proj", ["7", "up", "a b"]), ("proj", ["7", "up", P, P]), ("proj", ["7", "move", "-", P]), ("proj", ["7", "move", L]),
                       ("proj", ["7", "moveto", L, ""]), ("proj", ["7", "nosuch", P]), ("proj", ["7", "up", "あ"]), ("projs", []), ("projs", ["x"]),
                       ("projs", ["get", "x"])):
            with self.assertRaises(pr.Bad, msg=(cmd, a)):
                pr.check_args(cmd, a)

    def test_bad_name_tokens_are_parsed_and_judged_by_the_receiver(self):
        for tok in ("!!!", "a" * 1200, "%%%"):
            got = pr.check_args("proj", ["1", "new", tok])
            self.assertEqual(got[:3], (1, "new", tok))
        with self.assertRaises(pr.Bad):
            pr.check_args("proj", ["1", "new", "a" * 1201])

    def test_line_lengths_stay_short(self):
        name = "𠮷" * 40
        self.assertLess(len(pr.proj_pj("0123abcd", 99, name, 1234567)), 400)
        self.assertLess(len(pr.proj_pa(lid(1), "0123abcd", 1234567)), 200)
        self.assertLess(len(pr.proj_pjx("0123abcd", 1234567)), 100)
        self.assertEqual(pr.proj_pa(lid(1), None), "pa %s -" % lid(1))
        self.assertEqual(pr.proj_pj("0123abcd", 2, "Koto"), "pj 0123abcd 2 S290bw")

    def test_words_are_listed(self):
        self.assertEqual(pr.PROJ_WORDS, ("ok", "same", "limit", "gone", "bad"))
        self.assertEqual((pr.PROJ_MAX, pr.PROJ_ASSIGN_MAX, pr.PROJ_NAME_MAX, pr.PROJ_EXTRA_MAX), (100, 5000, 40, 200))


# ---- 段1.5: カードの源（CLI の会話・Codex・Antigravity・エージェントの会話）は、入れた会話をウィンドウ（日数・件数）の外でも残す

def sid_n(n, head="aaaaaaaa"):
    return "%s-0000-4000-8000-%012x" % (head, n)


class PinStoreTest(StoreBase):
    def test_pins_follow_every_change_without_the_lock(self):
        s = self.store()
        self.assertEqual(s.pins(), frozenset())
        _, a = s.new(b("A"))
        s.move(lid(1), a, card(1))
        s.move(lid(2), a, card(2))
        self.assertEqual(s.pins(), frozenset({lid(1), lid(2)}))
        s.move(lid(1), None, None)
        self.assertEqual(s.pins(), frozenset({lid(2)}))
        s.delete(a)
        self.assertEqual(s.pins(), frozenset())
        _, a = s.new(b("B"))
        s.carry(lid(9), lid(8))   # 元が無い＝何も起きない
        s.move(lid(3), a, card(3, cli=["S3"]))
        s.touch([card(4, cli=["S3"])], NOW, 1.0)
        self.assertEqual(s.pins(), frozenset({lid(3), lid(4)}), "引き継ぎ")
        self.assertEqual(self.store().pins(), frozenset({lid(3), lid(4)}), "読み込み")
        s.assign[lid(3)]["seen"] -= 120 * DAY
        s.touch([card(4, cli=["S3"])], NOW, 100.0)
        self.assertEqual(s.pins(), frozenset({lid(4)}), "捨てた時")
        # 錠を持たれていても読める（源の見直しを止めない）
        done = []
        with s.lock:
            th = threading.Thread(target=lambda: done.append(s.pins()), daemon=True)
            th.start()
            th.join(2)
            self.assertFalse(th.is_alive(), "pins は錠を取らない")
        self.assertEqual(done, [frozenset({lid(4)})])

    def test_unknown_version_has_no_pins(self):
        self.raw('{"v":2}')
        self.assertEqual(self.store().pins(), frozenset())

    def test_pin_of_is_safe(self):
        self.assertEqual(pr.pin_of(types.SimpleNamespace()), frozenset())
        self.assertEqual(pr.pin_of(types.SimpleNamespace(pin=None)), frozenset())
        self.assertEqual(pr.pin_of(types.SimpleNamespace(pin=lambda: {"x"})), {"x"})

        def boom():
            raise RuntimeError("x")
        self.assertEqual(pr.pin_of(types.SimpleNamespace(pin=boom)), frozenset(), "失敗は空（窓の外を残さないだけ）")


class CliPinTest(C.CliAllBase):
    """CLI の会話（CliAllCards）: 30 日・48 本のウィンドウの外の入れた会話が残る。"""

    def conv(self, n, age):
        return self.put(sid_n(n, "bbbbbbbb"), [T.conv_line("user", "発言%d" % n, entrypoint="cli", cwd="C:\\w")], age=age)

    def cl(self, n):
        return "local_" + sid_n(n, "bbbbbbbb")

    def live(self, pin=None, **kw):
        c = self.cards(**kw)
        c.pin = (lambda: frozenset(pin)) if pin is not None else None
        return sorted(x["lid"] for x in c.live())

    def test_old_assigned_record_appears_and_unassigned_old_one_does_not(self):
        self.conv(1, 100)
        self.conv(2, 40 * 86400)   # 30 日のウィンドウの外・入れた
        self.conv(3, 41 * 86400)   # ウィンドウの外・入れていない
        self.assertEqual(self.live(), [self.cl(1)])
        self.assertEqual(self.live(pin=[]), [self.cl(1)])
        self.assertEqual(self.live(pin=[self.cl(2)]), sorted([self.cl(1), self.cl(2)]))
        self.assertEqual(self.live(pin=[self.cl(2), "local_" + sid_n(77)]), sorted([self.cl(1), self.cl(2)]), "記録の無い番号は何も出さない")

    def test_assigned_beyond_keep_do_not_use_the_keep_slots(self):
        for n in range(1, 6):
            self.conv(n, 10 + n)
        self.conv(6, 3600)
        self.assertEqual(len(self.live(keep=3)), 3)
        got = self.live(pin=[self.cl(6)], keep=3)
        self.assertEqual(len(got), 4)
        self.assertIn(self.cl(6), got)
        got = self.live(pin=[self.cl(1)], keep=3)
        self.assertEqual(got, sorted(self.cl(n) for n in (1, 2, 3, 4)), "新しい方を入れても、入れていない会話の枠は 3 本のまま")

    def test_extra_cap(self):
        for n in range(1, 8):
            self.conv(n, 40 * 86400 + n * 100)   # 7 本ともウィンドウの外・古い順に n が大きい
        pin = [self.cl(n) for n in range(1, 8)]
        with mock.patch.object(pr, "PROJ_EXTRA_MAX", 3):
            self.assertEqual(self.live(pin=pin), sorted(self.cl(n) for n in (1, 2, 3)), "窓の外へ足すのは新しい方から PROJ_EXTRA_MAX 本")
        self.conv(20, 3600)
        with mock.patch.object(pr, "PROJ_EXTRA_MAX", 2):
            for n in range(21, 26):
                self.conv(n, 60 + n)
            got = self.live(pin=[self.cl(n) for n in range(21, 26)], keep=1)
            self.assertEqual(len(got), 1 + 2, "窓の内で keep を越える入れた会話も PROJ_EXTRA_MAX 本まで")

    def test_works_while_the_store_lock_is_held(self):
        s = pr.ProjStore(os.path.join(self.root, "projects.json"))
        _, a = s.new(b("A"))
        self.conv(2, 40 * 86400)
        s.move(self.cl(2), a, card(2))
        c = self.cards()
        c.pin = s.pins
        out = []
        with s.lock:
            th = threading.Thread(target=lambda: out.append([x["lid"] for x in c.live()]), daemon=True)
            th.start()
            th.join(5)
            self.assertFalse(th.is_alive(), "札の見直しは入れた会話の表の錠を待たない")
        self.assertEqual(out, [[self.cl(2)]])

    def test_failing_pin_does_not_stop_the_scan(self):
        self.conv(1, 100)
        c = self.cards()

        def boom():
            raise RuntimeError("x")
        c.pin = boom
        self.assertEqual([x["lid"] for x in c.live()], [self.cl(1)])


class CodexPinTest(unittest.TestCase):
    """Codex の会話（CodexCards）: 日数・keep・NATIVE_SCAN のウィンドウの外の入れた会話が残る。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.day = os.path.join(self.dir.name, "sessions", "2026", "11", "21")
        os.makedirs(self.day)

    def tid(self, n):
        return "019a0000-0000-7000-8000-%012x" % n

    def put(self, n, age):
        tid = self.tid(n)
        p = os.path.join(self.day, "rollout-2026-11-21T06-43-31-%s.jsonl" % tid)
        with open(p, "w", encoding="utf-8") as f:
            f.write("".join([T.cx_meta(tid), T.cx_line("event_msg", "user_message", message="発言%d" % n),
                             T.cx_line("event_msg", "task_complete", turn_id="t1")]))
        tm = time.time() - age
        os.utime(p, (tm, tm))

    def live(self, pin=None, **kw):
        c = pr.CodexCards(root=self.dir.name, every=0, **kw)
        c.pin = (lambda: frozenset(pin)) if pin is not None else None
        return sorted(x["lid"] for x in c.live())

    def cl(self, n):
        return "local_" + self.tid(n)

    def test_old_assigned_record_appears_and_unassigned_old_one_does_not(self):
        self.put(1, 100)
        self.put(2, 40 * 86400)
        self.put(3, 41 * 86400)
        self.assertEqual(self.live(), [self.cl(1)])
        self.assertEqual(self.live(pin=[self.cl(2)]), sorted([self.cl(1), self.cl(2)]))
        got = pr.CodexCards(root=self.dir.name, every=0)
        got.pin = lambda: {self.cl(2)}
        c2 = {x["lid"]: x for x in got.live()}[self.cl(2)]
        self.assertEqual((c2["src"], c2["ro"], c2["title"]), ("codex", True, "発言2"), "窓の内の札と同じ形の札")

    def test_beyond_keep_and_scan_window(self):
        for n in range(1, 6):
            self.put(n, 100 + n)
        self.put(6, 2000)   # ウィンドウの内だが keep を越える
        self.assertEqual(len(self.live(keep=2)), 2)
        got = self.live(pin=[self.cl(6)], keep=2)
        self.assertEqual(got, sorted([self.cl(1), self.cl(2), self.cl(6)]), "入れていない会話の枠は keep のまま")
        with mock.patch.object(pr, "NATIVE_SCAN", 2):
            self.assertEqual(self.live(pin=[self.cl(5)]), sorted([self.cl(1), self.cl(2), self.cl(5)]), "NATIVE_SCAN の外でも残る")

    def test_extra_cap(self):
        for n in range(1, 8):
            self.put(n, 40 * 86400 + n * 100)
        pin = [self.cl(n) for n in range(1, 8)]
        with mock.patch.object(pr, "PROJ_EXTRA_MAX", 3):
            self.assertEqual(self.live(pin=pin), sorted(self.cl(n) for n in (1, 2, 3)))

    def test_no_pin_no_change_and_failing_pin_is_safe(self):
        self.put(1, 100)
        self.put(2, 40 * 86400)
        c = pr.CodexCards(root=self.dir.name, every=0)
        self.assertEqual([x["lid"] for x in c.live()], [self.cl(1)])

        def boom():
            raise RuntimeError("x")
        c.pin = boom
        self.assertEqual([x["lid"] for x in pr.CodexCards.live(c)], [self.cl(1)])

    def test_works_while_the_store_lock_is_held(self):
        s = pr.ProjStore(os.path.join(self.dir.name, "projects.json"))
        self.put(2, 40 * 86400)
        _, a = s.new(b("A"))
        s.move(self.cl(2), a, card(2))
        c = pr.CodexCards(root=self.dir.name, every=0)
        c.pin = s.pins
        out = []
        with s.lock:
            th = threading.Thread(target=lambda: out.append([x["lid"] for x in c.live()]), daemon=True)
            th.start()
            th.join(5)
            self.assertFalse(th.is_alive())
        self.assertEqual(out, [[self.cl(2)]])


class AgyPinTest(unittest.TestCase):
    """Antigravity（AntigravityCards）: 30 日・12 本のウィンドウの外の入れた会話が残る。"""

    def setUp(self):
        import sqlite3
        from contextlib import closing
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.root = self.dir.name
        os.makedirs(os.path.join(self.root, "conversations"))
        self.now = time.time()
        with closing(sqlite3.connect(os.path.join(self.root, "conversation_summaries.db"))) as db, db:
            db.execute("""CREATE TABLE `conversation_summaries` (`conversation_id` text,`title` text NOT NULL DEFAULT "",
                `step_count` integer NOT NULL DEFAULT 0,`last_modified_time` datetime NOT NULL,`status` text NOT NULL DEFAULT "",
                `parent_conversation_id` text NOT NULL DEFAULT "",`nesting_depth` integer NOT NULL DEFAULT 0,
                `not_fully_idle` numeric NOT NULL DEFAULT false,`killed` numeric NOT NULL DEFAULT false, PRIMARY KEY (`conversation_id`))""")

    def add(self, n, age):
        import sqlite3
        from contextlib import closing
        sid = sid_n(n, "%08d" % n)
        iso = time.strftime("%Y-%m-%d %H:%M:%S", time.gmtime(self.now - age)) + ".123456+00:00"
        with closing(sqlite3.connect(os.path.join(self.root, "conversation_summaries.db"))) as db, db:
            db.execute("INSERT INTO conversation_summaries (conversation_id, title, step_count, last_modified_time, status) VALUES (?,?,?,?,?)",
                       (sid, "題%d" % n, 5, iso, "CASCADE_RUN_STATUS_IDLE"))
        dbf = os.path.join(self.root, "conversations", sid + ".db")
        with closing(sqlite3.connect(dbf)) as cdb, cdb:
            cdb.execute("CREATE TABLE steps (idx)")
        os.utime(dbf, (self.now - age, self.now - age))
        return "local_" + sid

    def live(self, pin=None, **kw):
        c = pr.AntigravityCards(root=self.root, every=0, clock=lambda: self.now, orca=[], **kw)
        c.pin = (lambda: frozenset(pin)) if pin is not None else None
        return sorted(x["lid"] for x in c.live())

    def test_old_assigned_record_appears_and_unassigned_old_one_does_not(self):
        new = self.add(1, 100)
        old = self.add(2, 40 * 86400)
        self.add(3, 41 * 86400)
        self.assertEqual(self.live(), [new])
        self.assertEqual(self.live(pin=[old]), sorted([new, old]))

    def test_beyond_keep_do_not_use_the_keep_slots(self):
        ids = [self.add(n, 100 + n) for n in range(1, 7)]
        self.assertEqual(len(self.live(keep=2)), 2)
        self.assertEqual(self.live(pin=[ids[5]], keep=2), sorted([ids[0], ids[1], ids[5]]))
        self.assertEqual(self.live(pin=[ids[0]], keep=2), sorted([ids[0], ids[1], ids[2]]), "新しい方を入れても、入れていない会話の枠は 2 本のまま")

    def test_extra_cap(self):
        ids = [self.add(n, 40 * 86400 + n * 100) for n in range(1, 8)]
        with mock.patch.object(pr, "PROJ_EXTRA_MAX", 3):
            self.assertEqual(self.live(pin=ids), sorted(ids[:3]))

    def test_failing_pin_is_safe(self):
        new = self.add(1, 100)
        c = pr.AntigravityCards(root=self.root, every=0, clock=lambda: self.now, orca=[])

        def boom():
            raise RuntimeError("x")
        c.pin = boom
        self.assertEqual([x["lid"] for x in c.live()], [new])


class AgentPinTest(unittest.TestCase):
    """エージェントの会話（Agents）: AGENT_KEEP（一覧）・AGENT_KEEP_FILE（threads.json）の外の入れた会話が残る。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None,
                            http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")), conv_root=self.dir.name)
        self.addCleanup(self.ag.live_close_all)

    def fill(self, n):
        with self.ag.lock:
            for i in range(1, n + 1):
                self.ag.threads[sid_n(i, "cccccccc")] = {"kind": "claude", "title": "題%d" % i, "last": NOW - i * 1000}

    def lids(self):
        return sorted(c["lid"] for c in self.ag.cards())

    def test_list_window(self):
        self.fill(pr.AGENT_KEEP + 5)
        old, old2 = "local_" + sid_n(pr.AGENT_KEEP + 3, "cccccccc"), "local_" + sid_n(pr.AGENT_KEEP + 4, "cccccccc")
        self.assertEqual(len(self.lids()), pr.AGENT_KEEP)
        self.assertNotIn(old, self.lids())
        self.ag.pin = lambda: frozenset({old})
        got = self.lids()
        self.assertEqual(len(got), pr.AGENT_KEEP + 1)
        self.assertIn(old, got)
        self.assertNotIn(old2, got, "入れていない古い会話は出ない")
        c = next(x for x in self.ag.cards() if x["lid"] == old)
        self.assertEqual((c["agent"], c["tid"]), ("claude", old[len("local_"):]))

    def test_extra_cap(self):
        self.fill(pr.AGENT_KEEP + 8)
        pin = {"local_" + sid_n(i, "cccccccc") for i in range(pr.AGENT_KEEP + 1, pr.AGENT_KEEP + 9)}
        self.ag.pin = lambda: frozenset(pin)
        with mock.patch.object(pr, "PROJ_EXTRA_MAX", 3):
            self.assertEqual(len(self.lids()), pr.AGENT_KEEP + 3)

    def test_threads_file_keeps_assigned_ones(self):
        self.fill(pr.AGENT_KEEP_FILE + 6)
        old = sid_n(pr.AGENT_KEEP_FILE + 4, "cccccccc")
        gone = sid_n(pr.AGENT_KEEP_FILE + 5, "cccccccc")
        self.ag.pin = lambda: frozenset({"local_" + old})
        with self.ag.lock:
            self.ag._save()
        self.assertIn(old, self.ag.threads)
        self.assertNotIn(gone, self.ag.threads, "入れていない古い会話は今まで通り落とす")
        self.assertEqual(len(self.ag.threads), pr.AGENT_KEEP_FILE + 1)
        self.ag.pin = None
        with self.ag.lock:
            self.ag._save()
        self.assertEqual(len(self.ag.threads), pr.AGENT_KEEP_FILE, "入れてなければ落ちる")

    def test_no_pin_no_change(self):
        self.fill(pr.AGENT_KEEP + 5)
        self.assertEqual(len(self.lids()), pr.AGENT_KEEP)
        self.ag.pin = lambda: frozenset()
        self.assertEqual(len(self.lids()), pr.AGENT_KEEP)


class AttachTest(unittest.TestCase):
    """Server.proj_attach: カードの源に pins をつなぐ・外す。ConvCards を通してウィンドウの外の会話が全部のカードに出る。"""

    def test_attach_and_detach(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        cliall = pr.CliAllCards(root=os.path.join(d.name, "p"), which=lambda k: None, runner=lambda *a, **k: None, threaded=False)
        codex = pr.CodexCards(root=d.name, every=0)
        agy = pr.AntigravityCards(root=d.name, every=0, orca=[])
        ag = pr.Agents(root=os.path.join(d.name, "agents"), which=lambda k: None)
        self.addCleanup(ag.live_close_all)
        srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, cards=StubCards(), cliall=cliall, agents=ag,
                        natives=pr.NativeCards([codex, agy]), conv_root=d.name)
        self.addCleanup(srv.close)
        st = pr.ProjStore(os.path.join(d.name, "projects.json"))
        srv.proj_attach(st)
        self.assertIs(srv.proj, st)
        for s in (cliall, codex, agy, ag):
            self.assertEqual(s.pin, st.pins)
        srv.proj_attach(None)
        self.assertIsNone(srv.proj)
        for s in (cliall, codex, agy, ag):
            self.assertIsNone(s.pin)

    def test_old_cli_conversation_reaches_the_receivers_whole_card_set(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        root = d.name
        os.makedirs(os.path.join(root, "p"))
        sid = sid_n(5, "dddddddd")
        p = os.path.join(root, "p", sid + ".jsonl")
        with open(p, "w", encoding="utf-8") as f:
            f.write(T.conv_line("user", "古い会話", entrypoint="cli", cwd="C:\\w"))
        old = time.time() - 60 * 86400
        os.utime(p, (old, old))
        cliall = pr.CliAllCards(root=root, which=lambda k: "/x/claude", threaded=False, every=0,
                                runner=lambda argv, **kw: types.SimpleNamespace(returncode=0, stdout=b"[]", stderr=b""))
        srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, cards=StubCards(), cliall=cliall, conv_root=d.name)
        self.addCleanup(srv.close)
        st = pr.ProjStore(os.path.join(d.name, "projects.json"))
        srv.proj_attach(st)
        self.assertEqual(srv.cards.live(), [])
        _, a = st.new(b("A"))
        st.move("local_" + sid, a, card(5, lid="local_" + sid))
        got = srv.cards.live()
        self.assertEqual([c["lid"] for c in got], ["local_" + sid])
        # 一覧では keep（接続ごとの上限の外）で残る
        line, picked = None, []
        pr.sessions_line(pr.cli_all_pick(got, 0, int(time.time() * 1000), st.assigned()), [], int(time.time() * 1000), v2=11, picked=picked, keep=st.assigned())
        self.assertEqual([c["lid"] for c in picked], ["local_" + sid])


if __name__ == "__main__":
    unittest.main()
