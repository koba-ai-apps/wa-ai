# -*- coding: utf-8 -*-
"""段1a 試験: 組む時に決まる値の集約（pcr_defaults）と2通りの組み方（TACT_FLAVOR）。

- 自分用の値の表が前と同じ: 段1a の前の版（04ef6865）の pc_remote.py・pcr_update.py を読み込み、大文字の名前の値をまるごと比べる＋書き写した表。
- 公開の既定の値の表（空・無効・仮の名前・OS の標準の置き場）。
- flavor の判定（private が無ければ組まずに止まる・public では private を読まない・ビルドした物は焼いた物だけ）。
- 公開版は守りの除外の道へ公開の置き場（Windows はホーム直下 ~/.waai）を足す（自分用は足さない＝前と同じ）。
- 組む台本: public でも生成物（FLAVOR=public）を書く・印があるのに TACT_FLAVOR=own なら止まる・追跡外の pcr_defaults_private.py があれば止まる。
- ビルドした物に生成物が無ければ止まる・固めていない時に公開の既定へ替われば標準エラーに1行。
- tact-private/defaults.properties の値の二重持ち（サーバーとスマホ）が揃っている。公開のビルドの pair の命令の字（am broadcast の -n）。

手元で（pc-remote の中で）: python -m unittest test_pc_remote_defaults
"""
import functools
import importlib.util
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import types
import unittest
from unittest import mock

import installer.gen_defaults as gen
import make_task
import pc_remote as pr
import pcr_defaults as pd
import pcr_install
import pcr_update
import setup_pc

HERE = os.path.dirname(os.path.abspath(__file__))
BASE_COMMIT = "04ef6865"   # 段1a の前の版（固定の commit・自分用の値を丸ごと比べる元・main の先頭が進んでも替えない）
BASE_1B1 = "343060f6"      # 段1b-1 の前の版（iss・task.xml・pcr_update.TASK_XML の前の本文を比べる元）
IS_OWN = pd.FLAVOR == "own"
# 段1a の後に、別の段の都合で意図して値を変えた定数（前の版と丸ごと比べる所から外す・値は各段の試験が固定している）:
#   CAN_WORDS（語 sug を足した・caps sug）・CAP_DEFAULT（鍵 sg を足した・同じ段）・SRVQ_WAIT（語 dialog・pcwait を足した・サーバー）
CHANGED_SINCE_BASE = ("CAN_WORDS", "CAP_DEFAULT", "CLI_SAY_SHOW_S", "CLI_SAY_QUIET_S", "CLI_SAY_MIN_S", "CLI_SAY_GAP_S", "SIDE_WANT", "SIDE_CODEX_WANT", "SRVQ_WAIT",
                      "CHOOSER_WORDS", "SRVQ_DONE")
# CHOOSER_WORDS は（Claude のアプリの 2 画面）で split を足した・SRVQ_DONE は later を足した
# Claude の設定・フック（~/.claude/settings*・hooks/）への書き込みの禁止は「自動」の会話だけの別の定数（LIVE_DENY_AUTO_*）＝LIVE_DENY_BASH・EDIT・POWERSHELL は前の版のまま
# SIDE_WANT・SIDE_CODEX_WANT は（コンテキスト）で圧縮の行（compact_boundary・isCompactSummary・compacted）を足した
# CLI_SAY_* の待ちは（送る道）で 15→8・1.5→0.7・2.0→1.0・1.0→0.4 に縮めた（値は test_pc_remote_clisay が固定）

# 段1a の前に pc_remote.py・pcr_update.py に直に書いてあった値の写し（前の版が読めない台でもこの表と比べる）
#   本物の住所・名前（配布サーバー・網の頭・網の名前・旧い名乗り・発行者・アプリの識別）は tact-private/golden.properties（公開の写しには載らない）から読む。
#   無い台（公開の写し）では、本物の値と比べる確かめだけを飛ばす（skip＝実行の最後の「skipped」に数が出る・理由は GOLDEN_SKIP）。
GOLDEN_PATH = os.path.join(pd.repo_root(HERE), "tact-private", "golden.properties")
GOLDEN_SKIP = "tact-private/golden.properties が無い（公開の写し）＝本物の値の確かめは飛ばした"


def _load_golden():
    if not os.path.isfile(GOLDEN_PATH):
        return None
    with open(GOLDEN_PATH, encoding="utf-8") as f:
        g = pd.parse_properties(f.read())
    return {
        "usage_urls": pd._csv(g["usage_urls"]),
        "bases": pd._csv(g["bases"]),
        "wifi_prefixes": pd._csv(g["wifi_prefixes"]),
        "lan_names": pd._csv(g["lan_names"]),
        "site_nets": pd._csv(g["site_nets"]),
        "legacy_labels": dict(x.split("=", 1) for x in pd._csv(g["legacy_labels"])),
        "inst_publisher": g["inst_publisher"],
        "inst_app_id": g["inst_app_id"],
        "inst_publisher_words": pd._csv(g["inst_publisher_words"]),
        "live_deny_read_own": g["live_deny_read_own"],
        "guard_dir_own": g["guard_dir_own"],
        "guard_word_own": g["guard_word_own"],
        "slack_script": g["slack_script"],
        "slack_hook": g["slack_hook"],
        "slack_to": g["slack_to"],
    }


GOLDEN = _load_golden()   # 無ければ None
GOLDEN_FAIL = "自分用の組み（FLAVOR=own）なのに tact-private/golden.properties が無い＝本物の値の確かめができない（飛ばすのは公開の組みだけ）"


def _golden_or_none():
    """golden（無ければ None＝公開のビルドでは本物の値を使わない）。自分用のビルドで無ければ落とす。"""
    if GOLDEN is None and IS_OWN:
        raise AssertionError(GOLDEN_FAIL)
    return GOLDEN


def needs_golden(fn):
    """本物の値と比べる確かめ: 自分用のビルドで golden が無ければ落とす・公開のビルドなら飛ばす（実行の最後の skipped に数が出る）。"""
    @functools.wraps(fn)
    def w(self, *a, **k):
        if _golden_or_none() is None:
            self.skipTest(GOLDEN_SKIP)
        return fn(self, *a, **k)
    return w


def _golden_iss_words():
    """公開の iss・定義に出てはいけない本物の言葉（発行者の中の名前・アプリの識別の頭）。公開のビルドで golden が無ければ空。"""
    g = _golden_or_none()
    return () if g is None else g["inst_publisher_words"] + (g["inst_app_id"][:8],)


def _public_net_prefixes():
    """公開のビルドの確かめに使う網の頭: 偽の網と、golden があれば本物の網の頭の両方。"""
    g = _golden_or_none()
    return ("192.168.1.",) + (tuple(g["wifi_prefixes"]) if g else ())

GOLDEN_LIVE_DENY_READ_PRE = ("Read(~/.ssh/**)", "Read(~/.claude/.credentials.json)", "Read(~/.codex/auth.json)", "Read(~/.own/**)")   # この後ろに golden の置き場の1つ・次の1つ
GOLDEN_LIVE_DENY_READ_POST = ("Read(~/.own/pc-remote-release/**)",)
GOLDEN_LIVE_DENY_EDIT = ("Edit(~/.own/**)", "Write(~/.own/**)", "Edit(~/.ssh/**)", "Write(~/.ssh/**)",
                         "Edit(~/.claude/settings*.json)", "Write(~/.claude/settings*.json)")
GOLDEN_GUARD_DIRS_PRE = ("~/.own", "~/.ssh", "~/.claude", "~/.codex")   # この後ろに golden の置き場の1つ
GOLDEN_GUARD_WORDS_PRE = (".own", ".ssh", ".claude", ".codex")   # この後ろに golden の言葉・"credentials"
GOLDEN_OBJ_DENY_HOME = (".claude", ".ssh", ".own", ".gnupg", ".aws", ".codex", ".gemini", ".config", ".azure", ".kube", ".docker", "AppData")
GOLDEN_OBJ_KEY_DIRS = (".ssh", ".gnupg", ".aws", ".azure", ".kube", ".docker", ".own")
GOLDEN_SIDE_KEY_DIRS = (".ssh", ".own", ".codex", ".claude")

