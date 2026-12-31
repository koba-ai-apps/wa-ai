"""（CLI の会話を全部）の試験: `claude` の CLI で起こされた会話（claude agents --json の動いている会話・~/.claude/projects の済んだ会話）を
会話のパネルの一覧へ出し、読むだけにする（CliAllCards・ConvCards の照らし・sessions の行・サーバー）。test_pc_remote.py の道具（偽の記録・Client）を借りる。"""
import json
import os
import re
import subprocess
import tempfile
import threading
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T

S1 = "11111111-0000-4000-8000-000000000001"
S2 = "22222222-0000-4000-8000-000000000002"
S3 = "33333333-0000-4000-8000-000000000003"
S4 = "44444444-0000-4000-8000-000000000004"
S5 = "55555555-0000-4000-8000-000000000005"


def title_line(name, kind="custom-title"):
    key = "customTitle" if kind == "custom-title" else "agentName"
    return json.dumps({"type": kind, key: name, "sessionId": S1}, ensure_ascii=False) + "\n"


class CliAllBase(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.root = self.dir.name
        os.makedirs(os.path.join(self.root, "p"))
        self.agents_out = b"[]"
        self.calls = []
        self.rc = 0

    def tearDown(self):
        self.dir.cleanup()

    def put(self, sid, lines, age=0, sub="p"):
        d = os.path.join(self.root, sub)
        os.makedirs(d, exist_ok=True)
        p = os.path.join(d, sid + ".jsonl")
        with open(p, "w", encoding="utf-8") as f:
            f.write("".join(lines))
        t = time.time() - age
        os.utime(p, (t, t))
        return p

    def runner(self, argv, **kw):
        self.calls.append((argv, kw))
        if isinstance(self.agents_out, Exception):
            raise self.agents_out
        return types.SimpleNamespace(returncode=self.rc, stdout=self.agents_out, stderr=b"")

    def cards(self, which=lambda k: "/x/claude", **kw):
        kw.setdefault("threaded", False)
        return pr.CliAllCards(root=self.root, which=which, runner=self.runner, every=0, **kw)


class CliAllParseTest(unittest.TestCase):
    def test_parse_running(self):
        raw = [{"id": "212a41a9", "cwd": "C:\\a\\b", "kind": "background", "startedAt": 1796645031712, "sessionId": S1,
                "name": "🟡 🔄 設定を1つに＠自", "state": "blocked"},
               {"pid": 1, "cwd": "C:\\c", "kind": "interactive", "startedAt": 1796912032891, "sessionId": S2, "name": "対話", "status": "busy"},
               {"pid": 2, "id": "b797002f", "kind": "background", "sessionId": S3, "name": "裏で動く", "status": "idle", "state": "working"},
               {"kind": "interactive", "sessionId": S4, "name": "待ち", "status": "idle"},
               {"sessionId": "bad id", "name": "x"}, {"name": "id が無い"}, "x", None, {"sessionId": S5, "kind": "weird", "name": "別の種類"},
               {"sessionId": "66666666-0000-4000-8000-000000000006", "name": "種類が無い"}]
        r = pr.CliAllCards.parse_running(raw)
        self.assertEqual(sorted(r), [S1, S2, S3, S4], "形の違う行（番号が無い・形が違う・辞書でない）と、種類が background・interactive 以外の行は捨てる")
        self.assertEqual((r[S1]["busy"], r[S1]["kind"], r[S1]["cwd"], r[S1]["started"]), (False, "background", "C:\\a\\b", 1796645031712),
                         "blocked は考え中にしない")
        self.assertTrue(r[S2]["busy"], "対話は status が busy")
        self.assertTrue(r[S3]["busy"], "裏は state が working")
        self.assertFalse(r[S4]["busy"])
        # 一覧の「作業中」（working）は status が busy の時だけ・送ってよいかの判定（busy）は今まで通り。status の無い古い claude は state で決める
        w = lambda **kw: next(iter(pr.CliAllCards.parse_running([dict({"kind": "background", "sessionId": raw[0]["sessionId"]}, **kw)]).values()))
        got = [(x["working"], x["busy"]) for x in (w(status="busy", state="working"), w(status="idle", state="working"), w(status="idle", state="done"), w(state="working"))]
        self.assertEqual(got, [(True, True), (False, True), (False, False), (True, True)])
        self.assertEqual(pr.CliAllCards.parse_running({"a": 1}), {})
        self.assertEqual(pr.CliAllCards.parse_running(None), {})


class CliAllCardsTest(CliAllBase):
    def test_running_and_done_list(self):
        self.put(S1, [T.conv_line("user", "裏の発言", entrypoint="cli"), T.conv_line(text="答え")], age=5)
        self.put(S2, [T.conv_line("user", "対話の発言", entrypoint="cli")], age=100)
        self.put(S3, [T.conv_line("user", "済んだ会話の最初の発言です", entrypoint="cli", cwd="C:\\w"), T.conv_line(text="答え")], age=1000)
        self.put(S4, [T.conv_line("user", "古い", entrypoint="cli")], age=31 * 86400)
        self.agents_out = json.dumps([
            {"id": "a", "pid": 9, "kind": "background", "sessionId": S1, "name": "裏の名前", "status": "busy", "state": "working", "cwd": "C:\\r",
             "startedAt": 1796645031712},
            {"pid": 8, "kind": "interactive", "sessionId": S2, "name": "対話の名前", "status": "idle"},
            {"pid": 7, "kind": "interactive", "sessionId": S5, "name": "まだ記録が無い", "status": "busy"}]).encode()
        c = self.cards().live()
        self.assertEqual([x["lid"] for x in c], ["local_" + S1, "local_" + S2, "local_" + S3], "新しい順・30 日より古い物・記録の無い物は出さない")
        self.assertEqual([x["title"] for x in c], ["裏の名前", "対話の名前", "済んだ会話の最初の発言です"], "動いている物は name・済んだ物は最初の発言")
        self.assertEqual([x["busy"] for x in c], [True, False, False])
        self.assertTrue(c[0]["bg"] and not c[1]["bg"])
        for x in c:
            self.assertTrue(x["ro"] and x["cliall"], "読むだけの印")
            self.assertTrue(pr.LOCAL_ID_RE.fullmatch(x["lid"]))
            self.assertEqual(x["cli"], [x["lid"][len("local_"):]])
        self.assertEqual(c[0]["file"], os.path.join(self.root, "p", S1 + ".jsonl"))
        self.assertEqual((c[0]["cwd"], c[0]["created"]), ("C:\\r", 1796645031712), "動いている会話の作業フォルダ・始めた時刻")
        self.assertEqual(c[2]["cwd"], "C:\\w", "済んだ会話は記録の cwd")
        self.assertGreater(c[2]["created"], 0)

    def test_agents_call_shape(self):
        self.put(S1, [T.conv_line("user", "x", entrypoint="cli")])
        self.cards().live()
        argv, kw = self.calls[0]
        self.assertEqual(argv, ["/x/claude", "agents", "--json"])
        self.assertEqual(kw["timeout"], pr.CLI_ALL_RUN_TIMEOUT_S)
        self.assertEqual(kw["creationflags"], getattr(subprocess, "CREATE_NO_WINDOW", 0), "端末の窓を開かない")
        self.assertEqual(kw["input"], b"")

    def test_title_order_tail_name_then_first_user(self):
        self.put(S1, [T.conv_line("user", "最初の発言", entrypoint="cli"), title_line("古い名前"), T.conv_line(text="答え"), title_line("新しい名前")])
        self.put(S2, [T.conv_line("user", "最初の発言2", entrypoint="cli"), title_line("エージェント名", kind="agent-name")], age=10)
        self.put(S3, [T.conv_line("user", "<command-name>/clear</command-name>", entrypoint="cli"),
                      T.conv_line("user", "二つ目の発言", entrypoint="cli")], age=20)
        self.put(S4, [json.dumps({"type": "attachment"}) + "\n"], age=30)
        c = {x["lid"]: x["title"] for x in self.cards(which=lambda k: None).live()}
        self.assertEqual(c["local_" + S1], "新しい名前", "記録の後ろの一番新しい custom-title")
        self.assertEqual(c["local_" + S2], "エージェント名")
        self.assertEqual(c["local_" + S3], "二つ目の発言", "/ の命令は名前にしない")
        self.assertEqual(c["local_" + S4], "（名前なし）")

    def test_running_name_wins_over_record(self):
        self.put(S1, [T.conv_line("user", "最初の発言", entrypoint="cli"), title_line("記録の名前")])
        self.agents_out = json.dumps([{"kind": "background", "sessionId": S1, "name": "動いている名前"}]).encode()
        self.assertEqual(self.cards().live()[0]["title"], "動いている名前")

    def test_hidden_kinds(self):
        """画面なしの実行（sdk 系）・/tmp の置き場・アプリの会話の記録（claude-desktop）は出さない。動いている会話は種類を問わず出す。"""
        self.put(S1, [T.conv_line("user", "台本の指示", entrypoint="sdk-cli")])
        self.put(S2, [T.conv_line("user", "ふつうの会話", entrypoint="cli")], age=1)
        self.put(S3, [T.conv_line("user", "tmp の会話", entrypoint="cli")], sub="-tmp")
        self.put(S4, [T.conv_line("user", "アプリの会話", entrypoint="claude-desktop")], age=2)
        self.put(S5, [T.conv_line("user", "対話で動く sdk 系", entrypoint="sdk-cli")], age=3)
        self.assertEqual([x["title"] for x in self.cards(which=lambda k: None).live()], ["ふつうの会話"])
        self.assertEqual(sorted(x["title"] for x in self.cards(which=lambda k: None, print_runs=True).live()), ["ふつうの会話", "台本の指示", "対話で動く sdk 系"],
                         "config で画面なしの実行も出せる")
        self.agents_out = json.dumps([{"kind": "interactive", "sessionId": S5, "name": "動いている", "status": "idle"},
                                      {"kind": "interactive", "sessionId": S4, "name": "動くアプリ", "status": "busy"}]).encode()
        t = {x["lid"]: x["title"] for x in self.cards().live()}
        self.assertEqual(sorted(t), ["local_" + S2, "local_" + S4, "local_" + S5], "動いている会話は除かない（アプリの札との重なりは ConvCards が照らす）")

    def test_resume_flag_only_for_stopped_sessions_with_a_workdir(self):
        """止まっている会話（run に居ない）で記録に作業フォルダがある物だけ resume（送ると claude --bg --resume で起こし直す）。
        動いている物（裏・対話）・記録に cwd が無い・画面なしの実行・CLI 以外の入り口・最近（CLI_RESUME_QUIET_S の内）書かれた記録には付けない。
        作業フォルダが今も在るかは見直しでは調べない（送る時に確かめる）。印 b は resume のカードにも付く（動いている対話のカードには付かない）。"""
        work = os.path.join(self.root, "作業")
        os.makedirs(work)
        S6, S7, S8, S9 = ("%s-0000-4000-8000-00000000000%d" % (c * 8, i) for c, i in (("6", 6), ("7", 7), ("8", 8), ("9", 9)))
        self.put(S1, [T.conv_line("user", "止まった会話", entrypoint="cli", cwd=work), T.conv_line(text="答え")], age=3600)
        self.put(S2, [T.conv_line("user", "フォルダが無い", entrypoint="orca", cwd=os.path.join(self.root, "消えた"))], age=3601)
        self.put(S3, [T.conv_line("user", "対話で動いている", entrypoint="cli", cwd=work)], age=3602)
        self.put(S4, [T.conv_line("user", "裏で動いている", entrypoint="cli", cwd=work)], age=3603)
        self.put(S5, [T.conv_line("user", "cwd が記録に無い", entrypoint="cli")], age=3604)
        self.put(S6, [T.conv_line("user", "さっきまで書かれていた", entrypoint="cli", cwd=work)], age=30)   # 引き直しに出ない動いている会話かもしれない
        self.put(S7, [T.conv_line("user", "画面なしの実行", entrypoint="sdk-cli", cwd=work)], age=3605)
        self.put(S8, [T.conv_line("user", "別の入り口", entrypoint="claude-vscode", cwd=work)], age=3606)
        self.put(S9, [T.conv_line("user", "入り口が記録に無い古い記録", cwd=work)], age=3607)
        self.agents_out = json.dumps([{"kind": "interactive", "sessionId": S3, "name": "対話", "status": "idle", "cwd": work},
                                      {"kind": "background", "sessionId": S4, "name": "裏", "state": "idle", "cwd": work}]).encode()
        with mock.patch.object(os.path, "isdir", side_effect=AssertionError("見直しの錠の中で stat しない")):
            cards = {x["lid"]: x for x in self.cards(print_runs=True).live()}
        self.assertEqual({k[len("local_"):][:1]: v["resume"] for k, v in cards.items()},
                         {"1": True, "2": True, "3": False, "4": False, "5": False, "6": False, "7": False, "8": False, "9": True})
        a = cards["local_" + S1]
        self.assertEqual((a["run"], a["bg"], a["say"], a["ro"], a["cwd"]), (False, False, False, True, work), "止まっている札の今までの形は変えない")
        flags = {}
        pr.sessions_line(list(cards.values()), [], 2_000_000_000_000, v2=11, bmark=True, flags_out=flags)
        for s in (S1, S2, S9):
            self.assertIn("b", flags["local_" + s], "止まっている会話にも印 b（送れる）")
        for s in (S3, S5, S6, S7, S8):
            self.assertNotIn("b", flags["local_" + s], s)
        for lid in ("local_" + S1, "local_" + S2):
            fl = {}
            pr.sessions_line([cards[lid]], [], 2_000_000_000_000, v2=11, bmark=False, flags_out=fl)
            self.assertNotIn("b", fl[lid], "clisay を言わない接続には印 b を出さない")

    def test_extra_skip_dirs(self):
        self.put(S1, [T.conv_line("user", "除く置き場", entrypoint="cli")], sub="-work")
        self.put(S2, [T.conv_line("user", "残る", entrypoint="cli")], age=1)
        self.assertEqual([x["title"] for x in self.cards(which=lambda k: None, skip_dirs=pr.CLI_SKIP_DIRS + ("-work",)).live()], ["残る"])

    def test_keep_limit_and_running_beyond(self):
        ids = ["%08d-0000-4000-8000-000000000000" % i for i in range(1, 8)]
        for i, s in enumerate(ids):
            self.put(s, [T.conv_line("user", "発言%d" % i, entrypoint="cli")], age=i * 10)
        self.agents_out = json.dumps([{"kind": "background", "sessionId": ids[6], "name": "古いが動いている", "state": "working"}]).encode()
        c = self.cards(keep=3).live()
        self.assertEqual([x["lid"] for x in c], ["local_" + s for s in ids[:3] + [ids[6]]], "済んだ会話は keep 本・動いている物は数の外")

    def test_run_is_cached(self):
        self.put(S1, [T.conv_line("user", "発言", entrypoint="cli")])
        c = self.cards()
        for _ in range(6):
            c.live()
        self.assertEqual(len(self.calls), 1, "claude agents は run_every ごとに 1 回だけ（2 秒ごとに起こさない）")
        c2 = self.cards(run_every=0)
        c2.live()
        c2.live()
        self.assertEqual(len(self.calls), 3)

    def test_no_claude_no_call(self):
        self.put(S1, [T.conv_line("user", "発言", entrypoint="cli")])
        self.assertEqual([x["title"] for x in self.cards(which=lambda k: None).live()], ["発言"])
        self.assertEqual(self.calls, [], "claude が無ければ起こさない・済んだ会話は記録から出る")

    def test_agents_failures_keep_then_clear(self):
        self.put(S1, [T.conv_line("user", "発言", entrypoint="cli")])
        self.agents_out = json.dumps([{"kind": "background", "sessionId": S1, "name": "動いている", "state": "working"}]).encode()
        c = self.cards(run_every=0)
        self.assertEqual(c.live()[0]["title"], "動いている")
        for n, bad in enumerate((b"not json", OSError("x"), subprocess.TimeoutExpired("c", 1)), 1):
            self.agents_out = bad
            got = c.live()[0]
            if n < 3:
                self.assertEqual((got["title"], got["busy"]), ("動いている", True), "引けなかった回は前の物を残す（ちらつかせない）")
            else:
                self.assertEqual((got["title"], got["busy"]), ("発言", False), "3 回続けて引けなければ「動いている」を捨てる（記録の名前へ戻る）")
        self.rc, self.agents_out = 1, b"[]"
        c.live()
        self.assertEqual(c.run_fail, 4, "終わりの数が 0 以外（claude が失敗で終わった）も引けなかった扱い")
        self.rc = 0
        self.agents_out = json.dumps([{"kind": "background", "sessionId": S1, "name": "戻った", "state": "working"}]).encode()
        self.assertEqual(c.live()[0]["title"], "戻った")
        self.assertEqual(c.run_fail, 0, "引けたら数え直す")

    def test_threaded_does_not_block_and_one_at_a_time(self):
        """裏のスレッド: live は claude を待たない・同時に 1 本だけ。"""
        self.put(S1, [T.conv_line("user", "発言", entrypoint="cli")])
        gate, started = threading.Event(), threading.Event()
        n = []

        def slow(argv, **kw):
            n.append(1)
            started.set()
            gate.wait(5)
            return types.SimpleNamespace(returncode=0, stdout=json.dumps(
                [{"kind": "background", "sessionId": S1, "name": "動いている名前", "state": "working"}]).encode(), stderr=b"")
        c = pr.CliAllCards(root=self.root, which=lambda k: "/x/claude", runner=slow, every=0, run_every=0)
        t0 = time.time()
        first = c.live()
        self.assertLess(time.time() - t0, 1.0, "待たない")
        self.assertEqual(first[0]["title"], "発言", "まだ引けていない間は記録の名前")
        self.assertTrue(started.wait(3))
        for _ in range(5):
            c.live()
        self.assertEqual(len(n), 1, "引いている間は 2 本目を起こさない")
        gate.set()
        end = time.time() + 3
        while time.time() < end and c.live()[0]["title"] != "動いている名前":
            time.sleep(0.02)
        self.assertEqual(c.live()[0]["title"], "動いている名前", "引けたら次の見直しで札へ出る")

    def test_head_and_names_forgotten(self):
        p = self.put(S1, [T.conv_line("user", "発言", entrypoint="cli")])
        c = self.cards(which=lambda k: None)
        c.live()
        self.assertEqual((len(c.heads), len(c.names)), (1, 1))
        os.remove(p)
        self.assertEqual(c.live(), [])
        self.assertEqual((len(c.heads), len(c.names)), (0, 0), "見えなくなった記録の覚えは捨てる")


    def test_hidden_heads_are_not_reread(self):
        """出さない記録（sdk・claude-desktop・-tmp）の頭を、見直しのたびに読み直さない（覚えは今回見た記録すべてで残す）。"""
        self.put(S1, [T.conv_line("user", "台本", entrypoint="sdk-cli")])
        self.put(S2, [T.conv_line("user", "アプリ", entrypoint="claude-desktop")], age=1)
        self.put(S3, [T.conv_line("user", "tmp", entrypoint="cli")], sub="-tmp", age=2)
        self.put(S4, [T.conv_line("user", "出る", entrypoint="cli")], age=3)
        c = self.cards(which=lambda k: None)
        n = []
        orig = pr.CliAllCards.__dict__["_head"]
        real = orig.__func__
        pr.CliAllCards._head = staticmethod(lambda path: (n.append(path), real(path))[1])
        self.addCleanup(lambda: setattr(pr.CliAllCards, "_head", orig))
        for _ in range(4):
            self.assertEqual([x["title"] for x in c.live()], ["出る"])
        self.assertEqual(len(n), 4, "4 本の頭を 1 回ずつだけ（出さない記録も読み直さない）")

    def test_windows_temp_projects_hidden(self):
        """%TEMP% の置き場の会話（projects の名前が C--Users-<利用者>-AppData-Local-Temp- で始まる）は除く（利用者名は決め打ちしない）。"""
        pre = pr.cli_temp_prefixes()
        self.assertEqual(len(pre), 1)
        self.assertTrue(pre[0].lower().endswith("-appdata-local-temp-"), pre)
        user = os.path.basename(os.path.expanduser("~"))
        self.assertIn("-" + user.lower() + "-appdata-local-temp-", pre[0].lower())
        self.put(S1, [T.conv_line("user", "temp の会話", entrypoint="cli")], sub=pre[0] + "claude-abc")
        self.put(S2, [T.conv_line("user", "temp 直下", entrypoint="cli")], sub=pre[0].upper().rstrip("-"), age=1)
        self.put(S3, [T.conv_line("user", "ふつう", entrypoint="cli")], sub=pre[0].replace("Temp-", "Tempo-"), age=2)
        self.put(S4, [T.conv_line("user", "ホームの下", entrypoint="cli")], age=3)
        c = pr.CliAllCards(root=self.root, which=lambda k: None, runner=self.runner, every=0, threaded=False, skip_prefixes=pre)
        self.assertEqual(sorted(x["title"] for x in c.live()), ["ふつう", "ホームの下"])
        self.assertEqual(pr.cli_all_cards({}).skip_prefixes, tuple(x.lower() for x in pre))

    def test_running_cards_are_pinned_even_when_not_busy(self):
        """動いている会話（run にいる）は考え中でなくても（許可待ち blocked・待機 idle）カードに run を付ける。"""
        self.put(S1, [T.conv_line("user", "待ち", entrypoint="cli")])
        self.put(S2, [T.conv_line("user", "済み", entrypoint="cli")], age=1)
        self.agents_out = json.dumps([{"kind": "background", "sessionId": S1, "name": "許可待ち", "state": "blocked"}]).encode()
        c = {x["lid"]: x for x in self.cards().live()}
        self.assertEqual((c["local_" + S1]["run"], c["local_" + S1]["busy"]), (True, False))
        self.assertFalse(c["local_" + S2]["run"])


class ConvCardsMergeTest(CliAllBase):
    """アプリのカード・サーバーが起こした CLI の会話と同じ番号は出さない（先に並べた物が先）。"""

    def test_dedupe(self):
        for i, s in enumerate((S1, S2, S3, S4)):
            self.put(s, [T.conv_line("user", "発言%d" % i, entrypoint="cli")], age=i)
        app = {"lid": "local_aaaaaaaa-0000-4000-8000-00000000000a", "title": "アプリ", "cli": [S5, S1], "starred": False, "archived": False, "last": 1}
        ag = {"lid": "local_" + S2, "title": "Claude CLI・受け口", "cli": [S2], "starred": False, "archived": False, "last": 2, "agent": "ccli", "tid": S2}
        ccd = types.SimpleNamespace(live=lambda: [app])
        agents = types.SimpleNamespace(cards=lambda: [ag])
        cc = pr.ConvCards(ccd, agents, None, self.cards(which=lambda k: None))
        lids = [c["lid"] for c in cc.live()]
        self.assertEqual(sorted(lids), sorted([app["lid"], "local_" + S2, "local_" + S3, "local_" + S4]),
                         "アプリの札の cli に含まれる番号（S1）・受け口の会話の番号（S2）は CLI の札として出さない")
        self.assertEqual([c for c in cc.live() if c["lid"] == "local_" + S2][0]["title"], "Claude CLI・受け口", "受け口の札が先")
        self.assertIsNotNone(cc.find("local_" + S3))
        self.assertIsNone(cc.find("local_" + S1))

    def test_cli_failure_does_not_stop_the_list(self):
        app = {"lid": "local_aaaaaaaa-0000-4000-8000-00000000000a", "title": "アプリ", "cli": [S5], "starred": False, "archived": False, "last": 1}
        bad = types.SimpleNamespace(live=lambda: 1 / 0)
        cc = pr.ConvCards(types.SimpleNamespace(live=lambda: [app]), None, None, bad)
        self.assertEqual([c["lid"] for c in cc.live()], [app["lid"]])


def fake_card(i, **kw):
    c = {"lid": "local_%08d-0000-4000-8000-000000000000" % i, "title": "t%d" % i, "cli": ["%08d-0000-4000-8000-000000000000" % i],
         "starred": False, "archived": False, "last": 1000 + i}
    c.update(kw)
    return c


class SessionsLineTest(unittest.TestCase):
    NOW = 10 ** 6

    def line(self, cards, v2, replies=None):
        return pr.sessions_line(cards, replies or [], now_ms=self.NOW, v2=v2)

    def items(self, line):
        return [x.split(",") for x in line.split(" ")[1:]]

    def cli(self, i, **kw):
        return fake_card(i, ro=True, cliall=True, file="x", **kw)

    def test_only_sessions_4_and_up_with_o_mark(self):
        cards = [fake_card(1), self.cli(2, busy=True), self.cli(3)]
        for v in (1, 2, 3):
            self.assertNotIn("%08d" % 2, self.line(cards, v), "sessions 1〜3 の電話には並べない（読むだけの印 o を知らない）")
        it = self.items(self.line(cards, 4))
        by = {x[0][len("local_"):len("local_") + 8]: x for x in it}
        self.assertEqual(sorted(by), ["00000001", "00000002", "00000003"])
        self.assertEqual((by["00000002"][3], by["00000002"][5]), ("ro", "claude"), "動いている＝r・読むだけ＝o・係は claude")
        self.assertEqual((by["00000003"][3], by["00000003"][5]), ("o", "claude"), "印の並びは今の形（FLAGS_V4 s?r?a?f?o?l?）")
        self.assertEqual(by["00000001"][3], "-")
        for x in it:
            self.assertRegex(x[3], r"^(s?r?a?f?o?l?|-)$")

    def test_own_quota_does_not_push_out_claude_cards(self):
        cards = [fake_card(i) for i in range(1, 25)] + [self.cli(i) for i in range(100, 140)]
        it = self.items(self.line(cards, 4))
        self.assertEqual(sum(1 for x in it if x[3].endswith("o")), pr.CLI_ALL_LIST, "済んだ CLI の会話は CLI_ALL_LIST 本")
        self.assertEqual(sum(1 for x in it if x[3] in ("-", "r")), 24, "Claude の札 24 本は押し出されない")
        self.assertLessEqual(len(it), pr.SESSIONS_MAX)

    def test_busy_beyond_quota_and_total_cap(self):
        cards = [self.cli(i, busy=True) for i in range(1, 21)] + [self.cli(i) for i in range(100, 130)]
        it = self.items(self.line(cards, 4))
        self.assertEqual(sum(1 for x in it if "r" in x[3]), 20, "動いている会話は数の外で全部残る")
        self.assertEqual(len(it), 20 + pr.CLI_ALL_LIST)
        many = [self.cli(i, busy=True) for i in range(1, 80)]
        self.assertEqual(len(self.items(self.line(many, 4))), pr.SESSIONS_MAX, "電話の上限（SESSIONS_MAX）を越えない")

    def test_running_not_busy_stays_outside_quota_and_cap(self):
        """動いている会話は考え中でなくても（blocked・待機）16 本の枠と SESSIONS_MAX の外で先に残す。"""
        cards = [self.cli(i, run=True) for i in range(1, 21)] + [self.cli(i) for i in range(100, 130)]
        it = self.items(self.line(cards, 4))
        self.assertEqual(len(it), 20 + pr.CLI_ALL_LIST, "動いている 20 本は全部・済んだ物は 16 本")
        got = {x[0] for x in it}
        self.assertTrue(all("local_%08d" % i in "".join(got) for i in range(1, 21)))
        self.assertTrue(all(x[3] == "o" for x in it), "考え中でなければ印 r は付けない（動いているだけ）")
        many = [self.cli(i, run=True) for i in range(1, 80)] + [fake_card(1000, last=10 ** 9)]
        it = self.items(self.line(many, 4))
        self.assertEqual(len(it), pr.SESSIONS_MAX)
        self.assertEqual(len([x for x in it if x[0].startswith("local_0000")]), pr.SESSIONS_MAX, "上限を越える時も動いている会話を先に残す")

    def test_no_reply_join(self):
        c = self.cli(1)
        rep = [{"id": 7, "session_id": c["cli"][0]}]
        self.assertEqual(self.items(self.line([c], 4, rep))[0][4], "-", "読むだけの会話に返事の札は結ばない")
        self.assertEqual(self.items(self.line([dict(c, cliall=False, ro=False)], 4, rep))[0][4], "7", "ふつうの札は今まで通り結ぶ")


class CliAllServerTest(CliAllBase):
    """サーバー: 一覧に出る・読める・送れない・前に出さない・caps の native。"""

    def setUp(self):
        super().setUp()
        self.put(S1, [T.conv_line("user", "CLI の発言", entrypoint="cli"), T.conv_line(text="CLI の返事です長めにしておく"),
                      title_line("裏の会話の名前")], age=3)
        self.put(S2, [T.conv_line("user", "アプリと同じ会話", entrypoint="cli")], age=2)
        self.agents_out = json.dumps([{"id": "a", "kind": "background", "sessionId": S1, "name": "裏の会話の名前", "status": "idle", "state": "working"}]).encode()
        app = {"lid": "local_aaaaaaaa-0000-4000-8000-00000000000a", "title": "アプリの会話", "cli": [S2], "starred": False, "archived": False, "last": 5}
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0,
                             cards=types.SimpleNamespace(live=lambda: [app], find=lambda lid: app if lid == app["lid"] else None),
                             cliall=self.cards(), fronter=lambda lid: self.fail("前に出さない"),
                             sayer=lambda *a, **k: self.fail("打たない"), title_check=lambda: "warn")
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.lid = "local_" + S1

    def tearDown(self):
        self.srv.close()
        super().tearDown()

    until = T.ConvOnlyServerTest.until

    def test_list_read_and_read_only(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertIn(" native", c.caps, "natives が無くても CLI の会話の係があれば sessions 4 を受ける")
        self.assertTrue(c.send("sessions 3").startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions "))
        self.assertNotIn(self.lid, line, "sessions 3 の電話には出さない")
        self.assertTrue(c.send("sessions 4").startswith("ok "))
        line = self.until(c, lambda x: x.startswith("sessions ") and (self.lid + ",") in x)
        self.assertRegex(line, re.escape(self.lid) + r",[^,]+,\d+,r?o,-,claude")
        self.assertIn("local_aaaaaaaa", line, "アプリの札も並ぶ")
        self.assertNotIn("local_" + S2, line, "アプリの札と同じ番号は CLI の会話として出さない")
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("cb ") and T.unb64(x.split(" ")[5]) == "CLI の返事です長めにしておく")
        self.assertTrue(c.send("csay %s %s" % (self.lid, pr.label_b64("x"))).startswith("ok "))
        self.until(c, lambda x: x == "csaid %s ro ." % self.lid)
        self.assertEqual(self.srv._csay(self.lid, None), "ro", "空の「送る」（灰色の候補）も打たない")
        self.assertEqual(self.srv._csay(self.lid, "替える", check_only=True), "ro")
        self.assertTrue(c.send("front " + self.lid).startswith("ok "))
        self.until(c, lambda x: x == "fronted %s cli" % self.lid)
        self.assertIsNone(self.srv._slash_items(self.lid), "読むだけの会話には「/」の一覧を出さない")
        c.close()

    def test_config_off_has_no_native_cap(self):
        srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, cards=pr.CcdCards(dirs=lambda: [], every=0))
        self.addCleanup(srv.close)
        self.assertNotIn(" native", srv.caps())
        self.assertIn(" native", self.srv.caps())
        self.assertNotIn(" native", self.srv.caps(route="ble"))

    def test_factory(self):
        c = pr.cli_all_cards({"conv_print_runs": True, "conv_skip_dirs": ["-work", 5]})
        self.assertTrue(c.print_runs)
        self.assertEqual(c.skip_dirs, pr.CLI_SKIP_DIRS + ("-work",))
        self.assertIs(pr.cli_all_cards({}).which, pr.claude_which)
        self.assertTrue(pr.cli_all_cards({}).which("claude") in (None,) or os.path.isfile(pr.cli_all_cards({}).which("claude")), "名前を渡して呼べる")

    def test_claude_which_fallback(self):
        self.assertEqual(pr.claude_which("claude", which=lambda k: "/p/" + k), "/p/claude")
        self.assertEqual(pr.claude_which(which=lambda k: "/p/claude"), "/p/claude")
        got = pr.claude_which("claude", which=lambda k: None)
        self.assertTrue(got is None or os.path.isfile(got))


if __name__ == "__main__":
    unittest.main()
