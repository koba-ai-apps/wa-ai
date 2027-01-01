"""以前の試験（caps climkdir）: 新しい会話の作業フォルダをスマホから作る（cli mkdir → cli mkdird）。
形の検査・名前の決まり・親の決まり・ok／exists／fail・made_dirs.json・作った後の cli dirs の送り直し・caps・権限・記録に名前と道が出ない。
試しのホーム（USERPROFILE・PC_REMOTE_HOME）だけを使い、本物の ~/.own には触れない。"""
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T

SKIP = ("/skipme/",)   # 試験の一時フォルダの道に /temp/ が入る＝候補に入れない道の表は試験用に差し替える


def b64(s):
    return pr.label_b64(s)


class NameTest(unittest.TestCase):
    def test_good_names(self):
        for n in ("新しい物", "a", "work 2", "a.b", "a-b_c", "1", "日本語 フォルダ", "x" * 100, "con_", "COM10", "AUXILIARY", "a b.c"):
            self.assertTrue(pr.mkdir_name_ok(n), n)

    def test_bad_names(self):
        bad = ["", " ", ".", "..", ".hidden", "a/b", "a\\b", "a<b", "a>b", "a:b", 'a"b', "a|b", "a?b", "a*b",
               "a\x00b", "a\nb", "a\tb", "a\x7fb", "a\x85b", "trail ", "trail.", "a. ", "x" * 101, "あ" * 101,
               "CON", "con", "PRN", "Aux", "NUL", "COM1", "com9", "LPT1", "lpt9", "CON.txt", "nul.tar.gz", "COM1 .x", "../x", "a/../b", "C:"]
        for n in bad:
            self.assertFalse(pr.mkdir_name_ok(n), repr(n))
        self.assertFalse(pr.mkdir_name_ok(None))
        self.assertFalse(pr.mkdir_name_ok(5))

    def test_length_is_utf16(self):
        self.assertTrue(pr.mkdir_name_ok("😀" * 50), "50 字＝UTF-16 で 100")
        self.assertFalse(pr.mkdir_name_ok("😀" * 51), "UTF-16 で 102")
        self.assertTrue(pr.mkdir_name_ok("あ" * 100))


class CheckArgsTest(unittest.TestCase):
    def test_shapes(self):
        self.assertEqual(pr.check_args("cli", ["mkdir", "-", b64("新しい")]), ("mkdir", None, "新しい"))
        self.assertEqual(pr.check_args("cli", ["mkdir", b64("C:\\x\\y"), b64("n")]), ("mkdir", "C:\\x\\y", "n"))
        self.assertEqual(pr.check_args("cli", ["mkdir", "-", b64("." * 5)]), ("mkdir", None, "....."), "名前の中身の照らしは受け口（bad）")
        self.assertEqual(pr.check_args("cli", ["mkdir", "-", b64("x" * 400)])[2], "x" * 400, "101〜400 字も形は壊れていない（bad で返す）")

    def test_bad_forms(self):
        for args in (["mkdir"], ["mkdir", "-"], ["mkdir", "-", "-"], ["mkdir", "-", b64("a"), b64("b")], ["mkdir", "!!", b64("a")],
                     ["mkdir", "-", "!!"], ["mkdir", b64("p"), "-"], ["mkdir", "-", b64("x" * 401)], ["mkdir", b64("p" * 401), b64("a")],
                     ["mkdir", "-", "A" * 2401], ["mkdir", "-", "_w"], ["mkdir", "-", ""]):
            with self.assertRaises(pr.Bad, msg=args):
                pr.check_args("cli", args)

    def test_line(self):
        self.assertEqual(pr.mkdird_line("bad"), "cli mkdird bad -")
        self.assertEqual(pr.mkdird_line("ok", "C:\\a\\新"), "cli mkdird ok " + b64("C:\\a\\新"))


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = os.path.realpath(self.tmp.name)
        self.home = os.path.join(self.root, "home")
        self.work = os.path.join(self.home, "work")
        self.pcr = os.path.join(self.root, "pcr")
        for d in (self.home, self.work, self.pcr):
            os.makedirs(d)
        env = mock.patch.dict(os.environ, {"USERPROFILE": self.home, "HOME": self.home, "PC_REMOTE_HOME": self.pcr})
        env.start()
        self.addCleanup(env.stop)
        skip = mock.patch.object(pr, "LIVE_DIRS_SKIP", SKIP)
        skip.start()
        self.addCleanup(skip.stop)
        self.addCleanup(self.tmp.cleanup)

    def mk(self, parent, name, cands=None):
        return pr.cli_mkdir(parent, name, [self.work] if cands is None else cands, home_dir=self.home)