PROPS = """# 試験用
lan.nets=192.168.1.0/24=甲,10.1.2.0/24
update.hosts=http://192.168.1.5:1
usage.urls=http://192.168.1.5:1/u
slack=1
slack.script=~/.x/notify.py
slack.hook=~/.x/hook
slack.to=x-room
labels=aa=あ,bb=い
pkg.remote=x.remote
pkg.update=x.update
data.dir=~/.xx/pc
data.root=~/.xx
inst.app_name=xapp
inst.publisher=X Co (x-tools)
inst.app_id=11111111-2222-3333-4444-555555555555
task.name=x-task
task.update=x-task-update
"""


def _have_commit(commit):
    """その commit が git の履歴にあるか（公開の写し・浅い clone・git の無い台では無い＝前の版と比べる試験は飛ばす）。"""
    try:
        r = subprocess.run(["git", "cat-file", "-e", "%s^{commit}" % commit], cwd=HERE, capture_output=True, timeout=60)
    except (OSError, subprocess.SubprocessError):
        return False
    return r.returncode == 0


def _git_show(path, commit=None):
    """前の版の本文。履歴が無い（公開の写し・浅い clone）時は None＝呼ぶ側の試験は飛ばす。"""
    if not _have_commit(commit or BASE_COMMIT):
        return None
    try:
        r = subprocess.run(["git", "show", "%s:%s" % (commit or BASE_COMMIT, path)], cwd=HERE, capture_output=True, timeout=60)
    except (OSError, subprocess.SubprocessError):
        return None
    return r.stdout.decode("utf-8") if r.returncode == 0 else None


def _load_old(name, path):
    """前の版の本文を別の名前で読み込む（今の版の pc_remote・pcr_update とは別の物）。無ければ None。"""
    src = _git_show(path)
    if src is None:
        return None
    m = types.ModuleType(name)
    m.__file__ = os.path.join(HERE, os.path.basename(path))
    sys.modules[name] = m
    try:
        exec(compile(src, m.__file__, "exec"), m.__dict__)
    finally:
        del sys.modules[name]
    return m


def _comparable(v):
    if isinstance(v, re.Pattern):
        return ("re", v.pattern, v.flags)
    if isinstance(v, (str, int, float, bool, bytes, type(None))):
        return v
    if isinstance(v, (tuple, list)):
        return tuple(_comparable(x) for x in v)
    if isinstance(v, (dict, set, frozenset)):
        return None   # 順や中身が実行で変わる物がある＝この比べでは見ない（辞書の表は個別の試験が持つ）
    return None


class OldTableSame(unittest.TestCase):
    """自分用の値の表が段1a の前と同じ（値を移しただけ）。"""

    @classmethod
    def setUpClass(cls):
        if not IS_OWN:
            raise unittest.SkipTest("自分用の組み方ではない（公開の組み方では自分用の表は無い）")

    @needs_golden
    def test_golden_private_values(self):
        """本物の住所・名前の表（tact-private/golden.properties の期待）が前と同じ。"""
        self.assertEqual(pr.USAGE_URLS, GOLDEN["usage_urls"])
        self.assertEqual(pcr_update.BASES, GOLDEN["bases"])
        self.assertEqual(pr.WIFI_PREFIXES, GOLDEN["wifi_prefixes"])
        self.assertEqual(pr.WIFI_PREFIX, GOLDEN["wifi_prefixes"][0])
        self.assertEqual(pr.LEGACY_LABELS, GOLDEN["legacy_labels"])
        self.assertEqual((pd.INST_PUBLISHER, pd.INST_APP_ID), (GOLDEN["inst_publisher"], GOLDEN["inst_app_id"]))
        # 守りの置き場（自分用の鍵の置き場の名前は golden）・知らせの台本の道・鍵の置き場・送り先の名前（前の字のまま）
        self.assertEqual((pd.SLACK_SCRIPT, pd.SLACK_HOOK, pd.SLACK_TO), (GOLDEN["slack_script"], GOLDEN["slack_hook"], GOLDEN["slack_to"]))
        self.assertEqual(pr.LIVE_DENY_READ, GOLDEN_LIVE_DENY_READ_PRE + (GOLDEN["live_deny_read_own"],) + GOLDEN_LIVE_DENY_READ_POST)
        self.assertEqual(pr.HOOKPERM_GUARD_DIRS, GOLDEN_GUARD_DIRS_PRE + (GOLDEN["guard_dir_own"],))
        self.assertEqual(pr.HOOKPERM_GUARD_WORDS, GOLDEN_GUARD_WORDS_PRE + (GOLDEN["guard_word_own"], "credentials"))

    def test_golden_tables(self):
        self.assertEqual(pr.PKG, "io.github.kobaaiapps.waai")
        self.assertEqual(pcr_update.PKG, "io.github.kobaaiapps.pcremote")
        self.assertIs(pd.SLACK, True)
        self.assertEqual(pr.LIVE_DENY_EDIT, GOLDEN_LIVE_DENY_EDIT)
        self.assertEqual(pr.OBJ_DENY_HOME, GOLDEN_OBJ_DENY_HOME)
        self.assertEqual(pr.OBJ_KEY_DIRS, GOLDEN_OBJ_KEY_DIRS)
        self.assertEqual(pr.SIDE_KEY_DIRS, GOLDEN_SIDE_KEY_DIRS)
        # 段1b-1: インストーラー・予定作業の値（前の iss・pcr_install・pcr_update に書いてあった字のまま）
        self.assertEqual(pd.INST_APP_NAME, "pc-remote")   # 発行者・アプリの識別は golden（test_golden_private_values）
        self.assertEqual((pd.TASK_NAME, pd.TASK_UPDATE), ("pc-remote", "pc-remote-update"))
        self.assertEqual((pcr_install.TASK, pcr_install.TASK_UPDATE, pcr_update.TASK, setup_pc.TASK), ("pc-remote", "pc-remote-update", "pc-remote-update", "pc-remote"))

    @needs_golden
    def test_slack_defaults_same_as_before(self):
        """段1b-2: 知らせの台本の道・鍵の置き場・送り先は、本体の直書きから設定へ移した＝自分用は前と同じ道・同じ送り先で動く（期待は golden から）。"""
        home = os.path.expanduser("~")
        old_script = os.path.join(home, *GOLDEN["slack_script"][2:].split("/"))   # 「~/」の後ろ
        old_hook = os.path.join(home, *GOLDEN["slack_hook"][2:].split("/"))
        seen = []

        def isfile(p):
            seen.append(os.path.normcase(p))
            return True
        with mock.patch.object(pr, "FROZEN", False), mock.patch("os.path.isfile", isfile):
            n = pr.Notifier({})
            self.assertEqual(n.slack_paths(), (sys.executable, old_script))
            self.assertTrue(n.can_slack())
        self.assertIn(os.path.normcase(old_script), seen)
        self.assertIn(os.path.normcase(old_hook), seen)
        calls = []
        with mock.patch.object(pr, "FROZEN", False), mock.patch("os.path.isfile", lambda p: True), \
                mock.patch("subprocess.run", lambda cmd, **k: (calls.append(cmd), subprocess.CompletedProcess(cmd, 0))[1]):
            pr.Notifier({}, pc="PC")._send_slack("ok", "t", "x")
        self.assertEqual(calls[0][:4], [sys.executable, old_script, "--to", GOLDEN["slack_to"]])
        # 送り先の名前が空なら台本を呼ばない・見込みも無し
        with mock.patch.object(pr, "FROZEN", False), mock.patch("os.path.isfile", lambda p: True), mock.patch.object(pd, "SLACK_TO", ""), \
                mock.patch("subprocess.run", side_effect=AssertionError("台本を呼んだ")):
            with self.assertRaises(FileNotFoundError):
                pr.Notifier({}, pc="PC")._send_slack("ok", "t", "x")
            self.assertFalse(pr.Notifier({}).can_slack())

    @needs_golden
    def test_site_words_same_as_before(self):
        """段1b-2: 「拠点／家」の言葉は本体の直書きから lan.nets の名前へ移した＝自分用は前と同じ字（記録・CLI の訳に出る）。期待の網と名前は golden から。"""
        p1, p2 = GOLDEN["wifi_prefixes"]
        n1, n2 = GOLDEN["lan_names"]
        self.assertEqual(pd.lan_names(), (n1, n2))
        self.assertEqual((pr.site_name(p1), pr.site_name(p2), pr.site_name("10.9.9.")), (n1, n2, "網"))
        self.assertEqual((pr.site_net(p1), pr.site_net(p2)), tuple(GOLDEN["site_nets"]))
        self.assertEqual(pr.site_names_text(), "・".join((n1, n2)))
        self.assertEqual(pr.wifi_pick([], [], None), (None, "%sの印が未設定（wifi-here --save）" % GOLDEN["site_nets"][0], None))

    def test_data_dir_same_as_before(self):
        home = os.path.expanduser("~")
        with mock.patch.dict(os.environ):
            os.environ.pop("PC_REMOTE_HOME", None)
            os.environ.pop("PC_REMOTE_INBOX", None)
            self.assertEqual(pd.data_dir(), os.path.join(home, ".own", "pc-remote"))
            self.assertEqual(pr.home(), os.path.join(home, ".own", "pc-remote"))
            self.assertEqual(pr.inbox_root(), os.path.join(home, ".own", "inbox"))
        self.assertEqual(pd.data_root(), os.path.join(home, ".own"))
        self.assertEqual((pd.guard_extra_roots(), pd.guard_extra_tops(), pd.guard_extra_names()), ((), (), ()))
        self.assertEqual(pd.guard_roots(), ("~/.own",))

    def test_env_override_still_wins(self):
        with mock.patch.dict(os.environ, {"PC_REMOTE_HOME": "X:/h", "PC_REMOTE_INBOX": "X:/i"}):
            self.assertEqual(pr.home(), "X:/h")
            self.assertEqual(pr.inbox_root(), "X:/i")

    def test_all_upper_constants_same_as_old_pc_remote(self):
        old = _load_old("pc_remote_old_1a", "pc-remote/pc_remote.py")
        if old is None:
            self.skipTest("前の版 %s を git から読めない（上の書き写した表だけ）" % BASE_COMMIT)
        same = diff = 0
        for k in sorted(vars(old)):
            if not k.isupper() or k in ("VERSION",) + CHANGED_SINCE_BASE:
                continue
            a = _comparable(getattr(old, k))
            if a is None:
                continue
            self.assertTrue(hasattr(pr, k), "前にあった名前が無くなった: " + k)
            b = _comparable(getattr(pr, k))
            if a != b:
                diff += 1
                self.fail("値が前と違う: %s\n前: %r\n今: %r" % (k, a, b))
            same += 1
        self.assertGreater(same, 400)   # 大文字の定数をまるごと比べた（数が極端に少なければ比べ損ね）

    def test_pcr_update_constants_same_as_old(self):
        old = _load_old("pcr_update_old_1a", "pc-remote/pcr_update.py")
        if old is None:
            self.skipTest("前の版 %s を git から読めない" % BASE_COMMIT)
        for k in sorted(vars(old)):
            if k.isupper():
                if k == "TASK_XML":   # 段1b-1: URI の名前だけ __TASK__ に替えた（自分用の名前を入れれば前と同じ字）
                    self.assertEqual(old.TASK_XML, pcr_update.TASK_XML.replace("__TASK__", old.TASK))
                    continue
                self.assertEqual(_comparable(getattr(old, k)), _comparable(getattr(pcr_update, k)), k)

    def test_old_home_functions_same(self):
        old = _load_old("pc_remote_old_1a2", "pc-remote/pc_remote.py")
        if old is None:
            self.skipTest("前の版 %s を git から読めない" % BASE_COMMIT)
        with mock.patch.dict(os.environ):
            os.environ.pop("PC_REMOTE_HOME", None)
            os.environ.pop("PC_REMOTE_INBOX", None)
            self.assertEqual(pr.home(), old.home())
            self.assertEqual(pr.inbox_root(), old.inbox_root())
            self.assertEqual(pd.data_dir(), old.home())
        old_side = old._side_secret_re().pattern
        self.assertEqual(pr._side_secret_re().pattern, old_side)

    def test_generated_module_same_as_properties(self):
        with tempfile.TemporaryDirectory() as t:
            self.assertEqual(gen.main([t]), 0)
            spec = importlib.util.spec_from_file_location("pcr_defaults_private_gen", os.path.join(t, "pcr_defaults_private.py"))
            m = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(m)
            baked = {k: getattr(m, k) for k in pd.PUBLIC_DEFAULTS}
        want = pd.resolve(env={}, frozen=False, baked=False)
        self.assertEqual(want["FLAVOR"], "own")
        self.assertEqual(baked, want)
        self.assertEqual(pd.resolve(env={}, frozen=True, baked=baked), want)


