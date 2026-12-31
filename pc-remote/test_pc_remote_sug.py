"""以前の試験: 選択ボタン 段①（台本・caps sug・sugv・cli sug）。
台本 pick_choices（表 testdata/pick_table.tsv の全行＋規則ごとの例）・行の形・caps と can の語・サーバーの往復（見ていない会話・古い端末〈sugv を言わない〉・
sugv 0・番の途中・消す・重ねて送らない・見る会話を言い直すと送り直す・記録に本文を書かない）・全部の種類の読み手（Claude の記録・サーバーが起こす ACP の記録・
Codex・Antigravity の記録と db）。本物の記録・端末は使わない。"""
import base64
import json
import os
import re
import sqlite3
import tempfile
import time
import unittest
from contextlib import closing
from unittest import mock

import pcr_defaults
import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す（以前の固定）

HERE = os.path.dirname(os.path.abspath(__file__))
PICK_TABLE = os.path.join(HERE, "testdata", "pick_table.tsv")
CAN_TABLE = os.path.join(HERE, "testdata", "can_table.tsv")


def unb64(s):
    return base64.urlsafe_b64decode(s + "=" * (-len(s) % 4)).decode("utf-8")


def b64(s):
    return base64.urlsafe_b64encode(s.encode("utf-8")).decode("ascii").rstrip("=")


def unescape(t):
    """表の本文の書き方（\\n＝改行・\\\\＝バックスラッシュ）を戻す（左から順に）。"""
    out, i = [], 0
    while i < len(t):
        if t[i] == "\\" and i + 1 < len(t) and t[i + 1] in "n\\":
            out.append("\n" if t[i + 1] == "n" else "\\")
            i += 2
        else:
            out.append(t[i])
            i += 1
    return "".join(out)


def table_rows():
    rows = []
    with open(PICK_TABLE, encoding="utf-8") as f:
        for n, ln in enumerate(f.read().split("\n"), 1):
            if not ln or ln.startswith("#"):
                continue
            text, want = ln.split("\t")   # 2 列だけ
            rows.append((n, unescape(text), [] if want == "-" else want.split("・")))
    return rows


class PickTableTest(unittest.TestCase):
    """表の全行（スマホ・PC 版も同じ表を読む）。"""

    def test_every_row(self):
        for n, text, want in table_rows():
            self.assertEqual(pr.pick_choices(text), want, "表の %d 行目: %r" % (n, text[:60]))

    def test_table_has_enough_and_both_languages(self):
        rows = table_rows()
        yes = [r for r in rows if r[2]]
        no = [r for r in rows if not r[2]]
        self.assertGreaterEqual(len(yes), 22)
        self.assertGreaterEqual(len(no), 22)
        for part in (yes, no):
            self.assertTrue(any(re.search(r"[\u3040-\u30ff\u4e00-\u9fff]", r[1]) for r in part), "日本語の例")
            self.assertTrue(any(re.fullmatch(r"[\x20-\x7e\n]+", r[1]) and r[1].strip() for r in part), "英語の例")
        for _, _, want in rows:
            self.assertLessEqual(len(want), 4)
            self.assertTrue(all(0 < len(x) <= 40 and "・" not in x and "\t" not in x and "\n" not in x for x in want))
        got = {tuple(r[2]) for r in yes}   # 5 つの規則がどれも表にある（括弧・対応・A にしますか・番号・はい／いいえ）
        self.assertTrue({("はい", "いいえ"), ("A案", "B案"), ("今日", "明日"), ("赤", "青", "緑"), ("A", "B"), ("Yes", "No")} <= got)

    def test_table_file_form(self):
        with open(PICK_TABLE, encoding="utf-8", newline="") as f:
            data = f.read()
        self.assertNotIn("\r", data, "改行は LF（取り出しで CRLF になった時は端末が読み替える）")
        for ln in data.split("\n"):
            if ln and not ln.startswith("#"):
                self.assertEqual(ln.count("\t"), 1, ln)

    def test_pure_function(self):
        self.assertEqual(pr.pick_choices(None), [])
        self.assertEqual(pr.pick_choices(""), [])
        self.assertIsInstance(pr.pick_choices("進めますか？"), list)
        for _, text, _ in table_rows():
            self.assertEqual(pr.pick_choices(text), pr.pick_choices(text))


