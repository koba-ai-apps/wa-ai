# -*- coding: utf-8 -*-
"""以前の試験: 種類ごとの「できる事の表」の段①（CORE_AGENTS・caps clicap・「cap <種類> <鍵>=<値> …」の行・login・usg）と
段③（perm・pk・ask・pd_*_t）・段④（会話のカードごとの「can <local_id> <語>,…」の行）。cli kinds の行は表（CORE_AGENTS＋ACP_AGENTS）から作る形にしても 1 文字も変わらない事を、前の行の写し（GOLDEN_KINDS）で確かめる。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_cap test_pc_remote_acp test_pc_remote_mkdir test_pc_remote_srvq"""
import base64
import glob
import io
import os
import re
import tempfile
import threading
import time
import sys
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_acp as A
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

# 表を作る前（be14dbea）の cli kinds の行（ただし OpenCode の明るい色だけ 0F6E66 → 0C625B＝スマホの既定スキンの地 dad6ce の上で 4.5:1 に届かなかったため濃くした）
GOLDEN_KINDS = ("cli kinds ccli,Q2xhdWRl,claude,B5532A,F6A284 xcli,Q29kZXg,codex,1E6B47,7FD3A8 gcli,QW50aWdyYXZpdHk,gemini,2B57B8,9DB8F5 "
                "curcli,Q3Vyc29y,curcli,3F3F46,D4D4D8 qwencli,UXdlbiBDb2Rl,qwencli,5B3CC4,B9A6F5 opencli,T3BlbkNvZGU,opencli,0C625B,5EEAD4 "
                "goosecli,R29vc2U,goosecli,6B4E16,E0C47A kimicli,S2ltaQ,kimicli,9D174D,F9A8D4")
# 表を作る前（be14dbea）の辞書・組のまるごとの写し（`git show be14dbea:pc-remote/pc_remote.py` を import した後の値）
GOLDEN_LIVE_KINDS = ("ccli", "xcli", "gcli", "curcli", "qwencli", "opencli", "goosecli", "kimicli")
GOLDEN_ACP_KINDS = ("gcli", "curcli", "qwencli", "opencli", "goosecli", "kimicli")
GOLDEN_LIVE_NEW_KINDS = ("gcli",)
GOLDEN_LIVE_EXE = {"ccli": "claude", "xcli": "codex", "gcli": "agy", "curcli": "cursor-agent", "qwencli": "qwen", "opencli": "opencode",
                   "goosecli": "goose", "kimicli": "kimi"}
GOLDEN_LIVE_SRC = {"ccli": "claude", "xcli": "codex", "gcli": "gemini", "curcli": "curcli", "qwencli": "qwencli", "opencli": "opencli",
                   "goosecli": "goosecli", "kimicli": "kimicli"}
GOLDEN_AGENT_LABEL = {"claude": "Claude（裏）", "gemini": "Gemini", "codex": "Codex", "local": "ローカル LLM", "ccli": "Claude CLI", "xcli": "Codex CLI",
                      "gcli": "Antigravity CLI", "curcli": "Cursor CLI", "qwencli": "Qwen Code CLI", "opencli": "OpenCode CLI",
                      "goosecli": "Goose CLI", "kimicli": "Kimi CLI"}
GOLDEN_LOGIN_OF = {"claude": "claude", "ccli": "claude", "codex": "codex", "xcli": "codex", "gemini": "gemini", "gcli": "agy"}
GOLDEN_LIVE_NAMES = (("ccli", "Claude", "claude", ("B5532A", "F6A284")), ("xcli", "Codex", "codex", ("1E6B47", "7FD3A8")))
# 新しい会話の権限の型ごとの説明（スマホの字の表 core/Msg*.java・PC 版の字の表 core/src/i18n/table.rs の文を一字も変えずに写した物）
PD_CLAUDE = "AI が判断して聞かずに進めます（危ないと見た物は聞きます）。決まった形の危ない命令（rm -rf 等）は止めます"
PD_CODEX = "作業場所の中は聞かずに進みます。外・ネットは聞きます"
PD_AGY = "編集と安全な命令は聞かずに進み、元に戻せない物は聞きます"
PD_OTHER = "聞く回数を減らして進めます"
PD_KINDS = ("ccli", "xcli", "gcli", "qwencli", "goosecli", "kimicli")   # 説明の文がある種類（auto を選べる担当）
ALL_PK = ("allow_once", "allow_session", "allow_always", "reject_once", "reject_always")
STAGE5_KEYS = {"side", "diff", "plan", "topen", "mdl", "sl", "cont", "orch", "stop", "files", "q"}
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PHONE_SRC_DIR = os.path.join(ROOT, "android-remote", "src", "io", "github", "kobaaiapps", "waai", "core")   # 字の表（Msg.java・MsgConv.java 等）
PHONE_SRC = sorted(glob.glob(os.path.join(PHONE_SRC_DIR, "Msg*.java")))
PC_SRC = os.path.join(ROOT, "pc-client", "core", "src", "i18n", "table.rs")
KEY_RE = re.compile(r"[a-z][a-z0-9_]{0,15}")
WORD_RE = re.compile(r"[a-z0-9_-]{1,16}")


def unb64(v):
    return base64.urlsafe_b64decode(v + "=" * (-len(v) % 4)).decode("utf-8")


def b64(t):
    return base64.urlsafe_b64encode(t.encode("utf-8")).decode("ascii").rstrip("=")


def parse_cap(line):
    """「cap <種類> <鍵>=<値> …」を (種類, {鍵: 値}) へ（文法に外れたら AssertionError）。"""
    assert len(line) <= 900, "1 行 900 字まで"
    p = line.split(" ")
    assert p[0] == "cap" and len(p) >= 3 and all(p), line
    assert len(p) - 2 <= 32, "1 行 32 鍵まで"
    kv = {}
    for x in p[2:]:
        k, eq, v = x.partition("=")   # 鍵と値は最初の「=」
        assert eq and KEY_RE.fullmatch(k), x
        assert k not in kv, "鍵の重なり"
        kv[k] = v
    return p[1], kv


def value_ok(k, v):
    if k.endswith("_t"):   # 文＝b64url（パディングなし）・UTF-8・戻して 120 字まで
        return bool(re.fullmatch(r"[A-Za-z0-9_-]+", v)) and len(unb64(v)) <= 120
    if re.fullmatch(r"[0-9]{1,4}", v):   # 数・真偽（0|1）
        return True
    return all(WORD_RE.fullmatch(x) for x in v.split(","))   # 語・リスト