class PublicDefaults(unittest.TestCase):
    def test_table(self):
        d = pd.PUBLIC_DEFAULTS
        self.assertEqual(d["FLAVOR"], "public")
        self.assertEqual(d["LAN_NETS"], ())
        self.assertEqual(d["UPDATE_BASES"], ())
        self.assertEqual(d["USAGE_URLS"], ())
        self.assertIs(d["SLACK"], False)
        self.assertEqual((d["SLACK_SCRIPT"], d["SLACK_HOOK"], d["SLACK_TO"]), ("", "", ""))   # 公開版は送り先を持たない（本体に台本の道・送り先の名前は書かない）
        self.assertEqual(d["LEGACY_LABELS"], {})
        self.assertEqual(d["PKG_REMOTE"], "io.github.kobaaiapps.waai")   # 公開版は全アプリ共通の形 io.github.kobaaiapps.<アプリ名>
        self.assertEqual(d["PKG_UPDATE"], "io.github.kobaaiapps.waai.pcremote")
        self.assertIsNone(d["DATA_DIR"])
        self.assertIsNone(d["DATA_ROOT"])
        # 段1b-1: 公開版の見せる名前は Wa-Ai・発行者も Wa-Ai・AppId は自分用とは別の GUID・予定作業の名前は中の識別子（ハイフンなしの WaAi）
        self.assertEqual((d["INST_APP_NAME"], d["INST_PUBLISHER"]), ("Wa-Ai", "Wa-Ai"))
        self.assertEqual((d["TASK_NAME"], d["TASK_UPDATE"]), ("WaAi", "WaAi-update"))
        self.assertTrue(pd.GUID_RE.fullmatch(d["INST_APP_ID"]))
        self.assertNotEqual(d["INST_APP_ID"], "7B7C6D2E-4B1A-4E57-9C55-2F5C0E3A1C66", "自分用の AppId を公開版が使わない（同じ AppId だと別のアプリが上書きされる）")
        pd.check_inst(d)
        self.assertEqual(set(d), set(pd.resolve(env={"TACT_FLAVOR": "public"})))

    def test_os_data_dir(self):
        # Windows はホーム直下（AppData の下は MSIX の書き込みの振り替えで見えなくなる）＝LOCALAPPDATA があっても使わない
        self.assertEqual(pd.os_data_dir("win32", {"LOCALAPPDATA": "C:\\L"}, "C:\\H"), os.path.join("C:\\H", ".waai"))
        self.assertEqual(pd.os_data_dir("win32", {}, "C:\\H"), os.path.join("C:\\H", ".waai"))
        self.assertEqual(pd.os_data_dir("darwin", {}, "/Users/u"), os.path.join("/Users/u", "Library", "Application Support", "WaAi"))
        self.assertEqual(pd.os_data_dir("linux", {}, "/home/u"), os.path.join("/home/u", ".config", "waai"))

    def _public(self):
        return mock.patch.multiple(pd, DATA_DIR=None, DATA_ROOT=None)

    def test_public_dirs_and_guards(self):
        with self._public(), mock.patch("os.path.expanduser", lambda p: "/home/u" if p == "~" else p), \
                mock.patch.object(sys, "platform", "linux"):
            self.assertEqual(pd.data_dir(), os.path.join("/home/u", ".config", "waai"))
            self.assertEqual(pd.data_root(), pd.data_dir())
            self.assertEqual(pd.inbox_dir(), os.path.join("/home/u", ".config", "waai-inbox"))
            self.assertEqual(pd.guard_roots("/home/u"), ("~/.own", "~/.config/waai"))   # 両方の置き場
            self.assertEqual(pd.guard_extra_roots("/home/u"), ("~/.config/waai",))
            self.assertEqual(pd.guard_extra_tops("/home/u"), (".config",))
            self.assertEqual(pd.guard_extra_names("/home/u"), ("waai",))

    def test_public_dirs_and_guards_win32(self):
        with self._public(), mock.patch("os.path.expanduser", lambda p: "/home/u" if p == "~" else p), \
                mock.patch.object(sys, "platform", "win32"):
            self.assertEqual(pd.data_dir(), os.path.join("/home/u", ".waai"))
            self.assertEqual(pd.inbox_dir(), os.path.join("/home/u", ".waai-inbox"))
            self.assertEqual(pd.guard_roots("/home/u"), ("~/.own", "~/.waai"))
            self.assertEqual(pd.guard_extra_tops("/home/u"), (".waai",))
            self.assertEqual(pd.guard_extra_names("/home/u"), (".waai",))

    def test_lan_names_and_site_words_without_nets(self):
        self.assertEqual(pd.lan_names(()), ())
        self.assertEqual(pd.lan_names(("192.168.1.0/24=甲", "10.1.2.0/24", "172.16.0.0/16", "192.168.5.7/24", "10.3.4.0/24=")), ("甲", "網", "網"))
        # 公開の既定（網が空）: 自分用の言葉（拠点・家）が出ず「網」になる
        with mock.patch.object(pd, "LAN_NETS", ()), mock.patch.object(pr, "WIFI_PREFIXES", ()), mock.patch.object(pr, "WIFI_PREFIX", ""):
            for pre in _public_net_prefixes():   # 偽の網と（あれば）本物の網の頭の両方で「網」
                self.assertEqual((pr.site_name(pre), pr.site_net(pre), pr.site_names_text()), ("網", "網", "網"), pre)
            why = pr.wifi_pick([], [], None)[1]
            self.assertEqual(why, "網の印が未設定（wifi-here --save）")
            for s in (why, pr.site_names_text()):
                self.assertNotIn("工場", s)
                self.assertNotIn("家", s)
        with mock.patch.object(pd, "LAN_NETS", ("10.1.2.0/24=甲", "10.1.3.0/24=乙")), mock.patch.object(pr, "WIFI_PREFIXES", ("10.1.2.", "10.1.3.")), mock.patch.object(pr, "WIFI_PREFIX", "10.1.2."):
            self.assertEqual(pr.wifi_pick([], [], None)[1], "甲の網の印が未設定（wifi-here --save）")
            self.assertEqual(pr.site_names_text(), "甲・乙")

    def test_lan_prefixes(self):
        self.assertEqual(pd.lan_prefixes(()), ())
        self.assertEqual(pd.lan_prefixes(("192.168.1.0/24=甲", "10.1.2.0/24", "172.16.0.0/16", "192.168.5.7/24")), ("192.168.1.", "10.1.2."))

    def test_public_process_end_to_end(self):
        """TACT_FLAVOR=public で pc_remote を読み込む（別の過程）: 自分用の値は1つも入らず、守りの道は両方の置き場。"""
        code = ("import json, pc_remote as p, pcr_update as u, pcr_defaults as d\n"
                "print(json.dumps(dict(f=d.FLAVOR, pkg=p.PKG, upkg=u.PKG, ub=u.BASES, uu=p.USAGE_URLS, wp=p.WIFI_PREFIXES, w=p.WIFI_PREFIX,"
                " ll=p.LEGACY_LABELS, slack=d.SLACK, home=p.home(), rd=p.LIVE_DENY_READ, ed=p.LIVE_DENY_EDIT, gd=p.HOOKPERM_GUARD_DIRS)))")
        env = dict(os.environ, TACT_FLAVOR="public")
        env.pop("PC_REMOTE_HOME", None)
        r = subprocess.run([sys.executable, "-c", code], cwd=HERE, env=env, capture_output=True, timeout=120)
        self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-800:])
        j = json.loads(r.stdout.decode("utf-8").strip().splitlines()[-1])
        self.assertEqual((j["f"], j["pkg"], j["upkg"]), ("public", "io.github.kobaaiapps.waai", "io.github.kobaaiapps.waai.pcremote"))
        self.assertEqual((j["ub"], j["uu"], j["wp"], j["w"], j["ll"], j["slack"]), ([], [], [], "", {}, False))
        self.assertEqual(os.path.basename(j["home"]), ".waai" if sys.platform == "win32" else ("WaAi" if sys.platform == "darwin" else "waai"))
        if sys.platform == "win32":
            self.assertEqual(os.path.normcase(j["home"]), os.path.normcase(os.path.join(os.path.expanduser("~"), ".waai")))   # AppData の下でなくホーム直下
        self.assertNotIn(".own\\pc-remote", j["home"])
        g = _golden_or_none()   # 自分用の置き場の守りも残す（本物の置き場の名前は golden・無い公開のビルドでは形だけ）
        if g is not None:
            self.assertEqual(j["rd"][:6], list(GOLDEN_LIVE_DENY_READ_PRE + (g["live_deny_read_own"],) + GOLDEN_LIVE_DENY_READ_POST))
        else:
            rd = j["rd"][:6]
            self.assertEqual(rd[:4] + rd[5:], list(GOLDEN_LIVE_DENY_READ_PRE + GOLDEN_LIVE_DENY_READ_POST))
            self.assertTrue(rd[4].startswith("Read(~/.config/") and rd[4].endswith("/**)"), rd[4])
        self.assertEqual(len(j["rd"]), 7)
        self.assertEqual(len(j["ed"]), 8)
        self.assertEqual(len(j["gd"]), 6)
        self.assertTrue(j["rd"][6].startswith("Read(~/") and j["rd"][6].endswith("/**)"))
        dump = json.dumps({k: v for k, v in j.items() if k not in ("rd", "ed", "gd")})
        for s in ("192.168", "100.86", "jp.own", "工場", "管制"):
            self.assertNotIn(s, dump)


    def test_public_pair_command_names_full_component(self):
        """TACT_FLAVOR=public のサーバーがスマホへ打つ am broadcast の -n は <アプリ ID>/<Java の完全な部品名>（app_id と Java の package は別＝略の .X では届かない）。"""
        code = ("import pc_remote as p\n"
                "print(p.pair_script('x7', 'a' * 64, 18777, 'b' * 64).splitlines()[0])\n"
                "print(p.hello_script('pc1', 'ab', 18777, 'b' * 64).splitlines()[0])\n")
        env = dict(os.environ, TACT_FLAVOR="public")
        env.pop("PC_REMOTE_HOME", None)
        r = subprocess.run([sys.executable, "-c", code], cwd=HERE, env=env, capture_output=True, timeout=120)
        self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-800:])
        lines = r.stdout.decode("utf-8").strip().splitlines()
        self.assertIn(" -n io.github.kobaaiapps.waai/io.github.kobaaiapps.waai.PairReceiver -a io.github.kobaaiapps.waai.PAIR ", lines[-2])
        self.assertIn(" -n io.github.kobaaiapps.waai/io.github.kobaaiapps.waai.UsbHelloReceiver -a io.github.kobaaiapps.waai.USB_HELLO ", lines[-1])
        for ln in lines[-2:]:
            self.assertNotIn("/.", ln)   # 略の部品名は使わない


