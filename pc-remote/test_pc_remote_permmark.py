#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""許可の答えに付く「見ていた問いの字の印」。今の問いと違えば答えない（番が同じまま中身が替わった問いに、前の答えを出さない）。"""
import os
import re
import types
import unittest

import pc_remote

TABLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "perm_mark_table.tsv")


def table_rows():
    """見本の表（PC 版・スマホと同じ物）→ [(印, 問いの字)]。"""
    back = {"t": "\t", "n": "\n", "r": "\r", "\\": "\\"}
    with open(TABLE, encoding="utf-8", newline="") as f:
        lines = f.read().split("\n")
    rows = [line.split("\t", 1) for line in lines if line and not line.startswith("#")]
    return [(mark, re.sub(r"\\(.)", lambda m: back[m.group(1)], text)) for mark, text in rows]

LID = "local_0000000a-0000-4000-8000-00000000000a"


class Parse(unittest.TestCase):
    def test_a_marked_answer_parses_like_the_old_one_and_carries_the_mark(self):
        for args, want in (
                (["perm", LID, "p12", "y"], ("perm", LID, "p12", True)),
                (["perm", LID, "p12", "n"], ("perm", LID, "p12", False)),
                (["perm", LID, "p12", "allow_session"], ("perm", LID, "p12", True, "allow_session")),
        ):
            plain = pc_remote.check_args("cli", list(args))
            self.assertEqual(plain, want)
            self.assertFalse(getattr(plain, "mark", ""))
            marked = pc_remote.check_args("cli", list(args) + ["m:0123456789abcdef"])
            self.assertEqual(marked, want)
            self.assertEqual(marked.mark, "0123456789abcdef")

    def test_a_broken_mark_is_refused(self):
        for bad in ("m:0123", "m:0123456789ABCDEF", "x:0123456789abcdef"):
            with self.assertRaises(pc_remote.Bad):
                pc_remote.check_args("cli", ["perm", LID, "p12", "y", bad])

    def test_the_mark_matches_the_shared_table(self):
        rows = table_rows()
        self.assertGreaterEqual(len(rows), 11)
        for mark, text in rows:
            self.assertEqual(pc_remote.perm_mark(text), mark, repr(text))
        texts = "".join(t for _, t in rows)
        for part in ("日本語", "😀", "\n", "\t", "\r", "字省略", "で覚える内容"):
            self.assertIn(part, texts)


class Answer(unittest.TestCase):
    """今の問いの字と印が違えば「changed」を返して何も答えない。同じなら今まで通り答える道へ。"""

    def server(self, text):
        answered = []

        class Hook:
            def text_of(self, lk, rid):
                return text if rid == "p1" else None

            def has(self, lk, rid):
                return rid == "p1"

        srv = types.SimpleNamespace(hookperm=Hook(), cards=None, agents=None)
        srv._perm_sent_text = types.MethodType(pc_remote.Server._perm_sent_text, srv)
        srv._hook_perm_cli = lambda lid, args, route, cv=None: answered.append(args) or "cli did %s perm ok" % lid
        return srv, answered

    def answer(self, srv, mark, cv=None):
        args = pc_remote.check_args("cli", ["perm", LID, "p1", "y"] + (["m:" + mark] if mark else []))
        return pc_remote.Server._cli(srv, args, "lan", cv=cv)

    def test_a_changed_question_is_not_answered_and_is_sent_again(self):
        srv, answered = self.server("Bash\trm -rf build")
        w = {"cperm": "前に送った行"}
        out = self.answer(srv, pc_remote.perm_mark("Bash\tls"), cv={"ws": {LID: w}})
        self.assertEqual(out, "cli did %s perm changed" % LID)
        self.assertEqual(answered, [])
        self.assertIsNone(w["cperm"])

    def test_the_same_question_is_answered_with_or_without_the_mark(self):
        srv, answered = self.server("Bash\tls")
        for mark in (pc_remote.perm_mark("Bash\tls"), ""):
            self.assertEqual(self.answer(srv, mark), "cli did %s perm ok" % LID)
        self.assertEqual(len(answered), 2)


if __name__ == "__main__":
    unittest.main()