class PickRulesTest(unittest.TestCase):
    """規則ごと（表と重ならない境目）。"""

    def test_limits_and_dedupe(self):
        self.assertEqual(pr.SUG_MAX, 4)
        self.assertEqual(pr.SUG_ITEM_MAX, 40)
        self.assertEqual(pr.pick_choices("どれにしますか？\n1. " + "い" * 60 + "\n2. 見送る"), ["い" * 40, "見送る"])
        self.assertEqual(pr.pick_choices("どちらにしますか？（A／B／A）"), ["A", "B"], "重なりは 1 つ")
        self.assertEqual(pr.pick_choices("どちらにしますか？（A／A）"), [], "重なりを外すと 1 つ＝選び肢ではない")
        self.assertEqual(pr.pick_choices("どれにしますか？（A／B／C／D／E）"), [], "5 つは選び肢と見ない")

    def test_code_table_quote_are_removed(self):
        self.assertEqual(pr.pick_choices("```\n1. a\n2. b\n```\nどれにしますか？"), [])
        self.assertEqual(pr.pick_choices("~~~\nどちらにしますか？（A／B）\n~~~"), [])
        self.assertEqual(pr.pick_choices("```\n閉じていない\nどちらにしますか？（A／B）"), [], "閉じていない囲みは後ろ全部がコード")
        self.assertEqual(pr.pick_choices("> どちらにしますか？（A／B）"), [])
        self.assertEqual(pr.pick_choices("|どちらにしますか？（A／B）|"), [])
        self.assertEqual(pr.pick_choices("どちらにしますか？（`A`／`B`）"), ["A", "B"], "文の中のバッククォートは字だけ残す")

    def test_only_the_last_paragraph(self):
        self.assertEqual(pr.pick_choices("どちらにしますか？（A／B）\n\n以上です。"), [])
        self.assertEqual(pr.pick_choices("以上です。\n\nどちらにしますか？（A／B）"), ["A", "B"])
        self.assertEqual(pr.pick_choices("先に決めた。\n\n1. a\n2. b\n\n以上です。"), [], "最後の段落が問いでなければ前の段落の番号の並びは拾わない")

    def test_bulleted_needs_a_pick_question_not_just_a_heading(self):
        """問いの無い箇条（内訳の「…案：」の見出し＋「・…」）を選択ボタンにしない（4b は選ぶ言葉のある問い・頼みの直前だけ）。"""
        report = "掃除の結果です。内訳は次の通りです（案の一覧）：\n・Claude のアプリ 12件: アプリの名前案を整理\n・Claude の CLI 18件: 古い会話を閉じた\n\n提案\n・効率: まとめて回す\n・安全: 提案なし。"
        self.assertEqual(pr.pick_choices(report), [])
        self.assertEqual(pr.pick_choices("案：\n- 速い\n- 安い"), [], "見出しだけでは拾わない")
        self.assertEqual(pr.pick_choices("方針:\n・速い\n・安い"), [])
        self.assertEqual(pr.pick_choices("候補一覧:\n- 速い\n- 安い\n\n以上です。"), [])
        # 今まで拾えていた形
        self.assertEqual(pr.pick_choices("以下の案から選んでください：\n・速い\n・安い"), ["速い", "安い"], "選ぶ頼みの後ろの箇条")
        self.assertEqual(pr.pick_choices("どれにしますか？\n・速い\n・安い"), ["速い", "安い"], "問いの後ろの箇条")
        self.assertEqual(pr.pick_choices("以下のどちらか選んでください:\n- 速い\n- 安い"), ["速い", "安い"])
        self.assertEqual(pr.pick_choices("方針：\n・速い\n・安い\n\nどれにしますか？"), ["速い", "安い"], "箇条の後ろの 1 行の選ぶ問い")
        # 番号つきの並びは見出しの救済が今まで通り効く（4b だけ狭めた）
        self.assertEqual(pr.pick_choices("案：\n1. 速い\n2. 安い"), ["速い", "安い"])

    def test_numbered_needs_a_question_and_a_clean_run(self):
        self.assertEqual(pr.pick_choices("どれにしますか？\n1. a\n2. b"), ["a", "b"])
        self.assertEqual(pr.pick_choices("次の通りです。\n1. a\n2. b"), [])
        self.assertEqual(pr.pick_choices("どれにしますか？\n2. a\n3. b"), [], "1 から始まらない")
        self.assertEqual(pr.pick_choices("どれにしますか？\n1.5倍\n2.5倍"), [], "小数は番号ではない")
        self.assertEqual(pr.pick_choices("どれにしますか？\n1. a\n2. b\n3. c\n4. d"), ["a", "b", "c", "d"])
        self.assertEqual(pr.pick_choices("どれにしますか？\n- 1. a\n- 2. b"), ["a", "b"], "箇条書きの印の後ろでも")
        self.assertEqual(pr.pick_choices("どちらにしますか？\nA. 速い\nB. 安い"), ["速い", "安い"])
        self.assertEqual(pr.pick_choices("どちらにしますか？\nA案\nB案"), [], "案の後ろに言葉が無い")

    def test_yes_no_only_for_the_last_line(self):
        self.assertEqual(pr.pick_choices("進めますか？\nはい、全部直しました。"), [])
        self.assertEqual(pr.pick_choices("直しました。進めますか？"), ["はい", "いいえ"])
        self.assertEqual(pr.pick_choices("どうしますか？進めますか？"), ["はい", "いいえ"], "最後の文だけ見る")
        self.assertEqual(pr.pick_choices("進めますか？どうしますか？"), [], "最後の文が開いた問い")
        self.assertEqual(pr.pick_choices("Would you like me to continue?"), ["Yes", "No"])
        self.assertEqual(pr.pick_choices("Which one?"), [])
        self.assertEqual(pr.pick_choices("Do you want A or B?"), [], "選ぶ問いは はい／いいえ にしない")

    def test_mapping_keys(self):
        self.assertEqual(pr.pick_choices("どうしますか？\n- A＝即時\n- B＝次回\n- C＝中止"), ["A", "B", "C"])
        self.assertEqual(pr.pick_choices("続けますか？\ntimeout=30\nretries=3"), [], "英語の長い鍵は対応の形ではない")

    def test_brackets_guard(self):
        self.assertEqual(pr.pick_choices("進めますか？（src/a.py／src/b.py）"), ["はい", "いいえ"], "道は選び肢にしない（問いは はい／いいえ）")
        self.assertEqual(pr.pick_choices("進捗は（3/10）です。"), [])
        self.assertEqual(pr.pick_choices("どちらですか？（1/2/3）"), ["1", "2", "3"])
        self.assertEqual(pr.pick_choices("どちらにしますか？（今日は、雨／雪）"), [], "読点を含む句は選び肢にしない")

    def test_proposals_at_the_tail_are_dropped(self):
        head = "| 🟩 **済み** 🟩 |\n|:---:|\n\n"
        yn = ["はい", "いいえ"]
        for tail in ("提案なし", "提案なし。", "**提案**\n- 効率: a\n- 安全: b", "## 提案\n- 拡張: a", "提案:\n- 効率: a", "提案：試験を足す",
                     "提案（最大3件）\n1. 効率: a\n2. 安全: b", "提案\n\n- 効率: a\n\n- 安全: b", "提案\n効率: a\n安全: b"):
            self.assertEqual(pr.pick_choices(head + "直しました。\n\n進めますか？\n\n" + tail), yn, tail)
            self.assertEqual(pr.pick_choices(head + "直しました。\n\n進めますか？（はい／いいえ）\n\n" + tail), yn, tail)
        self.assertEqual(pr.pick_choices(head + "直しました。\n\nShall I commit?\n\nSuggestions\n- efficiency: x"), ["Yes", "No"])
        self.assertEqual(pr.pick_choices(head + "どちらにしますか？\nA. 速い\nB. 安い\n\n提案なし"), ["速い", "安い"])
        self.assertEqual(pr.pick_choices("提案なし"), [])
        self.assertEqual(pr.pick_choices("提案\n- 効率: a\n- 安全: b"), [])
        # 見出しの後ろに問い・文が続く時は落とさない
        self.assertEqual(pr.pick_choices("提案\n1. 速い\n2. 安い\n\nどちらにしますか？"), ["速い", "安い"])
        self.assertEqual(pr.pick_choices("提案です。進めますか？"), yn)
        self.assertEqual(pr.pick_choices("提案を出しました。進めますか？"), yn)

    def test_a_list_before_a_yes_no_question_is_not_the_choices(self):
        yn = ["はい", "いいえ"]
        self.assertEqual(pr.pick_choices("次の手順で進めます:\n1. 読む\n2. 直す\n\n進めてよいですか？"), yn)
        self.assertEqual(pr.pick_choices("次の手順で進めます:\n1. 読む\n2. 直す\n\n進めてよいですか？（はい／いいえ）"), yn)
        self.assertEqual(pr.pick_choices("変更点:\n1. A を直した\n2. B を直した\n\nほかに直す所はありますか？"), [], "自由に答える問い")
        self.assertEqual(pr.pick_choices("1. 読む\n2. 直す\n\nどちらから始めますか？"), ["読む", "直す"], "選ぶ言葉があれば選び肢")
        self.assertEqual(pr.pick_choices("1. 読む\n2. 直す\n\n選んでください。"), ["読む", "直す"])
        self.assertEqual(pr.pick_choices("どれにしますか？\n1. 読む\n2. 直す"), ["読む", "直す"], "直前の問いは今まで通り")
        self.assertEqual(pr.pick_choices("A＝即時\nB＝次回\n\n進めますか？"), yn, "対応の形の直後の はい／いいえ の問いも同じ")

    def test_inline_settings_are_not_mapping_choices(self):
        yn = ["はい", "いいえ"]
        self.assertEqual(pr.pick_choices("上限＝40字、下限＝1字で直しました。よろしいですか？"), yn)
        self.assertEqual(pr.pick_choices("上限=40、下限=1 で直しました。よろしいですか？"), yn)
        self.assertEqual(pr.pick_choices("幅＝1.5倍、高さ＝3行で直しました。進めますか？"), yn)
        self.assertEqual(pr.pick_choices("続けますか？ はい＝全部直す／いいえ＝見送る"), yn, "右辺が言葉の 1 行の対応はそのまま")
        self.assertEqual(pr.pick_choices("続けますか（1=はい／2=いいえ）"), ["1", "2"], "問いの括弧の中の対応")
        self.assertEqual(pr.pick_choices("どちらですか？（1=速い／2=安い）"), ["1", "2"])
        self.assertEqual(pr.pick_choices("続けますか？\nA=3\nB=4"), ["A", "B"], "別々の行の対応は今まで通り")

    def test_brackets_only_near_the_question(self):
        self.assertEqual(pr.pick_choices("使い方: foo --bar（Windows / Linux）。他に何かありますか？"), [])
        self.assertEqual(pr.pick_choices("使い方: foo --bar（Windows / Linux）。続けますか？"), ["はい", "いいえ"])
        self.assertEqual(pr.pick_choices("設定（速い／安い）を直しました。\n続けますか？"), ["はい", "いいえ"], "問いと関係の無い行の括弧")
        self.assertEqual(pr.pick_choices("直しました（速い／安い）。\n\nどちらにしますか？（A／B）"), ["A", "B"])
        self.assertEqual(pr.pick_choices("以下で進めます。\nよろしいですか？\n（はい／いいえ）"), ["はい", "いいえ"], "問いの次の行の括弧")
        self.assertEqual(pr.pick_choices("ファイル（a／b）のどちらを直しますか？"), ["a", "b"], "問いの文の中の括弧（選ぶ言葉のある問い）")
        # 選ぶ言葉の無い問いの途中の括弧は言い足し＝置き場の名前がボタンに出て、押すと返事として送られた
        self.assertEqual(pr.pick_choices("ファイル（a／b）を直しますか？"), ["はい", "いいえ"])
        self.assertEqual(pr.pick_choices("よろしいですか？\n手順（速い／安い）は下の通りです。"), [], "問いの次の行でも括弧で始まらなければ見ない")

    def test_options_after_the_question_without_brackets(self):
        self.assertEqual(pr.pick_choices("直しますか？ はい／いいえ"), ["はい", "いいえ"])
        self.assertEqual(pr.pick_choices("直しますか？ はい / いいえ"), ["はい", "いいえ"])
        self.assertEqual(pr.pick_choices("Shall I continue? yes or no"), ["yes", "no"])
        self.assertEqual(pr.pick_choices("どちらにしますか？ A) 全部直す B) 一部だけ"), ["全部直す", "一部だけ"])
        self.assertEqual(pr.pick_choices("どちらにしますか？ A. 速い B. 安い C. 早い"), ["速い", "安い", "早い"])
        self.assertEqual(pr.pick_choices("どちらにしますか？ (1) 速い (2) 安い"), ["速い", "安い"])
        self.assertEqual(pr.pick_choices("どちらにしますか？ ① 速い ② 安い"), ["速い", "安い"])
        self.assertEqual(pr.pick_choices("Which one? A) fast B) cheap"), ["fast", "cheap"])
        self.assertEqual(pr.pick_choices("どちらにしますか？ B) 速い C) 安い"), [], "A から始まらない")
        self.assertEqual(pr.pick_choices("どちらにしますか？ A) 速い B) "), [], "空の項目")
        self.assertEqual(pr.pick_choices("どちらにしますか？ 1.5倍 2.5倍"), [], "小数は番号ではない")
        self.assertEqual(pr.pick_choices("進めますか？ 続きは明日／補足があれば書きます"), [], "文は選び肢にしない（1 件 8 字まで）")
        self.assertEqual(pr.pick_choices("進めますか？ 続きは明日／補足あり。"), [], "文（。）は選び肢にしない")
        self.assertEqual(pr.pick_choices("進めますか？ （3/10）"), ["はい", "いいえ"], "分数")

    def test_bullets_need_a_choosing_question(self):
        self.assertEqual(pr.pick_choices("以下のどちらか選んでください:\n- 速い\n- 安い"), ["速い", "安い"])
        self.assertEqual(pr.pick_choices("どれにしますか？\n- 速い\n- 安い\n- 早い"), ["速い", "安い", "早い"])
        self.assertEqual(pr.pick_choices("・速い\n・安い\n\nどちらにしますか？"), ["速い", "安い"])
        self.assertEqual(pr.pick_choices("以下を直しました:\n- 速い\n- 安い"), [])
        self.assertEqual(pr.pick_choices("今日の変更:\n- 追加\n- 削除\n\n進めますか？"), ["はい", "いいえ"])
        self.assertEqual(pr.pick_choices("どうしますか？\n- 速い\n- 安い"), [], "選ぶ言葉が無い開いた問い")
        self.assertEqual(pr.pick_choices("どれにしますか？\n- 1. a\n- 2. b"), ["a", "b"], "番号つきは番号の規則")
        self.assertEqual(pr.pick_choices("どれにしますか？\n- 速い\n- 安い\n- a\n- b\n- c"), [], "5 件は選び肢と見ない")

    def test_open_questions_get_no_buttons(self):
        for t in ("質問はありますか？", "ほかに？", "他にありますか？", "何か質問はありますか？", "この形でいかがですか？", "ご意見はありますか？",
                  "Is there anything else?", "Any questions?", "Do you have any other concerns?", "What do you think?", "Is that OK? Let me know."):
            self.assertEqual(pr.pick_choices(t), [], t)
        for t in ("この形でよいですか？", "Is that OK?", "テストも回しますか？"):
            self.assertEqual(pr.pick_choices(t), ["Yes", "No"] if t.isascii() else ["はい", "いいえ"], t)

    def test_slash_items_are_not_choices(self):
        self.assertEqual(pr.pick_choices("どれにしますか？\n1. /compact\n2. /clear"), [])
        self.assertEqual(pr.pick_choices("どちらにしますか？（/help／/clear）"), [])
        self.assertEqual(pr.pick_choices("どれにしますか？\n1. /clear\n2. 見送る\n3. 続行"), ["見送る", "続行"])
        self.assertEqual(pr.pick_choices("どちらにしますか？（/clear／見送る）"), [], "残りが 1 件なら選び肢ではない")
        self.assertEqual(pr.pick_choices("どれにしますか？\n1. src/a を直す\n2. 見送る"), ["src/a を直す", "見送る"], "途中の / は字")