class AppVersion(unittest.TestCase):
    """公開版の版は・自分用の版（pc_remote.py の VERSION）は今のまま。"""

    @staticmethod
    def source_literal():
        """pc_remote.py の `VERSION = "…"` の行（installer/build.sh・publish.sh の sed と同じ形）。"""
        with open(os.path.join(HERE, "pc_remote.py"), encoding="utf-8") as f:
            m = re.search(r'^VERSION = "([0-9.]*)"$', f.read(), re.M)
        assert m, "VERSION の行が読めない"
        return m.group(1)

    def test_public_version_constant(self):
        self.assertEqual(pd.PUBLIC_VERSION, pd.read_public_version())   # 版は tact-public/version.properties（ここを上げる）
        self.assertTrue(pcr_update.version_code(pd.PUBLIC_VERSION))   # 配布サーバーの版の比べ（x.y.z → 整数）に通る形

    def test_literal_line_is_readable_by_the_build_scripts(self):
        lit = self.source_literal()
        self.assertTrue(pcr_update.version_code(lit), lit)
        self.assertEqual(gen.source_version(HERE), lit)
        sed = "sed -n 's/^VERSION = \"\\([0-9.]*\\)\"$/\\1/p'"   # publish.sh は今もこの sed で自分用の版を読む（行末に注釈を足すと読めなくなる）
        publish = os.path.join(HERE, "installer", "publish.sh")
        if not os.path.isfile(publish):
            self.skipTest("installer/publish.sh が無い（公開の写しには載せない自分用の配り口の台本）")
        with open(publish, encoding="utf-8") as f:
            self.assertIn(sed, f.read())

    def test_gen_source_version_errors(self):
        with tempfile.TemporaryDirectory() as t:
            with self.assertRaises(ValueError):   # pc_remote.py が無い
                gen.source_version(t)
            with open(os.path.join(t, "pc_remote.py"), "w", encoding="utf-8") as f:
                f.write('VERSION = "1.2.3"   # 注釈\n')   # 行末に注釈があれば sed と同じに読めない
            with self.assertRaises(ValueError):
                gen.source_version(t)

    def test_this_process(self):
        if IS_OWN:   # 自分用: 上書きなし・版は pc_remote.py の行そのまま（段1b の前と同じ文字）
            self.assertIsNone(pd.APP_VERSION)
            self.assertEqual(pr.VERSION, self.source_literal())
            self.assertEqual(pr.version_text(), "pc-remote %s（%s）" % (self.source_literal(), "exe" if pr.FROZEN else "py"))
        else:
            self.assertEqual(pd.APP_VERSION, pd.read_public_version())
            self.assertEqual(pr.VERSION, pd.read_public_version())

    def test_reading_other_apps_records_is_off_in_the_public_flavor_until_the_user_turns_it_on(self):
        """Orca の内部の記録を読む機能は、公開版でも残すが既定で切る（config.json で入れる）。
        Antigravity の会話の一覧は公開版も最初から入。"""
        self.assertFalse(pd.gray_on("public"))
        self.assertTrue(pd.gray_on("own"))
        kinds = lambda cfg: [type(x).__name__ for x in pr.native_cards(cfg).sources]
        for flavor, want in (("public", False), ("own", True)):
            with mock.patch.object(pd, "FLAVOR", flavor):
                self.assertIn("AntigravityCards", kinds({}))
                self.assertEqual(pr.cfg_gray({}, "orca_say"), want)
                self.assertIn("AntigravityCards", kinds({"conv_antigravity": True}))
                self.assertNotIn("AntigravityCards", kinds({"conv_antigravity": False}))
                self.assertIn("CodexCards", kinds({}))

    def _version_in_process(self, flavor):
        code = ("import pc_remote as p, pcr_defaults as d\n"
                "print(d.FLAVOR, d.APP_VERSION, p.VERSION, p.version_text())")
        env = dict(os.environ)
        env.pop("PC_REMOTE_HOME", None)
        if flavor:
            env["TACT_FLAVOR"] = flavor
        else:
            env.pop("TACT_FLAVOR", None)
        r = subprocess.run([sys.executable, "-c", code], cwd=HERE, env=env, capture_output=True, timeout=120)
        self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-800:])
        return r.stdout.decode("utf-8").strip().splitlines()[-1]

    def test_public_process_takes_the_version_file(self):
        v = pd.read_public_version()
        self.assertEqual(self._version_in_process("public"), "public %s %s pc-remote %s（py）" % (v, v, v))

    def test_own_process_keeps_the_source_version(self):
        if not os.path.isfile(pd.private_path(HERE)):
            self.skipTest("tact-private/defaults.properties が無い（公開の写し）")
        lit = self.source_literal()
        self.assertEqual(self._version_in_process("own"), "own None %s pc-remote %s（py）" % (lit, lit))


