# -*- coding: utf-8 -*-
"""以前の試験: 会話のアーカイブ（caps arch・archived.json・「arch 1」「proj <n> arch|unarch|unarchp|delall」・archs begin/end・ar・arx・projd の語 stale・
一覧の上限の外に足さない・動き出した会話の自動の戻し・番号が変わった会話への引き継ぎ・古いサーバーの projects.json との行き来・can の語 arch）。
計画の正は（0.5 章）。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_arch"""
import json
import os
import tempfile
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_proj as P
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

NOW = P.NOW
lid, sid, card, b = P.lid, P.sid, P.card, P.b


def rb(path):
    with open(path, "rb") as f:
        return f.read()


class ArchBase(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.apath = os.path.join(self.dir.name, "pc-remote", "archived.json")
        self.ppath = os.path.join(self.dir.name, "pc-remote", "projects.json")
        self.ck = P.Clock()
        self.lines = []
        orig = pr.log
        pr.log = self.lines.append
        self.addCleanup(setattr, pr, "log", orig)

    def arch(self):
        return pr.ArchStore(self.apath, wall=self.ck.wall)

    def proj(self):
        return pr.ProjStore(self.ppath, wall=self.ck.wall)

    def read(self, path=None):
        with open(path or self.apath, encoding="utf-8") as f:
            return json.load(f)

    def raw(self, obj, path=None):
        path = path or self.apath
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(obj if isinstance(obj, str) else json.dumps(obj))

    def bads(self):
        d = os.path.dirname(self.apath)
        return [os.path.join(d, x) for x in sorted(os.listdir(d)) if x.startswith("archived.json.bad")] if os.path.isdir(d) else []

    def with_project(self, name="Koto", lids=(1, 2)):
        p = self.proj()
        _, pid = p.new(b(name))
        for n in lids:
            p.move(lid(n), pid, card(n))
        return p, pid


class FileTest(ArchBase):
    def test_nothing_is_written_until_something_changes(self):
        a = self.arch()
        self.assertTrue(a.ok)
        self.assertFalse(os.path.exists(self.apath))
        self.assertEqual((a.ver, a.snapshot()[1]), (0, []))

    def test_roundtrip_and_format_and_projects_json_has_no_new_keys(self):
        a = self.arch()
        p, pid = self.with_project("Koto", (1,))
        self.assertEqual(a.archive(lid(1), card(1), p), "ok")
        data = self.read()
        self.assertEqual((data["v"], data["ver"]), (1, 1))
        self.assertEqual(data["items"], {lid(1): {"cli": [sid(1)], "at": NOW, "proj": "Koto"}})
        self.assertEqual(set(self.read(self.ppath)), {"v", "ver", "projects", "assign"}, "projects.json に新しい欄を足さない（古い受け口が書き直しても支障が無い）")
        a2 = self.arch()
        self.assertEqual((a2.ver, a2.items), (a.ver, a.items), "起こし直しても残る")

    def test_write_goes_through_a_temp_file_and_replace(self):
        a = self.arch()
        a.archive(lid(1), card(1), None)
        before = rb(self.apath)
        seen = []
        real = os.replace

        def spy(src, dst, *x, **k):
            seen.append((src != dst, os.path.dirname(src) == os.path.dirname(dst), rb(dst) == before, json.loads(rb(src).decode("utf-8"))["ver"]))
            return real(src, dst, *x, **k)
        with mock.patch("os.replace", spy):
            a.archive(lid(2), card(2), None)
        self.assertEqual(seen, [(True, True, True, 2)])
        self.assertEqual(os.listdir(os.path.dirname(self.apath)), ["archived.json"], "一時のファイルを残さない")

    def test_write_failure_is_not_ok_and_keeps_memory_and_the_old_file(self):
        a = self.arch()
        a.archive(lid(1), card(1), None)
        before, snap = rb(self.apath), (a.ver, {k: dict(r) for k, r in a.items.items()}, list(a.log))
        with mock.patch.object(pr, "_write_json", side_effect=OSError("disk")):
            self.assertEqual(a.archive(lid(2), card(2), None), "bad", "保存できないのに ok と言わない")
            self.assertEqual(a.archive(lid(3), card(3), None), "bad")
        self.assertEqual(rb(self.apath), before)
        self.assertEqual((a.ver, a.items, list(a.log)), snap, "メモリも前のまま")
        self.assertEqual(sum("archived.json を書けない" in x for x in self.lines), 1, "同じ型の失敗は 1 回だけ記録")
        self.assertEqual(a.archive(lid(4), card(4), None), "ok")
        self.assertEqual(set(self.read()["items"]), {lid(1), lid(4)}, "書ける時は書く（失敗した分は残っていない）")

    def test_corrupt_files_move_to_bad_and_start_empty(self):
        good = {"v": 1, "ver": 3, "items": {lid(1): {"cli": [sid(1)], "at": 5, "proj": "x"}}}
        cases = {
            "not json": "{壊れた", "list": "[]", "empty": "", "no v": {"ver": 1, "items": {}},
            "items list": dict(good, items=[]), "no ver": {"v": 1, "items": {}}, "bool ver": dict(good, ver=True),
            "bad lid": dict(good, items={"../x": {"cli": [], "at": 1, "proj": None}}),
            "bad cli": dict(good, items={lid(1): {"cli": ["a b"], "at": 1, "proj": None}}),
            "no at": dict(good, items={lid(1): {"cli": [], "proj": None}}),
            "bool at": dict(good, items={lid(1): {"cli": [], "at": True, "proj": None}}),
            "bad proj": dict(good, items={lid(1): {"cli": [], "at": 1, "proj": "a\nb"}}),
            "long proj": dict(good, items={lid(1): {"cli": [], "at": 1, "proj": "あ" * 41}}),
            "bool v": dict(good, v=True), "float v": dict(good, v=1.0), "float ver": dict(good, ver=1.0),
            "huge ver": dict(good, ver=10 ** 15), "huge at": dict(good, items={lid(1): {"cli": [], "at": 10 ** 15, "proj": None}}),
            "float at": dict(good, items={lid(1): {"cli": [], "at": 1.5, "proj": None}}),
        }
        for name, obj in cases.items():
            self.raw(obj)
            was = rb(self.apath)
            a = self.arch()
            self.assertTrue(a.ok, name)
            self.assertEqual((a.ver, a.items), (0, {}), name)
            self.assertFalse(os.path.exists(self.apath), name)
            self.assertEqual([rb(x) for x in self.bads()], [was], "中身は消さず .bad-<日時> へ移す: " + name)
            self.assertEqual(a.archive(lid(7), card(7), None), "ok", name)
            os.remove(self.apath)
            os.remove(self.bads()[0])
        self.raw(good)
        a = self.arch()
        self.assertTrue(a.ok and a.ver == 3 and len(a.items) == 1, "正しいファイルは読む")

    def test_unknown_version_is_left_alone_and_unavailable(self):
        body = '{"v":2,"ver":9,"items":"新しい形"}'
        self.raw(body)
        a = self.arch()
        self.assertFalse(a.ok)
        p = self.proj()
        for call in (lambda: a.archive(lid(1), card(1), p), lambda: a.unarchive(lid(1), p), lambda: a.unarchive_proj(b("x"), p), lambda: a.delall("aaaaaaaa", 0, p)):
            self.assertEqual(call(), "bad")
        self.assertEqual(a.touch([card(1)], NOW, 1e9), 0)
        self.assertEqual(rb(self.apath).decode("utf-8"), body, "触らない（読むだけ・書かない・.bad へも移さない）")
        self.assertEqual(self.bads(), [])
        self.raw('{"v":0,"ver":0,"items":{}}')
        self.assertFalse(self.arch().ok, "知らない版は 2 に限らない")

    def test_a_transient_read_error_is_not_corruption_and_never_overwrites(self):
        good = {"v": 1, "ver": 3, "items": {lid(1): {"cli": [], "at": 5, "proj": None}}}
        self.raw(good)
        was = rb(self.apath)
        with mock.patch("builtins.open", side_effect=PermissionError(13, "共有違反")):
            a = self.arch()
        self.assertFalse(a.ok)
        self.assertEqual(rb(self.apath), was)
        self.assertEqual(self.bads(), [])
        self.assertEqual(a.archive(lid(2), card(2), None), "bad")
        self.assertEqual(a.touch([card(2, last=NOW + 99)], NOW, 1e9), 0)
        self.assertEqual(rb(self.apath), was, "操作しても上書きしない")

    def test_a_failed_move_to_bad_keeps_the_file_and_stays_unavailable(self):
        self.raw("{壊れた")
        was = rb(self.apath)
        with mock.patch("os.replace", side_effect=PermissionError(13, "使用中")):
            a = self.arch()
        self.assertFalse(a.ok)
        self.assertEqual(rb(self.apath), was)
        self.assertEqual(a.archive(lid(1), card(1), None), "bad")

    def test_old_receiver_rewriting_projects_json_never_disturbs_archived_json(self):
        a = self.arch()
        p, pid = self.with_project("Koto", (1, 2))
        a.archive(lid(1), card(1), p)
        a.delall(pid, p.ver, p)
        was = rb(self.apath)
        # 古いサーバー: projects.json を知っている欄だけで書き直す（archived.json は知らない）
        self.raw({"v": 1, "ver": p.ver + 7, "projects": [{"id": "cafe0001", "name": "古い受け口", "order": 0}], "assign": {}}, self.ppath)
        self.assertEqual(rb(self.apath), was)
        a2 = self.arch()
        self.assertEqual(a2.items, a.items)
        self.assertEqual(a2.ver, a.ver)
        self.assertEqual({k: v["proj"] for k, v in a2.items.items()}, {lid(1): "Koto", lid(2): "Koto"}, "元のプロジェクト名は名前で覚える（番号が消えても残る）")
        # 新しいサーバーが projects.json を直しても archived.json は同じ
        p2 = self.proj()
        p2.new(b("新しい"))
        self.assertEqual(rb(self.apath), was)
        # 戻す時は元の名前のプロジェクトが無ければ作って入れる
        self.assertEqual(a2.unarchive(lid(1), p2), "ok")
        self.assertEqual(p2.projects[p2.project_of(lid(1))]["name"], "Koto")


class CommandTest(ArchBase):
    def test_archive_remembers_the_project_name_and_leaves_the_project(self):
        a = self.arch()
        p, pid = self.with_project("Koto", (1, 2))
        v = p.ver
        self.assertEqual(a.archive(lid(1), card(1), p), "ok")
        self.assertEqual(a.items[lid(1)], {"cli": [sid(1)], "at": NOW, "proj": "Koto"})
        self.assertIsNone(p.project_of(lid(1)), "プロジェクトからは外す（未分類へ）")
        self.assertEqual(p.project_of(lid(2)), pid)
        self.assertEqual(p.ver, v + 1)
        self.assertEqual(a.log[-1], (1, [("ar", lid(1), "Koto", NOW)]))
        # 同じ会話をもう一度＝何も変えない
        self.assertEqual(a.archive(lid(1), card(1), p), "ok")
        self.assertEqual((a.ver, p.ver), (1, v + 1))

    def test_archive_without_a_project_or_without_a_card(self):
        a = self.arch()
        p, pid = self.with_project("Koto", (1,))
        self.assertEqual(a.archive(lid(5), card(5), p), "ok")
        self.assertIsNone(a.items[lid(5)]["proj"])
        self.assertEqual(a.archive(lid(9), None, p), "gone", "札も割り当ても無い会話")
        self.assertEqual(a.archive(lid(1), None, p), "ok", "札が一覧に無くても割り当て済みなら受ける（cli は割り当ての物）")
        self.assertEqual(a.items[lid(1)]["cli"], [sid(1)])
        self.assertEqual(a.archive(lid(6), card(6), None), "ok", "ProjStore が無い（config の projects: false）受け口でも使える")
        self.assertIsNone(a.items[lid(6)]["proj"])
        a.archive(lid(8), card(8, cli=["a b", sid(8)]), None)
        self.assertEqual(a.items[lid(8)]["cli"], [sid(8)], "形の外の cli は覚えない")

    def test_archive_limit_refuses_new_ones_and_never_drops_old_ones(self):
        a = self.arch()
        a.items = {lid(i): {"cli": [], "at": 1, "proj": None} for i in range(pr.ARCH_MAX)}
        a.ver = 5
        self.assertEqual(a.archive(lid(99999), card(99999), None), "limit")
        self.assertEqual((a.count(), a.ver), (pr.ARCH_MAX, 5))
        self.assertIn(lid(0), a.items, "古い物から捨てない")
        self.assertEqual(a.archive(lid(0), card(0), None), "ok", "もうアーカイブしてある会話は上限でも ok")

    def test_unarchive_goes_back_to_the_original_project_or_recreates_it(self):
        a = self.arch()
        p, pid = self.with_project("Koto", (1, 2))
        a.archive(lid(1), card(1), p)
        self.assertEqual(a.unarchive(lid(1), p), "ok")
        self.assertEqual(p.project_of(lid(1)), pid, "元のプロジェクトへ")
        self.assertEqual(a.items, {})
        self.assertEqual(a.log[-1], (2, [("arx", lid(1))]))
        a.archive(lid(1), card(1), p)
        p.delete(pid)   # 元のプロジェクトが無くなった
        self.assertEqual(a.unarchive(lid(1), p), "ok")
        again = p.project_of(lid(1))
        self.assertIsNotNone(again)
        self.assertEqual(p.projects[again]["name"], "Koto", "無ければ作って入れる（moveto と同じ）")
        self.assertEqual(a.unarchive(lid(1), p), "gone", "アーカイブにない会話")

    def test_unarchive_to_unclassified_when_there_is_no_original_or_projects_are_unusable(self):
        a = self.arch()
        p, pid = self.with_project("Koto", (1,))
        a.archive(lid(5), card(5), p)   # 元のプロジェクトが無い
        self.assertEqual(a.unarchive(lid(5), p), "ok")
        self.assertIsNone(p.project_of(lid(5)))
        a.archive(lid(1), card(1), p)
        self.assertEqual(a.unarchive(lid(1), None), "ok")
        self.assertIsNone(p.project_of(lid(1)), "プロジェクトを使えない（ProjStore が無い）時は未分類")
        a.archive(lid(1), card(1), p)
        p.ok = False
        self.assertEqual(a.unarchive(lid(1), p), "ok")
        self.assertEqual(a.items, {}, "プロジェクトが使えなくてもアーカイブからは戻る")
        p.ok = True
        self.assertIsNone(p.project_of(lid(1)))
        a.archive(lid(1), card(1), p)
        with mock.patch.object(pr, "PROJ_MAX", 1):
            p.delete(pid)
            p.new(b("別"))
            self.assertEqual(a.unarchive(lid(1), p), "ok")
        self.assertIsNone(p.project_of(lid(1)), "プロジェクトを作れない時も未分類")

    def test_unarchive_takes_the_same_conversation_under_another_number_with_it(self):
        a = self.arch()
        a.items[lid(1)] = {"cli": ["s1"], "at": NOW, "proj": None}
        a.items[lid(2)] = {"cli": ["s1", "s2"], "at": NOW, "proj": None}
        a.items[lid(3)] = {"cli": ["s9"], "at": NOW, "proj": None}
        self.assertEqual(a.unarchive(lid(1), None), "ok")
        self.assertEqual(set(a.items), {lid(3)}, "cli の重なる別の番号も戻す（戻した会話が隠れたまま残らない）")
        self.assertEqual(a.log[-1][1], [("arx", lid(1)), ("arx", lid(2))])

    def test_unarchive_by_project_name_restores_the_group_in_one_version(self):
        a = self.arch()
        p, pa = self.with_project("Koto", (1, 2))
        _, pb = p.new(b("つむぎ"))
        p.move(lid(3), pb, card(3))
        for n in (1, 2, 3):
            a.archive(lid(n), card(n), p)
        a.archive(lid(4), card(4), p)   # 元のプロジェクト無し
        p.delete(pa)
        v, pv = a.ver, p.ver
        self.assertEqual(a.unarchive_proj(b(" KOTO "), p), "ok", "名前の同じ・違いは大文字小文字・前後の空白を区別しない")
        self.assertEqual(a.ver, v + 1, "まとめて 1 版")
        self.assertEqual(p.ver, pv + 1, "プロジェクトを作って入れるのも 1 版")
        self.assertEqual(set(a.items), {lid(3), lid(4)})
        proj = p.project_of(lid(1))
        self.assertEqual((p.projects[proj]["name"], p.project_of(lid(2))), ("Koto", proj))
        self.assertEqual(a.log[-1][1], [("arx", lid(1)), ("arx", lid(2))])
        self.assertEqual(a.unarchive_proj(b("Koto"), p), "gone")
        self.assertEqual(a.unarchive_proj("-", p), "ok", "「-」＝元のプロジェクトが無い会話")
        self.assertEqual(set(a.items), {lid(3)})
        self.assertIsNone(p.project_of(lid(4)))
        self.assertEqual(a.unarchive_proj("-", p), "gone")
        self.assertEqual(a.unarchive_proj("!!!", p), "bad")
        self.assertEqual(a.unarchive_proj(b("a\nb"), p), "bad")
        self.assertEqual(a.unarchive_proj(b("つむぎ"), None), "ok", "プロジェクトを使えなくても戻る（未分類）")
        self.assertEqual(a.items, {})


class DelAllTest(ArchBase):
    def setUp(self):
        super().setUp()
        self.a = self.arch()
        self.p, self.pid = self.with_project("Koto", (1, 2))
        self.p.move(lid(99), self.pid, card(99))   # 一覧に出ていない会話
        _, self.other = self.p.new(b("別"))
        self.p.move(lid(3), self.other, card(3))

    def test_archives_every_conversation_of_the_project_and_removes_it(self):
        a, p, pid = self.a, self.p, self.pid
        pv = p.ver
        self.assertEqual(a.delall(pid, p.ver, p), "ok")
        self.assertEqual({k: (r["proj"], r["at"]) for k, r in a.items.items()}, {lid(n): ("Koto", NOW) for n in (1, 2, 99)}, "一覧に出ていない会話も")
        self.assertNotIn(pid, p.projects)
        self.assertEqual(p.snapshot()[2], {lid(3): self.other})
        self.assertEqual((a.ver, p.ver), (1, pv + 1))
        self.assertEqual(sorted(op[1] for op in a.log[-1][1]), sorted([lid(1), lid(2), lid(99)]))
        self.assertEqual(p.log[-1][1][0], ("pjx", pid))
        self.assertEqual(self.read()["items"][lid(99)]["proj"], "Koto")
        self.assertEqual([x["id"] for x in self.read(self.ppath)["projects"]], [self.other])
        self.assertEqual(a.delall(pid, p.ver, p), "gone")

    def test_a_stale_version_changes_nothing(self):
        a, p, pid = self.a, self.p, self.pid
        files = (os.path.exists(self.apath), rb(self.ppath))
        for ver in (p.ver - 1, p.ver + 1, 0):
            self.assertEqual(a.delall(pid, ver, p), "stale")
        self.assertEqual((a.items, a.ver), ({}, 0))
        self.assertIn(pid, p.projects)
        self.assertEqual((os.path.exists(self.apath), rb(self.ppath)), files)
        self.assertEqual(a.delall("deadbeef", p.ver, p), "gone")
        self.assertEqual(a.delall(pid, p.ver, None), "bad")

    def test_limit_is_checked_first_and_changes_nothing(self):
        a, p, pid = self.a, self.p, self.pid
        a.items = {lid(1000 + i): {"cli": [], "at": 1, "proj": None} for i in range(pr.ARCH_MAX - 2)}   # あと 2 件しか入らない（会話は 3 件）
        a.ver = 4
        a._save()
        before = (rb(self.apath), rb(self.ppath), p.ver, dict(p.assign))
        self.assertEqual(a.delall(pid, p.ver, p), "limit")
        self.assertEqual((rb(self.apath), rb(self.ppath), p.ver, dict(p.assign)), before)
        self.assertEqual((a.ver, a.count()), (4, pr.ARCH_MAX - 2))
        self.assertIn(pid, p.projects)
        del a.items[lid(1000)]   # 1 件空ける
        a.items[lid(1)] = {"cli": [], "at": 1, "proj": None}   # もうアーカイブ済みの会話は数えない（残り 2 件分の枠・新しく入るのは 2 件）
        self.assertEqual(a.delall(pid, p.ver, p), "ok")

    def test_an_empty_project_is_just_removed_without_touching_archived_json(self):
        a, p = self.a, self.p
        _, empty = p.new(b("空"))
        self.assertEqual(a.delall(empty, p.ver, p), "ok")
        self.assertNotIn(empty, p.projects)
        self.assertEqual((a.ver, os.path.exists(self.apath)), (0, False))

    def test_projects_json_write_failure_rolls_back_both(self):
        a, p, pid = self.a, self.p, self.pid
        a.archive(lid(7), card(7), None)   # 前から有る 1 件
        a_file, p_file = rb(self.apath), rb(self.ppath)
        snap = (a.ver, {k: dict(r) for k, r in a.items.items()}, p.ver, p.snapshot(), {k: dict(r) for k, r in p.assign.items()}, list(p.log), p.pins())
        real = pr._write_json

        def fail_projects(obj, path):
            if os.path.basename(path) == "projects.json":
                raise OSError("disk")
            return real(obj, path)
        with mock.patch.object(pr, "_write_json", fail_projects):
            self.assertEqual(a.delall(pid, p.ver, p), "bad")
        self.assertEqual((a.ver, a.items, p.ver, p.snapshot(), p.assign, list(p.log), p.pins()), (snap[0], snap[1], snap[2], snap[3], snap[4], snap[5], snap[6]),
                         "メモリは前のまま")
        self.assertEqual(rb(self.ppath), p_file, "projects.json は前のまま")
        self.assertEqual(self.arch().items, snap[1], "archived.json は前の中身へ戻す（版は戻した値）")
        self.assertEqual(self.arch().ver, snap[0])
        self.assertTrue(any("やめた" in x for x in self.lines))
        self.assertEqual(a.delall(pid, p.ver, p), "ok", "直ったらもう一度できる")
        self.assertEqual(len(a.items), 4)
        self.assertEqual(a_file != rb(self.apath), True)

    def test_archived_json_write_failure_changes_nothing(self):
        a, p, pid = self.a, self.p, self.pid
        p_file = rb(self.ppath)
        with mock.patch.object(pr, "_write_json", side_effect=OSError("disk")):
            self.assertEqual(a.delall(pid, p.ver, p), "bad")
        self.assertEqual((a.ver, a.items), (0, {}))
        self.assertIn(pid, p.projects)
        self.assertEqual(rb(self.ppath), p_file)
        self.assertFalse(os.path.exists(self.apath))
        self.assertEqual(a.delall(pid, p.ver, p), "ok")

    def test_unusable_stores_say_bad(self):
        a, p, pid = self.a, self.p, self.pid
        p.ok = False
        self.assertEqual(a.delall(pid, p.ver, p), "bad")
        p.ok = True
        a.ok = False
        self.assertEqual(a.delall(pid, p.ver, p), "bad")


class TouchTest(ArchBase):
    def test_a_conversation_that_moved_after_archiving_comes_back_only_when_strictly_newer(self):
        a = self.arch()
        a.archive(lid(1), card(1), None)   # at=NOW
        self.assertEqual(a.touch([card(1, last=NOW - 5)], NOW, 100.0), 0, "at より古い・今動いている会話をアーカイブしても戻らない")
        self.assertEqual(a.touch([card(1, last=NOW, busy=True)], NOW, 200.0), 0, "同じ時刻は新しくない")
        self.assertEqual(a.items.keys(), {lid(1)})
        self.assertEqual(a.touch([card(1, last=NOW + 1)], NOW, 300.0), 1)
        self.assertEqual(a.items, {})
        self.assertEqual(a.log[-1], (2, [("arx", lid(1))]))
        self.assertEqual(self.arch().items, {}, "ファイルにも")
        self.assertTrue(any("1 件をアーカイブから戻した" in x for x in self.lines))

    def test_touch_is_thinned_and_only_reads_the_cards(self):
        a = self.arch()
        a.archive(lid(1), card(1), None)
        self.assertEqual(a.touch([card(1, last=NOW)], NOW, 100.0), 0)
        self.assertEqual(a.touch([card(1, last=NOW + 9)], NOW, 100.0 + pr.ARCH_TOUCH_S - 0.1), 0, "ARCH_TOUCH_S に 1 回まで")
        self.assertEqual(a.touch([card(1, last=NOW + 9)], NOW, 100.0 + pr.ARCH_TOUCH_S), 1)
        self.assertEqual(a.touch([], NOW, 1e6), 0, "札が空の間は何もしない")
        a.archive(lid(2), card(2), None)
        self.assertEqual(a.touch([], NOW, 2e6), 0)
        self.assertEqual(a.count(), 1, "札が一覧から消えてもアーカイブは捨てない（90 日で捨てない）")
        self.ck.step(400)
        self.assertEqual(a.touch([card(5, last=NOW)], NOW, 3e6), 0)
        self.assertEqual(a.count(), 1)

    def test_a_changed_number_inherits_by_overlapping_cli_and_moves_when_the_old_card_is_gone(self):
        a = self.arch()
        p, pid = self.with_project("Koto", (1,))
        a.archive(lid(1), card(1, cli=["s1"]), p)
        new = card(2, cli=["s1", "s2"], last=NOW - 10)
        self.assertEqual(a.touch([new], NOW, 100.0), 1)
        self.assertEqual(a.items, {lid(2): {"cli": ["s1", "s2"], "at": NOW, "proj": "Koto"}}, "at・元のプロジェクト名はそのまま・元の番号の札が無ければ移す")
        self.assertEqual(a.log[-1][1], [("ar", lid(2), "Koto", NOW), ("arx", lid(1))])
        self.assertTrue(any("1 件へアーカイブを引き継いだ" in x for x in self.lines))
        # 元の番号のカードも今ある＝両方残す
        b2 = self.arch()
        b2.items = {lid(1): {"cli": ["s1"], "at": NOW, "proj": None}}
        self.assertEqual(b2.touch([card(1, cli=["s1"], last=NOW - 10), card(2, cli=["s1", "s3"], last=NOW - 10)], NOW, 100.0), 1)
        self.assertEqual(set(b2.items), {lid(1), lid(2)})
        # 重ならなければ引き継がない
        c2 = self.arch()
        c2.items = {lid(1): {"cli": ["s1"], "at": NOW, "proj": None}}
        self.assertEqual(c2.touch([card(2, cli=["s9"], last=NOW - 10)], NOW, 100.0), 0)
        self.assertEqual(set(c2.items), {lid(1)})

    def test_a_newer_card_with_a_new_number_brings_the_whole_conversation_back(self):
        a = self.arch()
        a.items = {lid(1): {"cli": ["s1"], "at": NOW, "proj": None}, lid(2): {"cli": ["s1", "s2"], "at": NOW, "proj": None}}
        self.assertEqual(a.touch([card(3, cli=["s1", "s3"], last=NOW + 5)], NOW, 100.0), 2)
        self.assertEqual(a.items, {}, "アーカイブした後に動いた＝引き継がずに戻す（同じ会話の別の番号も）")

    def test_inheritance_respects_the_limit_but_a_move_does_not_grow(self):
        a = self.arch()
        a.items = {lid(i): {"cli": ["s%d" % i], "at": NOW, "proj": None} for i in range(pr.ARCH_MAX)}
        n = card(99999, cli=["s0"], last=NOW - 1)
        self.assertEqual(a.touch([card(0, cli=["s0"], last=NOW - 1), n], NOW, 100.0), 0, "元の番号の札も有る（増える）＝上限では引き継がない")
        self.assertEqual(a.count(), pr.ARCH_MAX)
        self.assertEqual(a.touch([n], NOW, 200.0), 1, "元の番号の札が無ければ移す＝増えない")
        self.assertEqual((a.count(), lid(99999) in a.items, lid(0) in a.items), (pr.ARCH_MAX, True, False))

    def test_a_changed_cli_list_is_saved_without_a_version_bump(self):
        a = self.arch()
        a.archive(lid(1), card(1, cli=["s1"]), None)
        v = a.ver
        self.assertEqual(a.touch([card(1, cli=["s1", "s2"], last=NOW - 1)], NOW, 100.0), 0)
        self.assertEqual((a.ver, self.arch().items[lid(1)]["cli"]), (v, ["s1", "s2"]))


class ParseTest(unittest.TestCase):
    def test_check_args(self):
        L, N, P_ = lid(1), b("Koto"), "0123abcd"
        self.assertEqual(pr.check_args("arch", ["1"]), (True,))
        self.assertEqual(pr.check_args("arch", ["0"]), (False,))
        self.assertEqual(pr.check_args("proj", ["7", "arch", L]), (7, "arch", L))
        self.assertEqual(pr.check_args("proj", ["7", "unarch", L]), (7, "unarch", L))
        self.assertEqual(pr.check_args("proj", ["7", "unarchp", N]), (7, "unarchp", N))
        self.assertEqual(pr.check_args("proj", ["7", "unarchp", "-"]), (7, "unarchp", "-"))
        self.assertEqual(pr.check_args("proj", ["7", "delall", P_, "12"]), (7, "delall", P_, 12))
        for cmd, a in (("arch", []), ("arch", ["2"]), ("arch", ["1", "1"]), ("proj", ["7", "arch"]), ("proj", ["7", "arch", "lid"]), ("proj", ["7", "arch", L, L]),
                       ("proj", ["7", "unarch", "-"]), ("proj", ["7", "unarchp"]), ("proj", ["7", "unarchp", N, N]), ("proj", ["7", "delall", P_]),
                       ("proj", ["7", "delall", P_, "x"]), ("proj", ["7", "delall", P_, "1" * 13]), ("proj", ["7", "delall", "a b", "1"]), ("proj", ["7", "delall", P_, "1", "2"]),
                       ("proj", ["7", "delall", P_, "-1"])):
            with self.assertRaises(pr.Bad, msg=(cmd, a)):
                pr.check_args(cmd, a)

    def test_words_and_line_lengths(self):
        self.assertEqual(pr.ARCH_WORDS, ("ok", "gone", "limit", "bad", "stale"))
        self.assertEqual((pr.ARCH_MAX, pr.ARCH_LOG_KEEP), (5000, 64))
        name = "𠮷" * 40
        title = "𠮷" * 200
        self.assertLess(len(pr.arch_ar(lid(1), name, 1_800_000_000_000, title, 1234567)), 6000)
        self.assertEqual(pr.arch_ar(lid(1), None, 5, None), "ar %s - 5 -" % lid(1))
        self.assertEqual(pr.arch_ar(lid(1), "Koto", 5, "ab", 3), "ar %s S290bw 5 YWI 3" % lid(1))
        self.assertEqual(pr.arch_arx(lid(1)), "arx %s" % lid(1))
        self.assertEqual(pr.arch_arx(lid(1), 4), "arx %s 4" % lid(1))
        self.assertEqual(pr.can_line("local_x", {"arch", "send"}), "can local_x send,arch")

    def test_version(self):
        self.assertEqual(pr.VERSION, pr.pcr_defaults.PUBLIC_VERSION if pr.pcr_defaults.APP_VERSION else "1.91.0")


# ---- サーバーの往復

class ArchWireBase(P.ProjServerBase):
    def setUp(self):
        super().setUp()
        p = mock.patch.object(pr, "ARCH_TOUCH_S", 0.0)
        p.start()
        self.addCleanup(p.stop)
        self.ck = P.Clock()   # アーカイブした時刻 at は試験の「今」（NOW）＝カードの last と同じ時計
        self.arch = self.srv.arch = pr.ArchStore(os.path.join(self.dir.name, "archived.json"), wall=self.ck.wall)

    def client(self, other=False, proj=True, sessions="11", arch=True):
        c = super().client(other=other, proj=proj, sessions=sessions)
        if arch:
            self.assertTrue(c.send("arch 1").startswith("ok "))
        return c

    def alines(self, c, *prefix):
        return [x for x in getattr(c, "arch_in", []) if x.startswith(prefix or ("",))]

    def await_arch(self, c, cond, sec=3.0):
        end = time.time() + sec
        while time.time() < end:
            c.send("ping")
            got = [x for x in getattr(c, "arch_in", []) if cond(x)]
            if got:
                return got[-1]
            time.sleep(0.03)
        self.fail("来ない（%r）" % (getattr(c, "arch_in", None),))

    def archive_via_store(self, *ns):
        for n in ns:
            self.assertEqual(self.arch.archive(lid(n), card(n), self.store), "ok")


class WireTest(ArchWireBase):
    def test_caps_word(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertRegex(c.caps + " ", r" arch ")
        c.close()
        path = os.path.join(self.dir.name, "v2.json")
        with open(path, "w", encoding="utf-8") as f:
            f.write('{"v":2}')
        for name, val in (("None", None), ("unknown version", pr.ArchStore(path))):
            self.srv.arch = val
            c = T.Client(self.srv.port)
            c.send("ping")
            self.assertNotRegex(c.caps + " ", r" arch ", name)
            c.close()
        self.assertFalse(val.ok)

    def test_nothing_is_sent_unless_the_connection_says_arch_1(self):
        self.stub.cards += [card(1), card(2)]
        c = self.client(arch=False)
        d = self.client(other=True, proj=False, arch=False)
        self.archive_via_store(1)
        self.cmd(c, 1, "arch %s" % lid(2))
        self.settle(c)
        self.settle(d)
        self.assertEqual(self.alines(c), [], "arch 1 を言わない接続（proj 1 は言った）には送らない")
        self.assertEqual(self.alines(d), [])
        e = self.client()
        self.await_arch(e, lambda x: x.startswith("archs end"))
        self.assertTrue(e.send("arch 0").startswith("ok "))
        n = len(self.alines(e))
        self.archive_via_store(3)
        self.settle(e)
        self.assertEqual(len(self.alines(e)), n, "arch 0 の後は送らない")
        self.assertTrue(e.send("arch 1").startswith("ok "))
        self.await_arch(e, lambda x: x == "archs end %d" % self.arch.ver)
        self.assertEqual(len(self.alines(e, "archs begin")), 2, "言い直すと全部を送り直す")

    def test_full_send_has_everything_including_conversations_not_in_the_list(self):
        p1 = self.store.new(b("Koto"))[1]
        for n in (1, 2, 3):
            self.stub.cards.append(card(n))
        self.store.move(lid(1), p1, card(1))
        self.arch.archive(lid(1), card(1), self.store)
        self.arch.archive(lid(2), card(2), self.store)
        self.arch.archive(lid(99), card(99), self.store)   # 一覧に出ていない会話（カードが無い）
        self.stub.cards.remove(next(c for c in self.stub.cards if c["lid"] == lid(2)))   # カードが一覧から消えた会話
        c = self.client(sessions="11", proj=False)
        self.sessions_lids(c)
        self.await_arch(c, lambda x: x.startswith("archs end"))
        got = self.alines(c)
        v = self.arch.ver
        self.assertEqual(got[0], "archs begin %d" % v)
        self.assertEqual(got[-1], "archs end %d" % v)
        rows = {x.split(" ")[1]: x.split(" ") for x in got if x.startswith("ar ")}
        self.assertEqual(set(rows), {lid(1), lid(2), lid(99)}, "一覧に出ていない会話・札が消えた会話も")
        self.assertTrue(all(len(r) == 5 for r in rows.values()), "全部の送りの ar に版は付けない（lid・元のプロジェクト名・at・名前の 4 つ）")
        self.assertEqual(rows[lid(1)][2], b("Koto"))
        self.assertEqual(rows[lid(2)][2], "-")
        self.assertEqual(T.unb64(rows[lid(1)][4]), "会話1", "名前は札があれば")
        self.assertEqual(rows[lid(2)][4], "-", "札が無い会話の名前は -")
        self.assertEqual(rows[lid(99)][4], "-")
        ats = [int(x.split(" ")[3]) for x in got if x.startswith("ar ")]
        self.assertEqual(ats, sorted(ats, reverse=True), "新しくアーカイブした順")
        self.assertTrue(all(len(x) <= 6000 for x in got))

    def test_commands_and_replies_with_versions_before_projd(self):
        p1 = self.store.new(b("Koto"))[1]
        self.stub.cards += [card(1), card(2)]
        self.store.move(lid(1), p1, card(1))
        c = self.client()
        self.await_arch(c, lambda x: x.startswith("archs end"))
        self.wait(c, lambda x: x.startswith("projs end"))
        n0, m0 = len(self.alines(c)), len(self.lines_of(c))
        r = self.cmd(c, 1, "arch %s" % lid(1))
        self.assertEqual(r, "projd 1 ok")
        self.assertEqual(self.alines(c)[n0:], ["ar %s %s %d %s 1" % (lid(1), b("Koto"), self.arch.items[lid(1)]["at"], b("会話1"))],
                         "差の ar は版つき・名前つき・projd より前")
        mine = self.lines_of(c)[m0:]
        self.assertEqual(mine[-1], "projd 1 ok")
        self.assertIn("pa %s - %d" % (lid(1), self.store.ver), mine, "アーカイブするとプロジェクトからは外れる（pa -）・projd より前")
        self.assertEqual(self.cmd(c, 2, "arch %s" % lid(1)), "projd 2 ok", "もう一度は何も変えない")
        self.assertEqual(self.arch.ver, 1)
        self.assertEqual(self.cmd(c, 3, "arch %s" % lid(77)), "projd 3 gone")
        self.assertEqual(self.cmd(c, 4, "unarch %s" % lid(2)), "projd 4 gone")
        self.assertEqual(self.cmd(c, 5, "unarch %s" % lid(1)), "projd 5 ok")
        self.assertEqual(self.alines(c)[-1], "arx %s 2" % lid(1))
        self.assertEqual(self.store.project_of(lid(1)), p1, "元のプロジェクトへ戻る")
        self.assertEqual(self.cmd(c, 6, "unarchp !!!"), "projd 6 bad")
        self.assertEqual(self.cmd(c, 7, "unarchp %s" % b("Koto")), "projd 7 gone")
        self.cmd(c, 8, "arch %s" % lid(2))
        self.assertEqual(self.cmd(c, 9, "unarchp -"), "projd 9 ok")
        self.assertEqual(self.alines(c)[-1], "arx %s 4" % lid(2))
        with mock.patch.object(pr, "ARCH_MAX", 1):
            self.cmd(c, 10, "arch %s" % lid(1))
            self.assertEqual(self.cmd(c, 11, "arch %s" % lid(2)), "projd 11 limit")
        vers = [int(x.split(" ")[-1]) for x in self.alines(c) if (x.split(" ")[0], len(x.split(" "))) in (("ar", 6), ("arx", 3))]
        self.assertEqual(vers, sorted(vers))
        self.assertEqual(sorted(set(vers)), list(range(1, self.arch.ver + 1)), "版は 1 つずつ上がり、飛ばない")

    def test_delall_over_the_wire_sends_project_and_archive_lines_before_projd(self):
        p1 = self.store.new(b("Koto"))[1]
        self.stub.cards += [card(1), card(2), card(3)]
        for n in (1, 2):
            self.store.move(lid(n), p1, card(n))
        self.store.move(lid(99), p1, card(99))
        c = self.client()
        other = self.client(other=True)
        self.await_arch(c, lambda x: x.startswith("archs end"))
        self.wait(c, lambda x: x.startswith("projs end"))
        m0, n0 = len(self.lines_of(c)), len(self.alines(c))
        ver = self.store.ver
        self.assertEqual(self.cmd(c, 1, "delall %s %d" % (p1, ver - 1)), "projd 1 stale")
        self.assertIn(p1, self.store.projects, "古い版では何も変えない")
        self.assertEqual(self.cmd(c, 2, "delall deadbeef %d" % ver), "projd 2 gone")
        r = self.cmd(c, 3, "delall %s %d" % (p1, ver))
        self.assertEqual(r, "projd 3 ok")
        mine = self.lines_of(c)[m0:]
        self.assertEqual(mine[-1], "projd 3 ok")
        self.assertIn("pjx %s %d" % (p1, self.store.ver), mine)
        self.assertEqual(sorted(x for x in mine if x.startswith("pa ")), sorted("pa %s - %d" % (lid(n), self.store.ver) for n in (1, 2)),
                         "pa - は一覧に出している会話の分（一覧に無い会話の分は、その版に送る行が他にある時は送らない）")
        arow = self.alines(c)[n0:]
        self.assertEqual(sorted(x.split(" ")[1] for x in arow), sorted([lid(1), lid(2), lid(99)]))
        self.assertTrue(all(x.endswith(" %d" % self.arch.ver) and x.split(" ")[2] == b("Koto") for x in arow), "全部同じ版・元のプロジェクト名つき")
        self.assertNotIn(p1, self.store.projects)
        # もう 1 本の接続も同じ差を読める
        self.await_arch(other, lambda x: x == arow[-1])
        self.assertEqual({x.split(" ")[1] for x in self.alines(other) if x.startswith("ar ")}, {lid(1), lid(2), lid(99)})

    def test_two_connections_see_each_other_and_a_version_gap_falls_back_to_a_full_send(self):
        self.stub.cards += [card(1), card(2)]
        a = self.client()
        b2 = self.client(other=True)
        self.await_arch(a, lambda x: x.startswith("archs end"))
        self.await_arch(b2, lambda x: x.startswith("archs end"))
        t0 = time.time()
        self.cmd(a, 1, "arch %s" % lid(1))
        got = self.await_arch(b2, lambda x: x.startswith("ar "))
        self.assertLess(time.time() - t0, 1.0, "同じ網の内で 1 秒以内")
        self.assertEqual(got.split(" ")[1], lid(1))
        n = len(self.alines(a, "archs begin"))
        with self.arch.lock:   # 接続の見回りが割り込まない間に、控えより多く変える
            for i in range(pr.ARCH_LOG_KEEP + 3):
                self.arch.archive(lid(100 + i), card(100 + i), None)
        end = time.time() + 3
        while time.time() < end and len(self.alines(a, "archs begin")) < n + 1:
            a.send("ping")
            time.sleep(0.03)
        self.assertEqual(len(self.alines(a, "archs begin")), n + 1)
        got = self.alines(a)
        tail = got[got.index("archs begin %d" % self.arch.ver):]
        self.assertEqual(len([x for x in tail if x.startswith("ar ")]), pr.ARCH_LOG_KEEP + 4)

    def test_archived_conversations_are_not_added_beyond_the_cap_but_the_list_still_has_them(self):
        p1 = self.store.new(b("Koto"))[1]
        for n in range(1, 41):
            self.stub.cards.append(card(n))
        for n in (38, 39, 40):
            self.store.move(lid(n), p1, card(n))
        c = self.client()
        got = self.wait_list(c, lambda g: len(g) == pr.CONV_LIST + 3)
        self.assertTrue({lid(38), lid(39), lid(40)} <= set(got))
        # 割り当ても残っている（古いサーバーが projects.json を書き直した等）会話がアーカイブ側にもある＝上限の外に足さない
        self.arch.items[lid(40)] = {"cli": [sid(40)], "at": NOW, "proj": "Koto"}
        got = self.wait_list(c, lambda g: lid(40) not in g)
        self.assertEqual(len(got), pr.CONV_LIST + 2)
        # アーカイブした会話が件数の中なら、一覧には今まで通り出る（隠すのは端末）
        self.cmd(c, 1, "arch %s" % lid(1))
        self.settle(c)
        self.assertIn(lid(1), self.sessions_lids(c) or got)
        got = self.wait_list(c, lambda g: lid(1) in g)
        self.assertIn(lid(1), got)

    def test_a_conversation_that_moved_after_archiving_comes_back_over_the_wire(self):
        self.stub.cards += [card(1, last=NOW - 5000), card(2)]
        c = self.client()
        self.cmd(c, 1, "arch %s" % lid(1))
        self.settle(c, 0.5)
        self.assertEqual(self.arch.count(), 1, "まだ動いていない")
        for cd in self.stub.cards:
            if cd["lid"] == lid(1):
                cd["last"] = NOW + 60_000
        got = self.await_arch(c, lambda x: x.startswith("arx "))
        self.assertEqual(got, "arx %s %d" % (lid(1), self.arch.ver))
        self.assertEqual(self.arch.count(), 0)

    def test_a_changed_card_number_inherits_over_the_wire(self):
        self.stub.cards += [card(1, cli=["s1"], last=NOW - 5000)]
        c = self.client()
        self.cmd(c, 1, "arch %s" % lid(1))
        self.stub.cards[:] = [card(2, cli=["s1", "s2"], last=NOW - 5000)]
        got = self.await_arch(c, lambda x: x.startswith("ar ") and x.split(" ")[1] == lid(2))
        self.assertEqual(got.split(" ")[-1], str(self.arch.ver))
        self.assertEqual(self.await_arch(c, lambda x: x == "arx %s %d" % (lid(1), self.arch.ver)), "arx %s %d" % (lid(1), self.arch.ver))
        self.assertEqual(set(self.arch.items), {lid(2)})

    def test_old_receiver_words_do_not_exist_without_the_store(self):
        self.stub.cards += [card(1)]
        c = self.client(arch=False)
        self.srv.arch = None
        self.assertEqual(self.cmd(c, 1, "arch %s" % lid(1)), "projd 1 bad")
        self.assertEqual(self.cmd(c, 2, "delall 0123abcd 1"), "projd 2 bad")
        self.assertEqual(self.cmd(c, 3, "unarch %s" % lid(1)), "projd 3 bad")
        self.assertEqual(self.cmd(c, 4, "unarchp -"), "projd 4 bad")
        d = self.client(other=True, arch=False)
        self.assertTrue(d.send("arch 1").startswith("ok "), "言っても効かない（送らない）")
        self.settle(d, 0.4)
        self.assertEqual(self.alines(d), [])

    def test_works_without_the_project_store(self):
        self.stub.cards += [card(1)]
        self.srv.proj = None
        c = self.client(proj=False)
        self.assertEqual(self.cmd(c, 1, "arch %s" % lid(1)), "projd 1 ok")
        self.assertEqual(self.await_arch(c, lambda x: x.startswith("ar ")).split(" ")[2], "-")
        self.assertEqual(self.cmd(c, 2, "delall 0123abcd 1"), "projd 2 bad")
        self.assertEqual(self.cmd(c, 3, "unarch %s" % lid(1)), "projd 3 ok")

    def test_every_line_is_signed_and_the_log_has_only_counts(self):
        p1 = self.store.new(b("秘密の名前"))[1]
        self.stub.cards += [card(1, title="秘密の会話"), card(2)]
        self.store.move(lid(1), p1, card(1, title="秘密の会話"))
        c = self.client()
        self.cmd(c, 1, "arch %s" % lid(1))
        self.cmd(c, 2, "unarch %s" % lid(1))
        self.cmd(c, 3, "delall %s %d" % (p1, self.store.ver))
        self.cmd(c, 4, "unarchp %s" % b("秘密の名前"))
        self.assertFalse(any("秘密" in x for x in self.lines), "記録（ログ）にプロジェクト・会話の名前を書かない")
        self.assertFalse(any(lid(1) in x for x in self.lines if x.startswith("アーカイブ")), "会話の番号も")
        self.assertTrue(any("アーカイブ:" in x and "件" in x for x in self.lines))

    def test_can_word_arch_goes_to_every_listed_card_when_the_receiver_says_arch(self):
        self.stub.cards += [card(1), card(2, src="codex", ro=True, file="x"), card(3, cliall=True, ro=True)]
        flags = {}
        pr.sessions_line(self.stub.cards, [], NOW, v2=11, flags_out=flags, bmark=False)
        for cd in self.stub.cards:
            self.assertIn("arch", self.srv._can_words(cd, flags[cd["lid"]]), cd["lid"])
        self.srv.arch = None
        for cd in self.stub.cards:
            self.assertNotIn("arch", self.srv._can_words(cd, flags[cd["lid"]]))

    def test_a_full_send_of_many_conversations_keeps_every_line_short(self):
        with self.arch.lock:
            for i in range(300):
                self.arch.items[lid(i)] = {"cli": [sid(i)], "at": NOW + i, "proj": "𠮷" * 40}
            self.arch.ver = 1
        self.stub.cards += [card(i, title="𠮷" * 200) for i in range(5)]
        c = self.client()
        self.await_arch(c, lambda x: x.startswith("archs end"))
        got = self.alines(c)
        self.assertEqual(len(got), 302)
        self.assertTrue(all(len(x) <= 6000 for x in got))


class Crash(BaseException):
    """プロセスが途中で落ちた事の見立て（OSError ではない＝サーバーの except に捕まらず、その場で止まる）。"""


class ReviewSaveTest(ArchBase):
    def failing(self):
        return mock.patch.object(pr, "_write_json", side_effect=OSError("disk"))

    def state(self, a, p=None):
        return (a.ver, {k: dict(r) for k, r in a.items.items()}, list(a.log), p.ver if p else None, dict(p.assign) if p else None)

    def test_archive_unarchive_and_unarchive_proj_say_bad_and_roll_back_when_the_save_fails(self):
        a = self.arch()
        p, pid = self.with_project("Koto", (1, 2, 3))
        a.archive(lid(1), card(1), p)
        a.archive(lid(2), card(2), p)
        before = self.state(a, p)
        file_a, file_p = rb(self.apath), rb(self.ppath)
        with self.failing():
            self.assertEqual(a.archive(lid(3), card(3), p), "bad")
            self.assertEqual(self.state(a, p), before, "archive: アーカイブも割り当ても前のまま")
            self.assertEqual(a.unarchive(lid(1), p), "bad")
            self.assertEqual(self.state(a, p), before, "unarchive")
            self.assertEqual(a.unarchive_proj(b("Koto"), p), "bad")
            self.assertEqual(self.state(a, p), before, "unarchive_proj")
        self.assertEqual((rb(self.apath), rb(self.ppath)), (file_a, file_p))
        self.assertEqual(a.unarchive(lid(1), p), "ok", "直ったらできる")
        self.assertEqual(p.project_of(lid(1)), pid)

    def test_touch_save_failure_rolls_back_and_the_next_sweep_retries(self):
        a = self.arch()
        a.archive(lid(1), card(1, cli=["s1"]), None)
        before = self.state(a)
        with self.failing():
            self.assertEqual(a.touch([card(1, cli=["s1"], last=NOW + 5)], NOW, 100.0), 0)
        self.assertEqual(self.state(a), before, "戻した会話が、保存できないままメモリだけ外れた形にならない")
        self.assertEqual(a.touch([card(1, cli=["s1"], last=NOW + 5)], NOW, 200.0), 1, "次の見回りでやり直す")
        self.assertEqual(self.arch().items, {})
        # cli だけの書き直しも同じ
        a.archive(lid(2), card(2, cli=["s2"]), None)
        with self.failing():
            self.assertEqual(a.touch([card(2, cli=["s2", "s3"], last=NOW - 1)], NOW, 300.0), 0)
        self.assertEqual(a.items[lid(2)]["cli"], ["s2"])
        a.touch([card(2, cli=["s2", "s3"], last=NOW - 1)], NOW, 400.0)
        self.assertEqual(self.arch().items[lid(2)]["cli"], ["s2", "s3"])


class ReviewDelallTest(ArchBase):
    def setUp(self):
        super().setUp()
        self.a = self.arch()
        self.p, self.pid = self.with_project("Koto", (1, 2))
        self.a.archive(lid(7), card(7), None)   # 前から有る 1 件（archived.json がある状態）
        self.pend = self.apath + ".pending"

    def crash_on_projects(self):
        real = pr._write_json

        def w(obj, path):
            if os.path.basename(path) == "projects.json":
                raise Crash()
            return real(obj, path)
        return mock.patch.object(pr, "_write_json", w)

    def test_a_crash_between_the_two_files_is_put_back_at_the_next_start(self):
        a, p, pid = self.a, self.p, self.pid
        a_file, p_file = rb(self.apath), rb(self.ppath)
        with self.crash_on_projects():
            with self.assertRaises(Crash):
                a.delall(pid, p.ver, p)
        self.assertTrue(os.path.exists(self.pend), "書く前に控えを置いている")
        self.assertNotEqual(rb(self.apath), a_file, "archived.json だけ後になった中途半端な形（落ちた所）")
        a2 = self.arch()
        self.assertTrue(a2.ok)
        self.assertEqual((rb(self.apath), rb(self.ppath)), (a_file, p_file), "2 つとも前の中身へ")
        self.assertFalse(os.path.exists(self.pend), "直したら控えを消す")
        self.assertEqual(set(a2.items), {lid(7)})
        p2 = self.proj()
        self.assertIn(pid, p2.projects)
        self.assertEqual(p2.snapshot()[2], {lid(1): pid, lid(2): pid})
        self.assertEqual(a2.delall(pid, p2.ver, p2), "ok", "もう一度できる")

    def test_a_crash_after_both_files_were_written_keeps_the_finished_delall(self):
        a, p, pid = self.a, self.p, self.pid
        with mock.patch("os.remove", side_effect=Crash()):
            with self.assertRaises(Crash):
                a.delall(pid, p.ver, p)
        self.assertTrue(os.path.exists(self.pend))
        done = (rb(self.apath), rb(self.ppath))
        a2 = self.arch()
        self.assertEqual((rb(self.apath), rb(self.ppath)), done, "両方が後＝済んでいる＝そのまま")
        self.assertFalse(os.path.exists(self.pend))
        self.assertEqual(set(a2.items), {lid(1), lid(2), lid(7)})

    def test_a_stale_pending_whose_files_have_changed_since_is_dropped_without_touching_them(self):
        a, p, pid = self.a, self.p, self.pid
        with self.crash_on_projects():
            with self.assertRaises(Crash):
                a.delall(pid, p.ver, p)
        a3 = pr.ArchStore(self.apath, wall=self.ck.wall)   # 直す
        self.assertTrue(a3.ok)
        a3.archive(lid(5), card(5), None)   # その後に変わった
        self.raw({"v": 1, "arch": {"before": {"v": 1, "ver": 0, "items": {}}, "after": {"v": 1, "ver": 1, "items": {}}},
                  "proj": {"path": self.ppath, "before": {"v": 1, "ver": 0, "projects": [], "assign": {}}, "after": {"v": 1, "ver": 1, "projects": [], "assign": {}}}}, self.pend)
        was = (rb(self.apath), rb(self.ppath))
        self.assertTrue(self.arch().ok)
        self.assertEqual((rb(self.apath), rb(self.ppath)), was)
        self.assertFalse(os.path.exists(self.pend))

    def test_a_pending_that_cannot_be_read_is_set_aside_and_a_failed_put_back_disables_the_store(self):
        a, p, pid = self.a, self.p, self.pid
        self.raw("{壊れた", self.pend)
        self.assertTrue(self.arch().ok)
        self.assertFalse(os.path.exists(self.pend))
        self.assertTrue(os.path.exists(self.pend + ".bad"))
        os.remove(self.pend + ".bad")
        with self.crash_on_projects():
            with self.assertRaises(Crash):
                a.delall(pid, p.ver, p)
        mixed = rb(self.apath)
        with mock.patch.object(pr, "_write_json", side_effect=OSError("disk")):
            a2 = self.arch()
        self.assertFalse(a2.ok, "戻せなければ使わない")
        self.assertTrue(os.path.exists(self.pend), "控えは残す＝次の起動で直す")
        self.assertEqual(rb(self.apath), mixed)
        self.assertEqual(a2.archive(lid(9), card(9), None), "bad")
        self.assertTrue(self.arch().ok, "書けるようになった次の起動で直る")

    def test_a_failed_put_back_in_the_same_run_stops_writing_and_the_next_start_repairs(self):
        a, p, pid = self.a, self.p, self.pid
        a_file, p_file = rb(self.apath), rb(self.ppath)
        real = pr._write_json
        before_obj = a._obj()

        def w(obj, path):
            if os.path.basename(path) == "projects.json":
                raise OSError("disk")
            if os.path.basename(path) == "archived.json" and obj == before_obj:   # 前へ戻す書き直しだけ失敗
                raise OSError("disk")
            return real(obj, path)
        with mock.patch.object(pr, "_write_json", w):
            self.assertEqual(a.delall(pid, p.ver, p), "bad")
        self.assertFalse(a.ok, "戻せない＝以後は書かない")
        self.assertTrue(os.path.exists(self.pend))
        self.assertEqual(a.archive(lid(9), card(9), None), "bad")
        self.assertEqual(a.touch([card(7, last=NOW + 99)], NOW, 1e9), 0)
        self.assertNotEqual(rb(self.apath), a_file)
        a2 = self.arch()
        self.assertTrue(a2.ok)
        self.assertEqual((rb(self.apath), rb(self.ppath)), (a_file, p_file), "控えから前へ戻る")
        self.assertFalse(os.path.exists(self.pend))

    def test_no_pending_is_left_after_success_or_after_a_clean_failure(self):
        a, p, pid = self.a, self.p, self.pid
        with mock.patch.object(pr, "_write_json", side_effect=OSError("disk")):
            self.assertEqual(a.delall(pid, p.ver, p), "bad")
        self.assertFalse(os.path.exists(self.pend), "控えが書けない失敗でも残さない")
        real = pr._write_json

        def only_projects(obj, path):
            if os.path.basename(path) == "projects.json":
                raise OSError("disk")
            return real(obj, path)
        with mock.patch.object(pr, "_write_json", only_projects):
            self.assertEqual(a.delall(pid, p.ver, p), "bad")
        self.assertFalse(os.path.exists(self.pend))
        self.assertEqual(a.delall(pid, p.ver, p), "ok")
        self.assertFalse(os.path.exists(self.pend))

    def test_already_archived_conversations_keep_their_name_time_and_cli(self):
        a, p, pid = self.a, self.p, self.pid
        a.items[lid(1)] = {"cli": ["old"], "at": 5, "proj": "昔の名前"}
        self.assertEqual(a.delall(pid, p.ver, p), "ok")
        self.assertEqual(a.items[lid(1)], {"cli": ["old"], "at": 5, "proj": "昔の名前"}, "上書きしない")
        self.assertEqual(a.items[lid(2)], {"cli": [sid(2)], "at": NOW, "proj": "Koto"})
        self.assertEqual([op[1] for op in a.log[-1][1]], [lid(2)], "差の行は新しく入れた分だけ")
        self.assertNotIn(pid, p.projects)


class ReviewRelatedTest(ArchBase):
    def put(self, a, n, cli, proj=None):
        a.items[lid(n)] = {"cli": cli, "at": NOW, "proj": proj}

    def test_a_chain_of_overlapping_cli_is_one_conversation(self):
        a = self.arch()
        self.put(a, 1, ["s1"])
        self.put(a, 2, ["s1", "s2"])
        self.put(a, 3, ["s2"])
        self.put(a, 4, ["s9"])
        self.assertEqual(a._related(lid(1), ["s1"]), [lid(1), lid(2), lid(3)])
        self.assertEqual(a._related(lid(3), ["s2"]), [lid(1), lid(2), lid(3)])
        self.assertEqual(a.unarchive(lid(1), None), "ok")
        self.assertEqual(set(a.items), {lid(4)}, "A[1]・B[1,2]・C[2] は全部戻る")

    def test_unarchive_by_name_also_takes_related_numbers_with_another_name(self):
        a = self.arch()
        p = self.proj()
        self.put(a, 1, ["s1"], "Koto")
        self.put(a, 2, ["s1", "s2"], "別の名前")
        self.put(a, 3, ["s2"], None)
        self.put(a, 4, ["s9"], "Koto")
        self.put(a, 5, ["s7"], "別の名前")
        self.assertEqual(a.unarchive_proj(b("Koto"), p), "ok")
        self.assertEqual(set(a.items), {lid(5)}, "同じ会話の別の番号は名前が違っても一緒に外す")
        self.assertEqual(sorted(op[1] for op in a.log[-1][1]), sorted([lid(1), lid(2), lid(3), lid(4)]))
        self.assertEqual(set(p.assign), {lid(1), lid(4)}, "プロジェクトへ入れるのは名前の合った会話だけ")


class ReviewTouchTest(ArchBase):
    def test_a_rewritten_cli_is_used_by_the_same_sweep(self):
        a = self.arch()
        a.items[lid(1)] = {"cli": ["s1"], "at": NOW, "proj": None}
        got = a.touch([card(1, cli=["s2"], last=NOW - 9), card(2, cli=["s2"], last=NOW - 9)], NOW, 100.0)
        self.assertEqual(got, 1, "先の札で書き換えた cli で、後の札が引き継げる")
        self.assertEqual(set(a.items), {lid(1), lid(2)})

    def test_nothing_moves_before_the_sources_first_read(self):
        a = self.arch()
        a.items[lid(1)] = {"cli": ["s1"], "at": NOW, "proj": "x"}
        new = card(2, cli=["s1", "s2"], last=NOW - 10)
        self.assertEqual(a.touch([new], NOW, 100.0, ready=False), 0)
        self.assertEqual(set(a.items), {lid(1)}, "一覧が欠けた間は元の番号の札が無いと見て移さない")
        self.assertEqual(a.touch([card(1, cli=["s1"], last=NOW + 5)], NOW, 150.0, ready=False), 1, "動き出した会話を戻すのは待たない")
        a.items[lid(1)] = {"cli": ["s1"], "at": NOW, "proj": "x"}
        self.assertEqual(a.touch([new], NOW, 200.0, ready=True), 1)
        self.assertEqual(set(a.items), {lid(2)})

    def test_odd_cli_values_do_not_raise(self):
        for v in (5, 5.5, True, None, "abc", {"a": 1}, object(), [5, None, "ok-1"]):
            self.assertIsInstance(pr._cli_clean(v), list)
        self.assertEqual(pr._cli_clean(5), [])
        self.assertEqual(pr._cli_clean("abc"), [])
        self.assertEqual(pr._cli_clean(["a", 3, "b c", "d"]), ["a", "d"])
        a = self.arch()
        self.assertEqual(a.archive(lid(1), card(1, cli=5), None), "ok")
        self.assertEqual(a.items[lid(1)]["cli"], [])
        a.items[lid(2)] = {"cli": ["s2"], "at": NOW, "proj": None}
        self.assertEqual(a.touch([card(2, cli=7, last=NOW - 5), card(3, cli={"x": 1}), card(1, cli=None)], NOW, 100.0), 0)


class ReviewMiscTest(ArchBase):
    def test_old_bad_files_are_only_deleted_when_they_have_the_name_this_store_makes(self):
        d = os.path.dirname(self.apath)
        os.makedirs(d, exist_ok=True)
        mine = ["archived.json.bad-20250101-00000%d" % i for i in range(6)] + ["archived.json.bad-20250101-000009-01"]
        other = ["archived.json.bad-keep-me", "archived.json.bad-", "archived.json.bad-2025", "archived.json.backup", "archived.json.bad-20250101-000001.txt"]
        for x in mine + other:
            with open(os.path.join(d, x), "w") as f:
                f.write("x")
        self.raw("{壊れた")
        self.assertTrue(self.arch().ok)
        left = set(os.listdir(d))
        self.assertTrue(set(other) <= left, "利用者が置いた別の名前の物は消さない")
        now_mine = sorted(x for x in left if x.startswith("archived.json.bad-") and x not in other)
        self.assertEqual(len(now_mine), pr.ARCH_BAD_KEEP, "自分の形の物は新しい 5 個だけ")

    def test_an_archived_conversation_is_ok_even_without_a_card_or_an_assignment(self):
        a = self.arch()
        a.items[lid(1)] = {"cli": ["s1"], "at": 5, "proj": None}
        p = self.proj()
        self.assertEqual(a.archive(lid(1), None, None), "ok")
        self.assertEqual(a.archive(lid(1), None, p), "ok", "gone より先に「もうアーカイブ済み」")
        self.assertEqual(a.items[lid(1)]["at"], 5)
        self.assertEqual(a.archive(lid(2), None, p), "gone")

    def test_parse_accepts_more_than_the_limit_and_only_refuses_new_ones(self):
        items = {lid(i): {"cli": [], "at": 1, "proj": None} for i in range(pr.ARCH_MAX + 3)}
        self.raw({"v": 1, "ver": 4, "items": items})
        a = self.arch()
        self.assertTrue(a.ok)
        self.assertEqual((a.count(), self.bads()), (pr.ARCH_MAX + 3, []), ".bad にせず読む")
        self.assertEqual(a.archive(lid(99999), card(99999), None), "limit")
        self.assertEqual(a.archive(lid(0), card(0), None), "ok")
        self.assertEqual(a.count(), pr.ARCH_MAX + 3, "古い物は捨てない")
        self.assertEqual(a.unarchive(lid(0), None), "ok")
        self.assertEqual(a.count(), pr.ARCH_MAX + 2)

    def test_the_largest_accepted_numbers(self):
        self.raw({"v": 1, "ver": pr.ARCH_NUM_MAX - 1, "items": {lid(1): {"cli": [], "at": pr.ARCH_NUM_MAX - 1, "proj": None}}})
        a = self.arch()
        self.assertEqual((a.ver, a.items[lid(1)]["at"], self.bads()), (pr.ARCH_NUM_MAX - 1, pr.ARCH_NUM_MAX - 1, []))


class ReviewWireTest(ArchWireBase):
    def test_a_failing_sweep_does_not_stop_the_list_for_the_connection(self):
        self.stub.cards += [card(1), card(2)]
        c = self.client()
        with mock.patch.object(self.arch, "touch", side_effect=RuntimeError("boom")):
            self.settle(c, 0.4)
            got = self.wait_list(c, lambda g: lid(1) in g and lid(2) in g)
            self.assertTrue({lid(1), lid(2)} <= set(got), "一覧は今まで通り出る")
            self.settle(c, 0.4)
        self.assertEqual(sum("見回りに失敗 RuntimeError" in x for x in self.lines), 1, "同じ型は 1 回だけ記録")

    def test_a_failing_diff_send_does_not_stop_the_list_either(self):
        self.stub.cards += [card(1)]
        c = self.client(arch=False)
        self.wait_list(c, lambda g: lid(1) in g)
        with mock.patch.object(self.arch, "snapshot", side_effect=RuntimeError("boom")):
            self.assertTrue(c.send("arch 1").startswith("ok "))
            self.stub.cards.append(card(2))   # 差の送りが毎回失敗していても、変わった一覧は届く
            got = self.wait_list(c, lambda g: lid(2) in g)
        self.assertIn(lid(2), got)

    def test_ble_caps_never_say_arch(self):
        self.assertNotIn("arch", self.srv.caps(route="ble").split())
        self.assertIn("arch", self.srv.caps(route=None).split())

    def test_the_sweep_gets_the_ready_flag_of_the_card_source(self):
        self.stub.cards += [card(1)]
        c = self.client()
        seen = []
        real = self.arch.touch

        def spy(*a, **k):
            seen.append(k.get("ready"))
            return real(*a, **k)
        with mock.patch.object(self.arch, "touch", spy):
            self.settle(c, 0.5)
        self.assertTrue(seen and all(x is True for x in seen), seen)


if __name__ == "__main__":
    unittest.main()