class MkdirTest(Base):
    def test_home_and_candidate(self):
        w, p = self.mk(None, "新しい")
        self.assertEqual((w, p), ("ok", os.path.join(self.home, "新しい")))
        self.assertTrue(os.path.isdir(p))
        self.assertEqual(self.mk(None, "新しい"), ("exists", p), "もう有る＝exists・同じ道")
        w, p = self.mk(self.home, "second")
        self.assertEqual(w, "ok", "ホームの道をそのまま言っても同じ")
        w, p = self.mk(self.work, "sub")
        self.assertEqual((w, p), ("ok", os.path.join(self.work, "sub")))
        w, p = self.mk(self.work.upper() if os.name == "nt" else self.work, "sub2")
        self.assertEqual(w, "ok")

    def test_parent_rules(self):
        other = os.path.join(self.home, "other")
        os.makedirs(other)
        self.assertEqual(self.mk(other, "x"), ("noparent", None), "候補の外")
        self.assertEqual(self.mk(os.path.join(self.work, "無い"), "x", [os.path.join(self.work, "無い")]), ("noparent", None), "候補でも道が無い")
        self.assertEqual(self.mk(os.path.join(self.work, ".."), "x"), ("noparent", None), "字の上の .. は親にしない（ホームに着く道でも）")
        self.assertEqual(self.mk(self.work + "/../work", "x"), ("noparent", None))
        self.assertEqual(self.mk(self.root, "x", [self.root]), ("noparent", None), "ホームの上（候補でも）")
        self.assertEqual(self.mk(os.path.dirname(self.home) or self.root, "x", [self.root]), ("noparent", None))
        drive = os.path.splitdrive(self.home)[0] + os.sep if os.name == "nt" else "/"
        self.assertEqual(self.mk(drive, "x", [drive]), ("noparent", None), "ドライブの頭")
        for d in (".claude", ".ssh", ".own", "AppData", ".config", ".codex"):
            deny = os.path.join(self.home, d, "sub")
            os.makedirs(deny)
            self.assertEqual(self.mk(deny, "x", [deny]), ("noparent", None), d)
            self.assertEqual(self.mk(os.path.dirname(deny), "x", [os.path.dirname(deny)]), ("noparent", None), d)
            self.assertFalse(os.path.exists(os.path.join(deny, "x")))
        self.assertEqual(self.mk("", "x"), ("noparent", None))

    def test_net_parent(self):
        with mock.patch.object(pr, "is_net_path", lambda p: str(p).startswith(self.work)):
            self.assertEqual(self.mk(self.work, "x"), ("noparent", None), "網の先は親にできない")
            self.assertEqual(self.mk(None, "y")[0], "ok")
        self.assertEqual(pr.cli_mkdir("\\\\srv\\share\\d", "x", ["\\\\srv\\share\\d"], home_dir=self.home), ("noparent", None))

    def test_bad_names_make_nothing(self):
        before = sorted(os.listdir(self.home))
        for n in ("", ".x", "a/b", "CON", "x" * 101, "t."):
            self.assertEqual(self.mk(None, n), ("bad", None), n)
        self.assertEqual(self.mk(None, "AppData"), ("bad", None), "ホームの下の設定の置き場の名前は作らない")
        self.assertEqual(self.mk(None, "appdata"), ("bad", None))
        self.assertEqual(self.mk(None, "skipme"), ("bad", None), "候補に入れない道になる名前")
        self.assertEqual(sorted(os.listdir(self.home)), before)

    def test_path_too_long(self):
        with mock.patch.object(pr, "LIVE_DIR_MAX", len(self.home) + 5):
            self.assertEqual(self.mk(None, "abcd")[0], "ok", "LIVE_DIR_MAX ちょうど")
            self.assertEqual(self.mk(None, "abcde"), ("bad", None), "1 字超え")
        self.assertFalse(os.path.exists(os.path.join(self.home, "abcde")))

    def test_file_with_same_name(self):
        with open(os.path.join(self.home, "afile"), "w") as f:
            f.write("x")
        self.assertEqual(self.mk(None, "afile"), ("bad", None))

    def test_os_error_is_fail(self):
        for exc in (PermissionError("x"), OSError("disk")):
            with mock.patch("os.mkdir", side_effect=exc):
                self.assertEqual(self.mk(None, "x"), ("fail", None), repr(exc))

    def test_existing_link_into_key_place_is_refused(self):
        ssh = os.path.join(self.home, ".ssh")
        os.makedirs(ssh)
        link = os.path.join(self.work, "lnk")
        try:
            if os.name == "nt":
                r = subprocess.run(["cmd", "/c", "mklink", "/J", link, ssh], capture_output=True)
                if r.returncode != 0:
                    self.skipTest("接合点を作れない")
            else:
                os.symlink(ssh, link)
        except (OSError, NotImplementedError):
            self.skipTest("リンクを作れない")
        self.assertEqual(self.mk(self.work, "lnk"), ("bad", None), "鍵の置き場を指す物は exists にしない")


    def link(self, link, dest):
        """link から dest への接合点（Windows）・記号リンク（他）。作れなければ試験を飛ばす。"""
        try:
            if os.name == "nt":
                r = subprocess.run(["cmd", "/c", "mklink", "/J", link, dest], capture_output=True)
                if r.returncode != 0:
                    self.skipTest("接合点を作れない")
            else:
                os.symlink(dest, link)
        except (OSError, NotImplementedError):
            self.skipTest("リンクを作れない")

    def test_existing_folder_is_taken_unless_made_or_empty(self):
        """元から有る中身のあるフォルダは、親「-」＋名前でも控えず候補にも入れない（taken）。前に作った物・空の物だけ exists。"""
        docs = os.path.join(self.home, "Documents")
        os.makedirs(docs)
        with open(os.path.join(docs, "a.txt"), "w") as f:
            f.write("x")
        self.assertEqual(self.mk(None, "Documents"), ("taken", None))
        self.assertEqual(self.mk(self.work, "Documents"), ("ok", os.path.join(self.work, "Documents")), "別の親の同名は別の物")
        empty = os.path.join(self.home, "emp")
        os.makedirs(empty)
        self.assertEqual(self.mk(None, "emp"), ("exists", empty), "中が空")
        mine = os.path.join(self.home, "mine")
        os.makedirs(mine)
        with open(os.path.join(mine, "b.txt"), "w") as f:
            f.write("x")
        self.assertEqual(self.mk(None, "mine"), ("taken", None), "控えに無ければ中身ありは taken")
        w, p = pr.cli_mkdir(None, "mine", [self.work], home_dir=self.home, made=[mine.upper() if os.name == "nt" else mine])
        self.assertEqual((w, p), ("exists", mine), "前に自分が作った物（made）は中身が増えていても exists")
        pr.made_dirs_add(mine)
        self.assertEqual(self.mk(None, "mine"), ("exists", mine), "made_dirs.json の控えも読む")

    def test_real_parent_net_or_skip_is_noparent(self):
        dest = os.path.join(self.home, "netdest")
        skip = os.path.join(self.root, "skipme", "x")
        os.makedirs(dest)
        os.makedirs(skip)
        lnk = os.path.join(self.work, "lnk")
        self.link(lnk, dest)
        lnk2 = os.path.join(self.work, "lnk2")
        self.link(lnk2, skip)
        with mock.patch.object(pr, "is_net_path", lambda p: "netdest" in str(p)):   # 接合点の先が網の先
            self.assertEqual(self.mk(lnk, "x", [lnk]), ("noparent", None))
        self.assertEqual(self.mk(lnk2, "x", [lnk2]), ("noparent", None), "接合点の先が候補に入れない道")
        self.assertEqual(os.listdir(dest), [])
        self.assertEqual(os.listdir(skip), [])
        if os.name == "nt":
            win = os.environ.get("SystemRoot") or "C:\\Windows"
            lw = os.path.join(self.work, "lw")
            self.link(lw, win)
            self.assertEqual(self.mk(lw, "x", [lw]), ("noparent", None), "接合点の先が C:\\Windows")

    def test_real_target_net_or_skip_is_bad(self):
        dest = os.path.join(self.home, "netdest")
        skip = os.path.join(self.root, "skipme", "y")
        os.makedirs(dest)
        os.makedirs(skip)
        self.link(os.path.join(self.work, "lnk"), dest)
        self.link(os.path.join(self.work, "lnk2"), skip)
        with mock.patch.object(pr, "is_net_path", lambda p: "netdest" in str(p)):
            self.assertEqual(self.mk(self.work, "lnk"), ("bad", None), "作る物の実の道が網の先")
        self.assertEqual(self.mk(self.work, "lnk2"), ("bad", None), "作る物の実の道が候補に入れない道")
        self.assertEqual(os.listdir(skip), [])

    def test_failed_recheck_removes_the_new_folder(self):
        """作った後の照らしが通らなければ、今作った空のフォルダは片付ける（有った物は残す）。"""
        with mock.patch.object(pr, "_mkdir_root_ok", return_value=False):
            self.assertEqual(self.mk(None, "zz"), ("bad", None))
        self.assertFalse(os.path.exists(os.path.join(self.home, "zz")), "作ったフォルダが残らない")
        keep = os.path.join(self.home, "keep")
        os.makedirs(keep)
        with mock.patch.object(pr, "_mkdir_root_ok", return_value=False):
            self.assertEqual(self.mk(None, "keep"), ("bad", None))
        self.assertTrue(os.path.isdir(keep), "元から有った物は消さない")
        calls = []
        real = pr._mkdir_real_skip
        with mock.patch.object(pr, "_mkdir_real_skip", lambda p: calls.append(p) or len(calls) >= 3 or real(p)):   # 作る前は通り、作った後だけ当たる
            self.assertEqual(self.mk(None, "late"), ("bad", None))
        self.assertFalse(os.path.exists(os.path.join(self.home, "late")))