class Flavor(unittest.TestCase):
    def _tree(self, t, private=False, marker=False):
        here = os.path.join(t, "pc-remote")
        os.makedirs(here)
        with open(os.path.join(here, "pc_remote.py"), "w", encoding="utf-8") as f:   # 組む版を読む行（gen_defaults.source_version）
            f.write('# x\nVERSION = "9.8.7"\nFROZEN = False\n')
        if private:
            os.makedirs(os.path.join(t, "tact-private"))
            with open(os.path.join(t, "tact-private", "defaults.properties"), "w", encoding="utf-8") as f:
                f.write(PROPS)
        if marker:
            open(os.path.join(t, ".waai-public-copy"), "w").close()
        return here

    def test_build_flavor(self):
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t)
            with self.assertRaises(ValueError):   # private が無い・public でも印でもない＝組まずに止まる
                pd.build_flavor({}, here)
            self.assertEqual(pd.build_flavor({"TACT_FLAVOR": "public"}, here), "public")
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t, private=True)
            self.assertEqual(pd.build_flavor({}, here), "own")
            self.assertEqual(pd.build_flavor({"TACT_FLAVOR": "own"}, here), "own")
            self.assertEqual(pd.build_flavor({"TACT_FLAVOR": "public"}, here), "public")
            with self.assertRaises(ValueError):
                pd.build_flavor({"TACT_FLAVOR": "x"}, here)
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t, private=True, marker=True)   # 公開の写しの印があれば private があっても公開
            self.assertEqual(pd.build_flavor({}, here), "public")
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t, marker=True)   # 印があれば private が無くても止まらない
            self.assertEqual(pd.build_flavor({}, here), "public")
            self.assertEqual(pd.build_flavor({"TACT_FLAVOR": "public"}, here), "public")
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t, private=True, marker=True)   # 印があるのに own＝止まる（pc-client/build.sh と同じ）
            with self.assertRaises(ValueError):
                pd.build_flavor({"TACT_FLAVOR": "own"}, here)

    def test_resolve_public_does_not_read_private(self):
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t, private=True)
            self.assertEqual(pd.resolve({"TACT_FLAVOR": "public"}, here, False, False), pd.PUBLIC_DEFAULTS)
            baked = dict(pd.private_values(pd.parse_properties(PROPS)))
            self.assertEqual(pd.resolve({"TACT_FLAVOR": "public"}, here, False, baked), pd.PUBLIC_DEFAULTS)   # 焼いた物があっても読まない
            with mock.patch("builtins.open", side_effect=AssertionError("private を開いた")):
                self.assertEqual(pd.resolve({"TACT_FLAVOR": "public"}, here, False, False), pd.PUBLIC_DEFAULTS)
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t, private=True, marker=True)
            self.assertEqual(pd.resolve({}, here, False, False), pd.PUBLIC_DEFAULTS)   # 印があれば private を読まない

    def test_resolve_source_reads_properties_else_public(self):
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t, private=True)
            v = pd.resolve({}, here, False, False)
            self.assertEqual(v["FLAVOR"], "own")
            self.assertEqual(v["LAN_NETS"], ("192.168.1.0/24=甲", "10.1.2.0/24"))
            self.assertEqual(v["LEGACY_LABELS"], {"aa": "あ", "bb": "い"})
            self.assertIs(v["SLACK"], True)
            self.assertEqual((v["PKG_REMOTE"], v["PKG_UPDATE"], v["DATA_DIR"], v["DATA_ROOT"]), ("x.remote", "x.update", "~/.xx/pc", "~/.xx"))
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t)
            with mock.patch.object(sys, "stderr", new=io.StringIO()) as err:
                self.assertEqual(pd.resolve({}, here, False, False), pd.PUBLIC_DEFAULTS)   # どちらも無ければ公開の既定
            self.assertEqual(len(err.getvalue().strip().splitlines()), 1)   # 黙って替えず標準エラーに1行
            self.assertIn("公開の既定", err.getvalue())
            with mock.patch.object(sys, "stderr", new=io.StringIO()) as err:
                pd.resolve({"TACT_FLAVOR": "public"}, here, False, False)   # 公開を選んだ時は言わない
                pd.resolve({}, self._tree(os.path.join(t, "k"), private=True), False, False)   # 自分用が読めた時も言わない
            self.assertEqual(err.getvalue(), "")

    def test_frozen_uses_only_baked(self):
        with tempfile.TemporaryDirectory() as t:
            here = self._tree(t, private=True)
            with self.assertRaises(RuntimeError):   # ビルドした物に焼いた既定が無ければ公開の既定へ黙って替えず止まる（properties も読みに行かない）
                pd.resolve({}, here, True, False)
            baked = pd.private_values(pd.parse_properties(PROPS))
            self.assertEqual(pd.resolve({"TACT_FLAVOR": "public"}, here, True, baked), baked)   # 実行時の環境では替わらない

    def test_old_generated_module_may_lack_only_the_optional_keys(self):
        """古い生成物（pcr_defaults_private.py）に無くてよいのは後から足した鍵（_OPTIONAL＝SUG_PICK）だけ。ほかの鍵が欠けたら前のとおり止まる。"""
        self.assertEqual(pd._OPTIONAL, frozenset({"SUG_PICK"}))
        full = dict(pd.PUBLIC_DEFAULTS)
        full.update(FLAVOR="own", SUG_PICK=False)

        def mod(skip):
            m = types.ModuleType("pcr_defaults_private")
            for k, v in full.items():
                if k not in skip:
                    setattr(m, k, v)
            return m
        with mock.patch.dict(sys.modules, {"pcr_defaults_private": mod(())}):
            self.assertIs(pd.resolve({}, None, True, None)["SUG_PICK"], False, "全部あれば焼いた値")
        with mock.patch.dict(sys.modules, {"pcr_defaults_private": mod(("SUG_PICK",))}):
            got = pd.resolve({}, None, True, None)
            self.assertIs(got["SUG_PICK"], True, "欠けた新しい鍵は公開の既定")
            self.assertEqual(got["FLAVOR"], "own")
        for k in ("SLACK_SCRIPT", "SLACK_HOOK", "SLACK_TO"):   # 段1b-2: 知らせの送り先の鍵は他の新しい鍵と同じ＝古い生成物に無ければ止まる（黙って空＝送れないにならない）
            self.assertNotIn(k, pd._OPTIONAL)
            self.assertIn(k, pd.PUBLIC_DEFAULTS)
        for k in pd.PUBLIC_DEFAULTS:
            if k in pd._OPTIONAL:
                continue
            with mock.patch.dict(sys.modules, {"pcr_defaults_private": mod((k,))}):
                with self.assertRaises(AttributeError, msg=k):
                    pd.resolve({}, None, True, None)

    def test_properties_errors(self):
        p = pd.parse_properties(PROPS)
        pd.private_values(p)
        for k in p:
            q = dict(p)
            del q[k]
            with self.assertRaises(ValueError, msg=k):
                pd.private_values(q)
        q = dict(p, slack="yes")
        with self.assertRaises(ValueError):
            pd.private_values(q)
        for k, bad in (("slack.script", "/abs/x.py"), ("slack.script", "~/../x.py"), ("slack.hook", "C:/x"), ("slack.to", "a b"), ("slack.to", "A")):
            with self.assertRaises(ValueError, msg="%s=%s" % (k, bad)):
                pd.private_values(dict(p, **{k: bad}))
        v0 = pd.private_values({k: v for k, v in dict(p, slack="0").items() if not k.startswith("slack.")})   # 送り先が無ければ空（送れない）
        self.assertEqual((v0["SLACK"], v0["SLACK_SCRIPT"], v0["SLACK_HOOK"], v0["SLACK_TO"]), (False, "", "", ""))
        for k in ("slack.script", "slack.hook", "slack.to"):   # slack=1 なら3つとも要る（無い・空は止まる）
            for bad in ({kk: vv for kk, vv in p.items() if kk != k}, dict(p, **{k: ""})):
                with self.assertRaises(ValueError, msg=k):
                    pd.private_values(bad)
        q = dict(p, labels="oops")
        with self.assertRaises(ValueError):
            pd.private_values(q)
        for k, bad in (("inst.app_id", "7b7c6d2e-4b1a-4e57-9c55-2f5c0e3a1c66"), ("inst.app_id", "{7B7C6D2E-4B1A-4E57-9C55-2F5C0E3A1C66}"),
                       ("inst.app_name", 'a"b'), ("inst.publisher", " x"), ("task.name", "a b"), ("task.update", "a\\b"), ("task.update", "x-task")):
            with self.assertRaises(ValueError, msg="%s=%s" % (k, bad)):
                pd.private_values(dict(p, **{k: bad}))
        v = pd.private_values(dict(p, **{"lan.nets": "-", "update.hosts": "-", "usage.urls": "-", "labels": "-", "slack": "0"}))
        self.assertEqual((v["LAN_NETS"], v["UPDATE_BASES"], v["USAGE_URLS"], v["LEGACY_LABELS"], v["SLACK"]), ((), (), (), {}, False))

    def test_gen_defaults(self):
        out = os.path.join(tempfile.gettempdir(), "pcr_gen_t_%d" % os.getpid())
        try:
            with tempfile.TemporaryDirectory() as t:
                here = self._tree(t)
                self.assertEqual(gen.main([out], {}, here), 1)   # private が無い＝止まる・何も書かない
                self.assertFalse(os.path.exists(os.path.join(out, "pcr_defaults_private.py")))
                os.makedirs(out, exist_ok=True)
                stale = os.path.join(out, "pcr_defaults_private.py")
                with open(stale, "w") as f:
                    f.write("x = 1\n")
                self.assertEqual(gen.main([out], {"TACT_FLAVOR": "public"}, here), 0)   # 公開は古い生成物を消して公開の生成物を書く
                self.assertTrue(os.path.exists(stale))
                ns = {}
                with open(stale, encoding="utf-8") as f:
                    exec(compile(f.read(), "gen", "exec"), ns)
                self.assertEqual({k: ns[k] for k in pd.PUBLIC_DEFAULTS}, pd.PUBLIC_DEFAULTS)
                self.assertEqual(ns["FLAVOR"], "public")
                self.assertEqual(pd.resolve({}, here, True, {k: ns[k] for k in pd.PUBLIC_DEFAULTS}), pd.PUBLIC_DEFAULTS)
            with tempfile.TemporaryDirectory() as t:
                here = self._tree(t, private=True)
                with mock.patch.object(sys, "stdout", new=io.StringIO()) as so:
                    self.assertEqual(gen.main([out], {}, here), 0)
                self.assertEqual(so.getvalue().splitlines(), ["own", "9.8.7"])   # 自分用の版は pc_remote.py の VERSION の行
                with mock.patch.object(sys, "stdout", new=io.StringIO()) as so:
                    self.assertEqual(gen.main([out], {"TACT_FLAVOR": "public"}, here), 0)
                self.assertEqual(so.getvalue().splitlines(), ["public", pd.read_public_version()])   # 公開の組み方は版のファイル（pc_remote.py の行は読まない）
                self.assertEqual(gen.main([out], {}, here), 0)
                with open(os.path.join(out, "pcr_defaults_private.py"), encoding="utf-8") as f:
                    src = f.read()
                ns = {}
                exec(compile(src, "gen", "exec"), ns)
                self.assertEqual({k: ns[k] for k in pd.PUBLIC_DEFAULTS}, pd.private_values(pd.parse_properties(PROPS)))
                self.assertEqual(gen.main([out], {"TACT_FLAVOR": "public"}, here), 0)   # 公開に替えて組み直すと公開の物に書き変わる
                with open(os.path.join(out, "pcr_defaults_private.py"), encoding="utf-8") as f:
                    self.assertIn("FLAVOR = 'public'", f.read())
                self.assertEqual(gen.main([out], {"TACT_FLAVOR": "own"}, self._tree(os.path.join(t, "m"), private=True, marker=True)), 1)   # 印があるのに own＝止まる
                with open(os.path.join(here, "pcr_defaults_private.py"), "w") as f:   # 追跡外の置き物があれば止まる
                    f.write("FLAVOR = 'own'\n")
                self.assertEqual(gen.main([out], {}, here), 1)
        finally:
            import shutil
            shutil.rmtree(out, ignore_errors=True)

    def test_gen_defaults_cli_stops_without_private(self):
        with tempfile.TemporaryDirectory() as t:
            r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "installer", "gen_defaults.py"), os.path.join(t, "gen")],
                               env=dict(os.environ, TACT_FLAVOR=""), cwd=t, capture_output=True, timeout=60)
            # 本物の木には tact-private があるので通る＝止まる側は gen.main の試験が持つ。ここは「呼べて、組み方を1行で返す」だけ
            self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace"))
            if os.path.isfile(pd.private_path(HERE)):
                want = ["own", AppVersion.source_literal()]   # 1 行目＝組み方・2 行目＝組む版（自分用は pc_remote.py の行）
            else:
                want = ["public", pd.read_public_version()]   # 公開の写し（tact-private/ が無く、印 .waai-public-copy がある）は公開の組み方
            self.assertEqual(r.stdout.decode().strip().splitlines(), want)
            r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "installer", "gen_defaults.py"), os.path.join(t, "gen2")],
                               env=dict(os.environ, TACT_FLAVOR="public"), cwd=t, capture_output=True, timeout=60)
            self.assertEqual(r.stdout.decode().strip().splitlines(), ["public", pd.read_public_version()])   # 公開の版は版のファイル
            with open(os.path.join(t, "gen2", "pcr_defaults_private.py"), encoding="utf-8") as f:   # 公開でも生成物を書く
                self.assertIn("FLAVOR = 'public'", f.read())