class LineTest(unittest.TestCase):
    def test_sug_line_form(self):
        self.assertEqual(pr.sug_line("local_x", 12, ["はい", "いいえ"]), "cli sug local_x 12 pick %s,%s" % (b64("はい"), b64("いいえ")))
        self.assertEqual(pr.sug_line("local_x", 12), "cli sug local_x 12 - -")
        self.assertEqual(pr.sug_line("local_x", 3, []), "cli sug local_x 3 - -")
        self.assertEqual(unb64(pr.sug_line("local_x", 1, ["あ" * 50]).split(" ")[5]), "あ" * 40, "1 件 40 字まで")
        self.assertLessEqual(len(pr.sug_line("local_x", 999999999, ["あ" * 40] * 4)), 900)
        ln = pr.sug_line("l", 1, ["a,b", "c d"])
        self.assertEqual(len(ln.split(" ")), 6, "選び肢の中の , と空白は b64url に入って区切りを壊さない")
        self.assertEqual([unb64(x) for x in ln.split(" ")[5].split(",")], ["a,b", "c d"])

    def test_check_args(self):
        self.assertEqual(pr.check_args("sugv", ["1"]), (True,))
        self.assertEqual(pr.check_args("sugv", ["0"]), (False,))
        self.assertEqual(pr.check_args("sugv", ["2"]), (True, True), "段④: 2＝見えていて、候補が出ない訳（cli sgw）も読める")
        for bad in ([], ["3"], ["1", "1"], ["2", "2"], ["x"], [""]):
            with self.assertRaises(pr.Bad):
                pr.check_args("sugv", bad)

    def test_can_word_and_cap_key(self):
        self.assertEqual(pr.CAN_WORDS[-4:], ("files", "sug", "proj", "arch"), "files の後ろ（1.87.0: proj・1.88.0: 末尾は arch）")
        self.assertEqual(pr.can_line("local_x", {"sug", "send"}), "can local_x send,sug")
        self.assertEqual(pr.CAP_DEFAULT["sg"], "gen")
        for kind in pr.ALL_SPEC:
            kv = pr.cap_values(kind)
            self.assertEqual(kv[-1], ("sg", "own" if kind in ("ccli", "xcli") else "gen" if kind in ("gcli", "qwencli") else "-"),
                             "並びの最後・段②＝Claude・Codex は own・段③＝gen は Antigravity・Qwen だけ（OpenCode は対象外・Cursor・Goose・Kimi は plan の型が無い）（%s）" % kind)

    def test_cap_line_sg_in_every_kind(self):
        lines = pr.cap_lines()
        self.assertEqual(len(lines), len(pr.ALL_SPEC))
        for x in lines:
            kind = x.split(" ")[1]
            self.assertTrue(x.endswith(" sg=own" if kind in ("ccli", "xcli") else " sg=gen" if kind in ("gcli", "qwencli") else " sg=-"), x)

    def test_can_table_every_sendable_row_has_sug(self):
        """can の表（カード × caps）で、send の付く行には全部 sug（Claude のアプリ・裏・CLI・Codex・Antigravity・Orca・ACP）・send の無い行には付かない。"""
        n_send = n_none = 0
        names = set()
        with open(CAN_TABLE, encoding="utf-8") as f:
            for ln in f.read().split("\n"):
                if not ln or ln.startswith("#"):
                    continue
                cols = ln.split("\t")
                words = cols[3].split(" ")[2].split(",")
                self.assertEqual("sug" in words, "send" in words, ln[:80])
                if "send" in words:
                    names.add(cols[0].split("|")[0])
                    n_send += 1
                else:
                    n_none += 1
        self.assertGreater(n_send, 50)
        self.assertGreater(n_none, 5)
        self.assertGreaterEqual(len(names), 12, "send の付く札の種類（%s）" % sorted(names))

    def test_defaults_and_config(self):
        self.assertIs(pcr_defaults.PUBLIC_DEFAULTS["SUG_PICK"], True, "公開の既定も on")
        self.assertIs(pcr_defaults.SUG_PICK, True)
        props = {k: "-" for k in ("lan.nets", "update.hosts", "usage.urls", "labels")}
        props.update({"pkg.remote": "x", "pkg.update": "x", "data.dir": "x", "data.root": "x", "slack": "1", "slack.script": "~/x", "slack.hook": "~/x", "slack.to": "x",
                      "inst.app_name": "x", "inst.publisher": "x", "inst.app_id": "11111111-2222-3333-4444-555555555555",
                      "task.name": "x-t", "task.update": "x-u"})
        self.assertIs(pcr_defaults.private_values(props)["SUG_PICK"], True, "自分用も on")
        self.assertIn("SUG_PICK = True", pcr_defaults.render_module(dict(pcr_defaults.PUBLIC_DEFAULTS)))
        self.assertTrue(pr.sug_pick_on({}))
        self.assertTrue(pr.sug_pick_on(None))
        self.assertFalse(pr.sug_pick_on({"sug_pick": False}))
        self.assertTrue(pr.sug_pick_on({"sug_pick": True}))
        self.assertTrue(pr.sug_pick_on({"sug_pick": "no"}), "真偽でなければ既定")