class MadeDirsTest(Base):
    def test_add_order_dedup_limit(self):
        ds = []
        for i in range(20):
            d = os.path.join(self.home, "d%02d" % i)
            os.makedirs(d)
            ds.append(d)
            self.assertTrue(pr.made_dirs_add(d))
        got = pr.made_dirs_load()
        self.assertEqual(len(got), pr.MADE_DIRS_MAX)
        self.assertEqual(got[0], ds[-1], "新しい順")
        self.assertEqual(got, ds[::-1][:16])
        pr.made_dirs_add(ds[10])
        self.assertEqual(pr.made_dirs_load()[0], ds[10])
        self.assertEqual(len(pr.made_dirs_load()), 16, "同じ道は 1 つ")
        self.assertEqual(sum(1 for x in pr.made_dirs_load() if x == ds[10]), 1)
        self.assertFalse([f for f in os.listdir(self.pcr) if f.endswith(".tmp")], "書いてから入れ替え＝tmp は残らない")

    def test_file_is_under_home_of_receiver(self):
        self.assertEqual(pr.made_dirs_path(), os.path.join(self.pcr, "made_dirs.json"))
        pr.made_dirs_add(self.work)
        with open(pr.made_dirs_path(), encoding="utf-8") as f:
            self.assertEqual(json.load(f), {"dirs": [self.work]})

    def test_broken_files(self):
        p = pr.made_dirs_path()
        self.assertEqual(pr.made_dirs_load(), [], "無い")
        for body in ("{壊れた", "", "[]", "null", '{"dirs": 5}', '{"dirs": {"a": 1}}', '"x"'):
            with open(p, "w", encoding="utf-8") as f:
                f.write(body)
            self.assertEqual(pr.made_dirs_load(), [], body)
            self.assertTrue(pr.made_dirs_add(self.work), "壊れていても足せる（作り直す）")
            self.assertEqual(pr.made_dirs_load(), [self.work])
            os.remove(p)
        with open(p, "w", encoding="utf-8") as f:
            json.dump({"dirs": [3, None, "", "x" * 400, "a\nb", self.work, self.work, ["y"], os.path.join(self.home, "b")]}, f)
        self.assertEqual(pr.made_dirs_load(), [self.work, os.path.join(self.home, "b")], "字でない・長すぎ・制御の字・重なりは捨てる")

    def test_candidates_include_made_and_drop_gone(self):
        proj = os.path.join(self.root, "projects", "p")
        os.makedirs(proj)
        hist = os.path.join(self.home, "hist")
        os.makedirs(hist)
        with open(os.path.join(proj, "s.jsonl"), "w", encoding="utf-8") as f:
            f.write(json.dumps({"type": "user", "cwd": hist}) + "\n")
        a = os.path.join(self.home, "madeA")
        b = os.path.join(self.home, "madeB")
        os.makedirs(a)
        os.makedirs(b)
        pr.made_dirs_add(a)
        pr.made_dirs_add(b)
        root = os.path.dirname(proj)
        got = [p for _, p in pr.cli_dirs(root=root, home_dir=self.home)]
        self.assertEqual(got, [b, a, hist], "作った物（新しい順）が記録の cwd の前")
        os.rmdir(a)
        self.assertEqual([p for _, p in pr.cli_dirs(root=root, home_dir=self.home)], [b, hist], "無くなった物は出さない")
        self.assertEqual([p for _, p in pr.cli_dirs(cfg={}, root=root, home_dir=self.home)], [hist],
                         "cfg を渡した呼び方（既存の試験）は made_dirs.json を読まない")
        self.assertEqual([p for _, p in pr.cli_dirs(cfg={}, root=root, home_dir=self.home, made=[b])], [b, hist])
        with mock.patch.object(pr, "LIVE_DIRS", 1):
            self.assertEqual([p for _, p in pr.cli_dirs(root=root, home_dir=self.home)], [b], "上限は今までどおり")

    def test_made_dir_in_config_order(self):
        a = os.path.join(self.home, "cfgdir")
        m = os.path.join(self.home, "mm")
        os.makedirs(a)
        os.makedirs(m)
        proj = os.path.join(self.root, "projects")
        os.makedirs(proj)
        got = [p for _, p in pr.cli_dirs(cfg={"cli_dirs": [a]}, root=proj, home_dir=self.home, made=[m, a])]
        self.assertEqual(got, [a, m], "config の次・同じ道は 1 つ")