class PropertiesDuplicates(unittest.TestCase):
    """tact-private/defaults.properties はサーバーの値とスマホの値を同じファイルに持つ＝二重持ちの値が揃っているか（片方だけ直して食い違わない）。"""

    @classmethod
    def setUpClass(cls):
        p = pd.private_path(HERE)
        if not os.path.isfile(p):
            raise unittest.SkipTest("tact-private/defaults.properties が無い（公開の写し）")
        with open(p, encoding="utf-8") as f:
            cls.props = pd.parse_properties(f.read())

    def test_pkg_remote_is_android_app_id(self):
        self.assertTrue(self.props["android.app_id"])
        self.assertEqual(self.props["pkg.remote"], self.props["android.app_id"])

    def test_update_hosts_same(self):
        self.assertTrue(self.props["android.update.hosts"])
        self.assertEqual(pd._csv(self.props["update.hosts"]), pd._csv(self.props["android.update.hosts"]))

    def test_lan_nets_same_nets(self):
        """網の部分（=名前の前）が同じ並び（名前はサーバーが記録の言葉・スマホが置き場の名前で別でよい）。"""
        def nets(v):
            return tuple(n.split("=", 1)[0] for n in pd._csv(v))
        self.assertTrue(self.props["android.lan.nets"])
        self.assertEqual(nets(self.props["lan.nets"]), nets(self.props["android.lan.nets"]))