class CapTableTest(unittest.TestCase):
    def test_cli_kinds_line_is_unchanged(self):
        self.assertEqual(pr.cli_kinds_line(), GOLDEN_KINDS)

    def test_acp_light_colors_are_readable_on_every_light_ground(self):
        """ACP の種類の明るい画面の色は、スマホの既定のスキン（レトロウィンドウの地 dad6ce）・白・f4f1ea のどの上でも 4.5:1 以上（足りないと端末が灰色に落とす）。"""
        def lum(h):
            c = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
            c = [x / 12.92 if x <= 0.03928 else ((x + 0.055) / 1.055) ** 2.4 for x in c]
            return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]

        def ratio(a, b):
            return (max(lum(a), lum(b)) + 0.05) / (min(lum(a), lum(b)) + 0.05)
        for k, s in pr.ACP_SPEC.items():
            for ground in ("dad6ce", "ffffff", "f4f1ea"):
                self.assertGreaterEqual(ratio(s["color"][0], ground), 4.5, "%s の明るい色 %s は地 %s の上で" % (k, s["color"][0], ground))

    def test_core_rows_have_the_acp_shape(self):
        self.assertEqual(pr.CORE_KINDS, ("ccli", "xcli"))
        for s in pr.CORE_AGENTS:
            for k in ("kind", "name", "exe", "src", "color", "login", "usage"):
                self.assertIn(k, s, (s["kind"], k))
            self.assertEqual(len(s["color"]), 2)
        self.assertEqual(pr.LIVE_KINDS, pr.CORE_KINDS + pr.ACP_KINDS)
        self.assertEqual(list(pr.ALL_SPEC), list(pr.LIVE_KINDS))

    def test_old_hardcodes_keep_their_values(self):
        """表を作る前（be14dbea）の辞書・組をまるごと比べる（今の表から作った値と比べると表が変わっても気づかない）。"""
        self.assertEqual(pr.LIVE_KINDS, GOLDEN_LIVE_KINDS)
        self.assertEqual(pr.ACP_KINDS, GOLDEN_ACP_KINDS)
        self.assertEqual(pr.LIVE_NEW_KINDS, GOLDEN_LIVE_NEW_KINDS)
        self.assertEqual(pr.LIVE_EXE, GOLDEN_LIVE_EXE)
        self.assertEqual(pr.LIVE_SRC, GOLDEN_LIVE_SRC)
        self.assertEqual(pr.AGENT_LABEL, GOLDEN_AGENT_LABEL)
        self.assertEqual(pr.LOGIN_OF, GOLDEN_LOGIN_OF)
        self.assertEqual(pr.LIVE_NAMES, GOLDEN_LIVE_NAMES)

    def test_every_row_makes_a_cap_line(self):
        lines = pr.cap_lines()
        self.assertEqual(len(lines), len(pr.ACP_AGENTS) + len(pr.CORE_AGENTS))
        kinds_line = pr.cli_kinds_line().split(" ")[2:]
        self.assertEqual([parse_cap(x)[0] for x in lines], [r.split(",")[0] for r in kinds_line], "cli kinds に出る種類の全部・同じ並び")
        self.assertLessEqual(len(lines), 64)
        for x in lines:
            kind, kv = parse_cap(x)
            self.assertTrue(all(value_ok(k, v) for k, v in kv.items()), x)
            want = {"login", "usg", "perm", "pk", "ask"} | ({"pd_auto_t"} if kind in PD_KINDS else set()) | STAGE5_KEYS | {"sg"}
            self.assertEqual(set(kv), want, "段①・段③・段⑤の鍵だけ（ask・plan の説明の文は元から無い＝出さない）")
            self.assertLessEqual(len(kv), 32)
            self.assertLessEqual(len(x), 900)

    def test_login_and_usg_values(self):
        got = {k: parse_cap(x)[1] for x in pr.cap_lines() for k in [x.split(" ")[1]]}
        sub = lambda d: {k: v for k, v in d.items() if k in ("login", "usg")}   # noqa: E731
        self.assertEqual(sub(got["ccli"]), {"login": "claude", "usg": "claude"})
        self.assertEqual(sub(got["xcli"]), {"login": "codex", "usg": "codex"})
        self.assertEqual(sub(got["gcli"]), {"login": "agy", "usg": "agy"})
        for k, s in pr.ACP_SPEC.items():
            self.assertEqual(got[k]["login"], pr.LOGIN_OF.get(k, "-"), k)
            if s["usage"] == "acp":
                self.assertEqual(got[k]["usg"], "acp", k)
        self.assertEqual(sub(got["curcli"]), {"login": "-", "usg": "acp"})
        self.assertTrue(all(v["usg"] in ("claude", "codex", "agy", "acp", "-") for v in got.values()))
        self.assertTrue(all(v["login"] in ("claude", "codex", "gemini", "agy", "-") for v in got.values()))

    def test_exact_lines(self):
        lines = pr.cap_lines()
        acp_pk = "pk=allow_once,allow_always,reject_once,reject_always ask=choice,text"
        acp5 = "side=ctx diff=0 plan=0 topen=- mdl=session sl=- cont=resume orch=- stop=1 files=1 q=srv sg=gen"
        acp5_off = acp5[:-len("gen")] + "-"   # 段③で聞けない種類（OpenCode は対象外・Cursor・Goose・Kimi は表に plan の型が無い）
        self.assertEqual(lines[0], "cap ccli login=claude usg=claude perm=ask,auto,plan pk=allow_once,allow_session,reject_once ask=choice,text pd_auto_t=" + b64(PD_CLAUDE)
                         + " side=ctx,todo,term diff=1 plan=1 topen=attach,fork mdl=table sl=new,conv cont=resume orch=- stop=1 files=1 q=own sg=own")
        self.assertEqual(lines[1], "cap xcli login=codex usg=codex perm=ask,auto pk=allow_once,reject_once ask=choice,text pd_auto_t=" + b64(PD_CODEX)
                         + " side=ctx,term diff=1 plan=0 topen=resume,fork mdl=table sl=new,conv cont=resume orch=- stop=1 files=1 q=own sg=own")
        # 表が引けていない間の gcli・新しい ACP の種類は cli opts と同じ ask だけ（opts_empty）
        self.assertEqual(lines[2], "cap gcli login=agy usg=agy perm=ask %s pd_auto_t=%s side=ctx diff=0 plan=0 topen=resume mdl=table sl=new,conv cont=resume "
                         "orch=boost,swarm stop=1 files=1 q=srv sg=gen" % (acp_pk, b64(PD_AGY)))
        self.assertEqual(lines[3], "cap curcli login=- usg=acp perm=ask %s %s" % (acp_pk, acp5_off))
        self.assertEqual(lines[4], "cap qwencli login=- usg=acp perm=ask %s pd_auto_t=%s %s" % (acp_pk, b64(PD_OTHER), acp5))
        self.assertEqual(lines[5], "cap opencli login=- usg=acp perm=ask %s %s" % (acp_pk, acp5_off))   # auto を選べない担当は説明の文を出さない
        self.assertEqual(lines[6], "cap goosecli login=- usg=acp perm=ask %s pd_auto_t=%s %s" % (acp_pk, b64(PD_OTHER), acp5_off))
        self.assertEqual(lines[7], "cap kimicli login=- usg=acp perm=ask %s pd_auto_t=%s %s" % (acp_pk, b64(PD_OTHER), acp5_off))

    # ---- 段⑤（side・diff・plan・topen・mdl・sl・cont・orch・stop・files・q）: 値は今の決め打ち（side_kind・topen_plan・slash・opts_get 等）と照らす
    def stage5(self):
        return {k: parse_cap(x)[1] for x in pr.cap_lines() for k in [x.split(" ")[1]]}

    def test_stage5_grammar_and_limits(self):
        for x in pr.cap_lines():
            kind, kv = parse_cap(x)   # 1 行 900 字・32 鍵・鍵の形・鍵の重なり無し
            self.assertTrue(STAGE5_KEYS <= set(kv), kind)
            self.assertTrue(all(value_ok(k, v) for k, v in kv.items()), x)
            self.assertIn(kv["diff"], ("0", "1"))
            self.assertIn(kv["plan"], ("0", "1"))
            self.assertIn(kv["stop"], ("0", "1"))
            self.assertIn(kv["files"], ("0", "1"))
            self.assertIn(kv["mdl"], ("table", "session", "none"))
            self.assertIn(kv["cont"], ("resume", "none"))
            self.assertIn(kv["q"], ("srv", "own", "none"))

    def words(self, v, order):
        """リストの値 → 語の並び（- は空）。並びは order の並び・重なり無し・order の外の語無し。"""
        got = [] if v == "-" else v.split(",")
        self.assertEqual(got, [w for w in order if w in got], v)
        self.assertEqual(len(got), len(set(got)), v)
        return got

    def test_stage5_side_follows_side_kind(self):
        got = self.stage5()
        for k, kv in got.items():
            side = self.words(kv["side"], ("ctx", "todo", "term"))
            sk = pr.side_kind({"agent": k})
            self.assertEqual(bool(side), sk is not None, k)           # 読み方がある種類だけ右のサイドバーに出せる
            self.assertEqual("todo" in side, sk == "claude", k)       # ToDo は Claude の記録だけ（TodoWrite・TaskCreate）
            if side:
                self.assertIn("ctx", side, k)
        self.assertEqual(got["ccli"]["side"], "ctx,todo,term")        # Claude: ctx・TodoWrite・Bash
        self.assertEqual(got["xcli"]["side"], "ctx,term")             # Codex: ctx・side_term（サーバーが握る CLI）
        self.assertEqual(got["gcli"]["side"], "ctx")                  # Antigravity: ctx（記録の入力量・ウィンドウは分からない＝ctx のウィンドウは -）
        for k, sp in pr.ACP_SPEC.items():
            if sp["usage"] == "acp":
                self.assertEqual(got[k]["side"], "ctx", k)            # usage_update の ctx
        # term を出す種類は side_term を呼ぶ担当（LiveCodex）だけ
        self.assertEqual([k for k, kv in got.items() if "term" in kv["side"].split(",")], ["ccli", "xcli"])

    def test_stage5_diff_and_plan(self):
        got = self.stage5()
        self.assertEqual({k for k, kv in got.items() if kv["diff"] == "1"}, {"ccli", "xcli"})   # Edit・Write・MultiEdit／apply_patch
        self.assertEqual({k for k, kv in got.items() if kv["plan"] == "1"}, {"ccli"})           # ExitPlanMode のカードは Claude だけ
        self.assertEqual(pr.HOOKPERM_PLAN_TOOL, "ExitPlanMode")
        self.assertTrue(all(w in pr.OBJ_WRITE_TOOLS for w in ("Write", "Edit", "MultiEdit")))

    def test_stage5_topen_follows_topen_plan_and_argv(self):
        """topen＝topen_plan が返し得る開き方（カードの形を総当たり）＝topen_argv が組める開き方。ACP は nocli＝-。"""
        sid = "019a0000-0000-7000-8000-0000000000a1"
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        os.makedirs(os.path.join(tmp.name, "p"))
        with open(os.path.join(tmp.name, "p", sid + ".jsonl"), "w") as f:
            f.write("{}\n")
        seen = {k: set() for k in pr.ALL_SPEC}
        kind_of = {"ccli": "ccli", "xcli": "xcli", "gcli": "gcli"}
        for mode in ("auto", "fork"):
            for held in (False, True):
                for agy in (False, True):
                    cards = []
                    for cliall, bg in ((False, False), (True, False), (True, True)):   # Claude の CLI の会話・裏の会話
                        cards.append(({"lid": "local_" + sid, "cliall": cliall, "bg": bg, "cli": [sid]}, None))
                    for agent in pr.ALL_SPEC:   # Wa-Ai が起こした会話
                        for resume in (sid, ""):
                            cards.append(({"lid": "local_" + sid, "agent": agent, "tid": sid}, {"resume": resume}))
                    for src in ("codex", "gemini"):   # アプリの会話
                        cards.append(({"lid": "local_" + sid, "src": src}, None))
                    cards.append(({"lid": "local_" + sid, "cli": [sid]}, None))
                    for c, th in cards:
                        plan = pr.topen_plan(c, mode, th, held=lambda t, h=held: h, agy_cli=lambda s, a=agy: a, root=tmp.name)
                        if isinstance(plan, tuple):
                            self.assertIn(plan[0], kind_of, plan)
                            seen[plan[0]].add(plan[1])
                            pr.topen_argv(plan[0], plan[1], plan[2], "exe")   # 組める
        got = self.stage5()
        for k, kv in got.items():
            self.assertEqual(set(self.words(kv["topen"], ("attach", "resume", "fork"))), seen[k], k)
        self.assertEqual({k: got[k]["topen"] for k in ("ccli", "xcli", "gcli")}, {"ccli": "attach,fork", "xcli": "resume,fork", "gcli": "resume"})
        for k in pr.ACP_NEW_KINDS:
            self.assertEqual(got[k]["topen"], "-", k)      # ACP の新しい種類は topen_argv が組めない（ValueError）
            with self.assertRaises(ValueError):
                pr.topen_argv(k, "resume", sid, "exe")
            self.assertEqual(pr.topen_plan({"lid": "local_" + sid, "agent": k, "tid": sid}, "auto", {"resume": sid}), "nocli")

    def test_stage5_mdl_follows_the_models_route(self):
        got = self.stage5()
        for k, kv in got.items():
            if k in ("ccli", "xcli", "gcli"):
                self.assertEqual(kv["mdl"], "table", k)    # opts_get が自分で引く（claude・codex・agy models）
            else:
                self.assertEqual(kv["mdl"], "session", k)
        for k, sp in pr.ACP_SPEC.items():
            self.assertEqual(got[k]["mdl"], {"agy": "table", "session": "session"}[sp["models"]], k)

    def test_stage5_sl_follows_the_slash_table(self):
        got = self.stage5()
        self.assertEqual((got["ccli"]["sl"], got["xcli"]["sl"], got["gcli"]["sl"]), ("new,conv",) * 3)
        for k, sp in pr.ACP_SPEC.items():
            self.assertEqual(got[k]["sl"], "new,conv" if sp["slash"] else "-", k)   # slash:() の ACP は「/」なし
        for k in pr.ACP_NEW_KINDS:
            self.assertEqual(got[k]["sl"], "-", k)
        self.assertTrue(pr.SLASH_AGY_OK)   # gcli の「/」は許可表（空でない）から
        for k in pr.ALL_SPEC:
            self.assertIn(self.words(got[k]["sl"], ("new", "conv")), ([], ["new", "conv"]), k)

    def test_stage5_cont_stop_files_q(self):
        got = self.stage5()
        self.assertTrue(all(kv["cont"] == "resume" for kv in got.values()))   # 続き＝resume（Claude --resume・Codex thread/resume・ACP session/resume・load）
        self.assertTrue(all(kv["stop"] == "1" for kv in got.values()))        # LiveCli・LiveCodex・LiveAcp に stop がある
        self.assertTrue(all(kv["files"] == "1" for kv in got.values()))       # サーバーが caps に files を言う（conv_say）
        for cls in (pr.LiveCli, pr.LiveCodex, pr.LiveAcp):
            self.assertTrue(callable(getattr(cls, "stop", None)), cls)
        # Codex（turn/steer）と Claude（stream-json の user）は今の番へ取り込む・ACP の CLI・Antigravity は番の途中へ足す口が無くサーバーが預かる
        self.assertEqual({k: kv["q"] for k, kv in got.items() if kv["q"] != "srv"}, {"xcli": "own", "ccli": "own"})

    def test_stage5_orch_follows_the_table(self):
        got = self.stage5()
        for k, kv in got.items():
            self.assertEqual(kv["orch"], "boost,swarm" if (pr.ALL_SPEC[k].get("orch")) else "-", k)
        self.assertEqual([k for k, kv in got.items() if kv["orch"] != "-"], ["gcli"])
        for w in pr.CAP_ORCH_WORDS:
            self.assertTrue(pr.agy_orch_text("/%s 何か" % w), w)       # サーバーが通す語と同じ
        self.assertFalse(pr.agy_orch_text("/plan 何か"))

    def test_stage5_values_do_not_depend_on_the_agents_table(self):
        """段⑤の鍵は表を引けたかに依らない（perm だけが覚えた表で変わる）。"""
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        ag = pr.Agents(root=os.path.join(tmp.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None,
                       http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")), conv_root=tmp.name, login=lambda kind: True)
        self.addCleanup(ag.live_close_all)
        ag.opts["gcli"] = {"table": {"models": [{"id": "m", "name": "M", "efforts": [], "def_effort": None}], "def_model": "m",
                                     "perms": ["ask", "auto", "plan"]}, "at": 1e18, "vchk": 1e18, "ver": "1"}
        for k in pr.ALL_SPEC:
            a = {x: v for x, v in pr.cap_values(k) if x in STAGE5_KEYS}
            b = {x: v for x, v in pr.cap_values(k, ag) if x in STAGE5_KEYS}
            self.assertEqual(a, b, k)

    def test_pk_is_the_upper_bound_of_each_route(self):
        """pk＝その種類が出し得る許可の選び肢の上限（正は問いごとの cli permk）: Claude のフックの道・Codex の許す／断る・ACP。"""
        self.assertEqual(pr.cap_pk("ccli"), [k for k in ALL_PK if k in pr.HOOKPERM_KINDS])
        self.assertEqual(pr.cap_pk("xcli"), ["allow_once", "reject_once"])
        for k in pr.ACP_KINDS:
            self.assertEqual(pr.cap_pk(k), [x for x in ALL_PK if x in pr.ACP_PERM_KINDS], k)
        for k in pr.ALL_SPEC:
            self.assertTrue(set(pr.cap_pk(k)) <= set(ALL_PK), k)
        # 実際に出る種類は上限の内（ACP の問いの選び肢が 5 種類全部あっても cli permk に出るのは ACP_PERM_KINDS の内）
        shown = pr.acp_perm_kinds([{"kind": x, "optionId": "o" + x} for x in ALL_PK])
        self.assertTrue(set(shown) <= set(pr.cap_pk("gcli")))
        self.assertTrue(set(pr.HOOKPERM_KINDS) <= set(pr.cap_pk("ccli")))

    def test_ask_forms(self):
        for k in pr.ALL_SPEC:
            kv = parse_cap(next(x for x in pr.cap_lines() if x.startswith("cap %s " % k)))[1]
            self.assertEqual(kv["ask"], "choice,text", k)   # ボタン＋自分の言葉（multi は今どの道にも無い）

    def test_perm_matches_cli_opts(self):
        """perm は cli opts の perms と同じ正本（Agents.opts_get）から。表が引けていない間・覚えた表・昇格中の auto 外しまで食い違わない。"""
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        ag = pr.Agents(root=os.path.join(tmp.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None,
                       http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")), conv_root=tmp.name, login=lambda kind: True)
        self.addCleanup(ag.live_close_all)

        def perms():
            return {k: dict(pr.cap_values(k, ag))["perm"] for k in pr.ALL_SPEC}

        def opts():
            return {k: ",".join(p for p in ("ask", "auto", "plan") if p in ag.opts_get(k)["perms"]) for k in pr.ALL_SPEC}
        with mock.patch.object(pr, "self_elevated", lambda: False):
            self.assertEqual(perms(), opts(), "表が引けていない間")
            self.assertEqual(perms()["ccli"], "ask,auto,plan")
            self.assertEqual(perms()["gcli"], "ask")
            tab = lambda p: {"table": {"models": [{"id": "m", "name": "M", "efforts": [], "def_effort": None}], "def_model": "m", "perms": p},   # noqa: E731
                             "at": 1e18, "vchk": 1e18, "ver": "1"}
            ag.opts["gcli"] = tab(["ask", "auto", "plan"])
            ag.opts["qwencli"] = tab(["ask", "plan"])
            ag.opts["ccli"] = tab(["ask", "plan"])
            self.assertEqual(perms(), opts(), "覚えた表")
            self.assertEqual((perms()["gcli"], perms()["qwencli"], perms()["ccli"]), ("ask,auto,plan", "ask,plan", "ask,plan"))
        with mock.patch.object(pr, "self_elevated", lambda: True), mock.patch.object(pr, "lower_spawn_ok", lambda fresh=False: False):
            self.assertEqual(perms(), opts(), "昇格中")
            self.assertEqual(perms()["gcli"], "ask,plan", "昇格中は auto を外す")
            self.assertEqual(perms()["xcli"], "ask")
            self.assertNotIn("auto", ",".join(perms().values()))
        # 表を持つ担当が無い（agents なし）時は表が引けていない時と同じ
        with mock.patch.object(pr, "self_elevated", lambda: False):
            self.assertEqual({k: dict(pr.cap_values(k))["perm"] for k in pr.ALL_SPEC},
                             {k: ",".join(pr.opts_empty(k)["perms"]) for k in pr.ALL_SPEC})
        for k in pr.ALL_SPEC:   # perm の値は ask・auto・plan の部分集合
            v = dict(pr.cap_values(k, ag))["perm"]
            self.assertTrue(v == "-" or set(v.split(",")) <= {"ask", "auto", "plan"}, k)

    def test_pd_texts_are_the_old_hardcodes(self):
        """pd_*_t の文はスマホ・PC 版の直書きと一字違わない（ask・plan の文は元から無い＝鍵が無い）。"""
        got = {}
        for x in pr.cap_lines():
            k, kv = parse_cap(x)
            self.assertNotIn("pd_ask_t", kv)
            self.assertNotIn("pd_plan_t", kv)
            if "pd_auto_t" in kv:
                got[k] = unb64(kv["pd_auto_t"])
        self.assertEqual(got, {"ccli": PD_CLAUDE, "xcli": PD_CODEX, "gcli": PD_AGY, "qwencli": PD_OTHER, "goosecli": PD_OTHER, "kimicli": PD_OTHER})
        self.assertEqual(set(got), set(PD_KINDS))
        for k, sp in pr.ACP_SPEC.items():   # auto を選べる担当（表の modes に auto がある ACP の担当）には必ず文がある
            self.assertEqual("auto" in sp["modes"], k in got, k)

    @unittest.skipUnless(PHONE_SRC and os.path.isfile(PC_SRC), "スマホ・PC 版の元の木が無い")
    def test_pd_texts_match_the_phone_and_pc_sources(self):
        """元の文を載せているスマホの字の表（core/Msg*.java）・PC 版の字の表（core/src/i18n/table.rs）に、同じ文が一字違わず載っている。"""
        for name, paths in (("phone", PHONE_SRC), ("pc", [PC_SRC])):
            src = ""
            for path in paths:
                with io.open(path, encoding="utf-8") as f:
                    src += f.read()
            for t in (PD_CLAUDE, PD_CODEX, PD_AGY, PD_OTHER):
                self.assertIn('"%s"' % t, src, (name, t))

    def test_text_b64_roundtrip_and_limit(self):
        for t in (PD_CLAUDE, PD_CODEX, PD_AGY, PD_OTHER, "a", "あ" * 120):
            v = pr.cap_text(t)
            self.assertEqual(unb64(v), t)
            self.assertNotIn("=", v)
            self.assertTrue(value_ok("pd_auto_t", v))
        self.assertEqual(unb64(pr.cap_text("あ" * 200)), "あ" * 120)   # 120 字までで切る
        self.assertEqual(unb64(pr.cap_text("😀" * 130)), "😀" * 120)
        for x in pr.cap_lines():
            for k, v in parse_cap(x)[1].items():
                if k.endswith("_t"):
                    self.assertLessEqual(len(unb64(v)), 120)

    def test_unknown_kind_has_no_values(self):
        self.assertIsNone(pr.cap_values("nokind"))


class CapServerTest(A.AcpServerBase):
    """サーバーの往復: clicap を言った接続にだけ cli kinds の後に cap の行が出る。"""

    def kinds_and_caps(self, c):
        return [x for x in c.conv if x.startswith(("cli kinds ", "cap "))]

    def test_caps_word(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertIn(" clicap", c.caps)
        self.assertIn(" cliacp", c.caps)
        c.close()

    def test_cap_lines_follow_cli_kinds(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertTrue(c.send("clicap 1").startswith("ok "))
        self.assertTrue(c.send("cliacp 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("cap kimicli "))
        got = self.kinds_and_caps(c)
        self.assertEqual(got, [pr.cli_kinds_line()] + pr.cap_lines(self.srv.agents), "cli kinds の後に種類ごとの 1 行・同じ並び")
        c.close()

    def test_cap_lines_are_signed_like_cli_kinds(self):
        """cap の行は cli kinds と同じ署名の道（sign_reply）で送る＝署名なしだと端末は BADKEY で接続を切る（生の行で確かめる）。"""
        c = T.Client(self.srv.port)
        raw, orig = [], c.f.readline

        def rl():
            r = orig()
            raw.append(r.strip())
            return r
        c.f.readline = rl
        c.send("ping")
        self.assertTrue(c.send("clicap 1").startswith("ok "))
        self.assertTrue(c.send("cliacp 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("cap kimicli "))
        caps = [x for x in raw if x.startswith("cap ")]
        kinds = [x for x in raw if x.startswith("cli kinds ")]
        self.assertEqual(len(caps), len(pr.cap_lines(self.srv.agents)))
        self.assertEqual(len(kinds), 1)
        for r in kinds + caps:
            body, mac = r.rsplit(" ", 1)
            self.assertEqual(mac, pr.sign_reply(c.key, c.nonce, body), r)
        self.assertLess(raw.index(kinds[0]), raw.index(caps[0]), "cli kinds の後")
        c.close()

    def test_clicap_after_cliacp(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertTrue(c.send("cliacp 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("cli kinds "))
        self.assertEqual(self.kinds_and_caps(c), [pr.cli_kinds_line()], "clicap を言うまで cap は出ない")
        self.assertTrue(c.send("clicap 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("cap kimicli "))
        want = [pr.cli_kinds_line()] + pr.cap_lines(self.srv.agents)
        self.assertEqual(self.kinds_and_caps(c), want, "cli kinds は 2 度送らない")
        self.assertTrue(c.send("clicap 1").startswith("ok "))   # 言い直しても重ねて送らない
        c.send("ping")
        self.assertEqual(self.kinds_and_caps(c), want)
        c.close()

    def test_cap_perm_follows_the_agents_table(self):
        """サーバーの cap の行の perm は、その時の Agents の表（cli opts と同じ正本）から＝覚えた表が変われば次の接続の行も変わる。"""
        self.ag.opts["gcli"] = {"table": {"models": [{"id": "m", "name": "M", "efforts": [], "def_effort": None}], "def_model": "m",
                                          "perms": ["ask", "auto", "plan"]}, "at": 1e18, "vchk": 1e18, "ver": "1"}
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertTrue(c.send("clicap 1").startswith("ok "))
        self.assertTrue(c.send("cliacp 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("cap kimicli "))
        gcli = next(x for x in c.conv if x.startswith("cap gcli "))
        self.assertEqual(parse_cap(gcli)[1]["perm"], "ask,auto,plan")
        c.close()

    def test_no_cap_without_clicap(self):
        for first in (None, "clicap 0"):
            c = T.Client(self.srv.port)
            c.send("ping")
            if first:
                self.assertTrue(c.send(first).startswith("ok "))
            self.assertTrue(c.send("cliacp 1").startswith("ok "))
            self.until(c, lambda x: x.startswith("cli kinds "))
            self.assertTrue(c.send("sessions 11").startswith("ok "))
            self.until(c, lambda x: x.startswith("cli dirs "))
            self.assertEqual(self.kinds_and_caps(c), [pr.cli_kinds_line()], first)
            c.close()

    def test_clicap_off_after_on(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertTrue(c.send("clicap 1").startswith("ok "))
        self.assertTrue(c.send("clicap 0").startswith("ok "))
        self.assertTrue(c.send("cliacp 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("cli kinds "))
        c.send("ping")
        self.assertEqual(self.kinds_and_caps(c), [pr.cli_kinds_line()])
        c.close()

    def test_bad_forms(self):
        for bad in ("clicap", "clicap 2", "clicap 1 1", "clicap x"):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send(bad).startswith("ng "), bad)
            c.close()


class CapNoAgentsTest(T.ConvServerBase):
    """CLI の会話を扱わないサーバー（agents が無い）では caps に clicap が出ず、言われても cap の行は出ない。"""

    def test_no_caps_word_and_no_lines(self):
        self.assertIsNone(self.srv.agents)
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertNotIn(" clicap", c.caps)
        self.assertNotIn(" cliacp", c.caps)
        c.send("clicap 1")
        c.send("cliacp 1")
        c.send("ping")
        self.assertEqual([x for x in getattr(c, "conv", []) if x.startswith(("cli kinds ", "cap "))], [])
        c.close()


# ---- 会話のカードごとの can
LIVE_WORDS = ["send", "slash", "topen", "perm", "stop", "files", "sug", "proj", "arch"]
CAN_ORDER = ("send", "via_orca", "via_borrow", "slash", "model", "topen", "perm", "stop", "files", "sug", "proj", "arch")
SID = "019a0000-0000-7000-8000-0000000000c1"


def card(lid, **kw):
    """sessions_line が読むカードの最小の形（lid・title・cli・starred・last）に kw を足す。"""
    return dict({"lid": lid, "title": "題", "cli": [], "starred": False, "last": 1_000_000, "busy": False}, **kw)


OCX_SID = "5ab1c2d3-0000-4000-8000-0000000000aa"   # Orca の会話の番号（試験の見本）


def parse_can(line):
    p = line.split(" ")
    assert p[0] == "can" and len(p) == 3 and all(p), line
    assert p[2] == "-" or all(pr.CAP_WORD_RE.fullmatch(w) for w in p[2].split(",")), line
    return p[1], ([] if p[2] == "-" else p[2].split(","))


class CanLineTest(unittest.TestCase):
    def test_words_and_order_are_fixed(self):
        self.assertEqual(pr.CAN_WORDS, CAN_ORDER)

    def test_line_form_and_order(self):
        self.assertEqual(pr.can_line("local_x", set()), "can local_x -")
        self.assertEqual(pr.can_line("local_x", {"files", "send"}), "can local_x send,files", "並びは CAN_WORDS の並び（集合の並びに依らない）")
        self.assertEqual(pr.can_line("local_x", set(CAN_ORDER)), "can local_x " + ",".join(CAN_ORDER))
        self.assertEqual(pr.can_line("local_x", {"nokind"}), "can local_x -", "知らない語は出さない")


class CanFixture(unittest.TestCase):
    """サーバーのカードの見本（CanWordsTest・CanTableTest が使う・試験は持たない）。"""

    class Desk:   # Codex Desktop の送る担当（ready が偽なら順番待ちの道は使えない＝借りて送る道へ）
        ok = True

        def ready(self):
            return self.ok

        def notes(self, tid):
            return []

    class OrcaCx:   # Orca の Codex の会話へ送る担当（orca の実体が見つかる＝exe が真。ここでは送らない）
        def exe(self):
            return "C:/bin/orca"

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.agycli = os.path.join(self.dir.name, "antigravity-cli")   # 普通の agy の CLI の置き場（錠を見られる agy＝presence がある）
        os.makedirs(os.path.join(self.agycli, "presence"))
        os.makedirs(os.path.join(self.agycli, "conversations"))   # カード agy_cli の会話の本体（「ターミナルで開く」が agy --conversation で開ける）
        with open(os.path.join(self.agycli, "conversations", "019a0000-0000-7000-8000-000000000013.db"), "wb"):
            pass
        root = mock.patch.object(pr, "gemini_root", lambda: self.agycli)
        root.start()
        self.addCleanup(root.stop)
        self.desk = self.Desk()
        have = {"claude", "codex", "agy"}
        self.ag = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: "C:/bin/" + k if k in have else None,
                            runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                            conv_root=self.dir.name, login=lambda kind: True)
        self.addCleanup(self.ag.live_close_all)
        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY}, idle=2.0, cards=pr.CcdCards(dirs=lambda: [], every=0),
                             natives=pr.NativeCards([]), codex=self.desk, agents=self.ag, slash=pr.SlashList(home_dir=self.dir.name),
                             agy_sayer=object())
        self.addCleanup(self.srv.close)
        self.srv.clisay, self.srv.cliall, self.srv.ctx = object(), object(), object()   # 裏の会話を打つ担当・CLI の会話の一覧・TLS（clisay_ok が真になる）
        self.addCleanup(lambda: (setattr(self.srv, "clisay", None), setattr(self.srv, "cliall", None), setattr(self.srv, "ctx", None)))   # close が触らない
        self.srv.topen = lambda argv, cwd: "pt"
        self.srv.orcacx = self.OrcaCx()   # 印 orcacx のカードがある時だけ効く（無いカードには何も変わらない）
        self.srv.proj = pr.ProjStore(os.path.join(self.dir.name, "projects.json"))   # 手で分けるプロジェクト（サーバーが proj を言う＝どのカードの can にも語 proj）
        self.addCleanup(lambda: setattr(self.srv, "proj", None))
        self.srv.arch = pr.ArchStore(os.path.join(self.dir.name, "archived.json"))   # 会話のアーカイブ（サーバーが arch を言う＝どのカードの can にも語 arch）
        self.addCleanup(lambda: setattr(self.srv, "arch", None))

    def cards(self):
        sid = lambda n: "local_019a0000-0000-7000-8000-0000000000%02x" % n   # noqa: E731
        return {
            # Claude のアプリの会話（今まで通りのカード・読むだけでない）
            "app": card(sid(1), cli=[SID]),
            # Claude の裏の会話（claude --bg）＝読むだけのカードで、送れる時は印 b
            "bg": card(sid(2), cli=[SID], cliall=True, ro=True, bg=True, say=True, run=True),
            "bg_cant": card(sid(3), cli=[SID], cliall=True, ro=True, bg=True, say=False, run=True),
            "cli_old": card(sid(4), cli=[SID], cliall=True, ro=True, bg=False, say=False),   # 裏でない端末の会話（読むだけ）
            # Codex のアプリの会話（送れる／読むだけ／借りて送る）
            "codex": card(sid(5), src="codex", kind="vscode", ro=True, file="x.jsonl", cwd="C:/w"),
            "codex_cli": card(sid(6), src="codex", kind="cli", ro=True, file="x.jsonl", cwd="C:/w"),
            # Antigravity のアプリの会話（読むだけ）・Orca の会話（借りて送る）
            "agy_ro": card(sid(7), src="gemini", ro=True, file="x.pb"),
            "orca": card(sid(8), src="gemini", ro=True, orca=True, orcaslot="s", file="x.db", cwd="C:/w"),
            # 普通の Antigravity の CLI の会話（アプリに無い＝サーバーの agy で借りて送る）
            "agy_cli": card(sid(19), src="gemini", ro=True, file="x.db", cwd="C:/w", agycli=self.agycli),
            # Wa-Ai が起こした CLI の会話（生きた処理）・exec で動かす会話
            "live": card(sid(9), agent="ccli", live=True, tid=sid(9)[len("local_"):]),
            "live_acp": card(sid(10), agent="qwencli", live=True, tid=sid(10)[len("local_"):]),
            "exec": card(sid(11), agent="claude", tid=sid(11)[len("local_"):]),
            # 許可のフックの問いを出している裏の会話（印 l）
            "bg_hook": card(sid(12), cli=[SID], cliall=True, ro=True, bg=True, say=True, run=True, hookp=True),
            # Antigravity のアプリの会話の許可待ち（印 a＋l）
            "agy_perm": card(sid(13), src="gemini", ro=True, file="x.pb", agyperm=True),
            # Orca が開いている Codex の会話（印 orcacx）・端末の会話（借りて送る道があっても Orca の道が先）・Orca で許可待ち（印 a＋l）
            "orcacx": card(sid(14), src="codex", kind="vscode", ro=True, file="x.jsonl", cwd="C:/w", orcacx=OCX_SID),
            "orcacx_cli": card(sid(15), src="codex", kind="cli", ro=True, file="x.jsonl", cwd="C:/w", orcacx=OCX_SID),
            "orcacx_perm": card(sid(16), src="codex", kind="vscode", ro=True, file="x.jsonl", cwd="C:/w", orcacx=OCX_SID,
                                orcaperm={"rid": "p1", "text": "t", "kinds": ["allow_once"], "since": 1}),
            # 止まっている Claude の CLI の会話（動いていない・作業フォルダが在る）＝送ると claude --bg --resume で起こし直す（印 b・send・files・sug・topen だけ＝「/」・モデル・止めるは無い）
            "cli_resume": card(sid(17), cli=[SID], cliall=True, ro=True, bg=False, say=False, run=False, resume=True),
            # Orca のターミナルの中で対話で動いている Claude の会話（orcaterm＝そのターミナルの番号）＝送ると orca terminal send で打ち込む（印 b・send・files・sug・topen だけ）
            "cli_orcaterm": card(sid(18), cli=[SID], cliall=True, ro=True, bg=False, say=False, run=True, orcaterm="term_4a5b6c7d-0000-4000-8000-000000000001"),
        }

    def combos(self):
        """(カードの名前, カード, v2, bmark, 印, 語の集合) の総当たり: カード × sessions の版 × clisay を言ったか × Codex Desktop の有無。"""
        for desk_ok in (True, False):
            self.desk.ok = desk_ok
            for name, c in self.cards().items():
                for v2 in (4, 5, 6, 7, 8, 9, 10, 11):
                    for bmark in (False, True):
                        flags = {}
                        pr.sessions_line([c], [], 2_000_000, v2=v2, say=self.srv._native_can, bmark=bmark, acp=True, flags_out=flags)
                        if c["lid"] not in flags:
                            continue   # その版のスマホには並べないカード
                        yield name, c, v2, bmark, flags[c["lid"]], self.srv._can_words(c, flags[c["lid"]], bmark=bmark), desk_ok


class CanWordsTest(CanFixture):
    """_can_words は印（sessions の行の flags）と今の判定関数から引く。カードの組み合わせを総当たりして、印との食い違いが無い事を確かめる。"""

    def test_flags_out_is_the_flags_in_the_sessions_row(self):
        c = self.cards()["bg"]
        flags = {}
        line = pr.sessions_line([c], [], 2_000_000, v2=11, say=self.srv._native_can, bmark=True, acp=True, flags_out=flags)
        self.assertEqual(line.split(" ")[1].split(",")[3], flags[c["lid"]], "行の印そのもの")
        self.assertEqual(line, pr.sessions_line([c], [], 2_000_000, v2=11, say=self.srv._native_can, bmark=True, acp=True), "flags_out は行を変えない")

    def test_every_word_agrees_with_the_flags_and_the_judging_functions(self):
        n = 0
        for name, c, v2, bmark, f, w, desk_ok in self.combos():
            n += 1
            where = (name, v2, bmark, f, sorted(w), desk_ok)
            self.assertTrue(w <= set(CAN_ORDER), where)
            bg = bool(bmark and c.get("cliall") and c.get("bg"))   # 裏の会話へ送る道がこの接続にある（印 b は一時的に外れる）
            send = "o" not in f or "b" in f or bg
            self.assertEqual("send" in w, send, where)
            self.assertNotIn("ro", w, where)
            if "o" in f and "b" not in f and not bg:   # 印 o（読むだけ）＝送る・「/」・モデル・📎・借りて送るが無い
                self.assertFalse(w & {"send", "via_orca", "via_borrow", "slash", "model", "files"}, where)
            if w & {"via_orca", "via_borrow"}:   # 借りて送る道のカードには必ず send（端末は送れるかを send だけで見る）
                self.assertIn("send", w, where)
            # 借りて送る道は send の内だけ・今の判定関数と同じ
            self.assertEqual("via_orca" in w, send and (self.srv._orca_can(c) or self.srv._orcacx_can(c)), where)
            self.assertEqual("via_borrow" in w, send and (self.srv._codex_resume_can(c) or self.srv._agycli_can(c)), where)
            self.assertFalse({"via_orca", "via_borrow"} <= w, where)
            if w & {"via_orca", "via_borrow"}:
                self.assertTrue(self.srv._native_can(c) and (self.srv._orcacx_can(c) or not self.srv._codex_can(c)) and not self.srv._agy_can(c), where)
            self.assertEqual("slash" in w, send and self.srv._slash_mode(c) is not None, where)
            self.assertEqual("model" in w, send and self.srv._cm_how_of(c) not in (None, "no") and self.srv._cm_how_of(c, peek=True) not in (None, "no"), where)
            self.assertEqual("topen" in w, self.srv._topen_plan(c, c["lid"], held=lambda t: False) != "nocli", where)
            self.assertEqual("topen" in w, not pr.topen_nocli(c, self.srv._topen_thread(c, c["lid"])), where)
            self.assertEqual("perm" in w, "l" in f, where)
            self.assertEqual("files" in w, send and bool(self.srv.conv_say), where)   # send の付くカードには全部 files（サーバーが caps に files を言う時）
            self.assertIn("proj", w, where)   # サーバーが proj を言う＝一覧に出したカードは種類・印を問わず proj（種類ごとの鍵は無い）
            self.assertIn("arch", w, where)   # サーバーが arch を言う＝一覧に出したカードは種類・印を問わず arch（種類ごとの鍵は無い）
            self.assertEqual("sug" in w, send and bool(self.srv.conv_say) and self.srv.sug_pick, where)   # send の付くカードには全部 sug（本文が読めて入力欄が出る＝選択ボタンを出せる・config の sug_pick の切で消える）
            if c.get("resume") or c.get("orcaterm"):   # 止まっている会話（Orca のターミナルの対話の会話も）は attach できない＝「/」・モデル・止める・借りて送るは付かない（送る・📎・候補・ターミナルで開くだけ）
                self.assertFalse(w - {"send", "files", "sug", "topen", "proj", "arch"}, where)
            if "stop" in w:
                self.assertTrue(bg or "l" in f, where)
            if "b" in f and c.get("bg"):
                self.assertIn("stop", w, where)
        self.assertGreater(n, 300)

    def test_examples(self):
        def words(name, v2=11, bmark=True, desk_ok=True):
            self.desk.ok = desk_ok
            c, flags = self.cards()[name], {}
            pr.sessions_line([c], [], 2_000_000, v2=v2, say=self.srv._native_can, bmark=bmark, acp=True, flags_out=flags)
            return [x for x in CAN_ORDER if x in self.srv._can_words(c, flags[c["lid"]], bmark=bmark)]
        self.assertEqual(words("bg"), ["send", "slash", "model", "topen", "stop", "files", "sug", "proj", "arch"], "Claude の裏の会話（印 b）")
        self.assertEqual(words("bg", bmark=False), ["topen", "proj", "arch"], "clisay を言わない接続＝印 b が無い＝読むだけ")
        self.assertEqual(words("bg_cant"), ["send", "slash", "model", "topen", "stop", "files", "sug", "proj", "arch"], "印 b が外れている間（考え中・問いの間）も send は付けたまま")
        self.assertEqual(words("bg_cant", bmark=False), ["topen", "proj", "arch"], "clisay を言わない接続には送る道が無い")
        self.assertEqual(words("bg_hook"), ["send", "slash", "model", "topen", "perm", "stop", "files", "sug", "proj", "arch"], "許可のフックの問い＝印 l")
        self.assertEqual(words("cli_resume"), ["send", "topen", "files", "sug", "proj", "arch"], "止まっている Claude の CLI の会話（送ると起こし直す）＝送る・ターミナルで開く・📎・候補だけ（slash・model・stop は attach できないので付けない）")
        self.assertEqual(words("cli_resume", bmark=False), ["topen", "proj", "arch"], "clisay を言わない接続には送る道が無い")
        self.assertEqual(words("cli_resume", v2=4), ["send", "topen", "files", "sug", "proj", "arch"], "sessions 4 の電話にも印 b は出る（裏の会話と同じ）")
        self.assertEqual(words("cli_orcaterm"), ["send", "topen", "files", "sug", "proj", "arch"], "Orca のターミナルの中の対話の Claude の会話（orca terminal send で打ち込む）＝送る・ターミナルで開く・📎・候補だけ")
        self.assertEqual(words("cli_orcaterm", bmark=False), ["topen", "proj", "arch"], "clisay を言わない接続には送る道が無い")
        self.assertEqual(words("cli_orcaterm", v2=4), ["send", "topen", "files", "sug", "proj", "arch"], "sessions 4 の電話にも印 b は出る（裏の会話と同じ）")
        self.assertEqual(words("codex"), ["send", "slash", "topen", "files", "sug", "proj", "arch"], "Codex のアプリ（Desktop へ送る）")
        self.assertEqual(words("codex_cli", desk_ok=False), ["send", "via_borrow", "slash", "topen", "files", "sug", "proj", "arch"], "Codex の端末の会話＝受け口の Codex CLI で借りて送る")
        self.assertEqual(words("codex_cli", v2=4, desk_ok=False), ["topen", "proj", "arch"], "sessions 4 の古い電話は今まで通り読むだけ")
        self.assertEqual(words("orca"), ["send", "via_orca", "files", "sug", "proj", "arch"], "Antigravity の Orca の会話＝受け口の agy で借りて送る")
        if sys.platform == "win32":
            self.assertEqual(words("agy_cli"), ["send", "via_borrow", "topen", "files", "sug", "proj", "arch"], "Antigravity の CLI の会話＝受け口の agy で借りて送る・ターミナルでも開ける")
        self.assertEqual(words("orcacx"), ["send", "slash", "topen", "files", "sug", "proj", "arch"], "Codex のアプリ（Desktop）へ送れる会話は、Orca が開いていても Desktop の道が先（via_orca なし）")
        self.assertEqual(words("orcacx", desk_ok=False), ["send", "via_orca", "topen", "files", "sug", "proj", "arch"], "Codex のアプリが無ければ Orca の道（「/」は断る＝slash なし・モデルは替えられない）")
        self.assertEqual(words("orcacx_cli", desk_ok=False), ["send", "via_orca", "topen", "files", "sug", "proj", "arch"], "端末の Codex の会話でも Orca が開いていれば借りて送らない（via_borrow なし）")
        self.assertEqual(words("orcacx_perm"), ["send", "slash", "topen", "perm", "files", "sug", "proj", "arch"], "Desktop へ送れる会話でも、Orca で許可待ちなら perm（許可の答えは Orca の道）")
        self.assertEqual(words("orcacx_perm", desk_ok=False), ["send", "via_orca", "topen", "perm", "files", "sug", "proj", "arch"], "Orca で許可待ち＝perm（stop は無い＝Orca の画面で止める）")
        self.assertEqual(words("orcacx_perm", v2=6), ["send", "slash", "topen", "files", "sug", "proj", "arch"], "sessions 6 の電話は許可の印 l を持たない＝perm なし")
        self.assertEqual(words("orcacx_perm", v2=4), ["topen", "proj", "arch"], "sessions 4 の古い電話は今まで通り読むだけ")
        self.srv.agy_sayer = None   # Antigravity のアプリへ打つ担当（chooser）が無い PC
        self.assertEqual(words("agy_ro"), ["proj", "arch"], "読むだけの札（Antigravity のアプリ）")
        self.assertEqual(words("agy_perm"), ["perm", "proj", "arch"], "Antigravity のアプリの許可待ちは許可だけ")
        self.assertEqual(words("app"), ["send", "slash", "model", "topen", "files", "sug", "proj", "arch"], "Claude のアプリの会話（印 s・r だけ）も 📎 は今のまま出る（send の付く札には全部 files）")
        self.assertEqual(words("live"), LIVE_WORDS, "Wa-Ai が起こした生きた CLI の会話（ccli・印 a・l）")
        self.assertEqual(words("exec"), ["send", "topen", "files", "sug", "proj", "arch"], "exec で動かす Claude の会話（印 f）＝ターミナルでは続けられる")

    def test_orca_codex_words_follow_the_plain_codex_card_when_orca_is_not_there(self):
        """Orca が動いていない（印 orcacx が無い）・orca の実体が見つからない・config の切では、Orca の Codex のカードの語は普通の Codex のカードと同じ。"""
        def words(c, v2=11):
            flags = {}
            pr.sessions_line([c], [], 2_000_000, v2=v2, say=self.srv._native_can, bmark=True, acp=True, flags_out=flags)
            return [x for x in CAN_ORDER if x in self.srv._can_words(c, flags[c["lid"]], bmark=True)]
        plain = {}
        for n in ("orcacx", "orcacx_cli"):   # 印 orcacx が無いカード（Orca が動いていない時のカード）
            plain[n] = {k: v for k, v in self.cards()[n].items() if k not in ("orcacx", "orcaperm")}
        for desk_ok in (True, False):
            self.desk.ok = desk_ok
            ref = {n: words(c) for n, c in plain.items()}
            self.assertEqual(ref["orcacx"], ["send", "slash", "topen", "files", "sug", "proj", "arch"] if desk_ok else ["send", "via_borrow", "slash", "topen", "files", "sug", "proj", "arch"])
            for off in ("orcacx_none", "orcacx_noexe", "orca_codex_off"):
                if off == "orcacx_none":
                    self.srv.orcacx = None
                elif off == "orcacx_noexe":
                    self.srv.orcacx = type("NoExe", (), {"exe": lambda s: None})()
                else:
                    self.srv.orcacx, self.srv.orca_codex = self.OrcaCx(), False
                for n in plain:
                    self.assertEqual(words(self.cards()[n]), ref[n], (off, n, desk_ok))
                self.srv.orcacx, self.srv.orca_codex = self.OrcaCx(), True

    def test_send_is_stable_for_the_background_conversation(self):
        """Claude の裏の会話は、印 b が一時的に外れる（考え中・許可のフックの問い・送れない状態）間も send を付けたまま（外すと入力欄が出たり消えたりする）。"""
        base = self.cards()["bg"]
        seen = set()
        for extra in ({}, {"say": False}, {"busy": True, "say": False}, {"hookp": True, "say": False}, {"ask": True, "say": False},
                      {"pend": True, "say": False, "busy": True}):
            c, flags = dict(base, **extra), {}
            pr.sessions_line([c], [], 2_000_000, v2=11, say=self.srv._native_can, bmark=True, acp=True, flags_out=flags)
            w = self.srv._can_words(c, flags[c["lid"]], bmark=True)
            seen.add(frozenset(w & {"send", "slash", "model", "stop", "files"}))
            self.assertIn("send", w, (extra, flags))
        self.assertEqual(len(seen), 1, "印が外れても 5 つの語は変わらない")
        # 裏の会話でない（端末の会話・済んだ会話）は付けない
        old = self.cards()["cli_old"]
        flags = {}
        pr.sessions_line([old], [], 2_000_000, v2=11, say=self.srv._native_can, bmark=True, acp=True, flags_out=flags)
        self.assertNotIn("send", self.srv._can_words(old, flags[old["lid"]], bmark=True))

    def test_via_words_always_come_with_send_and_ro_is_not_a_word(self):
        self.desk.ok = False
        for name in ("codex_cli", "orca"):
            c = self.cards()[name]
            w = self.srv._can_words(c, "", bmark=True)
            self.assertTrue({"via_borrow"} <= w or {"via_orca"} <= w, name)
            self.assertIn("send", w, name)
            self.assertNotIn("send", self.srv._can_words(c, "o", bmark=True), "印 o＝送れない札には via も付けない")
            self.assertFalse(self.srv._can_words(c, "o", bmark=True) & {"via_borrow", "via_orca"})
        self.assertNotIn("ro", pr.CAN_WORDS)
        self.assertEqual(len(pr.CAN_WORDS), 12)

    def test_switches_cut_the_words(self):
        """config の切（codex_resume・orca_say・topen・slash・model）で、その語が消える。"""
        self.desk.ok = False
        c = self.cards()["codex_cli"]
        got = lambda: self.srv._can_words(c, "")   # noqa: E731
        self.assertIn("via_borrow", got())
        self.srv.codex_resume = False
        self.assertNotIn("via_borrow", got())
        self.assertNotIn("send", self.srv._can_words(c, "o"))
        o = self.cards()["orca"]
        self.assertIn("via_orca", self.srv._can_words(o, ""))
        self.srv.orca_say = False
        self.assertNotIn("via_orca", self.srv._can_words(o, ""))
        a = self.cards()["app"]
        self.srv.topen = None
        self.assertNotIn("topen", self.srv._can_words(a, ""))
        self.srv.slash = None
        self.assertNotIn("slash", self.srv._can_words(a, ""))
        self.srv.model_ok = False
        self.assertNotIn("model", self.srv._can_words(a, ""))
        self.assertEqual(self.srv._can_words(a, ""), {"send", "files", "sug", "proj", "arch"})
        self.srv.conv_say = False   # サーバーが caps に files を言わない（打てないサーバー）
        self.assertEqual(self.srv._can_words(a, ""), {"send", "proj", "arch"})
        self.srv.proj = None   # ProjStore が無い（config の "projects": false）サーバーは proj を言わない
        self.assertEqual(self.srv._can_words(a, ""), {"send", "arch"})
        self.srv.proj = pr.ProjStore(os.path.join(self.dir.name, "projects.json"))
        self.srv.proj.ok = False   # 知らない版の projects.json＝使えない
        self.assertEqual(self.srv._can_words(a, ""), {"send", "arch"})
        self.srv.arch.ok = False   # 知らない版の archived.json＝使えない
        self.assertEqual(self.srv._can_words(a, ""), {"send"})
        self.srv.arch = None   # ArchStore が無い（config の "archive": false）サーバーは arch を言わない
        self.assertEqual(self.srv._can_words(a, ""), {"send"})

    def test_topen_does_not_read_the_records_and_holds_no_memory(self):
        """can の topen は会話の記録の置き場（conv_path の glob）を読まず・覚えも持たない（接続のスレッドどうしで取り合わない・カードごとに舐めない）。"""
        a = self.cards()["app"]
        self.assertFalse(hasattr(self.srv, "_can_topen_c"))
        self.assertFalse(hasattr(pr, "CAN_TOPEN_S"))
        with mock.patch.object(pr, "conv_path", side_effect=AssertionError("記録を読んだ")), \
                mock.patch.object(pr, "codex_thread_held", side_effect=AssertionError("錠を読んだ")):
            for _ in range(3):
                self.assertTrue(self.srv._can_topen(a))
            self.assertFalse(self.srv._can_topen(dict(a, agent="curcli")), "Wa-Ai が起こした ACP の会話はターミナルで続けられない")
            self.assertTrue(self.srv._can_topen(self.cards()["codex"]))
            self.assertFalse(self.srv._can_topen(self.cards()["orca"]), "Orca の会話は agy の CLI から開けない")
            self.assertTrue(self.srv._can_topen(self.cards()["live"]))
        self.srv.topen = None
        self.assertFalse(self.srv._can_topen(a), "topen の係が無ければ出さない")

    def test_model_peek_agrees_with_opts_get_and_never_kicks_a_rebuild(self):
        """can の model は opts_has_models（待たず・作り直しを起こさず・写しを作らない）で見る＝opts_get(kind)["models"] の有無と同じ答え。"""
        kicks = []
        self.ag._opts_kick = lambda kind: kicks.append(kind)
        now = self.ag.mono()
        for kind in ("ccli", "xcli", "gcli", "qwencli", "claude", "nosuch"):
            for models in ([], [{"id": "m", "name": "M", "efforts": [], "def_effort": None}]):
                self.ag.opts.clear()
                self.assertEqual(self.ag.opts_has_models(kind), False, "表が無ければ models は無い")
                self.ag.opts[kind] = {"table": {"models": models, "def_model": None, "perms": ["ask"]}, "at": now, "vchk": now, "ver": ""}
                self.ag.opts_tried[kind] = now   # opts_get が作り直しを起こさない状態にして比べる
                before = list(kicks)
                self.assertEqual(self.ag.opts_has_models(kind), bool(self.ag.opts_get(kind)["models"]), (kind, models))
                self.assertEqual(kicks, before, "見るだけ・opts_get もここでは作り直さない")
        self.ag.opts.clear()
        self.ag.opts_tried.clear()
        kicks.clear()
        for _ in range(3):
            self.ag.opts_has_models("ccli")
        self.assertEqual(kicks, [], "表が無くても作り直しを起こさない（opts_get は起こす）")
        c = self.cards()["live"]
        self.assertEqual(self.srv._cm_how_of(c, peek=True), "no")
        self.assertEqual(kicks, [])
        self.ag.opts["ccli"] = {"table": {"models": [{"id": "m"}], "def_model": None, "perms": ["ask"]}, "at": now, "vchk": now, "ver": ""}
        self.assertEqual(self.srv._cm_how_of(c, peek=True), "ccli")
        self.assertEqual(self.srv._cm_how_of(c), "ccli")

    def test_topen_nocli_agrees_with_topen_plan_over_every_card_shape(self):
        """topen_nocli は topen_plan の nocli の分岐と同じ答え（カードの形 × thread × agy の CLI の有無 × 記録の有無を総当たり）。"""
        good, bad = "019a0000-0000-7000-8000-0000000000a1", "zz"
        os.makedirs(os.path.join(self.dir.name, "p"), exist_ok=True)
        with open(os.path.join(self.dir.name, "p", good + ".jsonl"), "w") as f:
            f.write("{}\n")
        n = 0
        for cliall, bg in ((False, False), (True, False), (True, True)):
            for agent in (None, "ccli", "claude", "xcli", "gcli", "curcli", "gemini", "codex", "local"):
                for src in (None, "claude", "codex", "gemini", "other"):
                    for ro, orca in ((False, False), (True, False), (False, True)):
                        for slot in (None, "s1"):
                            for resume in (good, bad, ""):
                                for agy in (False, True):
                                    for cli in ([], [good], [bad]):
                                        for lid_sid in (good, bad):
                                            card = {"lid": "local_" + lid_sid, "cliall": cliall, "bg": bg, "agent": agent, "src": src,
                                                    "ro": ro, "orca": orca, "cli": cli, "tid": lid_sid}
                                            thread = {"slot": slot, "resume": resume} if (slot or resume) else None
                                            plan = pr.topen_plan(card, "auto", thread, held=lambda t: False, agy_cli=lambda sid: agy, root=self.dir.name)
                                            n += 1
                                            self.assertEqual(pr.topen_nocli(card, thread, agy_cli=lambda sid: agy), plan == "nocli", (card, thread, agy, plan))
        self.assertGreater(n, 5000)
        self.assertFalse(pr.topen_nocli(None) or pr.topen_nocli({}), "札が無い＝gone（nocli ではない）")
        # 錠（held）は nocli に効かない
        cx = {"lid": "local_" + good, "src": "codex"}
        for held in (False, True):
            self.assertEqual(pr.topen_nocli(cx), pr.topen_plan(cx, "auto", None, held=lambda t: held) == "nocli")


CAN_TABLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "can_table.tsv")
CAN_TABLE_HEAD = """# 段④（会話の札ごとの can）の「札の種類 × 印 × caps → can の行」の一本の表。受け口の試験（test_pc_remote_cap.CanTableTest）が受け口の実際の出力と照らす。
# スマホ（android-remote/test/CanTest.java）と PC 版（pc-client/app/src/bridge/mod.rs の試験）が同じ表を読み、
# 「can あり」と「can 無し（今のまま）」で全部の判断（送れる・「/」・モデル・ターミナルで開く・許可・止める・📎）が一致するかを確かめる。
# 作り直す時（札の種類・語を変えた時）は、受け口の試験の手順で書き直す（CAN_TABLE_WRITE=1 を付けて test_pc_remote_cap を回す）。手で書き換えない。
# 列（タブ区切り）: 名前 / clisay（受け口が clisay を持ち、その接続が clisay 1 を言った＝印 b を出す。0＝受け口が持たない）/ sessions の行（署名なし・札 1 枚）/ can の行（署名なし）/
#   legacy_model（今のモデルを替える判断の元＝受け口の cm の答え＝_cm_how が no でない）/ legacy_slash（今の「/」の元＝受け口が「/」の一覧を返す札か＝_slash_items が出す札）
# 語 sug（入力欄の上の候補・caps sug）: send の付く札に全部（台本の選び肢＝段①）。config の sug_pick を切っても、受け口が起こした Claude・Codex の会話（sessions の行の印 l の生きた CLI の会話）は
#   AI の候補（段②）を出せるので付く。config の sug_ai が all なら、残り全部（Antigravity・ACP・起こしていない会話）も段③の AI の候補を出せるので付く（sug_pick を切っていても）。
"""


class CanTableTest(CanFixture):
    """カードの種類（16・Orca の Codex の会話 3 種を含む）× Codex Desktop の有無 × Antigravity のアプリへ打つ担当の有無 × clisay を言ったか → サーバーが実際に出す sessions の行と can の行。"""

    def rows(self):
        out = []
        now = self.ag.mono()
        self.ag._opts_kick = lambda kind: None   # 表を作り直さない（覚えた表だけで決める）
        for kind in ("ccli", "qwencli"):   # 選べるモデルのある生きた CLI の会話（表が覚えてある）
            self.ag.opts[kind] = {"table": {"models": [{"id": "m", "name": "M", "efforts": [], "def_effort": None}], "def_model": None, "perms": ["ask"]}, "at": now, "vchk": now}
        say = self.srv.clisay
        for agy in (True, False):
            self.srv.agy_sayer = object() if agy else None
            for desk_ok in (True, False):
                self.desk.ok = desk_ok
                for name, c in self.cards().items():
                    for bmark in (True, False):
                        self.srv.clisay = say if bmark else None   # clisay を持たないサーバー（印 b も裏の会話へ送る道も無い）
                        flags = {}
                        line = pr.sessions_line([c], [], 2_000_000, v2=11, say=self.srv._native_can, bmark=bmark, acp=True, flags_out=flags)
                        can = pr.can_line(c["lid"], self.srv._can_words(c, flags[c["lid"]], bmark=bmark))
                        legacy = self.srv._cm_how_of(c) not in (None, "no")
                        slash = self.srv._slash_mode(c) is not None
                        out.append("\t".join(["%s|clisay=%d|desk=%d|agy=%d" % (name, bmark, desk_ok, agy), str(int(bmark)), line, can, str(int(legacy)), str(int(slash))]))
        self.srv.clisay = say
        return out

    @unittest.skipUnless(sys.platform == "win32", "できる事の表は Windows の受け口の物")
    def test_the_table_file_is_what_the_receiver_says(self):
        rows = self.rows()
        text = CAN_TABLE_HEAD + "\n".join(rows) + "\n"
        if os.environ.get("CAN_TABLE_WRITE"):
            os.makedirs(os.path.dirname(CAN_TABLE), exist_ok=True)
            with open(CAN_TABLE, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
        with open(CAN_TABLE, encoding="utf-8") as f:   # 改行は読み替える（取り出しで CRLF になっても同じ）
            got = f.read()
        self.assertEqual(got.split("\n"), text.split("\n"), "表が受け口の出力と違う（札・語を変えたなら CAN_TABLE_WRITE=1 で書き直す＝スマホ・PC 版の試験の結果も確かめる）")
        self.assertEqual(len(rows), len(set(r.split("\t")[0] for r in rows)), "名前は重ならない")
        self.assertGreaterEqual(len({r.split("\t")[0].split("|")[0] for r in rows}), 13, "札の種類は 13 以上")


CAP_TABLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "cap_table.tsv")
CAP_TABLE_HEAD = """# 段⑤（種類ごとの「できる事の表」）の「種類 → cap の行」の一本の表。受け口の試験（test_pc_remote_cap.CapValuesFileTest）が受け口の実際の出力（cap_lines＝cap_values の全種類）と照らす。
# スマホ（android-remote/test/CapTest.java）と PC 版（pc-client/app/src/bridge/act.rs の試験）が同じ表を読み、「表あり」と「表なし（今の決め打ち）」で
# 判断（オーケストラ・モデルの替え方・右のサイドバー・新しい会話の「/」・ターミナルで開く 等）を比べる＝今と違う物は報告済みの変化だけに固定してある。
# 作り直す時（種類・鍵・値を変えた時）は、受け口の試験の手順で書き直す（CAP_TABLE_WRITE=1 を付けて test_pc_remote_cap を回す）。手で書き換えない。
# 行（署名なし）: 「cap <種類> <鍵>=<値> …」（受け口の表を引けていない＝agents なしの値）
# 鍵 sg（入力欄の上の AI の候補・caps sug）: own＝その種類の CLI が自分で作る（段②＝ccli の prompt_suggestion・xcli の thread/sample＝受け口が起こした会話）・
#   gen＝受け口が別の短い使い捨ての会話で作る（段③＝gcli・qwencli。ccli・xcli も受け口が起こしていない会話はこの道）・-＝作らない（OpenCode は対象外・Cursor・Goose・Kimi は
#   表に道具を使わせない型 plan が無い）。agents があり config の sug_ai が off の受け口は全部 -・own の受け口は gen の種類が -・Antigravity は許可（印か config sug_ai_agy）が無ければ -。
"""


class CapValuesFileTest(unittest.TestCase):
    """cap_values の全種類（ACP の担当を含む）の「cap」の行を 1 つの表の台帳に書き出し、サーバーの実際の出力と照らす（段④の can_table.tsv と同じ作り）。"""

    def test_the_table_file_is_what_the_receiver_says(self):
        with mock.patch.object(pr, "self_elevated", lambda: False):
            lines = pr.cap_lines()
        self.assertEqual([x.split(" ")[1] for x in lines], list(pr.ALL_SPEC), "全種類が表に載る（1 行の上限で落ちた種類が無い）")
        text = CAP_TABLE_HEAD + "\n".join(lines) + "\n"
        if os.environ.get("CAP_TABLE_WRITE"):
            os.makedirs(os.path.dirname(CAP_TABLE), exist_ok=True)
            with open(CAP_TABLE, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
        with open(CAP_TABLE, encoding="utf-8") as f:   # 改行は読み替える（取り出しで CRLF になっても同じ）
            got = f.read()
        self.assertEqual(got.split("\n"), text.split("\n"), "表が受け口の出力と違う（種類・鍵・値を変えたなら CAP_TABLE_WRITE=1 で書き直す＝スマホ・PC 版の試験の結果も確かめる）")


class CanServerTest(A.AcpServerBase):
    """サーバーの往復: clicap を言った接続にだけ、一覧と同じ見回りで can の行（変わったカードだけ）が出る。"""

    def setUp(self):
        super().setUp()
        tick = mock.patch.object(pr, "CONV_LIST_S", 0.2)
        tick.start()
        self.addCleanup(tick.stop)
        self.srv.topen = lambda argv, cwd: "pt"

    def cans(self, c, lid=None):
        return [x for x in getattr(c, "conv", []) if x.startswith("can ") and (lid is None or x.split(" ")[1] == lid)]

    def settle(self, c, sec=0.8):
        end = time.time() + sec
        while time.time() < end:
            c.send("ping")
            time.sleep(0.05)

    def connect(self, clicap=True, sessions="11"):
        c = T.Client(self.srv.port)
        c.send("ping")
        if clicap:
            self.assertTrue(c.send("clicap 1").startswith("ok "))
        self.assertTrue(c.send("cliacp 1").startswith("ok "))
        self.assertTrue(c.send("sessions " + sessions).startswith("ok "))
        return c

    def test_can_rows_for_each_card_signed_in_the_row_order(self):
        c = self.connect()
        a = self.until(c, lambda x: x.startswith("can %s " % self.A))
        b = self.until(c, lambda x: x.startswith("can %s " % self.B))
        self.assertEqual(parse_can(a), (self.A, ["send", "model", "topen", "files", "sug"]), "署名は Client が sign_reply で確かめている（cap と同じ道）")
        self.assertEqual(parse_can(b)[0], self.B)
        sess = self.until(c, lambda x: x.startswith("sessions "))
        self.assertIn(self.A, sess)
        self.assertEqual(self.cans(c, self.A)[0], a)
        c.close()

    def test_signature_is_checked_on_the_raw_line(self):
        c = T.Client(self.srv.port)
        raw, orig = [], c.f.readline

        def rl():
            r = orig()
            raw.append(r.strip())
            return r
        c.f.readline = rl
        c.send("ping")
        self.assertTrue(c.send("clicap 1").startswith("ok "))
        self.assertTrue(c.send("cliacp 1").startswith("ok "))
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.until(c, lambda x: x.startswith("can %s " % self.A))
        cans = [x for x in raw if x.startswith("can ")]
        self.assertTrue(cans)
        for r in cans:
            body, mac = r.rsplit(" ", 1)
            self.assertEqual(mac, pr.sign_reply(c.key, c.nonce, body), r)
        c.close()

    def test_no_can_without_clicap(self):
        for first in (None, "clicap 0"):
            c = self.connect(clicap=False)
            if first:
                self.assertTrue(c.send(first).startswith("ok "))
            self.until(c, lambda x: x.startswith("sessions ") and self.A in x)
            self.settle(c)
            self.assertEqual(self.cans(c), [], first)
            c.close()

    def test_sessions_row_and_flags_are_unchanged(self):
        """can を受ける接続も受けない接続も、sessions の行は同じ（印は変えない）。"""
        rows = []
        for clicap in (False, True):
            c = self.connect(clicap=clicap)
            rows.append(self.until(c, lambda x: x.startswith("sessions ") and self.A in x))
            c.close()
        self.assertEqual(rows[0], rows[1])

    def test_only_changed_cards_are_sent(self):
        c = self.connect()
        self.until(c, lambda x: x.startswith("can %s " % self.A))
        self.until(c, lambda x: x.startswith("can %s " % self.B))
        self.settle(c)
        self.assertEqual((len(self.cans(c, self.A)), len(self.cans(c, self.B))), (1, 1), "変わらなければ送り直さない")
        self.srv.model_ok = False   # 全部のカードで model が消える
        self.until(c, lambda x: x == "can %s send,topen,files,sug" % self.A)
        self.until(c, lambda x: x == "can %s send,topen,files,sug" % self.B)
        self.settle(c)
        self.assertEqual((len(self.cans(c, self.A)), len(self.cans(c, self.B))), (2, 2))
        # 1 枚だけ変わる: A のカードを読むだけへ（Claude のアプリのカードが ro になる＝印 o）
        self.srv.model_ok = True
        self.until(c, lambda x: x == "can %s send,model,topen,files,sug" % self.A)
        self.until(c, lambda x: x == "can %s send,model,topen,files,sug" % self.B)
        n = (len(self.cans(c, self.A)), len(self.cans(c, self.B)))
        self.srv.topen = None
        self.until(c, lambda x: x == "can %s send,model,files,sug" % self.B)
        self.settle(c)
        self.assertEqual(len(self.cans(c, self.B)), n[1] + 1)
        c.close()

    def test_resay_sessions_and_clicap_resend_all(self):
        c = self.connect()
        self.until(c, lambda x: x.startswith("can %s " % self.A))
        self.settle(c, 0.5)
        self.assertEqual(len(self.cans(c, self.A)), 1)
        self.assertTrue(c.send("sessions 11").startswith("ok "))   # 言い直し＝覚えを捨てて全部
        end = time.time() + 3
        while time.time() < end and len(self.cans(c, self.A)) < 2:
            c.send("ping")
            time.sleep(0.05)
        self.assertEqual(len(self.cans(c, self.A)), 2)
        self.assertTrue(c.send("clicap 1").startswith("ok "))   # すでに言っている言い直しでは重ねない
        self.settle(c, 0.6)
        self.assertEqual(len(self.cans(c, self.A)), 2)
        c.close()

    def test_clicap_said_after_sessions_sends_all(self):
        c = self.connect(clicap=False)
        self.until(c, lambda x: x.startswith("sessions ") and self.A in x)
        self.settle(c, 0.5)
        self.assertEqual(self.cans(c), [])
        self.assertTrue(c.send("clicap 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("can %s " % self.A))
        self.until(c, lambda x: x.startswith("can %s " % self.B))
        self.assertTrue(c.send("clicap 0").startswith("ok "))
        n = len(self.cans(c))
        self.srv.model_ok = False
        self.settle(c, 0.8)
        self.assertEqual(len(self.cans(c)), n, "clicap 0 にしたら送らない")
        c.close()

    def test_gone_card_is_forgotten_and_sent_again(self):
        c = self.connect()
        self.until(c, lambda x: x.startswith("can %s " % self.B))
        cards = os.path.join(self.dir.name, "cards", "acct", "org", self.B + ".json")
        with open(cards, encoding="utf-8") as f:
            keep = f.read()
        os.remove(cards)
        self.settle(c, 1.0)
        with open(cards, "w", encoding="utf-8") as f:
            f.write(keep)
        end = time.time() + 3
        while time.time() < end and len(self.cans(c, self.B)) < 2:
            c.send("ping")
            time.sleep(0.05)
        self.assertEqual(len(self.cans(c, self.B)), 2, "一覧から消えて戻った札は送り直す")
        c.close()

    def test_other_connection_without_clicap_unaffected(self):
        a, b = self.connect(), T.Client(self.srv.port, key=T.OTHER, dev="f7")
        b.send("ping")
        self.assertTrue(b.send("cliacp 1").startswith("ok "))
        self.assertTrue(b.send("sessions 11").startswith("ok "))
        self.until(a, lambda x: x.startswith("can %s " % self.A))
        self.until(b, lambda x: x.startswith("sessions ") and self.A in x)
        self.settle(b, 0.5)
        self.assertEqual(self.cans(b), [])
        for x in (a, b):
            x.close()

    def test_live_cli_conversation_can(self):
        """Wa-Ai が起こした CLI の会話（ACP の Qwen・生きた処理）: 送れる・止める・許可に答えられる（印 l）・ターミナルでは続けられない（nocli）。"""
        c = self.connect()
        lid = self.start_acp(c, "qwencli", "こんにちは")
        got = self.until(c, lambda x: x.startswith("can %s " % lid))
        self.assertEqual(parse_can(got), (lid, ["send", "perm", "stop", "files", "sug"]), got)
        c.close()


class CanNoClicapServerTest(T.ConvServerBase):
    """agents の無いサーバーは clicap を受けない＝can も出ない。"""

    def test_nothing(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        c.send("clicap 1")
        self.assertTrue(c.send("sessions 4").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions "))
        end = time.time() + 0.6
        while time.time() < end:
            c.send("ping")
            time.sleep(0.05)
        self.assertEqual([x for x in getattr(c, "conv", []) if x.startswith("can ")], [])
        c.close()


if __name__ == "__main__":
    unittest.main()