class ServerTest(T.ConvServerBase):
    def setUp(self):
        super().setUp()
        self.home = os.path.join(self.dir.name, "home")
        self.work = os.path.join(self.home, "work")
        self.pcr = os.path.join(self.dir.name, "pcr")
        for d in (self.home, self.work, self.pcr):
            os.makedirs(d)
        for p in (mock.patch.dict(os.environ, {"USERPROFILE": self.home, "HOME": self.home, "PC_REMOTE_HOME": self.pcr}),
                  mock.patch.object(pr, "LIVE_DIRS_SKIP", SKIP)):
            p.start()
            self.addCleanup(p.stop)
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k if k in ("claude", "codex") else None,
                            runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                            conv_root=os.path.dirname(self.proj))
        self.srv.agents = self.ag
        self.srv.cards = pr.ConvCards(self.srv.cards, self.ag)
        self.srv.cli_dirs_val = [("work", self.work)]
        self.srv.cli_dirs_at = time.monotonic()   # 10 分は作り直さない

    def tearDown(self):
        self.ag.live_close_all()
        super().tearDown()

    def dirs_of(self, line):
        return [T.unb64(x.split(",")[1]) for x in line.split(" ")[3:] if "," in x]

    def mkdir(self, c, parent, name, want=None):
        c.conv = []
        arg = "-" if parent is None else b64(parent)
        self.assertTrue(c.send("cli mkdir %s %s" % (arg, b64(name))).startswith("ok "))
        got = self.until(c, lambda x: x.startswith("cli mkdird ")).split(" ")
        self.assertEqual(len(got), 4, got)
        if want:
            self.assertEqual(got[2], want, got)
        return got[2], ("" if got[3] == "-" else T.unb64(got[3]))

    def test_caps_and_ok_flow(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertIn(" climkdir", c.caps)
        self.assertIn(" clinew2", c.caps, "今の caps は変えない")
        self.assertTrue(c.send("sessions 7").startswith("ok "))
        self.until(c, lambda x: x.startswith("cli dirs "))
        word, path = self.mkdir(c, None, "新しい仕事")
        self.assertEqual((word, path), ("ok", os.path.join(self.home, "新しい仕事")))
        self.assertTrue(os.path.isdir(path))
        line = self.until(c, lambda x: x.startswith("cli dirs ") and b64(path).rstrip("=") in x)
        self.assertIn(path, self.dirs_of(line), "作ったフォルダが候補に入っている")
        order = [x.split(" ")[1] for x in c.conv if x.startswith(("cli mkdird", "cli dirs"))]
        self.assertEqual(order[:2], ["mkdird", "dirs"], "mkdird の後に dirs")
        self.assertEqual(pr.made_dirs_load(), [path])
        self.assertEqual(self.srv.cli_dirs_val[0], ("新しい仕事", path))
        # 同じ名前＝exists（候補に入ったまま・続けて cli dirs）
        word, path2 = self.mkdir(c, None, "新しい仕事", "exists")
        self.assertEqual(path2, path)
        self.until(c, lambda x: x.startswith("cli dirs "))
        # 候補（work）の下・作った物の下にも
        self.assertEqual(self.mkdir(c, self.work, "sub")[0], "ok")
        self.assertEqual(self.mkdir(c, path, "孫")[0], "ok", "作った直後に候補へ入っている＝その下にも作れる")
        c.close()

    def test_other_connection_gets_new_dirs(self):
        a = T.Client(self.srv.port)
        b = T.Client(self.srv.port, key=T.OTHER, dev="f7")
        for c in (a, b):
            c.send("ping")
            self.assertTrue(c.send("sessions 7").startswith("ok "))
            self.until(c, lambda x: x.startswith("cli dirs "))
        word, path = self.mkdir(a, None, "共有")
        self.assertEqual(word, "ok")
        want = lambda x: x.startswith("cli dirs ") and b64(path).rstrip("=") in x   # noqa: E731
        end, got = time.time() + 8, []
        while time.time() < end and not got:   # サーバーは 2 秒 ping が無いと切る＝両方の接続で ping しながら待つ
            a.send("ping")
            b.send("ping")
            got = [x for x in b.conv if want(x)]
            time.sleep(0.1)
        self.assertTrue(got, "見ている別の接続へも送り直される")
        self.assertIn(path, self.dirs_of(got[-1]))
        self.assertFalse([x for x in b.conv if x.startswith("cli mkdird")], "mkdird は聞いた接続だけ")
        n = len([x for x in a.conv if x.startswith("cli dirs ") and b64(path).rstrip("=") in x])
        for _ in range(6):   # 見回り（2 秒ごと）が 1 回りする間（サーバーは 2 秒 ping が無いと切る）
            time.sleep(0.5)
            a.send("ping")
        self.assertEqual(len([x for x in a.conv if x.startswith("cli dirs ") and b64(path).rstrip("=") in x]), n,
                         "聞いた接続へ見回りが同じ行をもう一度送らない")
        a.close()
        b.close()

    def test_results(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        other = os.path.join(self.home, "other")
        os.makedirs(other)
        self.assertEqual(self.mkdir(c, None, ".hidden", "bad"), ("bad", ""))
        self.assertEqual(self.mkdir(c, None, "CON", "bad"), ("bad", ""))
        self.assertEqual(self.mkdir(c, other, "x", "noparent"), ("noparent", ""))
        self.assertEqual(self.mkdir(c, self.home + os.sep + "work" + os.sep + "..", "x", "noparent"), ("noparent", ""))
        with mock.patch("os.mkdir", side_effect=PermissionError("x")):
            self.assertEqual(self.mkdir(c, None, "x", "fail"), ("fail", ""))
        self.assertFalse([x for x in c.conv if x.startswith("cli dirs ")], "失敗の時は候補の行を送り直さない")
        self.assertFalse(os.path.exists(pr.made_dirs_path()), "失敗の時は控えない")
        self.assertEqual(self.srv.cli_dirs_val, [("work", self.work)])
        c.close()

    def test_taken_is_not_remembered(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        docs = os.path.join(self.home, "Documents")
        os.makedirs(docs)
        with open(os.path.join(docs, "a.txt"), "w") as f:
            f.write("x")
        self.assertEqual(self.mkdir(c, None, "Documents", "taken"), ("taken", ""))
        self.assertFalse([x for x in c.conv if x.startswith("cli dirs ")], "taken は候補の行を送り直さない")
        self.assertFalse(os.path.exists(pr.made_dirs_path()), "taken は控えない")
        self.assertEqual(self.srv.cli_dirs_val, [("work", self.work)])
        c.close()

    def test_bad_forms_cut(self):
        for cmd in ("cli mkdir", "cli mkdir -", "cli mkdir - !!", "cli mkdir - -", "cli mkdir - %s extra" % b64("a")):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send(cmd).startswith("ng "), cmd)
            c.close()

    def test_permission_same_as_new2(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.srv.title_check = lambda: "strict"
        self.assertEqual(self.mkdir(c, None, "x", "stop"), ("stop", ""))
        self.assertFalse(os.path.exists(os.path.join(self.home, "x")), "止めるスイッチの間は作らない")
        self.srv.title_check = lambda: "log"
        self.assertEqual(self.mkdir(c, None, "x", "ok")[0], "ok")
        self.srv.agents = None   # CLI の会話を扱わないサーバー
        self.assertEqual(self.mkdir(c, None, "y", "none"), ("none", ""))
        self.assertFalse(os.path.exists(os.path.join(self.home, "y")))
        c2 = T.Client(self.srv.port)
        c2.send("ping")
        self.assertNotIn(" climkdir", c2.caps, "agents の無い受け口は caps に出さない")
        c.close()
        c2.close()

    def test_log_has_no_name_nor_path(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        with mock.patch.object(pr, "log") as lg:
            self.mkdir(c, None, "秘密の名前XYZ", "ok")
            self.mkdir(c, None, "秘密の名前XYZ", "exists")
            self.mkdir(c, None, "..", "bad")
        text = "\n".join(str(x) for call in lg.call_args_list for x in call.args)
        self.assertIn("新しいフォルダを作る", text)
        self.assertNotIn("秘密の名前XYZ", text)
        self.assertNotIn(self.home, text)
        c.close()

    def test_rebuild_does_not_overwrite_a_newer_folder(self):
        calls = []

        def fake(root=None):
            calls.append(1)
            if len(calls) == 1:
                self.srv.made_gen += 1   # 作っている間にフォルダが作られた
            return [("v%d" % len(calls), "/x")]
        with mock.patch.object(pr, "cli_dirs", fake):
            self.srv.cli_dirs_at = -1e9
            self.srv._cli_dirs()
            end = time.time() + 5
            while time.time() < end and not (len(calls) >= 2 and not self.srv.cli_dirs_busy.locked()):
                time.sleep(0.02)
        self.assertEqual(len(calls), 2, "古い作りは捨てて作り直す")
        self.assertEqual(self.srv.cli_dirs_val, [("v2", "/x")])


if __name__ == "__main__":
    unittest.main()
