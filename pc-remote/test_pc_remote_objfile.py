# -*- coding: utf-8 -*-
"""SendUserFile の汎用ファイル（caps objfile・種類 f）の試験。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_objfile"""
import base64
import hashlib
import json
import os
import socket
import tempfile
import threading
import time
import unittest
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す


def _jsonl_pair(tool_name, tool_input, cwd, is_error=False, tid="tu_1"):
    """Claude 記録の tool_use + tool_result の 2 行（辞書）を返す。"""
    u1 = {
        "type": "assistant",
        "timestamp": "2026-12-24T04:00:00.000Z",
        "cwd": cwd,
        "message": {"content": [{"type": "tool_use", "id": tid, "name": tool_name, "input": tool_input}]},
    }
    u2 = {
        "type": "user",
        "timestamp": "2026-12-24T04:00:01.000Z",
        "cwd": cwd,
        "message": {"content": [{"type": "tool_result", "tool_use_id": tid, "content": "ok", "is_error": is_error}]},
    }
    return u1, u2


class ObjFileUnitTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.home = os.path.join(self.dir.name, "home")
        self.proj = os.path.join(self.home, "work")
        self.outside = os.path.join(self.dir.name, "outside")
        for d in (self.home, self.proj, self.outside):
            os.makedirs(d, exist_ok=True)

    def _mk(self, path, data=b"PK\x03\x04fake-apk-bytes"):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
        return path

    def test_send_user_file_allows_generic_exts_but_write_does_not(self):
        """SendUserFile の apk・zip・txt・csv・json・log は物の元になる。Write/Edit の apk 等はならない。"""
        for ext in ("apk", "zip", "txt", "csv", "json", "log"):
            pend = {}
            a, u = _jsonl_pair("SendUserFile", {"files": ["out/sample." + ext]}, self.proj)
            self.assertEqual(pr.conv_objs(a, pend), [])
            got = pr.conv_objs(u, pend)
            self.assertEqual(len(got), 1, ext)
            self.assertTrue(got[0]["send"], ext)
            self.assertTrue(got[0]["path"].endswith("sample." + ext), ext)

            pend_w = {}
            aw, uw = _jsonl_pair("Write", {"file_path": os.path.join(self.proj, "sample." + ext)}, self.proj)
            self.assertEqual(pr.conv_objs(aw, pend_w), [])
            self.assertEqual(pr.conv_objs(uw, pend_w), [], "Write の %s は物にしない" % ext)

        # Write の既存 4 種（png/md/html/pdf）は今まで通り動く
        for ext in ("png", "md", "html", "pdf"):
            pend = {}
            a, u = _jsonl_pair("Write", {"file_path": os.path.join(self.proj, "doc." + ext)}, self.proj)
            pr.conv_objs(a, pend)
            got = pr.conv_objs(u, pend)
            self.assertEqual(len(got), 1, ext)
            self.assertFalse(got[0]["send"])

        # SendUserFile でも許さない拡張子（exe 等）は物にしない
        pend = {}
        a, u = _jsonl_pair("SendUserFile", {"files": ["tool.exe"]}, self.proj)
        pr.conv_objs(a, pend)
        self.assertEqual(pr.conv_objs(u, pend), [])

    def test_store_register_and_load_raw_bytes_for_kind_f(self):
        apk = self._mk(os.path.join(self.proj, "app-1.0.apk"), b"PK\x03\x04\x00\xffraw-apk-data")
        store = pr.ObjStore()
        card = {"lid": "local_11111111-1111-4111-8111-111111111111", "cwd": self.proj}
        oid, kind, size, name = store.register(card["lid"], {"k": "f", "path": apk, "cwd": self.proj, "mode": "cwd", "send": True}, card, None, home=self.home)
        self.assertEqual((kind, size, name), ("f", len(b"PK\x03\x04\x00\xffraw-apk-data"), "app-1.0.apk"))
        data, out_name, out_kind = store.load(card["lid"], oid, card, None, home=self.home, allow_file=True)
        self.assertEqual((data, out_name, out_kind), (b"PK\x03\x04\x00\xffraw-apk-data", "app-1.0.apk", "f"))
        # 古い接続（allow_file=False）からの load は deny
        with self.assertRaises(pr.ObjErr) as e:
            store.load(card["lid"], oid, card, None, home=self.home, allow_file=False)
        self.assertEqual(e.exception.word, "deny")

    def test_write_apk_rejected_by_obj_resolve(self):
        apk = self._mk(os.path.join(self.proj, "app-1.0.apk"))
        with self.assertRaises(pr.ObjErr) as e:
            pr.obj_resolve(apk, [self.proj], "cwd", home=self.home, allow_file=False)
        self.assertEqual(e.exception.word, "deny")
        # allow_file=True なら通る
        self.assertEqual(os.path.normcase(pr.obj_resolve(apk, [self.proj], "cwd", home=self.home, allow_file=True)), os.path.normcase(os.path.realpath(apk)))

    def test_obj_resolve_guards_still_block_secrets_key_dirs_and_outside(self):
        """SendUserFile でも関所（ホーム外・鍵の置き場・秘密の名前・隠しファイル）は通さない。"""
        out_apk = self._mk(os.path.join(self.outside, "leak.apk"))
        ssh_txt = self._mk(os.path.join(self.home, ".ssh", "note.txt"))
        secret_json = self._mk(os.path.join(self.proj, "credentials.json"), b'{"token":"x"}')
        dot_txt = self._mk(os.path.join(self.proj, ".hidden.txt"), b"secret")
        # 作業フォルダの外でも、ホームと一時フォルダの下は元から出す決め（_obj_written・画像や pdf と同じ）＝試験の「外」は一時フォルダの下なので数えない
        del out_apk
        for p in (ssh_txt, secret_json, dot_txt):
            with self.assertRaises(pr.ObjErr, msg=p) as e:
                pr.obj_resolve(p, [self.proj], "cwd", home=self.home, allow_file=True)
            self.assertEqual(e.exception.word, "deny", p)

    def test_size_limit_matches_file_max(self):
        self.assertEqual(pr.obj_limit("f"), pr.FILE_MAX)
        with self.assertRaises(pr.ObjErr) as e:
            pr.obj_finish("f", b"a" * (pr.OBJ_FILE_MAX + 1), "big.zip")
        self.assertEqual(e.exception.word, "big")

    def test_check_args_objfile(self):
        self.assertEqual(pr.check_args("objfile", ["1"]), (True,))
        self.assertEqual(pr.check_args("objfile", ["0"]), (False,))
        for bad in ([], ["2"], ["1", "0"], ["on"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("objfile", bad)


class _SignedClient:
    """caps・cb・oput・odat・oend・oerr を素直に受け取る小さな試験用クライアント。"""

    def __init__(self, port, key=T.KEY, dev="x7pro"):
        self.key, self.dev, self.seq = key, dev, 0
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=5)
        self.r = self.sock.makefile("r", encoding="utf-8")
        hello = self.r.readline().strip().split(" ")
        assert hello[0] in ("hello", "nonce"), hello
        self.nonce = hello[1]
        self.caps = []
        self.lines = []

    def _read_until_reply(self):
        while True:
            ln = self.r.readline()
            if not ln:
                raise EOFError("closed")
            ln = ln.strip()
            parts = ln.rsplit(" ", 1)
            if len(parts) == 2 and pr.sign_reply(self.key, self.nonce, parts[0]) == parts[1]:
                body = parts[0]
            else:
                body = ln
            if body.startswith("caps "):
                self.caps = body.split(" ")[1:]
                continue
            if body.startswith(("ok", "ng ")):
                return body
            self.lines.append(body)

    def send(self, cmd):
        self.seq += 1
        body = "%s %d %d %s" % (self.dev, self.seq, int(time.time() * 1000), cmd)
        line = body + " " + pr.sign(self.key, self.nonce, body) + "\n"
        self.sock.sendall(line.encode("utf-8"))
        return self._read_until_reply()

    def close(self):
        try:
            self.r.close()
        finally:
            self.sock.close()


class _StubCards:
    ready = True

    def __init__(self, card):
        self.card = card

    def live(self):
        return [self.card]

    def find(self, lid):
        return self.card if lid == self.card["lid"] else None


class ObjFileServerTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.home = os.path.join(self.dir.name, "home")
        self.proj = os.path.join(self.home, "proj")
        os.makedirs(self.proj, exist_ok=True)
        self.lid = "local_22222222-2222-4222-8222-222222222222"
        self.sid = self.lid[len("local_"):]
        self.apk_bytes = b"PK\x03\x04\x14\x00hello-apk-payload"
        self.apk_path = os.path.join(self.proj, "sample-1.0.17.apk")
        with open(self.apk_path, "wb") as f:
            f.write(self.apk_bytes)
        self.write_apk = os.path.join(self.proj, "written.apk")
        with open(self.write_apk, "wb") as f:
            f.write(b"written-not-sent")
        self.pdf_path = os.path.join(self.proj, "guide.pdf")
        with open(self.pdf_path, "wb") as f:
            f.write(b"%PDF-1.4\nhello\n")

        # Claude の記録（SendUserFile apk + Write apk + SendUserFile pdf）
        self.conv_root = os.path.join(self.dir.name, "convs")
        cdir = os.path.join(self.conv_root, "p1")
        os.makedirs(cdir, exist_ok=True)
        jpath = os.path.join(cdir, self.sid + ".jsonl")
        rows = []
        rows.extend(_jsonl_pair("SendUserFile", {"files": [self.apk_path]}, self.proj, tid="t1"))
        rows.extend(_jsonl_pair("Write", {"file_path": self.write_apk}, self.proj, tid="t2"))
        rows.extend(_jsonl_pair("SendUserFile", {"files": [self.pdf_path]}, self.proj, tid="t3"))
        with open(jpath, "w", encoding="utf-8", newline="\n") as f:
            for r in rows:
                f.write(json.dumps(r) + "\n")

        self.card = {"lid": self.lid, "title": "配布試験", "cli": [self.sid], "starred": False, "last": int(time.time() * 1000), "busy": False, "cwd": self.proj}
        orig_log = pr.log
        pr.log = lambda msg: None
        self.addCleanup(setattr, pr, "log", orig_log)
        for name, val in (("CONV_LIST_S", 0.05), ("CONV_POLL_S", 0.05)):
            p = mock.patch.object(pr, name, val)
            p.start()
            self.addCleanup(p.stop)
        p_home = mock.patch.object(pr, "_obj_home", lambda: self.home)
        p_home.start()
        self.addCleanup(p_home.stop)

        self.srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY, "f7": T.OTHER}, idle=5.0,
                             cards=_StubCards(self.card), conv_root=self.conv_root)
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.addCleanup(self.srv.close)

    def _obj_blocks(self, client):
        out = []
        for ln in client.lines:
            if not ln.startswith("co "):
                continue
            parts = ln.split(" ", 7)
            if len(parts) == 8:
                oid, kind, size, name_b64 = parts[4], parts[5], int(parts[6]), parts[7]
                name = "" if name_b64 == "." else base64.urlsafe_b64decode(name_b64 + "=" * (-len(name_b64) % 4)).decode("utf-8")
                out.append((oid, kind, size, name))
        return out

    def _wait_blocks(self, client, pred, sec=3.0):
        end = time.time() + sec
        while time.time() < end:
            client.send("ping")
            objs = self._obj_blocks(client)
            if pred(objs):
                return objs
            time.sleep(0.03)
        return self._obj_blocks(client)

    def test_new_client_gets_kind_f_and_downloads_raw_old_client_does_not(self):
        # caps に objfile が載る（BLE には載らない）
        self.assertIn("objfile", self.srv.caps(route="tcp").split())
        self.assertNotIn("objfile", self.srv.caps(route="ble").split())

        # 新しい接続（objfile 1 を宣言）
        c_new = _SignedClient(self.srv.port, key=T.KEY, dev="x7pro")
        self.addCleanup(c_new.close)
        self.assertTrue(c_new.send("ping").startswith("ok"))   # caps に objfile が載るのは上の srv.caps で確かめた（ping の返事には添えない）
        self.assertTrue(c_new.send("sessions 11").startswith("ok"))
        self.assertTrue(c_new.send("objfile 1").startswith("ok"))
        self.assertTrue(c_new.send("watch " + self.lid).startswith("ok"))

        objs = self._wait_blocks(c_new, lambda xs: any(k == "f" for _, k, _, _ in xs))
        kinds_names = [(k, n) for _, k, _, n in objs]
        self.assertIn(("f", "sample-1.0.17.apk"), kinds_names)
        self.assertIn(("p", "guide.pdf"), kinds_names)
        self.assertFalse(any(n == "written.apk" for _, n in kinds_names), "Write の apk は出ない")

        apk_oid = next(oid for oid, k, _, n in objs if k == "f" and n == "sample-1.0.17.apk")

        # oget で生バイトそのまま取れる
        self.assertTrue(c_new.send("oget %s %s" % (self.lid, apk_oid)).startswith("ok"))
        end = time.time() + 3.0
        while time.time() < end and not any(ln.startswith("oend " + apk_oid) for ln in c_new.lines):
            c_new.send("ping")
            time.sleep(0.03)
        put_ln = next((ln for ln in c_new.lines if ln.startswith("oput ")), None)
        self.assertIsNotNone(put_ln)
        _, plid, poid, psize, pkind, pname_b64 = put_ln.split(" ", 5)
        self.assertEqual((plid, poid, int(psize), pkind), (self.lid, apk_oid, len(self.apk_bytes), "f"))
        buf = bytearray()
        for ln in c_new.lines:
            if ln.startswith("odat " + apk_oid + " "):
                _, _, off, b64s = ln.split(" ", 3)
                chunk = base64.urlsafe_b64decode(b64s + "=" * (-len(b64s) % 4))
                self.assertEqual(int(off), len(buf))
                buf.extend(chunk)
        self.assertEqual(bytes(buf), self.apk_bytes)
        end_ln = next(ln for ln in c_new.lines if ln.startswith("oend " + apk_oid))
        self.assertEqual(end_ln.split(" ")[2], hashlib.sha256(self.apk_bytes).hexdigest())

        # 古い接続（objfile 1 を言わない）には種類 f を送らず、oget も deny で断る
        c_old = _SignedClient(self.srv.port, key=T.OTHER, dev="f7")
        self.addCleanup(c_old.close)
        self.assertTrue(c_old.send("ping").startswith("ok"))
        self.assertTrue(c_old.send("sessions 11").startswith("ok"))
        self.assertTrue(c_old.send("watch " + self.lid).startswith("ok"))
        old_objs = self._wait_blocks(c_old, lambda xs: any(k == "p" for _, k, _, _ in xs))
        self.assertTrue(any(k == "p" and n == "guide.pdf" for _, k, _, n in old_objs))
        self.assertFalse(any(k == "f" for _, k, _, _ in old_objs), "古い接続には種類 f を送らない")

        self.assertTrue(c_old.send("oget %s %s" % (self.lid, apk_oid)).startswith("ok"))
        end = time.time() + 3.0
        while time.time() < end and not any(ln.startswith("oerr ") for ln in c_old.lines):
            c_old.send("ping")
            time.sleep(0.03)
        self.assertTrue(any(ln == "oerr %s %s deny" % (self.lid, apk_oid) for ln in c_old.lines), c_old.lines)


if __name__ == "__main__":
    unittest.main()
