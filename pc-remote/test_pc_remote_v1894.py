# -*- coding: utf-8 -*-
"""以前の試験（Wa-Ai サーバー）:
 1  モデル・強さを替えた後に settings.json の model・effortLevel だけを戻す（SettingsKeep・_cli_cm_for）
 4  引き継ぎの最初の値（今の権限を、替えられない Claude の会話の cmp にも送る）
 5  会話ごとのオンライン・オフライン（caps presence・pres の行）と Remote Control（~/.claude/sessions/<pid>.json の bridgeSessionId）
 6  daemon の確かめの一時的な「読めない」（終わった処理は数えない・読めない時は 1 回だけ列挙し直す）
 7  「自動で再起動」（caps keepalive・keepalive <lid> on|off・ka・kad）
 8  作業中に送った文（記録の attachment の queued_command）を発言の流れに出す（caps cbq・cbq の行）
本物の claude・端末・利用者の settings.json は使わない（試験用の置き場を差し替える）。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_v1894"""
import base64
import io
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
import test_pc_remote_clisay as S
import test_pc_remote_clibg as BG
import test_pc_remote_cmore as CM
import test_pc_remote_v1893 as V3
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す

S1, S3 = S.S1, S.S3
REAL_LOWERED = pr._settings_put_lowered


def unb64(s):
    return base64.urlsafe_b64decode(s + "=" * (-len(s) % 4)).decode("utf-8")


# ---------------------------------------------------------------- 8 作業中に送った文
# 実物（PC・claude 2.1.352 の記録）の形
def queued(prompt, kind="human", mode="prompt", human=True, ts="2026-12-18T01:30:45.004Z", **kw):
    att = {"type": "queued_command", "prompt": prompt, "source_uuid": "73ef1783-8fdc-4e4b-af6c-419b7d72d987", "delivery_id": "bdee2557",
           "commandMode": mode, "origin": {"kind": kind}, "timestamp": ts}
    if human:
        att["humanTurn"] = True
    att.update(kw)
    return json.dumps({"parentUuid": "x", "isSidechain": False, "attachment": att, "type": "attachment", "uuid": "u1", "timestamp": ts,
                       "rendered": [{"content": "<system-reminder>…</system-reminder>"}], "renderedRole": "system", "userType": "external"},
                      ensure_ascii=False) + "\n"