def _iss_expand(text, defs_text):
    """ISPP の最小の真似（試験用）: #ifndef DefsFile〜#endif を捨て・#include DefsFile を外し・#ifdef／#else／#endif を defines で選び・
    defines の #define NAME "値" で {#NAME} を替える。{#AppVersion} など defines に無い物はそのまま。"""
    defs = dict(re.findall(r'^#define (\w+) "(.*)"$', defs_text.lstrip("\ufeff"), re.M))
    out, skip, cond = [], False, []
    for ln in text.lstrip("\ufeff").splitlines():
        s = ln.strip()
        if s == "#ifndef DefsFile":
            skip = True
            continue
        if skip:
            skip = s != "#endif"
            continue
        if s == "#include DefsFile":
            continue
        if s.startswith("#ifdef "):
            cond.append(s.split()[1] in defs)
            continue
        if cond and s == "#else":
            cond[-1] = not cond[-1]
            continue
        if cond and s == "#endif":
            cond.pop()
            continue
        if all(cond):
            out.append(ln)
    body = "\n".join(out)
    return re.sub(r"\{#(\w+)\}", lambda m: defs.get(m.group(1), m.group(0)), body)


def _no_comments(text):
    return [ln for ln in text.lstrip("\ufeff").splitlines() if not ln.lstrip().startswith(";")]


_OWN_ISS_DEFINES = """#define AppIdValue "{{@APP_ID@}"
#define AppNameValue "pc-remote"
#define PublisherValue "@PUBLISHER@"
#define TaskName "pc-remote"
#define DataRel ".own\\pc-remote"
#define DataTilde "~/.own/pc-remote"
"""


def _own_iss_defines():
    """自分用の定義の期待の字（発行者とアプリの識別は golden から）。"""
    return _OWN_ISS_DEFINES.replace("@APP_ID@", GOLDEN["inst_app_id"]).replace("@PUBLISHER@", GOLDEN["inst_publisher"])

PUBLIC_ISS_DEFINES = """#define AppIdValue "{{FC4B3A47-D3B2-4974-9C6A-5F65A9034F3F}"
#define AppNameValue "Wa-Ai"
#define PublisherValue "Wa-Ai"
#define TaskName "WaAi"
#define DataRel ".waai"
#define DataTilde "~/.waai"
#define PublicBuild "1"
"""