# ---- 読み手ごとの偽の会話（全部の種類）

def ts(i):
    return "2026-11-13T12:%02d:%02d.000Z" % (i // 60 % 60, i % 60)


def varint(n):
    out = bytearray()
    while n >= 128:
        out.append((n & 127) | 128)
        n >>= 7
    return bytes(out) + bytes([n])


def field(n, data):
    return varint(n * 8 + 2) + varint(len(data)) + data


class ClaudeKind:
    """1 種類の偽の会話。start(dir) で記録を作り読み手を返す・say＝user の発言・working＝番の途中の文・answer＝番が終わる返事。"""
    name = "Claude の記録（アプリ・CLI・裏の会話）"

    def start(self, d):
        self.p = os.path.join(d, "claude.jsonl")
        self.i = 0
        self.put(T.conv_line("user", "最初の発言", ts=ts(0)))
        return pr.ConvTail(self.p)

    def put(self, s):
        with open(self.p, "a", encoding="utf-8") as f:
            f.write(s)

    def say(self, text):
        self.i += 1
        self.put(T.conv_line("user", text, ts=ts(self.i)))

    def working(self, text):
        self.i += 1
        self.put(T.conv_line(text=text, stop=None, ts=ts(self.i)))

    def answer(self, text):
        self.i += 1
        self.put(T.conv_line(text=text, ts=ts(self.i)))


class AcpKind(ClaudeKind):
    name = "受け口が起こす ACP の CLI（受け口が書く記録＝今の読み手と同じ形）"

    def start(self, d):
        self.p = os.path.join(d, "acp-thread.jsonl")
        self.i = 0
        self.put(T.conv_line("user", "最初の発言", ts=ts(0)))
        return pr.conv_tail({"agent": "curcli", "tid": "acp-thread", "lid": "local_acp-thread"}, self.p)


class CodexKind:
    name = "Codex の記録（rollout）"

    def start(self, d):
        self.p = os.path.join(d, "rollout-2026-12-13T00-00-00-12345678-1234-1234-1234-123456789abc.jsonl")
        self.i = 0
        self.ev("user_message", "最初の発言")
        return pr.conv_tail({"src": "codex"}, self.p)

    def ev(self, kind, msg=None):
        self.i += 1
        pl = {"type": kind}
        if msg is not None:
            pl["message"] = msg
        with open(self.p, "a", encoding="utf-8") as f:
            f.write(json.dumps({"timestamp": ts(self.i), "type": "event_msg", "payload": pl}) + "\n")

    def say(self, text):
        self.ev("user_message", text)

    def working(self, text):
        self.ev("agent_message", text)

    def answer(self, text):
        self.ev("agent_message", text)
        self.ev("task_complete")


class AgyJsonlKind:
    name = "Antigravity の記録（jsonl）"

    def start(self, d):
        self.p = os.path.join(d, "transcript.jsonl")
        self.i = 0
        self.step({"type": "USER_INPUT", "source": "USER_EXPLICIT", "content": "最初の発言"})
        self.tail = pr.AntigravityTail(self.p)
        self.tail.busy = False
        return self.tail

    def step(self, st):
        st.update(step_index=self.i, created_at="2026-11-30T10:00:00Z")
        self.i += 1
        with open(self.p, "a", encoding="utf-8") as f:
            f.write(json.dumps(st, ensure_ascii=False) + "\n")

    def say(self, text):
        self.tail.busy = True   # カードの busy（考え中）はカードを引き直す時に新しくなる＝試験では番の途中の間 True
        self.step({"type": "USER_INPUT", "source": "USER_EXPLICIT", "content": text})

    def working(self, text):
        self.tail.busy = True
        self.step({"type": "PLANNER_RESPONSE", "source": "MODEL", "content": text})

    def answer(self, text):
        self.tail.busy = False
        self.step({"type": "PLANNER_RESPONSE", "source": "MODEL", "content": text})


class AgyDbKind:
    name = "Antigravity の記録（db）"

    def start(self, d):
        self.p = os.path.join(d, "conv.db")
        self.i = 0
        with closing(sqlite3.connect(self.p)) as db, db:
            db.execute("CREATE TABLE steps (idx, step_type, step_format, step_payload)")
        self.row(14, b"\x08\x0e" + field(19, field(2, "最初の発言".encode())))
        self.tail = pr.AntigravityTail(self.p)
        self.tail.busy = False
        return self.tail

    def row(self, typ, payload):
        with closing(sqlite3.connect(self.p)) as db, db:
            db.execute("INSERT INTO steps VALUES (?,?,?,?)", (self.i, typ, 0, payload))
        self.i += 1

    def say(self, text):
        self.tail.busy = True
        self.row(14, b"\x08\x0e" + field(19, field(2, text.encode())))

    def working(self, text):
        self.tail.busy = True
        self.row(15, b"\x08\x0f" + field(20, field(1, text.encode())))

    def answer(self, text):
        self.tail.busy = False
        self.row(15, b"\x08\x0f" + field(20, field(1, text.encode())))


KINDS = (ClaudeKind, AcpKind, CodexKind, AgyJsonlKind, AgyDbKind)


class EveryKindTest(T.ConvServerBase):
    """読み手 5 種類（Claude・ACP・Codex・Antigravity の jsonl と db）の偽の会話で、サーバーの見回りと同じ流れ（読み → 塊を送る → _tell_sug）を回す:
    返事が終わった時だけ選択ボタン・番の途中は出さない・新しい発言で消す・同じ状態は重ねて送らない。"""

    def run_kind(self, K):
        k = K()
        with tempfile.TemporaryDirectory() as d:
            w = pr.conv_state()
            w.update(lid="local_x", gen=1, started=True, tail=k.start(d), path=k.p)
            cv = {"sugv": True}
            out = []

            def pump():
                _reset, blocks, st = w["tail"].poll()   # 最初の読みは reset（ここでは始めの行は要らない）
                if st in ("ask", "stopped", "stale"):
                    st = "idle"
                w["q"].extend(b for b in blocks if b[0] != "m")
                w["want_st"] = st
                pr.Server._conv_flush(out.append, w, [100])
                self.srv._tell_sug(out.append, cv, w)

            def sugs(n=0):
                return [x for x in out[n:] if x.startswith("cli sug ")]
            name = k.name
            pump()
            self.assertEqual(sugs(), [], name + ": 最初の発言だけ＝何も出ない")
            k.working("どれにしますか？\n1. 全部\n2. 一部")   # 番の途中
            pump()
            self.assertEqual(sugs(), [], name + ": 番の途中は出さない")
            k.answer("どれにしますか？\n1. 全部直す\n2. 一部だけ")
            pump()
            got = sugs()
            self.assertEqual(len(got), 1, (name, got))
            p = got[0].split(" ")
            self.assertEqual(p[:3], ["cli", "sug", "local_x"])
            self.assertEqual(p[4], "pick")
            self.assertEqual([unb64(x) for x in p[5].split(",")], ["全部直す", "一部だけ"], name)
            last_a = [x for x in out if x.startswith("cb ") and x.split(" ")[3] == "a"][-1].split(" ")
            self.assertEqual(p[3], last_a[2], "通し＝元にした最後の返事の塊の通し")
            self.assertTrue(re.fullmatch(r"[0-9]{1,9}", p[3]))
            n1 = len(out)
            for _ in range(3):
                pump()
            self.assertEqual(sugs(n1), [], name + ": 同じ状態は重ねて送らない")
            k.say("1")
            n2 = len(out)
            pump()
            self.assertEqual(sugs(n2), ["cli sug local_x %s - -" % p[3]], name + ": 新しい発言で消す（通しは消す物の通し）")
            k.working("考えています。続けますか？")
            n3 = len(out)
            pump()
            self.assertEqual(sugs(n3), [], name + ": 番の途中は出さない")
            k.answer("全部直しました。進めますか？")
            n4 = len(out)
            pump()
            got = sugs(n4)
            self.assertEqual(len(got), 1, (name, got))
            self.assertEqual([unb64(x) for x in got[0].split(" ")[5].split(",")], ["はい", "いいえ"], name)
            self.assertGreater(int(got[0].split(" ")[3]), int(p[3]), "通しは増える")

    def test_every_kind(self):
        for K in KINDS:
            with self.subTest(K.name):
                self.run_kind(K)

    def test_long_reply_keeps_the_question_at_the_end(self):
        """3000 字（CONV_TEXT）を越える返事は端末へ送る字を切るが、選択ボタンは切る前の末尾から拾う（全部の読み手）。"""
        for K in KINDS:
            with self.subTest(K.name):
                k = K()
                with tempfile.TemporaryDirectory() as d:
                    w = pr.conv_state()
                    w.update(lid="local_x", gen=1, started=True, tail=k.start(d), path=k.p)
                    out = []

                    def pump():
                        _reset, blocks, st = w["tail"].poll()
                        w["q"].extend(b for b in blocks if b[0] != "m")
                        w["want_st"] = "idle" if st in ("ask", "stopped", "stale") else st
                        pr.Server._conv_flush(out.append, w, [100])
                        self.srv._tell_sug(out.append, {"sugv": True}, w)
                    pump()
                    body = ("長い説明です。" * 600) + "\n\n続けますか？（はい／いいえ）\n\n提案なし"
                    self.assertGreater(len(body), pr.CONV_TEXT + 100)
                    k.answer(body)
                    pump()
                    cb = [x for x in out if x.startswith("cb ") and x.split(" ")[3] == "a"][-1]
                    sent = unb64(cb.split(" ")[5])
                    self.assertLessEqual(len(sent), pr.CONV_TEXT)
                    self.assertTrue(sent.endswith("…"), "端末へ送る字は切ってある")
                    sugs = [x for x in out if x.startswith("cli sug ")]
                    self.assertEqual(len(sugs), 1, (K.name, sugs))
                    self.assertEqual([unb64(x) for x in sugs[0].split(" ")[5].split(",")], ["はい", "いいえ"], K.name)
                    self.assertEqual(sugs[0].split(" ")[3], cb.split(" ")[2], "通し＝その返事の塊")
                    self.assertTrue(w["sg_last"][2].endswith("提案なし"), "元の字は切る前の末尾")
                    self.assertLessEqual(len(w["sg_last"][2]), pr.CONV_SUG_TAIL)

    def test_tail_of_a_cut_block(self):
        long = "あ" * 3500 + "\n\n進めますか？"
        b = pr.conv_atext(5, long)
        self.assertEqual(tuple(b), ("a", 5, long.strip()[:pr.CONV_TEXT - 1] + "…"))
        self.assertEqual(b.tail, long[-pr.CONV_SUG_TAIL:])
        self.assertIsNone(pr.conv_atext(5, "短い").tail, "切らなかった塊は持たない")
        self.assertEqual(tuple(pr.conv_atext(5, "短い")), ("a", 5, "短い"))
        self.assertEqual(pr.conv_at(b, (1, 0)).tail, b.tail, "位置を添えても末尾を失わない")
        self.assertEqual(pr.conv_at(b, (1, 0)).at, (1, 0))
        w = {}
        pr.conv_sug_note(w, "a", 3, "切れた字…", b.tail)
        self.assertEqual(w["sg_last"], ("a", 3, b.tail))
        pr.conv_sug_note(w, "a", 4, "短い")
        self.assertEqual(w["sg_last"], ("a", 4, "短い"))

    def test_restart_clears(self):
        w = pr.conv_state()
        w.update(lid="local_x", gen=1, started=True, sg_sent=(5, ("はい", "いいえ"), "pick"), sg_last=("a", 5, "進めますか？"))
        out = []
        self.srv._sug_reset(out.append, w)
        self.assertEqual(out, ["cli sug local_x 5 - -"])
        self.assertIsNone(w["sg_sent"])
        self.assertIsNone(w["sg_last"])
        self.srv._sug_reset(out.append, w)
        self.assertEqual(len(out), 1, "出していなければ何も送らない")

    def test_off_when_not_viewing_or_config_off(self):
        w = pr.conv_state()
        w.update(lid="local_x", gen=1, started=True, st="idle", sg_last=("a", 5, "進めますか？"))
        for cv in ({}, {"sugv": False}):
            out = []
            self.srv._tell_sug(out.append, cv, w)
            self.assertEqual(out, [])
        self.srv.sug_pick = False
        out = []
        self.srv._tell_sug(out.append, {"sugv": True}, w)
        self.assertEqual(out, [])
        self.srv.sug_pick = True
        self.srv._tell_sug(out.append, {"sugv": True}, w)
        self.assertEqual(len(out), 1)

    def test_pick_error_does_not_stop_the_watch(self):
        w = pr.conv_state()
        w.update(lid="local_x", gen=1, started=True, st="idle", sg_last=("a", 5, "進めますか？"))
        out, logged = [], []
        with mock.patch.object(pr, "pick_choices", side_effect=ValueError("x")), mock.patch.object(pr, "log", logged.append):
            self.srv._tell_sug(out.append, {"sugv": True}, w)
            self.srv._tell_sug(out.append, {"sugv": True}, w)
        self.assertEqual(out, [])
        self.assertEqual(logged, ["選択ボタン: 拾えません ValueError"], "型の名前だけ・1 回だけ")


class SugServerTest(T.ConvServerBase):
    """サーバーの往復: caps・形・見ている会話だけ・sugv を言わない端末と 0 の接続に出ない・番の途中は出さない・消す・重ねない・
    見る会話を言い直すと送り直す・記録に本文を書かない。"""

    def setUp(self):
        super().setUp()
        self.log = []
        p = mock.patch.object(pr, "log", self.log.append)
        p.start()
        self.addCleanup(p.stop)
        # caps の sug は clicap と同じ条件（CLI の会話の担当 agents があるサーバー）＝試験のサーバーにも担当を付ける
        self.srv.agents = pr.Agents(root=os.path.join(self.dir.name, "agents"), which=lambda k: None, runner=lambda *a, **k: None,
                                    conv_root=os.path.dirname(self.proj))

    def sugs(self, c, lid=None):
        return [x for x in getattr(c, "conv", []) if x.startswith("cli sug ") and (lid is None or x.split(" ")[2] == lid)]

    def settle(self, c, sec=0.8):
        end = time.time() + sec
        while time.time() < end:
            c.send("ping")
            time.sleep(0.05)

    def watch(self, c, lid, sugv=True):
        if sugv is not None:
            self.assertTrue(c.send("sugv %d" % int(sugv)).startswith("ok "))
        self.assertTrue(c.send("watch " + lid).startswith("ok "))
        self.until(c, lambda x: x.startswith("conv ") and x.split(" ")[1] == lid)

    def test_caps(self):
        c = T.Client(self.srv.port)
        c.send("ping")
        self.assertIn("sug", c.caps.split(" "))
        self.assertIn("sug", self.srv.caps("usb").split(" "))
        self.assertNotIn("sug", self.srv.caps("ble").split(" "))
        self.srv.sug_pick = False
        self.assertNotIn("sug", self.srv.caps("usb").split(" "), "config の切")
        self.srv.sug_pick = True
        self.srv.conv_say = False
        self.assertNotIn("sug", self.srv.caps("usb").split(" "), "打てない受け口")
        self.srv.conv_say = True
        self.assertIn("sug", self.srv.caps("usb").split(" "))
        self.assertEqual(self.srv.caps("usb").split(" ").index("sug"), self.srv.caps("usb").split(" ").index("clicap") + 1, "clicap と同じ組")
        ag, self.srv.agents = self.srv.agents, None
        self.assertNotIn("clicap", self.srv.caps("usb").split(" "))
        self.assertNotIn("sug", self.srv.caps("usb").split(" "), "CLI の会話の係が無い受け口は clicap と同じく sug も出ない")
        self.srv.agents = ag
        c.close()

    def test_no_agents_no_buttons(self):
        """caps に sug を出さないサーバー（agents なし）は、sugv 1 を言われても選択ボタンを送らない。"""
        self.srv.agents = None
        c = T.Client(self.srv.port)
        self.watch(c, self.A)
        self.write(self.pa, T.conv_line(text="進めますか？"))
        self.settle(c)
        self.assertEqual(self.sugs(c), [])
        c.close()

    def test_hidden_then_shown_clears_a_stale_button(self):
        """隠れていた間に選び肢が無くなった（新しい返事に問いが無い）時、見え始めに前に送った物を消す行を送る（端末の手元に古い候補を残さない）。"""
        c = T.Client(self.srv.port)
        self.watch(c, self.A)
        self.write(self.pa, T.conv_line(text="進めますか？"))
        line = self.until(c, lambda x: x.startswith("cli sug ") and not x.endswith(" - -"))
        seq = line.split(" ")[3]
        self.assertTrue(c.send("sugv 0").startswith("ok "))
        self.write(self.pa, T.conv_line("user", "はい"))
        self.write(self.pa, T.conv_line(text="全部直しました。"))
        self.settle(c)
        self.assertEqual(len(self.sugs(c)), 1, "隠れている間は何も送らない")
        self.assertTrue(c.send("sugv 1").startswith("ok "))
        self.until(c, lambda x: x == "cli sug %s %s - -" % (self.A, seq))
        n = len(self.sugs(c))
        self.assertTrue(c.send("watchset " + self.A).startswith("ok "))
        self.settle(c)
        self.assertEqual(len(self.sugs(c)), n, "前に送った物が無ければ消す行は送らない")
        c.close()

    def test_redo_sends_the_same_buttons_again_and_clears_when_none(self):
        w = pr.conv_state()
        w.update(lid="local_x", gen=1, started=True, st="idle", sg_last=("a", 6, "進めますか？"), sg_sent=(6, ("はい", "いいえ"), "pick"))
        out = []
        self.srv._tell_sug(out.append, {"sugv": True}, w)
        self.assertEqual(out, [], "同じ物は重ねて送らない")
        w["sg_redo"] = True
        self.srv._tell_sug(out.append, {"sugv": True}, w)
        self.assertEqual(len(out), 1, "送り直す印＝同じ物も送り直す")
        self.assertNotIn("sg_redo", w)
        w.update(sg_last=("a", 7, "完了しました。"), sg_redo=True)
        self.srv._tell_sug(out.append, {"sugv": True}, w)
        self.assertEqual(out[-1], "cli sug local_x 6 - -", "選び肢が無くても前に送った物を消す")
        self.assertIsNone(w["sg_sent"])
        n = len(out)
        w["sg_redo"] = True
        self.srv._tell_sug(out.append, {"sugv": True}, w)
        self.assertEqual(len(out), n, "送った物が無ければ消す行も送らない")
        w["sg_redo"] = True
        self.srv._tell_sug(out.append, {"sugv": False}, w)
        self.assertTrue(w["sg_redo"], "隠れている間は印を残す")

    def test_bad_forms(self):
        for bad in ("sugv", "sugv 3", "sugv 1 1", "sugv x"):
            c = T.Client(self.srv.port)
            self.assertTrue(c.send(bad).startswith("ng"), bad)
            c.close()

    def test_watching_connection_gets_the_buttons_and_clears_them(self):
        c = T.Client(self.srv.port)
        self.watch(c, self.A)
        self.assertEqual(self.sugs(c), [], "返事がまだ無い")
        self.write(self.pa, T.conv_line(text="テストも回しますか？"))
        line = self.until(c, lambda x: x.startswith("cli sug "))
        p = line.split(" ")
        self.assertEqual(p[:3], ["cli", "sug", self.A])
        self.assertEqual((p[4], [unb64(x) for x in p[5].split(",")]), ("pick", ["はい", "いいえ"]))
        cb = [x.split(" ") for x in c.conv if x.startswith("cb ")]
        self.assertEqual(p[3], cb[-1][2], "通し＝その返事の塊")
        self.assertEqual(unb64(cb[-1][5]), "テストも回しますか？")
        self.settle(c)
        self.assertEqual(len(self.sugs(c)), 1, "同じ状態は重ねて送らない")
        # 見る会話を言い直すと、残る会話にも今の選択ボタンを送り直す（端末は見る会話を替えると消す）
        self.assertTrue(c.send("watchset " + self.A).startswith("ok "))
        self.until(c, lambda x: len(self.sugs(c)) == 2 or None)
        self.assertEqual(self.sugs(c)[0], self.sugs(c)[1])
        # 新しい user の発言で消す
        self.write(self.pa, T.conv_line("user", "はい"))
        self.until(c, lambda x: x == "cli sug %s %s - -" % (self.A, p[3]))
        # 番の途中（考え中）の問いは出さない・終わったら出す
        n = len(self.sugs(c))
        self.write(self.pa, T.conv_line(text="調べています。どちらにしますか？（A／B）", stop=None))
        self.settle(c)
        self.assertEqual(len(self.sugs(c)), n, "考え中は出さない")
        self.write(self.pa, T.conv_line(text="終わりました。どちらにしますか？（A／B）"))
        self.until(c, lambda x: x.startswith("cli sug ") and x.split(" ")[4] == "pick" and unb64(x.split(" ")[5].split(",")[0]) == "A")
        c.close()

    def test_old_terminal_gets_nothing(self):
        old, shown = T.Client(self.srv.port), T.Client(self.srv.port, key=T.OTHER, dev="f7")
        self.watch(old, self.A, sugv=None)   # sugv を言わない（古い端末）
        self.watch(shown, self.A)
        self.write(self.pa, T.conv_line(text="進めますか？"))
        self.until(shown, lambda x: x.startswith("cli sug "))
        self.write(self.pa, T.conv_line("user", "はい"))
        self.until(shown, lambda x: x.endswith(" - -"))
        self.settle(old)
        self.assertEqual(self.sugs(old), [])
        for c in (old, shown):
            c.close()

    def test_hidden_input_gets_nothing_until_shown(self):
        hidden, shown = T.Client(self.srv.port), T.Client(self.srv.port, key=T.OTHER, dev="f7")
        self.watch(hidden, self.A, sugv=False)
        self.watch(shown, self.A)
        self.write(self.pa, T.conv_line(text="進めますか？"))
        self.until(shown, lambda x: x.startswith("cli sug "))
        self.settle(hidden)
        self.assertEqual(self.sugs(hidden), [], "sugv 0")
        # 見え始めたら、今の選択ボタンをすぐ送る・また隠したら以後の変化は消す行も送らない
        self.assertTrue(hidden.send("sugv 1").startswith("ok "))
        line = self.until(hidden, lambda x: x.startswith("cli sug "))
        self.assertEqual([unb64(x) for x in line.split(" ")[5].split(",")], ["はい", "いいえ"])
        self.assertTrue(hidden.send("sugv 0").startswith("ok "))
        self.write(self.pa, T.conv_line("user", "はい"))
        self.until(shown, lambda x: x.endswith(" - -"))
        self.settle(hidden)
        self.assertEqual(len(self.sugs(hidden)), 1, "sugv 0 の間は消す行も送らない")
        for c in (hidden, shown):
            c.close()

    def test_only_the_watched_conversation(self):
        c = T.Client(self.srv.port)
        self.watch(c, self.B)
        self.write(self.pa, T.conv_line(text="Aの質問です。進めますか？"))
        self.write(self.pb, T.conv_line(text="Bの質問です。コミットしますか？"))
        self.until(c, lambda x: x.startswith("cli sug "))
        self.settle(c)
        self.assertEqual([x.split(" ")[2] for x in self.sugs(c)], [self.B])
        c.close()

    def test_log_has_no_text(self):
        c = T.Client(self.srv.port)
        self.watch(c, self.A)
        self.write(self.pa, T.conv_line(text="秘密の本文です。進めますか？"))
        self.until(c, lambda x: x.startswith("cli sug "))
        c.close()
        self.assertTrue([m for m in self.log if m.startswith("選択ボタン: ")], "件数は記録する")
        self.assertFalse([m for m in self.log if "秘密" in m or "進めますか" in m or "はい" in m], self.log)


if __name__ == "__main__":
    unittest.main()