class QueuedBlocksTest(unittest.TestCase):
    def blocks(self, line):
        return pr.conv_blocks(json.loads(line))

    def test_human_queued_prompt_is_a_user_block_with_the_mark(self):
        got, st = self.blocks(queued("手元アプリは関係ある？"))
        self.assertEqual(got, [("u", pr._conv_ms("2026-12-18T01:30:45.004Z"), "手元アプリは関係ある？")])
        self.assertTrue(got[0].q, "印 q（端末が「作業中に送った」を添える）")
        self.assertEqual(st, "busy", "その番はまだ続いている")

    def test_only_human_prompts(self):
        for line in (queued("<task-notification>x</task-notification>", kind="task-notification", mode="task-notification", human=False),
                     queued("次は", kind="coordinator", human=False),
                     queued("次は", kind="unclassified", human=False),
                     queued("次は", kind="peer", human=False, origin={"kind": "peer", "from": "uds:x", "body": "b"}),
                     queued("次は", mode="task-notification"),
                     queued("次は", kind="peer", human=True)):
            with self.subTest(line[:120]):
                self.assertEqual(self.blocks(line), ([], None))

    def test_human_turn_without_an_origin_kind_counts_and_system_text_does_not(self):
        o = json.loads(queued("はい", human=True))
        del o["attachment"]["origin"]
        self.assertEqual(pr.conv_blocks(o)[0][0][2], "はい")
        o["attachment"]["humanTurn"] = False
        self.assertEqual(pr.conv_blocks(o), ([], None))
        self.assertEqual(self.blocks(queued("<system-reminder>x</system-reminder>")), ([], None), "差し込みの字は今まで通り出さない")

    def test_queue_operation_lines_stay_unread_and_normal_user_lines_have_no_mark(self):
        self.assertEqual(pr.conv_blocks({"type": "queue-operation", "operation": "enqueue", "content": "文", "reason": "absorbed_mid_turn"}), ([], None))
        got, _ = pr.conv_blocks(json.loads(T.conv_line("user", "ふつう")))
        self.assertFalse(getattr(got[0], "q", False))

    def test_tail_reads_the_attachment_line_without_a_user_word(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        p = os.path.join(d.name, "a.jsonl")
        with open(p, "w", encoding="utf-8") as f:
            f.write(T.conv_line("user", "最初") + queued("作業中に打った") + T.conv_line(text="返事"))
        _, blocks, _ = pr.ConvTail(p).poll()
        self.assertEqual([b[2] for b in blocks], ["最初", "作業中に打った", "返事"])
        self.assertEqual([getattr(b, "q", False) for b in blocks], [False, True, False])


class PastedBlocksTest(unittest.TestCase):
    """改行入りの文を貼り付けで打つと記録に <pasted_content> の囲いが付く＝発言を囲いごと落とさず、中身を出す。"""

    def test_pasted_content_wrapper_is_removed_not_dropped(self):
        wrapped = '\n\n<pasted_content id="cc91">\n一行目\n/foo 行\n    字下げ\n</pasted_content id="cc91">\n'
        got = pr.conv_blocks({"type": "user", "message": {"role": "user", "content": wrapped}, "timestamp": "2026-12-21T06:20:18.000Z"})
        self.assertEqual([(b[0], b[2]) for b in got[0]], [("u", "一行目\n/foo 行\n    字下げ")])
        self.assertEqual(got[1], "busy")
        # 配列の形（text の塊）でも・囲いの無い今までの発言・囲いに似た差し込みは変わらない
        got = pr.conv_blocks({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": wrapped}]}, "timestamp": "2026-12-21T06:20:18.000Z"})
        self.assertEqual([b[2] for b in got[0]], ["一行目\n/foo 行\n    字下げ"])
        self.assertEqual(pr._conv_user("ふつう"), "ふつう")
        self.assertIsNone(pr._conv_user("<system-reminder>x</system-reminder>"))
        self.assertIsNone(pr._conv_user('<pasted_content id="a">\n\n</pasted_content id="a">'), "中身が空なら出さない")

    def test_pasted_html_is_shown_but_injected_text_outside_the_wrapper_is_not(self):
        """「<」始まりの差し込みの判定は囲いの外の字で＝貼った HTML・XML の発言は消さない。閉じの id は開きと同じ物だけ。"""
        html = '<pasted_content id="h1">\n<html>\n<p>x</p>\n</html>\n</pasted_content id="h1">'
        self.assertEqual(pr._conv_user(html), "<html>\n<p>x</p>\n</html>")
        self.assertEqual(pr._conv_user("見て\n" + html), "見て\n<html>\n<p>x</p>\n</html>")
        self.assertIsNone(pr._conv_user("<system-reminder>x</system-reminder>\n" + html), "囲いの外が「<」始まりの差し込み")
        self.assertIsNone(pr._conv_user('<pasted_content id="a">\n<x>\n</pasted_content id="b">'), "閉じの id が違えば囲いではない＝「<」始まりの差し込みのまま")
        two = '<pasted_content id="a">\n一\n</pasted_content id="a">\nと\n<pasted_content id="b">\n二\n</pasted_content id="b">'
        self.assertEqual(pr._conv_user(two), "一\nと\n二")
        nested = '<pasted_content id="a">\n<pasted_content id="b">\n中\n</pasted_content id="a">'
        self.assertEqual(pr._conv_user(nested), '<pasted_content id="b">\n中')
        t0 = time.time()   # 開きだけが何度も並ぶ長い文でも二乗にならない
        got = pr._conv_user('<pasted_content id="z">\n' * 20000 + "\n</pasted_content id=\"y\">")
        self.assertLess(time.time() - t0, 3.0)
        self.assertIsNone(got)


class QueuedWireTest(T.ConvServerBase):
    """caps cbq・cbq 1 を言った接続だけ cb の直後に「cbq <番> <通し>」（見始め・cmore の cbo の後・同じ通し）。"""

    def setUp(self):
        super().setUp()
        lines = [T.conv_line("user" if i % 2 == 0 else "assistant", "発言%d" % i, ts=CM.ts(i)) for i in range(6)]
        lines.insert(3, queued("作業中の一言"))
        self.write(self.pa, "".join(lines), "w")

    def read(self, c, announce):
        c.send("ping")
        self.assertIn(" cbq", c.caps)
        if announce:
            self.assertTrue(c.send("cbq 1").startswith("ok "))
        self.assertTrue(c.send("watch " + self.A).startswith("ok "))
        self.until(c, lambda x: x.startswith("cb ") and unb64(x.split(" ")[5]) == "発言5")
        return [x.split(" ") for x in c.conv]

    def test_mark_follows_the_block_for_a_connection_that_asked(self):
        c = T.Client(self.srv.port)
        rows = self.read(c, True)
        i = [k for k, p in enumerate(rows) if p[0] == "cb" and unb64(p[5]) == "作業中の一言"]
        self.assertEqual(len(i), 1)
        cb, nxt = rows[i[0]], rows[i[0] + 1]
        self.assertEqual((cb[3], nxt[0], nxt[1], nxt[2]), ("u", "cbq", cb[1], cb[2]), "kind は普通の発言 u のまま・直後に cbq <番> <通し>")
        self.assertEqual(len([p for p in rows if p[0] == "cbq"]), 1, "ほかの発言には付けない")
        c.close()

    def test_old_peers_see_a_plain_user_block(self):
        c = T.Client(self.srv.port)
        rows = self.read(c, False)
        self.assertTrue(any(p[0] == "cb" and p[3] == "u" and unb64(p[5]) == "作業中の一言" for p in rows), "印が無くても普通の発言として出る")
        self.assertFalse(any(p[0] == "cbq" for p in rows))
        c.close()

    def test_cmore_adds_the_mark_after_the_old_block(self):
        with mock.patch.object(pr, "CONV_KEEP", 3):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send("cbq 1").startswith("ok "))
            self.assertTrue(c.send("watch " + self.A).startswith("ok "))
            self.until(c, lambda x: x.startswith("cb ") and unb64(x.split(" ")[5]) == "発言5")
            gen = int(self.until(c, lambda x: x.startswith("conv ")).split(" ")[2])
            seq0 = min(int(x.split(" ")[2]) for x in c.conv if x.startswith("cb "))
            c.conv = []
            self.assertTrue(c.send("cmore %s %d %d 50" % (self.A, gen, seq0)).startswith("ok "))
            self.until(c, lambda x: x.startswith("cme "))
            rows = [x.split(" ") for x in c.conv]
            i = [k for k, p in enumerate(rows) if p[0] == "cbo" and unb64(p[5]) == "作業中の一言"]
            self.assertEqual(len(i), 1, "前の方にも出る")
            self.assertEqual(rows[i[0] + 1][:3], ["cbq", str(gen), rows[i[0]][2]], "cbo の直後に同じ通しで cbq")
            c.close()

    def test_args(self):
        self.assertEqual(pr.check_args("cbq", ["1"]), (True,))
        self.assertEqual(pr.check_args("cbq", ["0"]), (False,))
        for bad in ([], ["2"], ["1", "1"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("cbq", bad)


# ---------------------------------------------------------------- 1 settings.json の既定を戻す
SETTINGS = ('{\n  "env": {\n    "A": "1"\n  },\n  "model": "opus[1m]",\n  "effortLevel": "high",\n'
            '  "hooks": {\n    "Stop": [\n      {\n        "model": "inner"\n      }\n    ]\n  },\n  "language": "日本語"\n}\n')


class SettingsKeepTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.path = os.path.join(self.dir.name, "settings.json")
        self.put(SETTINGS)
        pl = mock.patch.object(pr, "_settings_put_lowered", side_effect=OSError("試験: 普段の権限の子は使わない"))   # その場書きの道を試す（子の道は別の試験）
        pl.start()
        self.addCleanup(pl.stop)

    def put(self, text):
        with open(self.path, "wb") as f:
            f.write(text.encode("utf-8"))

    def get(self):
        with open(self.path, "rb") as f:
            return f.read().decode("utf-8")

    def keep(self, elevated=False):
        k = pr.SettingsKeep(self.path, elevated=elevated, sleep=lambda s: None)
        self.assertTrue(k.snap())
        return k

    def test_values_come_back_and_nothing_else_moves(self):
        for elevated in (False, True):
            with self.subTest(elevated=elevated):
                self.put(SETTINGS)
                k = self.keep(elevated)
                self.put(SETTINGS.replace('"opus[1m]"', '"sonnet"').replace('"high"', '"medium"'))   # Claude Code が既定を書き替えた
                self.assertEqual(k.restore(), "restored")
                self.assertEqual(self.get(), SETTINGS, "1 字も違わない（入れ子の model・並び・空白・日本語）")
                self.assertEqual(k.restore(), "same", "もう一度は何もしない")
                self.assertEqual([x for x in os.listdir(self.dir.name)], ["settings.json"], "一時ファイルを残さない")

    def test_a_value_that_was_missing_loses_its_line_and_comma_rules(self):
        base = '{\n  "language": "日本語",\n  "model": "opus"\n}\n'
        for before, now in ((base, '{\n  "language": "日本語",\n  "model": "opus",\n  "effortLevel": "low"\n}\n'),     # 最後に足された
                            (base, '{\n  "effortLevel": "low",\n  "language": "日本語",\n  "model": "opus"\n}\n'),     # 先頭に足された
                            ('{\n  "language": "日本語"\n}\n', '{\n  "language": "日本語",\n  "model": "sonnet",\n  "effortLevel": "low"\n}\n'),
                            ('{"language":"日本語"}', '{"language":"日本語","model":"x"}')):
            with self.subTest(now[:40]):
                self.put(before)
                k = self.keep()
                self.put(now)
                self.assertEqual(k.restore(), "restored")
                self.assertEqual(self.get(), before)

    def test_in_place_keeps_the_same_file(self):
        k = self.keep(elevated=True)
        before = os.stat(self.path)
        self.put(SETTINGS.replace('"high"', '"low"'))
        self.assertEqual(k.restore(), "restored")
        after = os.stat(self.path)
        self.assertEqual((before.st_ino, before.st_size), (after.st_ino, after.st_size), "昇格中は新しいファイルを作らない（持ち主・権限が変わらない）")

    def test_other_changes_mean_hands_off(self):
        k = self.keep()
        changed = SETTINGS.replace('"opus[1m]"', '"sonnet"').replace('"日本語"', '"英語"')   # 人が同時に別の所も書いた
        self.put(changed)
        self.assertEqual(k.restore(), "changed")
        self.assertEqual(self.get(), changed, "書かない")
        k2 = self.keep()
        self.put("{ broken")
        self.assertEqual(k2.restore(), "bad")
        self.assertEqual(self.get(), "{ broken")
        k3 = pr.SettingsKeep(self.path)
        self.assertEqual(k3.restore(), "nosnap", "覚えが無い＝何もしない")

    def test_bom_crlf_and_unchanged_values(self):
        crlf = SETTINGS.replace("\n", "\r\n")
        self.put("\ufeff" + crlf)
        k = self.keep()
        self.assertEqual(k.restore(), "same")
        self.put("\ufeff" + crlf.replace('"opus[1m]"', '"haiku"'))
        self.assertEqual(k.restore(), "restored")
        self.assertEqual(self.get(), "\ufeff" + crlf)

    def test_late_rewrite_is_caught_once(self):
        k = pr.SettingsKeep(self.path, elevated=False, sleep=lambda s: self.put(SETTINGS.replace('"high"', '"max"')))   # 戻した直後にもう一度書き替えられた
        k.snap()
        self.put(SETTINGS.replace('"opus[1m]"', '"sonnet"'))
        self.assertEqual(k.restore(), "restored")
        self.assertEqual(self.get(), SETTINGS, "戻した後の確かめで書き直されていたら、もう 1 回戻す")

    def test_per_model_effort_level_is_restored_too(self):
        """/effort は最上位ではなく modelSettings.<モデルの完全な名前>.effortLevel（入れ子）を書く。"""
        base = ('{\n  "model": "claude-opus-5-5",\n  "modelSettings": {\n    "claude-opus-5-5": {\n      "autoCompactWindow": 1000000\n    },\n'
                '    "claude-sonnet-5-5": {\n      "autoCompactWindow": 1000000\n    }\n  },\n  "language": "japanese"\n}\n')
        for now in (base.replace('"claude-opus-5-5",', '"sonnet",').replace('"autoCompactWindow": 1000000\n    }\n  },\n  "language"',
                                                                            '"autoCompactWindow": 1000000,\n      "effortLevel": "low"\n    }\n  },\n  "language"'),   # 実機の形
                    base.replace('"language"', '"language"').replace('    "claude-sonnet-5-5": {\n      "autoCompactWindow": 1000000\n    }\n',
                                                                   '    "claude-sonnet-5-5": {\n      "autoCompactWindow": 1000000\n    },\n    "claude-haiku-5-5": {\n      "effortLevel": "high"\n    }\n'),   # 新しいモデルの欄ごと
                    base.replace('"autoCompactWindow": 1000000\n    },\n    "claude-sonnet', '"autoCompactWindow": 1000000,\n      "effortLevel": "max"\n    },\n    "claude-sonnet')):
            with self.subTest(now[-200:]):
                self.put(base)
                k = self.keep()
                self.put(now)
                self.assertEqual(k.restore(), "restored")
                self.assertEqual(self.get(), base, "戻した後は 1 字も違わない")
        # 前から入っていた入れ子の値を替えた時は、元の値に戻す
        had = base.replace('"autoCompactWindow": 1000000\n    },\n    "claude-sonnet', '"autoCompactWindow": 1000000,\n      "effortLevel": "high"\n    },\n    "claude-sonnet')
        self.put(had)
        k = self.keep()
        self.put(had.replace('"high"', '"low"'))
        self.assertEqual(k.restore(), "restored")
        self.assertEqual(self.get(), had)
        # 戻す対象以外（modelSettings の別の項目）が変わっていたら書かない
        self.put(base)
        k = self.keep()
        changed = base.replace("1000000", "200000").replace('"claude-opus-5-5",', '"sonnet",')
        self.put(changed)
        self.assertEqual(k.restore(), "changed")
        self.assertEqual(self.get(), changed)

    def test_members_scanner(self):
        mem = pr._json_members(SETTINGS)
        self.assertEqual([m[0] for m in mem], ["env", "model", "effortLevel", "hooks", "language"], "最上位だけ（入れ子の model は数えない）")
        self.assertIsNone(pr._json_members("[1]"))
        self.assertEqual(pr._json_members("{}"), [])


class SettingsKeepSharedTest(unittest.TestCase):
    """1・2・3・4: 替えが重なっても取り違えない・人の /model は戻さない・今のモデルの欄が無い台・書く前の控えと読み直し・普段の権限の子で書く。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.path = os.path.join(self.dir.name, "settings.json")
        self.put(SETTINGS)
        pl = mock.patch.object(pr, "_settings_put_lowered", side_effect=OSError("試験"))
        self.lowered = pl.start()
        self.addCleanup(pl.stop)
        pc = mock.patch.object(pr, "claude_settings_path", return_value=self.path)   # settings-put は、この利用者の settings.json だけを書く
        pc.start()
        self.addCleanup(pc.stop)
        self.addCleanup(pr._SK_STATE.clear)

    def put(self, text):
        with open(self.path, "wb") as f:
            f.write(text.encode("utf-8"))

    def get(self):
        with open(self.path, "rb") as f:
            return f.read().decode("utf-8")

    def keep(self, texts, elevated=False):
        k = pr.SettingsKeep(self.path, elevated=elevated, sleep=lambda s: None)
        self.assertTrue(k.snap(texts))
        return k

    def test_overlapping_changes_restore_the_first_body_once_at_the_end(self):
        a = self.keep(["/model sonnet", "/effort low"])
        self.put(SETTINGS.replace('"opus[1m]"', '"sonnet"').replace('"high"', '"low"'))   # A の替え
        b = self.keep(["/model haiku"])   # B は A の仮の値の途中で始まる（後の snap が仮の値を「前」と覚えない）
        self.put(SETTINGS.replace('"opus[1m]"', '"haiku"').replace('"high"', '"low"'))
        self.assertEqual(a.restore(), "wait", "最後の 1 人でなければ戻さない")
        self.assertIn('"haiku"', self.get())
        self.assertEqual(b.restore(), "restored")
        self.assertEqual(self.get(), SETTINGS, "最初の本文へ 1 字も違わず戻る")
        self.assertEqual(pr._SK_STATE, {})
        # 順番が逆（B が先に終わる）でも同じ
        a = self.keep(["/model sonnet"])
        self.put(SETTINGS.replace('"opus[1m]"', '"sonnet"'))
        b = self.keep(["/model haiku"])
        self.put(SETTINGS.replace('"opus[1m]"', '"haiku"'))
        self.assertEqual(b.restore(), "wait")
        self.assertEqual(a.restore(), "restored")
        self.assertEqual(self.get(), SETTINGS)

    def test_a_value_others_set_by_hand_is_left_alone(self):
        a = self.keep(["/model sonnet"])
        hand = SETTINGS.replace('"opus[1m]"', '"fable"')   # 利用者 が別の会話で意図して打った /model
        self.put(hand)
        self.assertEqual(a.restore(), "same")
        self.assertEqual(self.get(), hand, "頼んだ値（sonnet）でない＝触らない")
        # 片方だけ頼んだ値・片方は人の値
        self.put(SETTINGS)
        a = self.keep(["/model sonnet", "/effort low"])
        self.put(SETTINGS.replace('"opus[1m]"', '"claude-sonnet-5-5"').replace('"high"', '"max"'))
        self.assertEqual(a.restore(), "restored")
        self.assertEqual(self.get(), SETTINGS.replace('"high"', '"max"'), "model は頼んだ値＝戻す・effortLevel は人の値＝残す")
        # 頼んでいない種類（effort）は、model だけ頼んだ替えでは戻さない
        self.put(SETTINGS)
        a = self.keep(["/model sonnet"])
        self.put(SETTINGS.replace('"opus[1m]"', '"sonnet"').replace('"high"', '"low"'))
        self.assertEqual(a.restore(), "restored")
        self.assertEqual(self.get(), SETTINGS.replace('"high"', '"low"'))

    def test_no_model_entry_for_the_current_model_still_restores(self):
        """modelSettings に今のモデルの欄が無い台（または modelSettings 自体が無い台）で /effort が欄ごと足しても、/model と一緒に戻す。"""
        for base, entry_at in (('{\n  "language": "日本語",\n  "model": "opus"\n}\n', None),
                               ('{"language":"日本語","model":"opus"}', None),
                               ('{\n  "modelSettings": {\n    "claude-opus-5-5": {\n      "autoCompactWindow": 1\n    }\n  },\n  "model": "opus"\n}\n', None)):
            with self.subTest(base[:30]):
                self.put(base)
                k = self.keep(["/model sonnet", "/effort low"])
                now = json.loads(base)
                now["model"] = "sonnet"
                now.setdefault("modelSettings", {})["claude-sonnet-5-5"] = {"effortLevel": "low"}
                self.put(json.dumps(now, ensure_ascii=False, indent=2))
                self.assertEqual(k.restore(), "restored")
                self.assertEqual(json.loads(self.get()), json.loads(base))
        # 文字列そのものも戻る（modelSettings 自体が無かった本文）
        base = '{\n  "language": "日本語",\n  "model": "opus"\n}\n'
        self.put(base)
        k = self.keep(["/model sonnet", "/effort low"])
        self.put('{\n  "language": "日本語",\n  "model": "sonnet",\n  "modelSettings": {\n    "claude-sonnet-5-5": {\n      "effortLevel": "low"\n    }\n  }\n}\n')
        self.assertEqual(k.restore(), "restored")
        self.assertEqual(self.get(), base)

    def test_in_place_copies_first_and_cleans_up(self):
        k = self.keep(["/model sonnet"], elevated=True)
        now = SETTINGS.replace('"opus[1m]"', '"sonnet"')
        self.put(now)
        seen = []
        orig = os.fsync

        def fsync(fd):
            seen.append(sorted(os.listdir(self.dir.name)))
            return orig(fd)
        with mock.patch.object(os, "fsync", fsync):
            self.assertEqual(k.restore(), "restored")
        self.assertTrue(any("settings.json.tact-bak" in x for x in seen), "書く前に控えを置く")
        self.assertEqual(os.listdir(self.dir.name), ["settings.json"], "済んだら控えは消す")
        self.assertEqual(self.get(), SETTINGS)

    def test_in_place_does_not_write_when_the_copy_fails(self):
        k = self.keep(["/model sonnet"], elevated=True)
        now = SETTINGS.replace('"opus[1m]"', '"sonnet"')
        self.put(now)
        os.mkdir(self.path + ".tact-bak")   # 控えが作れない
        self.assertEqual(k.restore(), "error")
        self.assertEqual(self.get(), now, "控えを置けなければ書かない")

    def test_in_place_restores_from_the_copy_when_the_write_dies(self):
        now = SETTINGS.replace('"opus[1m]"', '"sonnet"')
        self.put(now)
        data = SETTINGS.encode("utf-8")
        real = open

        class Dying:
            def __init__(self, f):
                self.f, self.n = f, 0

            def __getattr__(self, name):
                return getattr(self.f, name)

            def __enter__(self):
                self.f.__enter__()
                return self

            def __exit__(self, *a):
                return self.f.__exit__(*a)

            def write(self, d):
                self.n += 1
                if self.n == 1:   # 書き始めて途中で落ちる
                    self.f.write(d[:5])
                    raise OSError("disk")
                return self.f.write(d)

        def opener(p, mode="r", *a, **k):
            f = real(p, mode, *a, **k)
            return Dying(f) if p == self.path and mode == "r+b" else f
        with mock.patch("builtins.open", opener):
            with self.assertRaises(OSError):
                pr.settings_put_in_place(self.path, now.encode("utf-8"), data)
        self.assertEqual(self.get(), now, "途中で落ちたら控えの中身へ戻す")
        self.assertEqual(os.listdir(self.dir.name), ["settings.json"])

    def test_nothing_is_written_over_someone_elses_write(self):
        now = SETTINGS.replace('"opus[1m]"', '"sonnet"')
        other = now.replace("日本語", "英語")   # 読んでから書くまでに別の誰かが書いた
        self.put(other)
        data = SETTINGS.encode("utf-8")
        self.assertEqual(pr.settings_put_in_place(self.path, now.encode("utf-8"), data), "changed")
        self.assertEqual(pr.settings_put_local(self.path, now.encode("utf-8"), data), "changed")
        self.assertEqual(self.get(), other)
        self.assertEqual(os.listdir(self.dir.name), ["settings.json"])
        # 一時ファイルを書いている間に書かれた（置き換えの直前の読み直し）
        self.put(now)
        orig = os.fsync

        def fsync(fd):
            self.put(other)
            return orig(fd)
        with mock.patch.object(os, "fsync", fsync):
            self.assertEqual(pr.settings_put_local(self.path, now.encode("utf-8"), data), "changed")
        self.assertEqual(self.get(), other)
        self.assertEqual(os.listdir(self.dir.name), ["settings.json"], "一時ファイルを残さない")

    def test_elevated_uses_the_lowered_child_and_falls_back(self):
        now = SETTINGS.replace('"opus[1m]"', '"sonnet"')
        calls = []

        def fake_capture(argv, input=None, timeout=None, **kw):   # 普段の権限の子の代わり: 下位命令をこの中で動かす
            calls.append(argv)
            out = io.StringIO()
            rc = pr.settings_put_main(argv[argv.index("settings-put") + 1:], stdin=io.BytesIO(input), stdout=out)
            return types.SimpleNamespace(returncode=rc, stdout=out.getvalue().encode(), stderr=b"")
        with mock.patch.object(pr, "_settings_put_lowered", REAL_LOWERED), mock.patch.object(pr, "_lowered_capture", fake_capture), \
                mock.patch.object(pr, "_hookperm_head", lambda *a, **k: ["x.exe"]):
            k = self.keep(["/model sonnet"], elevated=True)
            self.put(now)
            self.assertEqual(k.restore(), "restored")
            self.assertEqual(self.get(), SETTINGS)
            self.assertEqual(calls[0][-2:], ["settings-put", self.path])
            self.assertEqual(os.listdir(self.dir.name), ["settings.json"])
            # 子が「書き換えられていた」と言えば、その場書きにも回らない
            self.put(SETTINGS)
            k = self.keep(["/model sonnet"], elevated=True)
            k._read = lambda: now   # 読んだ後に別の誰かが書いた
            self.put(now.replace("日本語", "英語"))
            self.assertEqual(k.restore(), "changed")
            self.assertIn("英語", self.get())
            # 子が打てない（OSError）→ その場書き
            with mock.patch.object(pr, "_lowered_capture", side_effect=pr.TermSpawnError("none", "exe")):
                self.put(SETTINGS)
                k = self.keep(["/model sonnet"], elevated=True)
                self.put(now)
                before = os.stat(self.path)
                self.assertEqual(k.restore(), "restored")
                self.assertEqual(os.stat(self.path).st_ino, before.st_ino, "その場書き＝同じファイル")
                self.assertEqual(self.get(), SETTINGS)

    def test_put_command_reads_stdin_and_says_one_word(self):
        out = io.StringIO()
        body = json.dumps({"expect": SETTINGS, "text": SETTINGS.replace("日本語", "x")}, ensure_ascii=False).encode()
        self.assertEqual(pr.settings_put_main([self.path], stdin=io.BytesIO(body), stdout=out), 0)
        self.assertEqual(out.getvalue().strip(), "ok")
        out = io.StringIO()
        self.assertEqual(pr.settings_put_main([self.path], stdin=io.BytesIO(body), stdout=out), 1)   # もう expect と違う
        self.assertEqual(out.getvalue().strip(), "changed")
        for bad in ([], [self.path, "x"], [os.path.join(self.dir.name, "other.json")]):
            out = io.StringIO()
            self.assertEqual(pr.settings_put_main(bad, stdin=io.BytesIO(body), stdout=out), 1)
            self.assertEqual(out.getvalue().strip(), "error")

    def test_put_command_writes_only_the_users_settings_path(self):
        """書き先は claude_settings_path()（normcase・abspath）と等しい時だけ（名前が settings.json で終わるだけの別の場所は断る）。"""
        body = json.dumps({"expect": SETTINGS, "text": SETTINGS.replace("日本語", "x")}, ensure_ascii=False).encode()
        other = os.path.join(self.dir.name, "sub", "settings.json")
        os.makedirs(os.path.dirname(other))
        with open(other, "wb") as f:
            f.write(SETTINGS.encode("utf-8"))
        for bad in (other, os.path.join(self.dir.name, "xsettings.json"), os.path.join(self.dir.name, "settings.json.bak")):
            out = io.StringIO()
            self.assertEqual(pr.settings_put_main([bad], stdin=io.BytesIO(body), stdout=out), 1, bad)
            self.assertEqual(out.getvalue().strip(), "error")
        with open(other, "rb") as f:
            self.assertEqual(f.read().decode("utf-8"), SETTINGS, "別の場所の settings.json は書かない")
        out = io.StringIO()   # 同じ場所の別の書き方（. を挟む）は受ける
        self.assertEqual(pr.settings_put_main([os.path.join(self.dir.name, ".", "settings.json")], stdin=io.BytesIO(body), stdout=out), 0)
        self.assertEqual(out.getvalue().strip(), "ok")

    def test_stale_temp_files_of_dead_children_are_swept_before_a_write(self):
        now = SETTINGS.replace('"opus[1m]"', '"sonnet"')
        self.put(now)
        old = self.path + ".tact-99999.tmp"
        fresh = self.path + ".tact-88888.tmp"
        bak = self.path + ".tact-bak"
        other = os.path.join(self.dir.name, "keep.tmp")
        for p in (old, fresh, bak, other):
            with open(p, "wb") as f:
                f.write(b"x")
        t = time.time() - pr.SETTINGS_TMP_STALE_S - 60
        os.utime(old, (t, t))
        os.utime(bak, (t, t))
        os.utime(other, (t, t))
        self.assertEqual(pr.settings_put_local(self.path, now.encode("utf-8"), SETTINGS.encode("utf-8")), "ok")
        self.assertEqual(sorted(os.listdir(self.dir.name)), sorted(["settings.json", os.path.basename(fresh), os.path.basename(bak), "keep.tmp"]),
                         "古い他人の一時ファイルだけ消す（新しい物・控え・別の名前は残す）")

    def test_a_symlinked_settings_json_is_written_through_not_replaced(self):
        real = os.path.join(self.dir.name, "real.json")
        os.replace(self.path, real)
        try:
            os.symlink(real, self.path)
        except (OSError, NotImplementedError):
            os.replace(real, self.path)
            self.skipTest("この台ではシンボリックリンクを作れない")
        now = SETTINGS.replace('"opus[1m]"', '"sonnet"')
        with open(real, "wb") as f:
            f.write(now.encode("utf-8"))
        self.assertEqual(pr.settings_put_local(self.path, now.encode("utf-8"), SETTINGS.encode("utf-8")), "ok")
        self.assertTrue(os.path.islink(self.path), "リンクは壊さない")
        with open(real, "rb") as f:
            self.assertEqual(f.read().decode("utf-8"), SETTINGS)

    def test_a_timed_out_child_that_already_replaced_is_ok_and_not_written_twice(self):
        now = SETTINGS.replace('"opus[1m]"', '"sonnet"')
        self.put(now)

        def lowered(path, exp, text):   # 子は置き換えを済ませたが、返事が時間切れになった
            self.put(text)
            raise OSError("普段の権限の子が終わらない（TimeoutExpired）")
        with mock.patch.object(pr, "_settings_put_lowered", lowered), mock.patch.object(pr, "settings_put_in_place", side_effect=AssertionError("二重に書かない")):
            self.assertEqual(pr._settings_write(self.path, SETTINGS, True, expect=now), "ok")
        self.assertEqual(self.get(), SETTINGS)
        self.put(now)   # 子が置き換えていなければ今まで通りその場書き
        self.assertEqual(pr._settings_write(self.path, SETTINGS, True, expect=now), "ok")
        self.assertEqual(self.get(), SETTINGS)

    def test_a_dropped_stale_generation_does_not_lower_the_new_ones_count(self):
        a = self.keep(["/model sonnet"])
        key = pr._sk_key(self.path)
        pr._SK_STATE[key]["at"] -= pr.SETTINGS_KEEP_STALE_S + 10   # 古くなって捨てられる
        b = self.keep(["/model haiku"])   # 新しい世代
        c = self.keep(["/model haiku"])
        self.assertEqual(pr._SK_STATE[key]["n"], 2)
        a.restore()   # 昔の仲間の restore は新しい世代の数を減らさない
        self.assertEqual(pr._SK_STATE[key]["n"], 2)
        self.assertEqual(b.restore(), "wait", "新しい世代の最後の 1 人でなければ戻さない")
        self.assertNotEqual(c.restore(), "wait")
        self.assertNotIn(key, pr._SK_STATE)


class NlPasteGuardsTest(unittest.TestCase):
    def test_first_nonblank_line_decides_in_both_helpers(self):
        """先頭の空白だけの行があっても、最初の空でない行の頭の # / @ ! を断る。cli_say_nl はその行を落とす。"""
        for bad in ("  \n# x\n二", "\t\n\n/clear\n二", " \n@a\nb", "\u3000\n！x\nb"):
            self.assertTrue(pr.cli_say_unsafe(bad, nl=True), repr(bad))
        self.assertFalse(pr.cli_say_unsafe("  \n一\n# x", nl=True))
        self.assertEqual(pr.cli_say_nl("  \n\t\n  一\n二\n\n"), "  一\n二")
        self.assertEqual(pr.cli_say_nl("一\n二"), "一\n二")

    def test_drive_refuses_a_newline_on_the_non_paste_branches(self):
        """貼り付けにしない枝（「/」で始まる・ESC を含む）へ \n を素通ししない＝何も打たずに断る。"""
        for text in ("/x\ny", "a\x1b[0m\nb"):
            fake = S.FakeAttach()
            cs = pr.CliSay(opener=lambda sid, cols, rows: fake, which=lambda k: "C:/x/claude.exe", **S.FAST)
            self.assertTrue(cs.take(S.S1))
            self.assertEqual(cs.send(S.S1, text, None), "fail", repr(text))
            S.settle(cs)
            self.assertFalse([w for w in fake.raw_writes if b"x" in w or b"a" in w or b"b" in w], "字は打っていない")


class AstraTest(unittest.TestCase):
    """Codex の型はサーバーが必ず渡す・astra は表から外し badopt で断る・config の allow_astra だけが許す。"""
    DATA = [{"id": "a", "model": "gpt-6.3-astra", "displayName": "Astra", "supportedReasoningEfforts": ["low", "high"], "defaultReasoningEffort": "high", "isDefault": True},
            {"id": "b", "model": "gpt-6.2-sol", "displayName": "Sol", "supportedReasoningEfforts": ["low", "high"], "defaultReasoningEffort": "low"},
            {"id": "c", "model": "gpt-reserve", "displayName": "Reserve", "supportedReasoningEfforts": ["low"], "defaultReasoningEffort": "low"}]

    def agents(self, cfg):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        ag = pr.Agents(root=os.path.join(d.name, "ag"), which=lambda k: "C:/bin/" + k, runner=lambda *a, **k: None,
                       http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")), conv_root=d.name, config=lambda: cfg,
                       opts_probe=lambda kind, exe, wd, popen=None: {"ver": "1", "models": self.DATA}, opts_ver=lambda k, e: "1")
        self.addCleanup(ag.live_close_all)
        return ag

    def build(self, ag):
        self.assertTrue(ag.opts_busy.acquire(False))
        ag._opts_work("xcli")

    def test_pick_and_drop(self):
        self.assertEqual((pr.CODEX_DEFAULT_MODEL, pr.CODEX_LIGHT_MODEL), ("gpt-6.2-sol", "gpt-reserve"))
        for yes in ("gpt-6.3-astra", "GPT-ASTRA-mini", "x-Astra-y"):
            self.assertTrue(pr.codex_astra(yes), yes)
        for no in ("gpt-6.2-sol", "gpt-reserve", "-", "", None):
            self.assertFalse(pr.codex_astra(no), no)
        self.assertEqual(pr.codex_model_pick("-"), "gpt-6.2-sol")
        self.assertEqual(pr.codex_model_pick(None), "gpt-6.2-sol")
        self.assertEqual(pr.codex_model_pick("gpt-6.3-astra"), "gpt-6.2-sol", "覚えた値が astra なら既定へ")
        self.assertEqual(pr.codex_model_pick("gpt-6.3-astra", True), "gpt-6.3-astra", "allow_astra の時だけ")
        self.assertEqual(pr.codex_model_pick("gpt-reserve"), "gpt-reserve")
        self.assertEqual(pr.codex_model_pick("-", default=pr.CODEX_LIGHT_MODEL), "gpt-reserve")
        rows, dm = pr.opts_parse_codex(self.DATA)
        self.assertEqual(dm, "gpt-6.3-astra", "元の表の既定は astra")
        rows, dm = pr.opts_drop_astra(rows, dm)
        self.assertEqual([r["id"] for r in rows], ["gpt-6.2-sol", "gpt-reserve"])
        self.assertEqual(dm, "gpt-6.2-sol")

    def test_table_and_refusals(self):
        ag = self.agents({})
        self.build(ag)
        tab = ag.opts_get("xcli")
        self.assertEqual([m["id"] for m in tab["models"]], ["gpt-6.2-sol", "gpt-reserve"], "astra は選択肢の表に出さない")
        self.assertEqual(tab["def_model"], "gpt-6.2-sol")
        self.assertTrue(ag.opts_ok("xcli", "gpt-6.2-sol", "low", "ask"))
        self.assertFalse(ag.opts_ok("xcli", "gpt-6.3-astra", "-", "ask"), "選んでも badopt")
        self.assertFalse(ag.opts_me_ok("xcli", "gpt-6.3-astra", "-"))
        self.assertEqual(ag.live_check("xcli", os.getcwd(), "x", ("gpt-6.3-astra", "-", "ask")), "badopt")
        self.assertEqual(ag._opts_resolve("xcli", "gpt-6.3-astra", "-", "ask")[:2], ("-", "-"), "覚えた値が astra なら既定へ落とす")
        self.assertEqual(ag._opts_resolve("xcli", "gpt-reserve", "low", "ask")[:2], ("gpt-reserve", "low"))
        # 表がまだ無い間（作れない間）も astra は通さない
        ag2 = self.agents({})
        self.assertFalse(ag2.opts_me_ok("xcli", "gpt-6.3-astra", "-"))
        self.assertEqual(ag2._opts_resolve("xcli", "gpt-6.3-astra", "-", "ask")[0], "-")

    def test_config_allow_astra_opens_it(self):
        ag = self.agents({"allow_astra": True})
        self.build(ag)
        self.assertIn("gpt-6.3-astra", [m["id"] for m in ag.opts_get("xcli")["models"]])
        self.assertTrue(ag.opts_ok("xcli", "gpt-6.3-astra", "-", "ask"))
        self.assertEqual(ag._opts_resolve("xcli", "gpt-6.3-astra", "-", "ask")[0], "gpt-6.3-astra")
        self.assertFalse(self.agents({"allow_astra": "yes"}).allow_astra(), "真（true）だけ")
        self.assertFalse(self.agents({}).allow_astra())

    def test_live_codex_always_hands_a_model(self):
        for model, allow, want in (("-", False, "gpt-6.2-sol"), (None, False, "gpt-6.2-sol"), ("gpt-reserve", False, "gpt-reserve"),
                                   ("gpt-6.3-astra", False, "gpt-6.2-sol"), ("gpt-6.3-astra", True, "gpt-6.3-astra")):
            stub = types.SimpleNamespace(model=model, ag=types.SimpleNamespace(allow_astra=lambda a=allow: a))
            self.assertEqual(pr.LiveCodex._model_pick(stub), want, (model, allow))
        self.assertEqual(pr.LiveCodex._model_pick(types.SimpleNamespace(model="-", ag=object())), "gpt-6.2-sol", "係に allow_astra が無くても既定")


class CmForRestoresSettingsTest(V3.DlgServerTest):
    """サーバー: 裏の会話へ /model・/effort を打つと Claude Code が書き替える設定を、訳を返す前に戻す（ok でも失敗でも）。"""

    def setUp(self):
        super().setUp()
        self.cfg = tempfile.TemporaryDirectory()
        self.addCleanup(self.cfg.cleanup)
        p = mock.patch.dict(os.environ, {"CLAUDE_CONFIG_DIR": self.cfg.name})
        p.start()
        self.addCleanup(p.stop)
        self.sp = os.path.join(self.cfg.name, "settings.json")
        with open(self.sp, "w", encoding="utf-8", newline="") as f:
            f.write(SETTINGS)
        pk = mock.patch.object(pr, "SETTINGS_KEEP_SETTLE_S", 0.0)
        pk.start()
        self.addCleanup(pk.stop)

    def touch_settings(self):   # Claude Code が頼まれた替え（sonnet・low）を既定として保存する
        with open(self.sp, "w", encoding="utf-8", newline="") as f:
            f.write(SETTINGS.replace('"opus[1m]"', '"sonnet"').replace('"high"', '"low"'))

    def read_settings(self):
        with open(self.sp, encoding="utf-8", newline="") as f:
            return f.read()

    def test_ok_path_restores(self):
        self.attach(on_yes=self.touch_settings)   # 「はい」を押した時に Claude Code が既定を保存する
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmset2(c, self.lid, "sonnet", "low"), "ok")
        self.assertEqual(self.read_settings(), SETTINGS)
        c.close()

    def test_a_value_set_by_hand_meanwhile_is_left(self):
        """替えの最中に 利用者 が別の会話で /model fable を打った（頼んだ sonnet ではない）＝サーバーは戻さない。"""
        def hand():
            with open(self.sp, "w", encoding="utf-8", newline="") as f:
                f.write(SETTINGS.replace('"opus[1m]"', '"fable"'))
        self.attach(on_yes=hand)
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmset2(c, self.lid, "sonnet", "low"), "ok")
        self.assertEqual(self.read_settings(), SETTINGS.replace('"opus[1m]"', '"fable"'))
        c.close()

    def test_failure_path_restores_too(self):
        self.attach(dialog=V3.PERM, on_yes=self.touch_settings)
        orig = self.srv.clisay.send

        def send(*a, **k):   # 打つ途中で既定が書き替わり、そのまま失敗
            self.touch_settings()
            return orig(*a, **k)
        self.srv.clisay.send = send
        c = T.Client(self.srv.port)
        self.assertEqual(self.cmset2(c, self.lid, "sonnet", "low"), "noadd")
        self.assertEqual(self.read_settings(), SETTINGS)
        c.close()


# ---------------------------------------------------------------- 6 daemon の確かめ
class DaemonRescanTest(unittest.TestCase):
    def api(self, *answers):
        seq = list(answers)
        api = types.SimpleNamespace(calls=0)

        def claude_daemons():
            api.calls += 1
            return seq.pop(0) if len(seq) > 1 else seq[0]
        api.claude_daemons = claude_daemons
        return api

    def check(self, api):
        with mock.patch.dict(pr._TERM_API, {"api": api}), mock.patch.object(pr, "IS_WIN", True), mock.patch.object(pr, "DAEMON_RESCAN_WAIT_S", 0.0):
            return pr.bg_daemon_check(True)

    def test_a_short_lived_process_is_forgiven_by_one_more_listing(self):
        api = self.api({"daemons": [(1, True, "ok")], "unreadable": 1}, {"daemons": [(1, True, "ok")], "unreadable": 0})
        self.assertEqual(self.check(api)[0], "ok")
        self.assertEqual(api.calls, 2, "列挙し直すのは 1 回だけ")

    def test_still_unreadable_after_the_second_listing_stays_unknown(self):
        api = self.api({"daemons": [(1, True, "ok")], "unreadable": 1})
        self.assertEqual(self.check(api), ("unknown", "unreadable"))
        self.assertEqual(api.calls, 2)

    def test_clean_and_high_results_do_not_wait(self):
        api = self.api({"daemons": [(1, True, "ok")], "unreadable": 0})
        self.assertEqual(self.check(api)[0], "ok")
        self.assertEqual(api.calls, 1)
        api = self.api({"daemons": [(1, False, "elevated")], "unreadable": 2})
        self.assertEqual(self.check(api)[0], "high")
        self.assertEqual(api.calls, 1, "高い daemon が見えた時は待たない")

    def test_exited_is_read_from_the_exit_code_not_from_wait(self):
        import ctypes
        from ctypes import wintypes
        t = pr._TermApi.__new__(pr._TermApi)
        t.c, t.w, t.k = ctypes, wintypes, mock.Mock()

        def code(value, ok=True):
            def f(h, ref):
                ref._obj.value = value
                return ok
            return f
        t.k.WaitForSingleObject.return_value = 0xFFFFFFFF   # SYNCHRONIZE が無いハンドルでは待ちはいつも失敗する
        for value, ok, want in ((259, True, False), (0, True, True), (1, True, True), (0, False, False)):
            t.k.GetExitCodeProcess.side_effect = code(value, ok)
            self.assertEqual(t._exited(5), want, (value, ok))
        t.k.GetExitCodeProcess.side_effect = OSError("x")
        self.assertFalse(t._exited(5))

    def test_gone_processes_are_not_counted(self):
        t = pr._TermApi.__new__(pr._TermApi)
        t.k = mock.Mock()
        t.k.OpenProcess.return_value = 0
        with mock.patch.object(pr._TermApi, "_pids_named", return_value=[10]), mock.patch.object(pr._TermApi, "_image_path", return_value=None), \
                mock.patch.object(pr._TermApi, "_gone_after_open_failed", return_value=True):
            self.assertEqual(t.claude_daemons(), {"daemons": [], "unreadable": 0}, "開く時にもう居ない（無い番号）")
        t.k.OpenProcess.return_value = 5
        with mock.patch.object(pr._TermApi, "_pids_named", return_value=[11]), mock.patch.object(pr._TermApi, "_image_path", return_value=None), \
                mock.patch.object(pr._TermApi, "_cmdline", return_value=None), mock.patch.object(pr._TermApi, "_exited", return_value=True):
            self.assertEqual(t.claude_daemons(), {"daemons": [], "unreadable": 0}, "命令行を読む間に終わった")
        with mock.patch.object(pr._TermApi, "_pids_named", return_value=[11]), mock.patch.object(pr._TermApi, "_image_path", return_value=None), \
                mock.patch.object(pr._TermApi, "_cmdline", return_value=None), mock.patch.object(pr._TermApi, "_exited", return_value=False):
            self.assertEqual(t.claude_daemons()["unreadable"], 1, "居るのに読めない物は今まで通り数える")
        t.k.OpenProcess.return_value = 0
        with mock.patch.object(pr._TermApi, "_pids_named", return_value=[12]), mock.patch.object(pr._TermApi, "_image_path", return_value=None), \
                mock.patch.object(pr._TermApi, "_gone_after_open_failed", return_value=False):
            self.assertEqual(t.claude_daemons()["unreadable"], 1, "権限が無い等で開けない物も数える")


# ---------------------------------------------------------------- 5 オンライン・オフライン・7 自動で再起動
class SessionsRecTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)

    def put(self, pid, sid, **kw):
        o = {"pid": pid, "sessionId": sid, "kind": "bg", "entrypoint": "cli", "status": "idle"}
        o.update(kw)
        with open(os.path.join(self.dir.name, "%d.json" % pid), "w", encoding="utf-8") as f:
            json.dump(o, f)

    def test_remote_control_mark(self):
        self.put(11, S1, bridgeSessionId="session_01abc")
        self.put(12, S3)
        self.put(13, "ffffffff-0000-4000-8000-0000000000ff", bridgeSessionId="")
        self.assertEqual(pr.claude_session_rec(S1, 11, base=self.dir.name)["rc"], True)
        self.assertEqual(pr.claude_session_rec(S3, 12, base=self.dir.name)["rc"], False)
        self.assertIsNone(pr.claude_session_rec(S1, 12, base=self.dir.name), "番号の記録の会話が合わない＝不明")
        self.assertIsNone(pr.claude_session_rec(S1, 99, base=self.dir.name), "記録が無い＝不明")
        self.assertEqual(pr.claude_session_rec("ffffffff-0000-4000-8000-0000000000ff", 13, base=self.dir.name)["rc"], False)

    def test_scan_by_session_id_only_for_live_processes(self):
        self.put(21, S1, bridgeSessionId="session_x", kind="interactive", entrypoint="claude-desktop")
        self.put(22, S3, bridgeSessionId="session_y")
        with mock.patch.dict(pr._SESS_CACHE, {"scan": (-1e9, {})}):
            got = pr.claude_session_rec(S1, base=self.dir.name, alive=lambda p: p == 21)
            self.assertEqual((got["rc"], got["entry"]), (True, "claude-desktop"))
            self.assertIsNone(pr.claude_session_rec(S3, base=self.dir.name, alive=lambda p: p == 21), "終わった処理の古い記録は取らない")


class PresenceServerTest(S.CliSayServerTest):
    """サーバー: caps presence・presence 1 を言った接続にだけ pres の行・変わった時だけ・Remote Control の印。"""

    def setUp(self):
        super().setUp()
        self.cfg = tempfile.TemporaryDirectory()
        self.addCleanup(self.cfg.cleanup)
        p = mock.patch.dict(os.environ, {"CLAUDE_CONFIG_DIR": self.cfg.name})
        p.start()
        self.addCleanup(p.stop)
        os.makedirs(os.path.join(self.cfg.name, "sessions"))
        self.srv.cliall.run_every = 0

    def rec(self, pid, sid, **kw):
        o = {"pid": pid, "sessionId": sid, "kind": "bg"}
        o.update(kw)
        with open(os.path.join(self.cfg.name, "sessions", "%d.json" % pid), "w", encoding="utf-8") as f:
            json.dump(o, f)

    def pres(self, c, lid, pred=None):
        got = self.until(c, lambda x: x.startswith("pres %s " % lid) and (pred is None or pred(x)), sec=8)
        return got.split(" ")[2:]

    def test_caps_and_args(self):
        self.assertIn(" presence", self.srv.caps())
        self.assertNotIn(" presence", self.srv.caps(route="ble"))
        self.assertEqual(pr.check_args("presence", ["1"]), (True,))
        with self.assertRaises(pr.Bad):
            pr.check_args("presence", ["x"])

    def test_online_offline_and_rc(self):
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("clisay 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        self.assertFalse([x for x in c.conv if x.startswith("pres ")], "言わない接続には送らない")
        self.set_state(pid=4242, id="c7754d9b")
        self.rec(4242, S1, bridgeSessionId="session_01abc")
        self.assertTrue(c.send("presence 1").startswith("ok "))
        self.assertEqual(self.pres(c, self.lid, lambda x: x.endswith(" 1")), ["on", "-", "1"], "動いている裏の会話・Remote Control つながっている")
        self.rec(4242, S1)   # 印が消えた
        self.assertEqual(self.pres(c, self.lid, lambda x: x.endswith(" 0")), ["on", "-", "0"])
        os.remove(os.path.join(self.cfg.name, "sessions", "4242.json"))
        self.assertEqual(self.pres(c, self.lid, lambda x: x.endswith(" -"))[2], "-", "記録が読めない＝不明")
        c.close()
        # 止まっている会話・種類ごと（カードから行を作る）
        L = self.srv._pres_line
        base = {"lid": "local_x", "cli": [S1], "cliall": True, "run": False, "busy": False}
        self.assertEqual(L(dict(base, resume=True)), "pres local_x off wake -", "送ると起こし直せる")
        self.assertEqual(L(dict(base, resume=False, rwhy="nodir")), "pres local_x off nodir -", "起こし直せない訳（A4 の rwhy と同じ語）")
        self.assertEqual(L(dict(base, resume=False, rwhy="ro")), "pres local_x off ro -")
        self.assertEqual(L(dict(base, resume=False, rwhy="running")), "pres local_x off running -")
        self.assertEqual(L(dict(base, resume=True), "r"), "pres local_x on - -", "一覧の印 r（最近動いた）＝端末の「オフラインを隠す」と同じ決めでオンライン")
        self.assertEqual(L(dict(base, run=True)), "pres local_x on - -", "claude agents に居る")
        self.assertEqual(L({"lid": "local_y", "cli": [S3], "busy": True}), "pres local_y on - -", "Claude のアプリの会話")
        self.assertEqual(L({"lid": "local_y", "cli": [S3], "src": "codex", "ro": True}), "pres local_y off - -", "Codex のアプリの会話（起こし直しの有無は言えない）")
        self.assertEqual(L({"lid": "local_y", "cli": [S3], "src": "codex", "ro": True}, "r"), "pres local_y on - -")
        now = int(time.time() * 1000)
        self.assertEqual(L({"lid": "local_y", "cli": [S3], "src": "codex", "ro": True, "last": now}), "pres local_y on - -", "1.89.5: 済んだ直後は印 r が無くてもオンライン")
        ag = types.SimpleNamespace(live_alive=lambda tid: tid == "t1")
        self.srv.agents = ag
        live = {"lid": "local_z", "cli": ["t1"], "agent": "ccli", "tid": "t1", "live": True}
        self.assertEqual(L(live), "pres local_z on - -", "受け口が起こした CLI の会話・処理が動いている")
        self.assertEqual(L(dict(live, tid="t2")), "pres local_z off wake -", "止まっている＝送ると起こし直す")


class CmpReadOnlyTest(unittest.TestCase):
    def test_current_permission_comes_from_the_record_for_ro_claude_conversations(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        p = os.path.join(d.name, "a.jsonl")
        with open(p, "w", encoding="utf-8") as f:
            f.write(json.dumps({"type": "permission-mode", "permissionMode": "plan"}) + "\n" + T.conv_line("user", "x"))
        srv = pr.Server.__new__(pr.Server)
        srv.lock = __import__("threading").Lock()
        srv.cli_rec = {}
        srv.conv_root, srv.agents = None, None
        app = {"lid": "local_a", "cli": [], "file": p}
        with mock.patch.object(pr, "conv_file", return_value=p):
            self.assertEqual(srv._cmp_cur_ro(app), "plan")
            self.assertEqual(srv._cmp_cur_ro({"lid": "x", "agent": "ccli"}), "-", "ほかの AI は今まで通り")
            self.assertEqual(srv._cmp_cur_ro({"lid": "x", "src": "codex"}), "-")
        with open(p, "w", encoding="utf-8") as f:
            f.write(json.dumps({"type": "permission-mode", "permissionMode": "acceptEdits"}) + "\n")
        srv.cli_rec = {}
        with mock.patch.object(pr, "conv_file", return_value=p):
            self.assertEqual(srv._cmp_cur_ro(app), "-", "知らない型は - ")

    def test_only_connections_that_declared_1_89_4_get_the_current_permission(self):
        """12: 古い端末は今まで通り「cmp <会話> - -」。"""
        srv = pr.Server.__new__(pr.Server)
        card = {"lid": "local_a", "cli": [], "bg": False}
        srv.cards = types.SimpleNamespace(find=lambda lid: card)
        with mock.patch.object(pr.Server, "_cmp_kind", return_value=None), mock.patch.object(pr.Server, "_cmp_cur_ro", return_value="plan"):
            self.assertEqual(srv._cmp_line("local_a"), "cmp local_a - -", "古い端末（宣言なし）")
            self.assertEqual(srv._cmp_line("local_a", False, False), "cmp local_a - -")
            self.assertEqual(srv._cmp_line("local_a", False, True), "cmp local_a plan -", "1.89.4 を宣言した接続")
            self.assertEqual(srv._cmp_line("local_a", True, True), "cmp local_a - -", "BLE の道は今まで通り")


class KeepaliveTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.reg = os.path.join(self.dir.name, "registry.json")
        p = mock.patch.dict(os.environ, {"KEEPALIVE_DIR": self.dir.name})
        p.start()
        self.addCleanup(p.stop)
        pr._KA_REG.update(sig=None, val=None)

    def write(self, sessions):
        with open(self.reg, "w", encoding="utf-8") as f:
            json.dump({"version": 1, "sessions": sessions}, f, ensure_ascii=False)
        os.utime(self.reg, (time.time() + 5, time.time() + 5))   # 同じ大きさでも読み直させる

    def test_state_compares_names_without_the_origin_mark(self):
        self.assertFalse(pr.keepalive_state("🗼 組織＠自"), "登録簿が無い＝入っていない")
        self.write([{"name": "⌨️ 組織＠自", "dir": "C:/x", "enabled": True, "always": True},
                    {"name": "別", "dir": "C:/y", "enabled": True, "always": False},
                    {"name": "止", "dir": "C:/z", "enabled": False, "always": True}])
        self.assertTrue(pr.keepalive_state("組織＠自"), "頭の印（⌨️）の違いは同じ名前")
        self.assertTrue(pr.keepalive_state("🐋 組織＠自"), "🐋（Orca のタブ）の印も外して比べる")
        self.assertFalse(pr.keepalive_state("🗼 組織＠自"), "起動元の印でない頭の字（🗼）は名前の一部＝別の名前")
        self.assertFalse(pr.keepalive_state("別"), "再起動の後だけの型は「自動で再起動」に数えない")
        self.assertFalse(pr.keepalive_state("止"), "enabled が偽")
        self.assertFalse(pr.keepalive_state("無い"))
        with open(self.reg, "w") as f:
            f.write("{ broken")
        os.utime(self.reg, (time.time() + 9, time.time() + 9))
        self.assertIsNone(pr.keepalive_state("組織＠自"), "登録簿が壊れている＝不明")

    def test_apply_builds_the_command_from_the_card_and_maps_exit_codes(self):
        seen = []
        script, bash = "C:/x/session_keepalive.sh", "C:/Git/bin/bash.exe"
        envs = []
        with mock.patch.object(pr, "keepalive_script", return_value=script), mock.patch.object(pr, "git_bash", return_value=bash):
            def run(rc):
                return lambda argv, env: (seen.append(argv), envs.append(env), rc)[2]
            self.assertEqual(pr.keepalive_apply("名前 -x", "ab944d02", True, run=run(0)), "ok")
            self.assertEqual(seen[-1], [bash, "-c", pr.KEEPALIVE_PROG, "tact-keepalive"], "殻へ渡す字は変わらない 1 行だけ（名前は引数に載せない）")
            e = envs[-1]
            self.assertEqual((e["TACT_KA_SCRIPT"], e["TACT_KA_VERB"], e["TACT_KA_NAME"], e["TACT_KA_ID"], e["TACT_KA_FLAG"]), (script, "add", "名前 -x", "ab944d02", "--always"))
            self.assertEqual(pr.keepalive_apply("名前", "ab944d02", True, run=run(1)), "refused")
            self.assertEqual(pr.keepalive_apply("名前", "ab944d02", True, run=run(2)), "error")
            self.assertEqual(pr.keepalive_apply("名前", "bad id;rm", True, run=run(0)), "ok")
            self.assertEqual(envs[-1]["TACT_KA_ID"], "", "形の違う番号は渡さない")
            # 名前の字は読み替えられない（環境変数で渡す）・- と @ で始まる名前は断る
            for nm in ("a*b", "it's", "a?b[1]", 'q"x', "a\\b"):
                n = len(seen)
                self.assertEqual(pr.keepalive_apply(nm, None, True, run=run(0)), "ok")
                self.assertEqual(envs[-1]["TACT_KA_NAME"], nm)
                self.assertNotIn(nm, seen[-1])
            n = len(seen)
            for nm in ("@x", "-x", " -x", "\u3000@x"):
                self.assertEqual(pr.keepalive_apply(nm, None, True, run=run(0)), "refused", nm)
            self.assertEqual(len(seen), n, "断った名前は台本を打たない")
            self.assertEqual(pr.keepalive_apply("名前\n改行", None, True, run=run(0)), "error")
            self.assertEqual(pr.keepalive_apply("名前", None, False, run=run(0)), "ok", "入っていない物を外す＝もう外れている（打たない）")
            n = len(seen)
            self.write([{"name": "🐋 名前", "dir": "C:/x", "enabled": True, "always": True}])
            self.assertEqual(pr.keepalive_apply("名前", None, False, run=run(0)), "ok")
            self.assertEqual((envs[n]["TACT_KA_VERB"], envs[n]["TACT_KA_NAME"]), ("off", "🐋 名前"), "外す時は登録簿の名前で（台本は登録簿の名前と完全に一致で探す）")
            self.assertEqual(pr.keepalive_apply("名前", "ab944d02", True, run=run(1)), "ok", "断られても、もう望む形になっていれば済み")

    @unittest.skipUnless(sys.platform == "win32", "Git の bash.exe の引数の読み替えは Windows だけ")
    def test_real_git_bash_hands_each_name_to_the_script_as_one_word(self):
        """本物の Git の bash.exe に KEEPALIVE_PROG と同じ組み立てで癖字の名前を通し、台本へ 1 語のまま届く事（MSYS=noglob は引用符を読み替えず終了 2 になった）。"""
        bash = "C:/Program Files/Git/bin/bash.exe"
        if not os.path.isfile(bash):
            self.skipTest("Git の bash.exe が無い")
        with tempfile.TemporaryDirectory() as d:
            d = d.replace("\\", "/")
            stub, outp = d + "/stub.sh", d + "/args.bin"
            with open(stub, "w", newline="\n") as f:   # 台本の代わり＝受け取った引数を NUL 区切りで書き出すだけ
                f.write('printf \'%s\\0\' "$@" > "$TACT_TEST_OUT"\n')

            def run(argv, env):
                env = dict(env, TACT_TEST_OUT=outp)
                if os.path.exists(outp):
                    os.remove(outp)
                r = subprocess.run(argv, env=env, input=b"", capture_output=True, timeout=60)
                self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[:200])
                return 0

            names = ["a*b", "it's", "$(echo PWNED)", 'x"; echo Y; "', "日本 語", "tail\\", "/foo", "C:/x", "a?b[1]", "名前 -x", "  two  spaces "]
            with mock.patch.object(pr, "keepalive_script", return_value=stub), mock.patch.object(pr, "git_bash", return_value=bash):
                for nm in names:
                    for on, bid, want in ((True, "ab944d02", ["add", nm, "--id", "ab944d02", "--always"]), (True, None, ["add", nm, "--always"])):
                        self.assertEqual(pr.keepalive_apply(nm, bid, on, run=run), "ok", nm)
                        with open(outp, "rb") as f:
                            got = f.read().decode("utf-8").split("\0")[:-1]
                        self.assertEqual(got, want, nm)
                os.remove(outp)
                self.assertEqual(pr.keepalive_apply("@x", None, True, run=run), "refused", "@ で始まる名前は断る（台本を打たない）")
                self.assertFalse(os.path.exists(outp))

    def test_names_taken_from_the_registry_are_checked_too(self):
        """登録簿の名前（台本へ実際に渡す名前）にも、制御の字・長さ・頭の - @ の検査をかける。"""
        script, bash = "C:/x/session_keepalive.sh", "C:/Git/bin/bash.exe"
        seen = []
        with mock.patch.object(pr, "keepalive_script", return_value=script), mock.patch.object(pr, "git_bash", return_value=bash):
            run = lambda argv, env: (seen.append(env["TACT_KA_NAME"]), 0)[1]
            for bad, word in (("\n🐋 名前", "error"), (" " * 300 + "🐋 名前", "error"), ("\x0b⌨️ 名前", "error")):
                self.write([{"name": bad, "dir": "C:/x", "enabled": True, "always": True}])
                for on in (True, False):
                    self.assertEqual(pr.keepalive_apply("名前", None, on, run=run), word, (bad[:6], on))
            self.write([{"name": "-x", "dir": "C:/x", "enabled": True, "always": True}])
            self.assertEqual(pr.keepalive_apply("-x", None, False, run=run), "refused")
            self.assertEqual(pr.keepalive_apply("-x", None, True, run=run), "refused")
            self.assertEqual(seen, [], "断った名前は台本を打たない")
            with mock.patch.object(pr, "claude_run", side_effect=ValueError("embedded null")):   # Popen の ValueError も受ける
                self.write([{"name": "名前", "dir": "C:/x", "enabled": True, "always": True}])
                self.assertEqual(pr.keepalive_apply("名前", None, False), "error")

    def test_nosh_when_script_or_bash_is_missing(self):
        with mock.patch.object(pr, "keepalive_script", return_value=None):
            self.assertEqual(pr.keepalive_apply("x", None, True), "nosh")
            self.assertFalse(pr.keepalive_ok(True))
        with mock.patch.object(pr, "keepalive_script", return_value="C:/x.sh"), mock.patch.object(pr, "git_bash", return_value=None):
            self.assertEqual(pr.keepalive_apply("x", None, False), "nosh")

    def test_args(self):
        lid = "local_" + S1
        self.assertEqual(pr.check_args("keepalive", ["1"]), (True,))
        self.assertEqual(pr.check_args("keepalive", [lid, "on"]), (lid, True))
        self.assertEqual(pr.check_args("keepalive", [lid, "off"]), (lid, False))
        for bad in ([], ["2"], [lid], [lid, "x"], ["x", "on"], [lid, "on", "1"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("keepalive", bad)


class KeepaliveServerTest(S.CliSayServerTest):
    """サーバー: caps keepalive（台本と bash がある台だけ）・ka の行・keepalive <lid> on|off → kad <lid> <語>・登録簿の変わりで ka が変わる。"""

    def setUp(self):
        super().setUp()
        self.kd = tempfile.TemporaryDirectory()
        self.addCleanup(self.kd.cleanup)
        for p in (mock.patch.dict(os.environ, {"KEEPALIVE_DIR": self.kd.name}),
                  mock.patch.object(pr, "keepalive_script", return_value="C:/x/session_keepalive.sh"),
                  mock.patch.object(pr, "git_bash", return_value="C:/Git/bin/bash.exe")):
            p.start()
            self.addCleanup(p.stop)
        pr._KA_OK["at"] = -1e9
        pr._KA_REG.update(sig=None, val=None)
        self.srv.cliall.run_every = 0
        self.set_state(id="c7754d9b", name="⌨️ 裏の会話", pid=1)
        self.ka_calls, self.ka_envs = [], []

    def reg(self, sessions):
        with open(os.path.join(self.kd.name, "registry.json"), "w", encoding="utf-8") as f:
            json.dump({"version": 1, "sessions": sessions}, f, ensure_ascii=False)
        os.utime(os.path.join(self.kd.name, "registry.json"), (time.time() + 5, time.time() + 5))

    def ka(self, c, pred=None, lid=None):
        lid = lid or self.lid
        return self.until(c, lambda x: x.startswith("ka %s " % lid) and (pred is None or pred(x)), sec=8).split(" ")[2]

    def test_caps_only_where_the_script_exists(self):
        self.assertIn(" keepalive", self.srv.caps())
        self.assertNotIn(" keepalive", self.srv.caps(route="ble"))
        pr._KA_OK["at"] = -1e9
        with mock.patch.object(pr, "keepalive_script", return_value=None):
            self.assertNotIn(" keepalive", self.srv.caps(), "その台に台本が無い＝言わない")

    def test_one_toggle_per_conversation_and_a_few_in_all(self):
        """8: 走っている間の同じ会話は kad refused・全体で KEEPALIVE_MAX_PARALLEL 本まで・済んだら戻る。"""
        self.reg([])
        gate = threading.Event()
        started = threading.Event()

        def slow(*a, **k):
            started.set()
            gate.wait(10)
            return types.SimpleNamespace(returncode=0)
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("clisay 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        with mock.patch.object(pr, "claude_run", side_effect=slow):
            self.assertTrue(c.send("keepalive %s on" % self.lid).startswith("ok "))
            self.assertTrue(started.wait(5))
            c.conv = []
            self.assertTrue(c.send("keepalive %s off" % self.lid).startswith("ok "))
            self.assertEqual(self.until(c, lambda x: x.startswith("kad "), sec=8), "kad %s refused" % self.lid, "走っている間の同じ会話は断る")
            with self.srv.lock:   # 全体の数（別の会話が埋めている）
                self.srv.ka_run.update(("local_a", "local_b"))
            c.conv = []
            self.assertTrue(c.send("keepalive local_ffffffff-0000-4000-8000-00000000000f on").startswith("ok "))
            self.until(c, lambda x: x == "kad local_ffffffff-0000-4000-8000-00000000000f refused")
            gate.set()
            self.until(c, lambda x: x == "kad %s ok" % self.lid, sec=8)
        with self.srv.lock:
            self.assertEqual(self.srv.ka_run, {"local_a", "local_b"}, "済んだ会話は片付く")
        c.close()

    def test_registry_is_not_reread_while_unchanged(self):
        self.reg([{"name": "x", "dir": "C:/x", "enabled": True, "always": True}])
        pr._KA_REG.update(sig=None, val=None)
        self.assertEqual(len(pr.keepalive_registry()), 1)
        with mock.patch("builtins.open", side_effect=AssertionError("読み直した")):
            self.assertEqual(len(pr.keepalive_registry()), 1)

    def test_state_line_and_toggle(self):
        self.reg([])
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("clisay 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        self.assertTrue(c.send("keepalive 1").startswith("ok "))
        self.assertEqual(self.ka(c), "0", "裏の会話の行だけ・入っていない")
        self.assertFalse([x for x in c.conv if x.startswith("ka local_%s " % S3) and not x.endswith(" -")], "対話の会話（裏でない）は出さない")
        # 入れる
        real = pr.claude_run

        def fake(rc, after=None):
            def f(argv, **k):
                if "tact-keepalive" not in argv:
                    return real(argv, **k)   # サーバーが claude agents を引く打ちは本物（偽の runner）
                self.ka_calls.append(argv)
                self.ka_envs.append(tuple(k["env"].get("TACT_KA_" + x, "") for x in ("SCRIPT", "VERB", "NAME", "ID", "FLAG")))
                if after:
                    after()
                return types.SimpleNamespace(returncode=rc)
            return f
        with mock.patch.object(pr, "claude_run", side_effect=fake(0, lambda: self.reg([{"name": "⌨️ 裏の会話", "dir": "C:/x", "enabled": True, "always": True}]))):
            c.conv = []
            self.assertTrue(c.send("keepalive %s on" % self.lid).startswith("ok "))
            self.assertEqual(self.until(c, lambda x: x.startswith("kad %s " % self.lid), sec=8), "kad %s ok" % self.lid)
        self.assertEqual(self.ka_calls[0][-1], "tact-keepalive")
        self.assertEqual(self.ka_envs[0][1:], ("add", "⌨️ 裏の会話", "c7754d9b", "--always"), "名前と番号は札から（端末の字は入れない）")
        self.assertEqual(self.ka(c, lambda x: x.endswith(" 1")), "1", "登録簿が変わったら印も変わる")
        # 外す・断られる・台の外
        with mock.patch.object(pr, "claude_run", side_effect=fake(1)):
            c.conv = []
            self.assertTrue(c.send("keepalive %s off" % self.lid).startswith("ok "))
            self.assertEqual(self.until(c, lambda x: x.startswith("kad "), sec=8), "kad %s refused" % self.lid)
        c.conv = []
        self.assertTrue(c.send("keepalive local_ffffffff-0000-4000-8000-00000000000f on").startswith("ok "))
        self.until(c, lambda x: x == "kad local_ffffffff-0000-4000-8000-00000000000f refused")
        c.conv = []
        self.assertTrue(c.send("keepalive local_%s on" % S3).startswith("ok "))
        self.until(c, lambda x: x == "kad local_%s refused" % S3)
        c.close()


# ---------------------------------------------------------------- 9 会話の呼び名
def b64(t):
    return base64.urlsafe_b64encode(t.encode("utf-8")).decode("ascii").rstrip("=")


class AliasStoreTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.path = os.path.join(self.dir.name, "aliases.json")

    def named(self, lid, name):
        return {"lid": lid, "cliall": True, "rawname": name}

    def test_text_rules(self):
        self.assertEqual(pr.alias_text(b64("経理の監査")), "経理の監査")
        self.assertEqual(pr.alias_text(b64("a" * 60)), "a" * 60)
        self.assertEqual(pr.alias_text(b64(" 前後の空白 ")), "前後の空白", "前後の空白は落とす")
        for bad in (b64("a" * 61), b64("改\n行"), b64("制\x00御"), b64("\u202e向き"), b64("行\u2028区切り"), "!!", "", b64("  ")):
            with self.subTest(bad):
                self.assertIsNone(pr.alias_text(bad))

    def test_binding_by_real_name_follows_a_handoff_and_falls_back_to_the_id(self):
        st = pr.AliasStore(self.path)
        old = self.named("local_old", "⌨️ 組織＠自")
        self.assertTrue(st.set(old, "組織"))
        self.assertEqual(st.get(old), "組織")
        new = self.named("local_new", "組織＠自")   # 引き継ぎで同じ名前（起動元の印は外して比べる）の新しい会話
        self.assertEqual(st.get(new), "組織", "呼び名が新しい方にも付く")
        other = self.named("local_other", "別の会話")
        self.assertIsNone(st.get(other))
        # 名前の無い種類は番号に
        codex = {"lid": "local_c1", "src": "codex"}
        self.assertTrue(st.set(codex, "調べ物"))
        self.assertEqual(st.get(codex), "調べ物")
        self.assertEqual(st.get({"lid": "local_c2", "src": "codex"}), None)
        # 起こし直し前（名前がまだ無い）でも番号の物は引ける・名前が付いても番号の物は残る
        st.set(self.named("local_x", None), "番号で")
        self.assertEqual(st.get(self.named("local_x", "新しい名前＠自")), "番号で")
        # 付け直す・消す（名前と番号の両方を片付ける）
        self.assertTrue(st.set(self.named("local_x", "新しい名前＠自"), "名前で"))
        self.assertIsNone(st.get(self.named("local_x", None)), "付け直したら古い番号の物は消える（名前の物に替わった）")
        self.assertTrue(st.set(old, None))
        self.assertIsNone(st.get(new))

    def test_persistence_and_bad_files(self):
        st = pr.AliasStore(self.path)
        st.set(self.named("local_a", "名前＠自"), "呼び名")
        again = pr.AliasStore(self.path)
        self.assertEqual(again.get(self.named("local_zzz", "名前＠自")), "呼び名")
        with open(self.path, encoding="utf-8") as f:
            self.assertEqual(json.load(f), {"v": 1, "items": {"n:名前＠自": "呼び名"}})
        self.assertEqual([x for x in os.listdir(self.dir.name)], ["aliases.json"], "一時ファイルを残さない")
        with open(self.path, "w") as f:
            f.write("{ broken")
        st = pr.AliasStore(self.path)
        self.assertTrue(st.ok)
        self.assertEqual(st.items, {})
        self.assertTrue([x for x in os.listdir(self.dir.name) if x.startswith("aliases.json.bad-")], "壊れた物は .bad へ")
        with open(self.path, "w") as f:
            json.dump({"v": 2, "items": {}}, f)
        self.assertFalse(pr.AliasStore(self.path).ok, "知らない版は触らない")
        with open(self.path, "w") as f:
            json.dump({"v": 1, "items": {"i:local_a": "制\u0000御"}}, f)
        self.assertEqual(pr.AliasStore(self.path).items, {}, "形が外れる物は壊れた扱い")

    def test_failed_save_restores_the_old_table(self):
        st = pr.AliasStore(self.path)
        c = self.named("local_a", "名前＠自")
        st.set(c, "前")
        with mock.patch.object(pr, "_write_json", side_effect=OSError("disk")):
            self.assertFalse(st.set(c, "後"))
        self.assertEqual(st.get(c), "前")
        with mock.patch.object(pr, "ALIAS_MAX_ITEMS", 1):
            self.assertFalse(st.set(self.named("local_b", "別＠自"), "多すぎ"))
            self.assertTrue(st.set(c, "同じ数で付け直す"), "上限でも既にある物の付け直しは通る")


class AliasStoppedAndLimitsTest(unittest.TestCase):
    """9・10: 止まっている会話でも名前で呼び名を引く・上限・ZWJ。"""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.path = os.path.join(self.dir.name, "aliases.json")

    def test_stopped_card_finds_the_alias_by_its_record_name(self):
        st = pr.AliasStore(self.path)
        running = {"lid": "local_a", "cliall": True, "rawname": "⌨️ 🤖Wa-Ai開発＠自", "tname": ""}
        stopped = {"lid": "local_a", "cliall": True, "rawname": None, "tname": "⌨️ 🤖Wa-Ai開発＠自"}   # 同じ会話が止まった（claude agents に出ない）
        self.assertTrue(st.set(running, "Wa-Ai"))
        self.assertEqual(st.get(stopped), "Wa-Ai", "止まっても呼び名が消えて見えない")
        # 止まっている間に付けた呼び名は名前に結び付く＝起こし直した（同じ名前の）会話にも付く
        stopped2 = {"lid": "local_b", "cliall": True, "rawname": None, "tname": "経理  の\u3000監査＠自"}
        self.assertTrue(st.set(stopped2, "経理"))
        self.assertEqual(list(st.items)[-1], "n:経理 の 監査＠自")
        self.assertEqual(st.get({"lid": "local_c", "cliall": True, "rawname": "経理 の 監査＠自"}), "経理")
        # 名前が無い（記録に名前が無い・名前の無い種類）は番号
        self.assertEqual(pr.alias_keys({"lid": "local_z", "cliall": True, "rawname": None, "tname": ""}), ["i:local_z"])

    def test_scan_gives_stopped_cards_their_record_name(self):
        import test_pc_remote_cliall as CA
        base = CA.CliAllBase()
        base.setUp()
        self.addCleanup(base.tearDown)
        base.put(CA.S2, [CA.title_line("止まった名前＠自"), json.dumps({"type": "user", "message": {"role": "user", "content": "hi"}, "cwd": "C:/x"}) + "\n"])
        c = {x["lid"]: x for x in base.cards().live()}["local_" + CA.S2]
        self.assertFalse(c["run"])
        self.assertEqual(c["tname"], "止まった名前＠自")
        self.assertEqual(pr.alias_keys(c)[0], "n:止まった名前＠自")

    def test_zwj_is_allowed_other_format_chars_are_not(self):
        fam = "👨\u200d👩\u200d👧 家族"
        self.assertEqual(pr.alias_text(b64(fam)), fam)
        for bad in ("a\u202eb", "a\u200bb", "a\u2060b", "a\x00b"):
            self.assertIsNone(pr.alias_text(b64(bad)), repr(bad))

    def test_the_table_makes_room_at_the_limit(self):
        st = pr.AliasStore(self.path)
        with mock.patch.object(pr, "ALIAS_MAX_ITEMS", 3):
            for i in range(3):
                self.assertTrue(st.set({"lid": "local_%d" % i}, "n%d" % i))
            new = {"lid": "local_new"}
            self.assertFalse(st.set(new, "x"), "掃除する材料（今の札）を言わない時は今まで通り断る")
            self.assertTrue(st.set(new, "x", live={"local_0", "local_2", "local_new"}), "今の札に無い local_1 を捨てて入る")
            self.assertEqual(sorted(st.items), ["i:local_0", "i:local_2", "i:local_new"])
            self.assertTrue(st.set({"lid": "local_n2"}, "y", live={"local_0", "local_2", "local_new", "local_n2"}), "全部今の札でも古い順に捨てて入る")
            self.assertEqual(sorted(st.items), ["i:local_2", "i:local_n2", "i:local_new"])


class AliasServerTest(S.CliSayServerTest):
    """サーバー: caps alias・alias 1 を言った接続にだけ al の行・alias <lid> <b64|-> → aliasd・消すと al <lid> -。"""

    def setUp(self):
        super().setUp()
        self.ad = tempfile.TemporaryDirectory()
        self.addCleanup(self.ad.cleanup)
        self.store = pr.AliasStore(os.path.join(self.ad.name, "aliases.json"))
        self.srv.cliall.run_every = 0
        self.set_state(id="c7754d9b", name="⌨️ 裏の会話")

    def aliasd(self, c, lid, arg):
        c.conv = []
        self.assertTrue(c.send("alias %s %s" % (lid, arg)).startswith("ok "))
        return self.until(c, lambda x: x.startswith("aliasd %s " % lid), sec=8).split(" ")[2]

    def al(self, c, pred=None):
        return self.until(c, lambda x: x.startswith("al %s " % self.lid) and (pred is None or pred(x)), sec=8).split(" ")[2]

    def test_caps_follow_the_store(self):
        self.assertNotIn(" alias", self.srv.caps())
        self.srv.alias_attach(self.store)
        self.assertIn(" alias", self.srv.caps())
        self.assertNotIn(" alias", self.srv.caps(route="ble"))
        self.store.ok = False
        self.assertNotIn(" alias", self.srv.caps(), "読めない・知らない版の表は言わない")

    def test_args(self):
        self.assertEqual(pr.check_args("alias", ["1"]), (True,))
        self.assertEqual(pr.check_args("alias", [self.lid, "-"]), (self.lid, "-"))
        self.assertEqual(pr.check_args("alias", [self.lid, b64("名")]), (self.lid, b64("名")))
        for bad in ([], ["2"], [self.lid], ["x", "-"], [self.lid, "!!"], [self.lid, "-", "x"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("alias", bad)

    def test_set_show_clear_and_the_words(self):
        self.srv.alias_attach(self.store)
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("clisay 1").startswith("ok "))
        self.until(c, lambda x: x.startswith("sessions ") and self.lid in x)
        self.assertEqual(self.aliasd(c, self.lid, b64("監査の窓")), "ok")
        self.assertFalse([x for x in c.conv if x.startswith("al ")], "alias 1 を言わない接続には行を送らない")
        self.assertTrue(c.send("alias 1").startswith("ok "))
        self.assertEqual(unb64(self.al(c)), "監査の窓")
        self.assertEqual(self.aliasd(c, self.lid, b64("改名")), "ok")
        self.assertEqual(unb64(self.al(c, lambda x: x.split(" ")[2] == b64("改名"))), "改名", "変わった分だけ送り直す")
        self.assertEqual(self.aliasd(c, self.lid, b64("制\x00御")), "bad", "制御の字は断る")
        self.assertEqual(self.aliasd(c, self.lid, b64("あ" * 61)), "bad", "60 字まで")
        self.assertEqual(self.aliasd(c, "local_ffffffff-0000-4000-8000-00000000000f", b64("x")), "stale", "札がもう無い")
        self.assertEqual(self.aliasd(c, self.lid, "-"), "ok")
        self.assertEqual(self.al(c, lambda x: x.endswith(" -")), "-", "消えたら al <lid> -")
        # 本当の名前に結び付く＝同じ名前の別の会話（引き継ぎ）にも付く
        self.assertEqual(self.aliasd(c, self.lid, b64("引き継ぎ先にも")), "ok")
        self.assertEqual(list(self.store.items), ["n:裏の会話"], "名前（起動元の印を外した形）に結び付く")
        c.close()
        with mock.patch.object(pr, "_write_json", side_effect=OSError("disk")):
            c = T.Client(self.srv.port)
            self.assertEqual(self.aliasd(c, self.lid, b64("書けない")), "bad", "保存に失敗＝前のまま")
            c.close()
        self.assertEqual(list(self.store.items.values()), ["引き継ぎ先にも"])

    def test_without_a_store_it_says_bad(self):
        c = T.Client(self.srv.port)
        self.assertEqual(self.aliasd(c, self.lid, b64("x")), "bad")
        c.close()


# ---------------------------------------------------------------- 10 答え待ちの知らせ塊を揺れで足し直さない
class AskNoteOnceTest(BG.StopServerTest):
    """「⏸ 許可か質問の答え待ち」の知らせ塊は、番（gen）＋訳の語ごとに 1 回・ask が偽⇄真に揺れても CLI_ASK_NOTE_AGAIN_S の間は足し直さない。"""

    def notes(self, c):
        return [x for x in c.conv if x.startswith("cb ") and x.split(" ")[3] == "n"]

    def test_flapping_ask_adds_the_note_once(self):
        self.srv.cliall.run_every = 0
        self.set_state(state="blocked", status="waiting")
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)
        for _ in range(3):   # ask が外れて、また付く（許可待ちの出入り）
            self.set_state(state="done", status="idle")
            self.srv.cliall.status(S1)
            self.assertFalse(self.srv.cliall.find(self.lid)["ask"])
            time.sleep(0.6)
            self.set_state(state="blocked", status="waiting")
            self.srv.cliall.status(S1)
            self.assertTrue(self.srv.cliall.find(self.lid)["ask"])
            time.sleep(0.6)
        self.assertEqual(len(self.notes(c)), 1, "揺れても 1 回")
        c.close()

    def test_again_after_the_window_and_for_a_new_gen_or_word(self):
        self.srv.cliall.run_every = 0
        self.set_state(state="blocked", status="waiting")
        c = T.Client(self.srv.port)
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)
        with mock.patch.object(pr, "CLI_ASK_NOTE_AGAIN_S", 0.0):   # 一定時間がたった＝同じ番でも次の答え待ちはもう 1 回
            self.set_state(state="done", status="idle")
            self.srv.cliall.status(S1)
            time.sleep(0.6)
            self.set_state(state="blocked", status="waiting")
            self.srv.cliall.status(S1)
            self.until(c, lambda x: len(self.notes(c)) >= 2, sec=8)
        c.close()
        c = T.Client(self.srv.port)   # パネルを始め直した（新しい接続＝新しい番）は今まで通りもう 1 回
        self.assertTrue(c.send("sessions 11").startswith("ok "))
        self.assertTrue(c.send("watch " + self.lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("cb ") and x.split(" ")[3] == "n", sec=8)
        c.close()


def load_tests(loader, tests, pattern):
    """CmForRestoresSettingsTest・PresenceServerTest・KeepaliveServerTest は親の setUp を借りるだけ（受け継いだ試験は元のファイルで回す）。"""
    suite = unittest.TestSuite()
    for cls in (QueuedBlocksTest, PastedBlocksTest, QueuedWireTest, SettingsKeepTest, SettingsKeepSharedTest, CmForRestoresSettingsTest, DaemonRescanTest, SessionsRecTest, PresenceServerTest,
                CmpReadOnlyTest, KeepaliveTest, KeepaliveServerTest, AliasStoreTest, AliasStoppedAndLimitsTest, AliasServerTest, AskNoteOnceTest, CodexAdoptModelTest):
        inherited = cls.__mro__[1] not in (unittest.TestCase,) and cls.__module__ == __name__ and cls.__bases__[0].__module__ != __name__
        names = [n for n in loader.getTestCaseNames(cls) if not inherited or n in cls.__dict__]
        suite.addTests(cls(n) for n in names)
    return suite


if __name__ == "__main__":
    unittest.main()

class CodexAdoptModelTest(unittest.TestCase):
    """借りた Codex の会話は記録の型・強さを引き継ぐ（astra は許しが無ければ既定へ）。"""

    def test_keeps_own_model(self):
        self.assertEqual(pr.codex_adopt_model("gpt-6.1-sol\thigh"), ("gpt-6.1-sol", "high"))
        self.assertEqual(pr.codex_adopt_model("gpt-6.1-sol\t"), ("gpt-6.1-sol", "-"))

    def test_astra_falls_back_unless_allowed(self):
        self.assertEqual(pr.codex_adopt_model("gpt-6.3-astra\tmax"), ("-", "-"))
        self.assertEqual(pr.codex_adopt_model("gpt-6.3-astra\tmax", allow=True), ("gpt-6.3-astra", "max"))

    def test_bad_shapes(self):
        for m in (None, "", "nomodel", "bad model\tlow", "x" * 80 + "\tlow"):
            self.assertEqual(pr.codex_adopt_model(m), ("-", "-"), m)