class InstallerAndTaskNames(unittest.TestCase):
    """段1b-1: インストーラー（iss）・予定作業の名前を pcr_defaults から渡す。自分用は前と同じ字・公開版は Wa-Ai と別の AppId。"""

    @classmethod
    def setUpClass(cls):
        with open(os.path.join(HERE, "installer", "pc-remote.iss"), encoding="utf-8") as f:
            cls.iss = f.read()
        p = pd.private_path(HERE)
        cls.own_vals = None
        if os.path.isfile(p):
            with open(p, encoding="utf-8") as f:
                cls.own_vals = pd.private_values(pd.parse_properties(f.read()))

    def _defs(self, kind):
        if kind == "public":
            return pd.render_iss_defines(dict(pd.PUBLIC_DEFAULTS))
        if self.own_vals is None:
            self.skipTest("tact-private/defaults.properties が無い（公開の写し）")
        return pd.render_iss_defines(self.own_vals)

    def test_defines_text(self):
        self.assertEqual("\n".join(l for l in self._defs("public").splitlines() if not l.startswith(";")) + "\n", PUBLIC_ISS_DEFINES)

    @needs_golden
    def test_defines_text_own(self):
        self.assertEqual("\n".join(l for l in self._defs("own").splitlines() if not l.startswith(";")) + "\n", _own_iss_defines())

    def test_iss_for_own_is_the_same_as_before(self):
        """自分用の定義で iss を展開すると、前の版（BASE_1B1）の iss と、注釈の行を除いて1字も同じ。"""
        old = _git_show("pc-remote/installer/pc-remote.iss", BASE_1B1)
        if old is None:
            self.skipTest("前の版 %s を git から読めない" % BASE_1B1)
        new = _iss_expand(self.iss, self._defs("own"))
        self.assertEqual(_no_comments(new), _no_comments(old))
        self.assertGreater(len(_no_comments(old)), 80)   # 比べ損ねでない

    def test_iss_for_public(self):
        new = _iss_expand(self.iss, self._defs("public"))
        for s in ("AppId={{FC4B3A47-D3B2-4974-9C6A-5F65A9034F3F}", "AppName=Wa-Ai", "AppVerName=Wa-Ai {#AppVersion}", "AppPublisher=Wa-Ai",
                  "DefaultGroupName=Wa-Ai", "UninstallDisplayName={cm:ServerName} {#AppVersion}",
                  'Parameters: "open-log"', "'/change /tn WaAi /disable'", "'/end /tn WaAi'", "'/change /tn WaAi /enable'",
                  "%USERPROFILE%\\.waai\\install.log", "(details in ~/.waai/install.log)", "'unsetup --purge'"):
            self.assertIn(s, new)
        code = "\n".join(_no_comments(new))
        for s in (".own", *_golden_iss_words(), "/tn pc-remote", "{#AppIdValue}", "{#TaskName}", "{#DataRel}", "{#DataTilde}", "{#PublisherValue}", "{#AppNameValue}"):
            self.assertNotIn(s, code, s)

    def test_iss_needs_defsfile_and_has_no_hardcoded_names(self):
        self.assertIn("#ifndef DefsFile", self.iss)
        self.assertIn("#include DefsFile", self.iss)
        code = "\n".join(_no_comments(self.iss))
        for s in (".own", *_golden_iss_words(), "/tn pc-remote", "AppName=pc-remote"):
            self.assertNotIn(s, code, s)

    def test_data_rel_win_and_check_inst(self):
        self.assertEqual(pd.data_rel_win(None), ".waai")
        self.assertEqual(pd.data_rel_win("~/.own/pc-remote"), ".own/pc-remote")
        for bad in ("C:/x", "~", "~/", "~/../x", "/abs"):
            with self.assertRaises(ValueError, msg=bad):
                pd.data_rel_win(bad)
        ok = dict(pd.PUBLIC_DEFAULTS)
        pd.check_inst(ok)
        for k, bad in (("INST_APP_ID", "x"), ("INST_APP_NAME", ""), ("INST_PUBLISHER", 'a"'), ("TASK_NAME", "a b"), ("TASK_UPDATE", "WaAi")):
            with self.assertRaises(ValueError, msg=k):
                pd.check_inst(dict(ok, **{k: bad}))

    def test_gen_writes_iss_defines(self):
        with tempfile.TemporaryDirectory() as t:
            self.assertEqual(gen.main([t], {"TACT_FLAVOR": "public"}), 0)
            with open(os.path.join(t, "inst-defines.iss"), "rb") as f:
                raw = f.read()
            self.assertTrue(raw.startswith(b"\xef\xbb\xbf"), "iss と同じ UTF-8 BOM")
            self.assertNotIn(b"\r", raw)
            self.assertEqual(_no_comments(raw.decode("utf-8")), PUBLIC_ISS_DEFINES.splitlines())
            if self.own_vals is not None:
                if _golden_or_none() is None:
                    self.skipTest(GOLDEN_SKIP)   # 公開の側の確かめはここまでで済んでいる
                self.assertEqual(gen.main([t], {}), 0)
                with open(os.path.join(t, "inst-defines.iss"), encoding="utf-8-sig") as f:
                    self.assertEqual(_no_comments(f.read()), _own_iss_defines().splitlines())

    def test_task_xml_same_as_before_for_own(self):
        old = _git_show("pc-remote/task.xml", BASE_1B1)
        if old is None:
            self.skipTest("前の版 %s を git から読めない" % BASE_1B1)
        with open(os.path.join(HERE, "task.xml"), encoding="utf-8", newline="") as f:
            new = f.read()
        def code(t):   # XML の注釈（<!-- -->）は比べない（注釈は段1b-2 で中立な言い方へ直した・要素は1字も同じ）
            return [l for l in re.sub(r"<!--.*?-->", "", t, flags=re.S).splitlines() if l.strip()]
        lines = [l for l in new.splitlines() if "__TASK__        the task name" not in l]   # 足した注釈の1行だけ除く
        self.assertEqual(code("\n".join(lines).replace("__TASK__", "pc-remote")), code(old))

    def test_make_task_uses_task_name(self):
        for name in ("zz-task", "WaAi"):
            with mock.patch.object(pd, "TASK_NAME", name):
                x = make_task.build("PC\\u", "C:/py/pythonw.exe")
                self.assertIn("<URI>\\%s</URI>" % name, x)
                self.assertNotIn("__TASK__", x)
                calls = []
                with tempfile.TemporaryDirectory() as t:
                    make_task.register(x, os.path.join(t, "x.xml"), runner=lambda cmd, **k: (calls.append(cmd), subprocess.CompletedProcess(cmd, 0))[1])
                self.assertEqual(calls[0][:4], ["schtasks", "/create", "/tn", name])
        if IS_OWN:
            self.assertIn("<URI>\\pc-remote</URI>", make_task.build("PC\\u", "C:/py/pythonw.exe"))

    def test_update_task_xml_uses_task_name(self):
        with mock.patch.object(pcr_update, "TASK", "zz-up"):
            x = pcr_update.task_xml("PC\\u", r"C:\P\update\s.exe")
        self.assertIn("<URI>\\zz-up</URI>", x)
        self.assertNotIn("__TASK__", x)
        if IS_OWN:
            self.assertIn("<URI>\\pc-remote-update</URI>", pcr_update.task_xml("PC\\u", r"C:\P\update\s.exe"))

    def test_install_steps_use_task_names(self):
        calls = []

        def run(cmd, **kw):
            calls.append([str(c) for c in cmd])
            return subprocess.CompletedProcess(cmd, 0, "", "")
        with mock.patch.object(pcr_install, "TASK", "zz-t"), mock.patch.object(pcr_install, "TASK_UPDATE", "zz-t-up"), \
                mock.patch.object(pcr_install, "task_info", return_value=("", "")):
            pcr_install.stop(run, out=lambda s: None)
            msgs = []
            pcr_install.unsetup(run, out=msgs.append)
        flat = [" ".join(c[1:]) for c in calls if c[0].lower().endswith("schtasks.exe")]
        self.assertIn("/change /tn zz-t /disable", flat)
        self.assertIn("/end /tn zz-t", flat)
        self.assertIn("/delete /tn zz-t-up /f", flat)
        self.assertTrue(any("zz-t" in m for m in msgs), msgs)
        with mock.patch.object(pcr_install, "TASK", "zz-q"):
            calls.clear()
            pcr_install.task_info(run)
        self.assertIn("-TaskName 'zz-q'", calls[0][-1])
        self.assertNotIn("__TASK__", calls[0][-1])


class SlackAndWifiGuards(unittest.TestCase):
    def test_public_no_slack(self):
        with mock.patch.object(pd, "SLACK", False), mock.patch("subprocess.run", side_effect=AssertionError("子を起こした")):
            n = pr.Notifier({})
            self.assertFalse(n.can_slack())
            self.assertIsNone(n._send_slack("ok", "t", "x"))

    def test_slack_on_keeps_old_failure(self):
        with mock.patch.object(pd, "SLACK", True), mock.patch.object(pr.Notifier, "slack_paths", return_value=None):
            with self.assertRaises(FileNotFoundError):
                pr.Notifier({})._send_slack("ok", "t", "x")

    def test_empty_prefix_never_matches_all(self):
        """公開の既定は LAN の範囲が空＝空の頭（全部の住所に当たる）で網の住所を選ばない。"""
        home = tempfile.TemporaryDirectory()   # 公開のビルドは覚えた網を config.json から読む＝この PC の利用者の本物を読まない
        self.addCleanup(home.cleanup)
        with mock.patch.dict(os.environ, {"PC_REMOTE_HOME": home.name}), \
                mock.patch.object(pr, "WIFI_PREFIXES", ()), mock.patch.object(pr, "WIFI_PREFIX", ""):
            for pre in _public_net_prefixes():   # 偽の網と（あれば）本物の網の頭の両方
                self.assertFalse(pr.lan_peer(pre + "5"), pre)
                ifaces = [{"ip": [pre + "9"], "category": "Private", "profile": "p", "gw_mac": "aa:bb:cc:dd:ee:ff"}]
                self.assertIsNone(pr.wifi_choice(ifaces, {"profile": "p", "gw_mac": "aa:bb:cc:dd:ee:ff"})[0], pre)
                with mock.patch.object(pr, "probe", return_value=ifaces), mock.patch.object(pr, "load_config", return_value={}):
                    self.assertIsNone(pr.pc_wifi_addr(None), pre)


class MakeTaskPath(unittest.TestCase):
    def test_dry_run_writes_under_data_dir(self):
        with tempfile.TemporaryDirectory() as t:
            with mock.patch.object(pd, "DATA_DIR", t), mock.patch.object(make_task, "check_pythonw"), \
                    mock.patch.object(make_task, "build", return_value="<x/>"):
                self.assertEqual(make_task.main([sys.executable, "--dry-run", "DOM\\u"]), 0)
            self.assertTrue(os.path.isfile(os.path.join(t, "task-filled.xml")))


if __name__ == "__main__":
    unittest.main()
