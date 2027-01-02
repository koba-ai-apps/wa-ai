# -*- coding: utf-8 -*-
"""プレビュー（caps preview・種類 w の束）の試験。約束は tact-private/waai-release/PREVIEW.md。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_preview"""
import base64
import collections
import io
import json
import os
import subprocess
import tempfile
import threading
import time
import unittest
import zipfile
from unittest import mock

import pc_remote as pr
import test_pc_remote as T
from test_pc_remote import setUpModule, tearDownModule   # noqa: F401 — 昇格していない前提で回す
from test_pc_remote_objfile import _SignedClient, _StubCards

PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
SID = "33333333-3333-4333-8333-333333333333"
LID = "local_" + SID
TS = "2027-01-02T03:00:00.000Z"
SAMPLE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testdata", "preview_sample.zip")


def _unzip(data):
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        return {n: z.read(n).replace(pr.PV_NO_RTC, b"") for n in z.namelist()}   # 束にする時に足す 1 行は QuietTest で見る


def _head(data):
    return json.loads(_unzip(data)["_waai.json"].decode("utf-8"))


def _use(name, inp, tid, cwd=""):
    return {"type": "assistant", "timestamp": TS, "cwd": cwd, "message": {"role": "assistant", "content": [{"type": "tool_use", "id": tid, "name": name, "input": inp}]}}


def _result(tid, text="ok", is_error=False, cwd=""):
    return {"type": "user", "timestamp": TS, "cwd": cwd, "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": tid, "content": [{"type": "text", "text": text}], "is_error": is_error}]}}


def _codex_item(item):
    return {"timestamp": TS, "type": "event_msg", "payload": {"type": "item_completed", "item": item}}


def _objs(rows, preview=True):
    pend, out = {}, []
    for r in rows:
        out += pr.conv_objs(r, pend, preview=preview)
    return out


class _Dirs(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.tmp = os.path.realpath(d.name)
        self.home = os.path.join(self.tmp, "home")
        self.proj = os.path.join(self.home, "work")
        os.makedirs(self.proj)
        self.store = pr.PreviewStore(os.path.join(self.tmp, "previews"))
        self.card = {"lid": LID, "cwd": self.proj}
        orig = pr.log
        self.logs = []
        pr.log = self.logs.append
        self.addCleanup(setattr, pr, "log", orig)

    def mk(self, rel, data=b"x", base=None):
        p = os.path.join(base or self.proj, *rel.split("/"))
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f:
            f.write(data.encode("utf-8") if isinstance(data, str) else data)
        return p

    def d(self, path, rev="t1", **kw):
        return dict({"k": "f", "ms": 1, "path": path, "cwd": self.proj, "mode": "cwd", "rev": rev}, **kw)

    def make(self, d, lid=LID):
        oid = pr.pv_oid(lid, d)
        meta = pr.pv_make(self.store, oid, d, self.card, home=self.home)
        return oid, meta, _unzip(self.store.read(oid))


class NamesAndRefsTest(_Dirs):
    def test_names(self):
        for ok in ("a.css", "img/a-1 (2)@x+y,z=~.png", "画面/見本ー１.html"):
            self.assertTrue(pr.pv_name_ok(ok), ok)
        for bad in ("", "..", "../a", "/a", "a//b", "a\\b", "C:/a", ".ssh/a", "a/.env", "a.", "a ", "a\x01b", "a:b", "（案）.html", "_waai.json", "a" * 201):
            self.assertFalse(pr.pv_name_ok(bad), repr(bad))

    def test_refs(self):
        self.assertEqual(pr.pv_ref("img/a.png?v=1#x", ""), ("in", "img/a.png"))
        self.assertEqual(pr.pv_ref("../img/a%20b.png", "css"), ("in", "img/a b.png"))
        for out in ("../a.png", "../../.ssh/id.png", "%2e%2e/a.png", "/etc/x.css", "data:,x", "file:///c:/x", "C:/x.png", "javascript:alert(1)", "#a", "a\\b.png"):
            self.assertEqual(pr.pv_ref(out, ""), (None, None), out)
        self.assertEqual(pr.pv_ref("//cdn.example/x.js", ""), ("ext", "//cdn.example/x.js"))
        self.assertEqual(pr.pv_css_refs("@import 'a.css'; b{x:url( \"b.png\" )} /* url(no.png) */ c{y:url(c.woff2)}"), ["a.css", "b.png", "c.woff2"])


class BundleTest(_Dirs):
    def _mock(self):
        self.mk("style.css", "@import 'sub/more.css'; body{background:url(img/bg.png)}")
        self.mk("sub/more.css", "i{background:url(../img/two.png)}")
        self.mk("app.js", "document.title='x'")
        self.mk("img/bg.png", PNG)
        self.mk("img/two.png", PNG)
        self.mk("img/logo.png", PNG)
        self.mk("unused.png", PNG)
        self.mk("page2.html", "<img src='img/logo.png'>")
        return self.mk("index.html", "<html><head><title>見本の画面</title><link rel=stylesheet href='style.css'>"
                       "<link rel=stylesheet href='https://fonts.example/x.css'><script src=app.js></script></head>"
                       "<body><a href='page2.html'>次</a><a href='https://example.com/'>外へ</a><img src='https://img.example/a.png'></body></html>")

    def test_collects_only_named_files(self):
        _, meta, files = self.make(self.d(self._mock()))
        self.assertEqual(sorted(files), ["_waai.json", "app.js", "img/bg.png", "img/logo.png", "img/two.png", "index.html",
                                         "page2.html", "style.css", "sub/more.css"])
        head = json.loads(files["_waai.json"].decode("utf-8"))
        self.assertEqual(head, {"v": 1, "title": "見本の画面", "entry": "index.html", "url": "", "ext": 2, "kind": "html"})
        self.assertEqual(meta["title"], "見本の画面")

    def test_quiet_removes_signals_and_keeps_the_doctype_first(self):
        src = (b'<!DOCTYPE html>\n<html lang="ja"><head><meta charset="utf-8"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>'
               b"<LINK href='//x.example' REL='dns-prefetch'><link rel=\"stylesheet\" href=\"a.css\"><link rel=icon href=i.png></head><body>x")
        got = pr.pv_quiet(src)
        self.assertTrue(got.startswith(b'<!DOCTYPE html>\n<html lang="ja"><head>' + pr.PV_NO_RTC + b'<meta charset'), got[:80])
        self.assertNotIn(b"preconnect", got)
        self.assertNotIn(b"dns-prefetch", got.lower())
        self.assertIn(b'<link rel="stylesheet" href="a.css"><link rel=icon href=i.png>', got)
        for raw in (b"", b"<p>", b"\xef\xbb\xbf<!doctype html><p>", b"<!-- a --><!doctype html><title>t</title>"):
            out = pr.pv_quiet(raw)
            self.assertEqual(out.replace(pr.PV_NO_RTC, b""), raw)
            self.assertEqual(out.count(pr.PV_NO_RTC), 1)
            if b"<!doctype" in raw:
                self.assertLess(out.index(b"<!doctype"), out.index(pr.PV_NO_RTC))
        # 控えから作り直しても 1 行のまま
        files = collections.OrderedDict([("index.html", src)])
        data, _ = pr.pv_bundle(files, "index.html", "t", "", "html")
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            self.assertEqual(z.read("index.html").count(pr.PV_NO_RTC), 1)
        self.assertEqual(files["index.html"], src)

    def test_quiet_is_linear_on_hostile_input(self):
        """> の無い <link・閉じない rel を並べただけの字で、サーバーが固まらない（正規表現だと大きさの 2 乗＝400KB で 10 秒かかった）。"""
        n = 2 * 1024 * 1024
        for unit, tail in ((b"<link ", b""), (b"<link ", b">"), (b"rel=a ", b">"), (b"<link rel='a ", b">"), (b"<link rel=\"preconnect", b""),
                           (b"<link rel=preconnect ", b">"), (b" rel \n=", b">"), (b"<!--", b""), (b"<script>import ", b""), (b"from   ", b"")):
            raw = b"<link " + unit * (n // len(unit)) + tail
            t = time.process_time()
            pr.pv_quiet(raw)
            pr.pv_html_refs(b"<script type=module>" + raw)
            pr.pv_js_refs(raw.decode("latin-1"))
            self.assertLess(time.process_time() - t, 3.0, unit)

    def test_quiet_keeps_ordinary_links(self):
        for keep in (b"<link rel=stylesheet href='preconnect.css'>", b"<linkx rel=preconnect>", b"<link href=a data-x='preconnect'>",
                     b"<link rel=stylesheet href=a", b"<link href='//x/rel=preconnect' rel=stylesheet>", b"<link rel=no-preconnect>",
                     b"<script>s='<link '+a;b('rel=preconnect')</script><link rel=icon href=i>", b"<p>&lt;link rel=preconnect&gt;"):
            self.assertEqual(pr._pv_drop_hints(keep), keep)
        for drop in (b"<link rel=preconnect href=//x>", b"<LINK\nREL = 'Preconnect' href=//x>", b"<link href='//x'rel=\"x dns-prefetch\">",
                     b"<link/rel=prerender href=//x />", b"<link href='//x/?rel=x' rel='preconnect'>", b"<link href=//x rel=preconnect>"):
            self.assertEqual(pr._pv_drop_hints(b"a" + drop + b"b" + drop + b"c"), b"abc", drop)
            for gap in (b"<link ", b"<link " + b"x" * 5000):   # 手前に閉じない <link があっても、本物だけを消す
                self.assertEqual(pr._pv_drop_hints(gap + drop + b"c"), gap + b"c", drop)

    def test_script_imports_are_counted_and_collected(self):
        self.mk("util.js", "export const a=1")
        self.mk("app.js", "import {a} from './util.js'; import fs from 'fs'")
        for body, ext in (("<script type=module>import React from \"https://esm.sh/react@18\"; import('https://a.example/b.js')</script>", 2),
                          ("<script type=importmap>{\"imports\":{\"react\":\"https://esm.sh/react\",\"x\":\"./util.js\"},\"scopes\":{\"/\":{\"y\":\"https://b.example/y\"}}}</script>", 2),
                          ("<script>import('https://a.example/b.js'); var s='import x from \"https://no.example\"'</script>", 1),
                          ("<script>const from='https://no.example/'; Array.from('https://no.example/')</script>", 0),
                          ("<script type=importmap>{</script><script type=importmap>[1]</script>", 0)):
            _, meta, files = self.make(self.d(self.mk("m%d.html" % len(body), body + "<script src=app.js></script>")))
            self.assertEqual(json.loads(files["_waai.json"])["ext"], ext, body)
            self.assertIn("util.js", files, "隣の js が読む js も入る")

    def test_long_name_is_refused_by_bytes(self):
        self.assertTrue(pr.pv_name_ok("あ" * 165 + ".html"))
        self.assertFalse(pr.pv_name_ok("あ" * 180 + ".html"), "端末の側は UTF-8 で 512 バイトまで")

    def test_listed_json_with_a_secret_is_left_out(self):
        key = "sk-ant-" + "api03-" + "A1b2C3d4" * 6
        p, ok, bad = self.mk("index.html", "<p>x"), self.mk("ok.json", "{}"), self.mk("data.json", json.dumps({"k": key}))
        d = _objs([_use("mcp__claude-artifacts__publish_files", {"files": [{"as": "index.html", "path": p}, {"as": "ok.json", "path": ok},
                                                                        {"as": "data.json", "path": bad}]}, "s1", self.proj), _result("s1", cwd=self.proj)])[-1]
        _, _, files = self.make(d)
        self.assertEqual(sorted(files), ["_waai.json", "index.html", "ok.json"])

    def test_same_content_gives_same_bytes(self):
        p = self._mock()
        a, _ = pr.pv_bundle(collections.OrderedDict([("index.html", b"<p>")]), "index.html", "t", "", "html")
        b, _ = pr.pv_bundle(collections.OrderedDict([("index.html", b"<p>")]), "index.html", "t", "", "html")
        self.assertEqual(a, b)
        oid, m1, _ = self.make(self.d(p))
        self.assertEqual(self.make(self.d(p, rev="t2"))[1]["digest"], m1["digest"])

    def test_opens_after_source_deleted(self):
        p = self._mock()
        oid, first, files = self.make(self.d(p))
        for n in ("index.html", "style.css", "app.js", "img/bg.png"):
            os.remove(os.path.join(self.proj, *n.split("/")))
        again = pr.pv_make(self.store, oid, self.d(p), self.card, home=self.home)
        self.assertEqual(again["digest"], first["digest"])
        self.assertEqual(_unzip(self.store.read(oid)), files)

    def test_deleted_neighbor_is_kept_from_copy(self):
        p = self._mock()
        oid, _, _ = self.make(self.d(p))
        os.remove(os.path.join(self.proj, "app.js"))
        self.mk("index.html", "<script src=app.js></script><p>v2")
        _, _, files = self.make(self.d(p, rev="t2"))
        self.assertEqual(files["app.js"], b"document.title='x'")
        self.assertIn(b"v2", files["index.html"])

    def test_body_used_only_when_file_is_missing(self):
        p = os.path.join(self.proj, "gone.html")
        _, meta, files = self.make(self.d(p, body="<title>本文から</title>"))
        self.assertEqual(meta["title"], "本文から")
        self.assertIn("本文から".encode("utf-8"), files["gone.html"])
        with self.assertRaises(pr.ObjErr) as e:
            self.make(self.d(os.path.join(self.proj, "none.html")))
        self.assertEqual(e.exception.word, "gone")

    def test_body_does_not_pass_a_denied_place(self):
        for p in (os.path.join(self.home, ".ssh", "a.html"), os.path.join(self.proj, "token.html"), "//server/share/a.html",
                  os.path.join(self.home, ".hidden", "a.html")):
            with self.assertRaises(pr.ObjErr, msg=p) as e:
                self.make(self.d(p, body="<p>"))
            self.assertEqual(e.exception.word, "deny", p)

    def test_bad_names_stay_out(self):
        self.mk("secret.png", PNG, base=self.home)
        self.mk("id.png", PNG, base=os.path.join(self.home, ".ssh"))
        self.mk("credentials.json", "{}")
        self.mk("data.json", '{"password": "hunter2hunter2"}')
        self.mk("ok.json", '{"a": 1}')
        self.mk(".env.js", "x")
        self.mk("tool.py", "x")
        self.mk("id.png", PNG, base=os.path.join(self.proj, ".ssh"))
        out = os.path.join(self.tmp, "outdir")
        self.mk("in.png", PNG, base=out)
        link = os.path.join(self.proj, "link")
        if os.name == "nt":
            import _winapi
            _winapi.CreateJunction(out, link)
        else:
            os.symlink(out, link)
        os.link(self.mk("far.png", PNG, base=out), os.path.join(self.proj, "hard.png"))
        p = self.mk("index.html", "".join("<img src='%s'>" % r for r in (
            "../secret.png", "../.ssh/id.png", "../../.ssh/id.png", "%2e%2e/secret.png", "/secret.png", "credentials.json", "data.json",
            "ok.json", ".env.js", "tool.py", ".ssh/id.png", "link/in.png", "hard.png", "file:///etc/passwd", os.path.join(self.home, "secret.png").replace("\\", "/"))))
        _, _, files = self.make(self.d(p))
        self.assertEqual(sorted(files), ["_waai.json", "index.html", "ok.json"])

    def test_names_outside_the_promise_are_counted_not_packed(self):
        self.mk("ok.png", PNG)
        self.mk("（案）.png", PNG)
        self.mk("a#b.css", "p{}")
        p = self.mk("index.html", "<img src='ok.png'><img src='（案）.png'><img src='%EF%BC%88%E6%A1%88%EF%BC%89.png'><link rel=stylesheet href='a%23b.css'>")
        _, _, files = self.make(self.d(p))
        self.assertEqual(sorted(files), ["_waai.json", "index.html", "ok.png"])
        self.assertEqual(json.loads(files["_waai.json"])["skipped"], 2)
        d = _objs([_use("mcp__claude-artifacts__publish_files", {"files": [{"as": "index.html", "path": p}, {"as": "（案）.png", "path": p}]}, "n1"),
                   _result("n1")])[0]
        _, _, files = self.make(d)
        self.assertEqual(sorted(files), ["_waai.json", "index.html"])
        self.assertEqual(json.loads(files["_waai.json"])["skipped"], 1)

    def test_page_directly_in_home_takes_no_neighbors(self):
        self.mk("a.png", PNG, base=self.home)
        p = self.mk("p.html", "<img src=a.png>", base=self.home)
        _, _, files = self.make(self.d(p))
        self.assertEqual(sorted(files), ["_waai.json", "p.html"])

    def test_limits(self):
        for i in range(6):
            self.mk("%d.js" % i, os.urandom(1000))
        p = self.mk("index.html", "".join("<script src=%d.js></script>" % i for i in range(6)))
        with mock.patch.object(pr, "PV_FILES_MAX", 4):   # _waai.json を含めて 4
            _, _, files = self.make(self.d(p))
        self.assertEqual(len(files), 4)
        self.assertEqual(json.loads(files["_waai.json"])["skipped"], 4)
        with mock.patch.object(pr, "PV_FILE_MAX", 900):
            _, _, files = self.make(self.d(p, rev="t2"), lid="local_one")   # 隣が大きすぎれば入れずに数える
            self.assertEqual(json.loads(files["_waai.json"])["skipped"], 6)
            large = self.mk("large.html", "<p>" + "x" * 1000)
            with self.assertRaises(pr.ObjErr) as e:   # 最初のページが入らなければ big
                self.make(self.d(large, rev="t2"), lid="local_other")
            self.assertEqual(e.exception.word, "big")
        with mock.patch.object(pr, "PV_TOTAL_MAX", 64 * 1024 + 2500):
            _, _, files = self.make(self.d(p, rev="t3"), lid="local_total")
        self.assertEqual(json.loads(files["_waai.json"])["skipped"], 4)
        with mock.patch.object(pr, "PV_ZIP_MAX", 64 * 1024 + 2600):
            oid, _, files = self.make(self.d(p, rev="t4"), lid="local_zip")
        self.assertGreater(json.loads(files["_waai.json"])["skipped"], 0)

    def test_failed_write_leaves_nothing(self):
        st = pr.PreviewStore(os.path.join(self.tmp, "full"))
        meta = {"title": "t", "size": 4, "digest": "d", "revs": []}
        with mock.patch.object(pr.os, "replace", side_effect=OSError(28, "full")), self.assertRaises(OSError):
            st.put("a" * 12, b"zip", meta)
        self.assertEqual(os.listdir(st.root), [])
        for n, age in (("old.tmp", 7200), ("new.tmp", 0)):
            with open(os.path.join(st.root, n), "wb"):
                pass
            os.utime(os.path.join(st.root, n), (time.time() - age,) * 2)
        st.put("a" * 12, b"zip", meta)
        self.assertEqual(sorted(os.listdir(st.root)), ["a" * 12 + ".json", "a" * 12 + ".zip", "new.tmp"])

    def test_store_drops_oldest(self):
        st = pr.PreviewStore(os.path.join(self.tmp, "small"), keep=2)
        for i, oid in enumerate(("a" * 12, "b" * 12, "c" * 12)):
            st.put(oid, b"zip%d" % i, {"title": "t", "size": 4, "digest": "d", "revs": []})
            os.utime(os.path.join(st.root, oid + ".zip"), (1000 + i, 1000 + i))
        self.assertIsNone(st.meta("a" * 12))
        self.assertIsNotNone(st.meta("c" * 12))
        self.assertEqual(sorted(os.listdir(st.root)), ["%s%s" % (o * 12, e) for o in "bc" for e in (".json", ".zip")])


class ClaudeTest(_Dirs):
    URL = "https://claude.ai/artifact/AbCd1234efGH5678ijKL90"

    def test_not_preview_is_unchanged(self):
        p = os.path.join(self.proj, "a.html")
        rows = [_use("Write", {"file_path": p, "content": "<p>"}, "t1", self.proj), _result("t1", cwd=self.proj),
                _use("mcp__claude-artifacts__publish_files", {"files": [{"as": "index.html", "path": p}]}, "t2"), _result("t2", self.URL),
                _use("Write", {"file_path": os.path.join(self.proj, "a.css")}, "t3"), _result("t3"),
                {"type": "assistant", "timestamp": TS, "message": {"content": []}, "pcrFiles": [{"path": p}]}]
        got = _objs(rows, preview=False)
        self.assertEqual(got, [{"k": "f", "ms": got[0]["ms"], "path": p, "cwd": self.proj, "mode": "cwd", "send": False}])

    def test_write_edit_send_and_failure(self):
        p = os.path.join(self.proj, "a.html")
        rows = [_use("Write", {"file_path": p, "content": "<p>1"}, "t1", self.proj), _result("t1"),
                _use("Edit", {"file_path": p}, "t2", self.proj), _result("t2"),
                _use("SendUserFile", {"files": ["a.html"]}, "t3", self.proj), _result("t3"),
                _use("Write", {"file_path": p, "content": "x"}, "t4"), _result("t4", is_error=True),
                _use("Artifact", {"file_path": p}, "t5"), _result("t5", is_error=True),
                _use("Write", {"file_path": os.path.join(self.proj, "a.css")}, "t6", self.proj), _result("t6")]
        got = _objs(rows)
        self.assertEqual([(d["k"], d.get("rev"), d.get("body")) for d in got],
                         [("f", "t1", "<p>1"), ("f", "t2", None), ("f", "t3", None), ("r", None, None)])

    def test_artifact_publish_patch_edit(self):
        html = self.mk("src/page.html", "<title>元</title><link rel=stylesheet href=main.css><p>one")
        css = self.mk("src/main.css", "p{}")
        png = self.mk("other/x.png", PNG)
        rows = [_use("mcp__claude-artifacts__publish_files", {"title": "注文の画面", "files": [
                    {"as": "index.html", "path": html}, {"as": "main.css", "path": css}, {"as": "img/pic.png", "path": png},
                    {"as": "../out.png", "path": png}, {"as": "k.png", "path": os.path.join(self.home, ".ssh", "k.png")}]}, "a1"),
                _result("a1", "Published to " + self.URL + " ok")]
        d = _objs(rows)[0]
        self.assertEqual((d["k"], d["url"], d["key"]), ("a", self.URL, "AbCd1234efGH5678ijKL90"))
        oid, meta, files = self.make(d)
        self.assertEqual(sorted(files), ["_waai.json", "img/pic.png", "index.html", "main.css"])
        self.assertEqual(json.loads(files["_waai.json"])["kind"], "artifact")
        self.assertEqual((meta["title"], meta["url"]), ("注文の画面", self.URL))
        # 一部だけの公開は前の控えに重ねる
        css2 = self.mk("v2.css", "p{color:red}")
        d2 = _objs([_use("mcp__claude-artifacts__publish_files", {"slug": "AbCd1234efGH5678ijKL90", "mode": "patch",
                    "files": [{"as": "main.css", "path": css2}]}, "a2"), _result("a2", self.URL)])[0]
        self.assertEqual(pr.pv_oid(LID, d2), oid)
        _, meta2, files2 = self.make(d2)
        self.assertEqual(files2["main.css"], b"p{color:red}")
        self.assertEqual(files2["index.html"], files["index.html"])
        self.assertEqual(meta2["title"], "注文の画面")
        # 直し（edit_version）は控えに当てる。同じ呼び出しを読み直しても 2 度当てない
        d3 = _objs([_use("mcp__claude-artifacts__edit_version", {"slug": "AbCd1234efGH5678ijKL90", "edits": [{"old_text": "one", "new_text": "one two"}]}, "a3"),
                    _result("a3", self.URL)])[0]
        for _ in range(2):
            _, _, files3 = self.make(d3)
        self.assertEqual(files3["index.html"].count(b"two"), 1)
        # 最初の公開を読み直しても、後の直しは戻らない
        self.assertEqual(self.make(d)[2]["main.css"], b"p{color:red}")
        # 元が全部消えても開ける
        for p in (html, css, png, css2):
            os.remove(p)
        self.assertEqual(self.make(d)[2], files3)

    def test_artifact_single_file_and_publish_version(self):
        html = self.mk("one.html", "<title>一枚</title>")
        d = _objs([_use("Artifact", {"file_path": html, "description": "d"}, "b1"), _result("b1", "https://claude.ai/code/artifact/11112222-3333")])[0]
        _, meta, _ = self.make(d)
        self.assertEqual((meta["kind"], meta["title"], meta["url"]), ("artifact", "一枚", "https://claude.ai/code/artifact/11112222-3333"))
        d2 = _objs([_use("mcp__x-artifacts__publish_version", {"slug": "zzzz9999", "content": "<title>版</title>", "title": "版の画面"}, "b2"),
                    _result("b2", "done")])[0]
        _, meta2, files = self.make(d2)
        self.assertEqual((meta2["title"], files["index.html"]), ("版の画面", "<title>版</title>".encode("utf-8")))

    def test_obj_resolve_default_is_unchanged(self):
        css = self.mk("a.css", "p{}")
        with self.assertRaises(pr.ObjErr):
            pr.obj_resolve(css, [self.proj], "cwd", home=self.home)
        self.assertTrue(pr.obj_resolve(css, [self.proj], "cwd", home=self.home, exts=pr.PV_EXTS))

    def test_heavy_write_line_is_read_only_with_preview(self):
        html = self.mk("big.html", "<p>big")
        jp = os.path.join(self.tmp, "c.jsonl")
        body = "x" * (pr.CONV_LINE_MAX + 100)
        with open(jp, "w", encoding="utf-8", newline="\n") as f:
            for r in (_use("Write", {"file_path": html, "content": body}, "h1", self.proj), _result("h1", cwd=self.proj),
                      _use("Edit", {"file_path": html}, "h2", self.proj), _result("h2", "y" * (pr.CONV_LINE_MAX + 100), cwd=self.proj)):
                f.write(json.dumps(r) + "\n")
        for pv, want in ((False, []), (True, ["h1", "h2"])):
            t = pr.ConvTail(jp)
            t.obj_on, t.pv_on = True, pv
            blocks = t.poll()[1]
            self.assertEqual([b[2].get("rev") for b in blocks if b[0] == "o"], want)


class CodexTest(_Dirs):
    def test_rollout_items(self):
        a, u, png, md = (os.path.join(self.proj, n) for n in ("a.html", "u.html", "p.png", "n.md"))
        changes = {a: {"type": "add", "content": "<p>new"}, u: {"type": "update", "unified_diff": "@@", "move_path": None}, png: {"type": "add", "content": ""},
                   md: {"type": "update", "unified_diff": "@@", "move_path": os.path.join(self.proj, "moved.md")},
                   os.path.join(self.proj, "del.html"): {"type": "delete", "content": ""}, os.path.join(self.proj, "x.py"): {"type": "add", "content": "1"},
                   os.path.join(self.proj, "s.css"): {"type": "add", "content": "1"}}
        got = pr.codex_objs(_codex_item({"type": "FileChange", "id": "c1", "status": "completed", "changes": changes}))
        self.assertEqual([(d["k"], os.path.basename(d["path"]), d.get("body")) for d in got],
                         [("f", "a.html", "<p>new"), ("f", "u.html", None), ("f", "p.png", None), ("f", "moved.md", None), ("r", "s.css", None)])
        img = pr.codex_objs(_codex_item({"type": "Extension", "id": "g", "status": "completed", "savedPath": png}))
        self.assertEqual([(d["k"], d["path"]) for d in img], [("f", png)])
        for bad in ({"type": "FileChange", "status": "failed", "changes": changes}, {"type": "Extension", "status": "failed", "savedPath": png},
                    {"type": "Extension", "status": None, "query": "q"}, {"type": "ImageView", "path": png}):
            self.assertEqual(pr.codex_objs(_codex_item(bad)), [], bad["type"])

    def test_live_records(self):
        h = os.path.join(self.proj, "a.html")
        self.assertEqual(pr.pv_codex_paths({"type": "fileChange", "status": "completed", "changes": [
            {"path": h, "kind": {"type": "add"}}, {"path": "d.html", "kind": {"type": "delete"}},
            {"path": "o.html", "kind": {"type": "update", "move_path": "m.html"}}]}), [h, "m.html"])
        self.assertEqual(pr.pv_codex_paths({"type": "fileChange", "status": "failed", "changes": [{"path": h, "kind": {"type": "add"}}]}), [])
        self.assertEqual(pr.pv_codex_paths({"type": "imageGeneration", "status": "completed", "savedPath": "g.png"}), ["g.png"])
        line = pr.pv_record_line([h, "rel.css", "x.py"], self.proj, "r1")
        o = json.loads(line)
        self.assertEqual(pr.conv_blocks(o), ([], None), "会話の塊にはならない")
        self.assertEqual([(d["k"], d["path"]) for d in _objs([o])], [("f", h), ("r", os.path.join(self.proj, "rel.css"))])
        self.assertEqual(_objs([o], preview=False), [])
        self.assertIsNone(pr.pv_record_line(["x.py"], self.proj, "r"))


class AcpAndAgyTest(_Dirs):
    def test_acp_paths(self):
        tc = {"kind": "edit", "content": [{"type": "diff", "path": "a.html"}, {"type": "content"}], "locations": [{"path": "a.html"}, {"path": "b.css"}]}
        self.assertEqual(pr.pv_acp_paths(tc), ["a.html", "b.css"])
        self.assertEqual(pr.pv_acp_paths({"kind": "read", "locations": [{"path": "read.html"}]}), [], "読んだだけのファイルは拾わない")
        self.assertEqual(pr.pv_acp_paths({"content": [{"type": "diff", "path": "n.html"}]}), ["n.html"])

    def test_agy_tool_written_html(self):
        bdir = os.path.join(self.tmp, "gm", "brain", SID)
        page = self.mk("w.html", "<p>")
        bad = self.mk("fail.html", "<p>")
        wait = self.mk("wait.html", "<p>")
        steps = [{"step_index": 1, "type": "PLANNER_RESPONSE", "status": "DONE", "created_at": TS, "tool_calls": [
                     {"name": "write_file", "args": {"Path": json.dumps(page), "Content": "\"cut"}},
                     {"name": "write_to_file", "args": {"TargetFile": bad}}, {"name": "view_file", "args": {"Path": wait}}]},
                 {"step_index": 2, "type": "GENERIC", "status": "DONE"}, {"step_index": 3, "type": "GENERIC", "status": "ERROR"},
                 {"step_index": 4, "type": "GENERIC", "status": "DONE"},
                 {"step_index": 5, "type": "PLANNER_RESPONSE", "status": "DONE", "tool_calls": [{"name": "edit_file", "args": {"Path": wait}}]}]
        self.mk(".system_generated/logs/transcript.jsonl", "".join(json.dumps(s) + "\n" for s in steps), base=bdir)
        ao = pr.AgyObjs(bdir, clock=lambda: 0.0)
        self.assertEqual(ao.scan(), [], "preview でない接続には今まで通り（brain の直下だけ）")
        ao.pv = True
        ao.reset()
        got = ao.scan()
        self.assertEqual([(d["k"], d["path"], d["step"]) for d in got], [("f", page, 1)])


class ServerTest(_Dirs):
    def setUp(self):
        super().setUp()
        for name, val in (("CONV_LIST_S", 0.05), ("CONV_POLL_S", 0.05), ("_obj_home", lambda: self.home)):
            p = mock.patch.object(pr, name, val)
            p.start()
            self.addCleanup(p.stop)

    def _server(self, card):
        srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": T.KEY, "f7": T.OTHER}, idle=10.0,
                        cards=_StubCards(card), conv_root=os.path.join(self.tmp, "convs"))
        srv.previews = self.store
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.close)
        return srv

    def _client(self, srv, preview, dev="x7pro", key=T.KEY):
        c = _SignedClient(srv.port, key=key, dev=dev)
        self.addCleanup(c.close)
        self.assertTrue(c.send("sessions 11").startswith("ok"))
        if preview:
            self.assertTrue(c.send("preview 1").startswith("ok"))
        self.assertTrue(c.send("watch " + LID).startswith("ok"))
        return c

    def _cos(self, c):
        out = []
        for ln in c.lines:
            if ln.startswith("co "):
                p = ln.split(" ")
                self.assertIn(p[8:-1] if p[5] == "w" else p[8:], ([], ["a"]), ln)
                if p[5] == "w":
                    self.assertRegex(p[-1], r"\A[0-9a-f]{16}\Z", "種類 w の最後の欄＝中身の印")
                out.append((p[4], p[5], int(p[6]), base64.urlsafe_b64decode(p[7] + "=" * (-len(p[7]) % 4)).decode("utf-8")))
        return out

    def _extra(self, c):
        """co の行の名前より後ろの欄（アーティファクトだけ ["a"]・最後の中身の印は除く）。"""
        return [(ln.split(" ")[5], ln.split(" ")[8:-1]) for ln in c.lines if ln.startswith("co ")]

    def _wait(self, c, pred, sec=6.0):
        end = time.time() + sec
        while time.time() < end and not pred():
            c.send("ping")
            time.sleep(0.03)
        self.assertTrue(pred(), "\n".join(x[:80] for x in c.lines[-20:]))

    def _get(self, c, oid):
        del c.lines[:]
        self.assertTrue(c.send("oget %s %s" % (LID, oid)).startswith("ok"))
        self._wait(c, lambda: any(x.startswith(("oend " + oid, "oerr ")) for x in c.lines))
        err = [x for x in c.lines if x.startswith("oerr ")]
        if err:
            return err[0].split(" ")[3], b""
        buf = b""
        for ln in c.lines:
            if ln.startswith("odat " + oid + " "):
                s = ln.split(" ", 3)[3]
                buf += base64.urlsafe_b64decode(s + "=" * (-len(s) % 4))
        put = next(x for x in c.lines if x.startswith("oput ")).split(" ")
        self.assertEqual(int(put[3]), len(buf))
        return put[4], buf

    def _record(self, rows, name="rec.jsonl"):
        p = os.path.join(self.tmp, name)
        with open(p, "w", encoding="utf-8", newline="\n") as f:
            for r in rows:
                f.write((r if isinstance(r, str) else json.dumps(r) + "\n"))
        return p

    def _both(self, card, want_title, want_plain):
        """preview の接続は種類 w を受けて束を取れる。言わない接続は今まで通り（want_plain の種類の並び）。"""
        srv = self._server(card)
        c = self._client(srv, True)
        self._wait(c, lambda: any(k == "w" for _, k, _, _ in self._cos(c)))
        oid, _, size, title = next(x for x in self._cos(c) if x[1] == "w")
        self.assertEqual(title, want_title)
        kind, data = self._get(c, oid)
        self.assertEqual((kind, len(data)), ("w", size))
        self.assertEqual(_head(data)["title"], want_title)
        old = self._client(srv, False, dev="f7", key=T.OTHER)
        self._wait(old, lambda: any(x.startswith("conv ") for x in old.lines))
        for _ in range(15):
            old.send("ping")
            time.sleep(0.03)
        self.assertEqual(sorted(k for _, k, _, _ in self._cos(old)), want_plain)
        self.assertEqual(self._get(old, oid)[0], "deny")
        return srv, oid, data

    def test_caps(self):
        srv = self._server({"lid": LID, "cli": [], "title": "t", "cwd": self.proj, "starred": False, "last": 1, "busy": False})
        self.assertIn("preview", srv.caps(route="tcp").split())
        self.assertNotIn("preview", srv.caps(route="ble").split())
        self.assertEqual(pr.check_args("preview", ["1"]), (True,))
        self.assertEqual(pr.check_args("preview", ["0"]), (False,))
        for bad in ([], ["2"], ["1", "0"]):
            with self.assertRaises(pr.Bad):
                pr.check_args("preview", bad)

    def _card(self, path, **kw):
        return dict({"lid": LID, "title": "t", "cli": [SID], "starred": False, "last": int(time.time() * 1000), "busy": False,
                     "cwd": self.proj, "file": path}, **kw)

    def test_claude_and_open_after_delete(self):
        html = self.mk("mock.html", "<title>注文の見本</title><img src=a.png>")
        png = self.mk("a.png", PNG)
        rec = self._record([_use("Write", {"file_path": html, "content": "<p>"}, "t1", self.proj), _result("t1", cwd=self.proj)])
        _, oid, data = self._both(self._card(rec), "注文の見本", ["h"])
        os.remove(html)
        os.remove(png)
        c = self._client(self._server(self._card(rec)), True)   # サーバーを起こし直した後
        self._wait(c, lambda: any(k == "w" for _, k, _, _ in self._cos(c)))
        self.assertEqual(self._get(c, oid)[1], data)

    def test_artifact_card_has_mark(self):
        html = self.mk("art.html", "<title>公開の見本</title>")
        rec = self._record([_use("Write", {"file_path": html}, "t1", self.proj), _result("t1", cwd=self.proj),
                            _use("mcp__claude-artifacts__publish_files", {"title": "タブ\tと\n改行", "files": [{"as": "index.html", "path": html}]}, "t2", self.proj),
                            _result("t2", ClaudeTest.URL, cwd=self.proj)])
        srv = self._server(self._card(rec))
        c = self._client(srv, True)
        self._wait(c, lambda: len(self._cos(c)) == 2)
        self.assertEqual(self._extra(c), [("w", []), ("w", ["a"])])
        self.assertEqual([x[3] for x in self._cos(c)], ["公開の見本", "タブ と 改行"])
        head = _head(self._get(c, self._cos(c)[1][0])[1])
        self.assertEqual((head["kind"], head["url"]), ("artifact", ClaudeTest.URL))
        old = self._client(srv, False, dev="f7", key=T.OTHER)
        self._wait(old, lambda: bool(self._cos(old)))
        self.assertEqual(self._extra(old), [("h", [])], "言わない接続にアーティファクトは送らない")

    def test_codex_rollout(self):
        html, png = self.mk("c.html", "<title>Codex の見本</title>"), self.mk("gen.png", PNG)
        rec = self._record([_codex_item({"type": "FileChange", "id": "c1", "status": "completed", "changes": {html: {"type": "add", "content": "<p>"}}}),
                            _codex_item({"type": "Extension", "id": "g1", "status": "completed", "savedPath": png})])
        srv, _, _ = self._both(self._card(rec, src="codex"), "Codex の見本", [])
        c = self._client(srv, True)
        self._wait(c, lambda: sorted(k for _, k, _, _ in self._cos(c)) == ["i", "w"])
        self.assertEqual(self._get(c, next(o for o, k, _, _ in self._cos(c) if k == "i"))[1], PNG)

    def test_acp_record(self):
        html = self.mk("q.html", "<title>ACP の見本</title>")
        rec = self._record([pr.agent_line("user", "作って"), pr.pv_record_line([html], self.proj, "x1")])
        self._both(self._card(rec, agent="qwencli"), "ACP の見本", [])

    def test_antigravity(self):
        bdir = os.path.join(self.tmp, "gm", "brain", SID)
        brain = self.mk("art.html", "<title>成果物の見本</title>", base=bdir)
        self.assertTrue(brain)
        steps = [{"step_index": 0, "type": "USER_INPUT", "source": "USER_EXPLICIT", "content": "作って", "created_at": TS}]
        tp = self.mk(".system_generated/logs/transcript.jsonl", "".join(json.dumps(s) + "\n" for s in steps), base=bdir)
        self._both(self._card(tp, src="gemini"), "成果物の見本", ["h"])

    def test_asset_written_after_page_updates_card(self):
        html = self.mk("late.html", "<title>後から</title><link rel=stylesheet href=late.css>")
        rows = [_use("Write", {"file_path": html}, "t1", self.proj), _result("t1", cwd=self.proj)]
        rec = self._record(rows)
        c = self._client(self._server(self._card(rec)), True)
        self._wait(c, lambda: len(self._cos(c)) == 1)
        css = self.mk("late.css", "p{}")
        with open(rec, "a", encoding="utf-8", newline="\n") as f:
            for r in (_use("Write", {"file_path": css}, "t2", self.proj), _result("t2", cwd=self.proj)):
                f.write(json.dumps(r) + "\n")
        self._wait(c, lambda: len(self._cos(c)) == 2)
        first, second = self._cos(c)
        self.assertEqual(first[0], second[0])
        self.assertIn("late.css", _unzip(self._get(c, second[0])[1]))

    def test_slow_build_keeps_order_then_goes_last(self):
        html = self.mk("s.html", "<title>遅い</title>")
        rec = self._record([pr.agent_line("user", "前"), _use("Write", {"file_path": html}, "t1", self.proj), _result("t1", cwd=self.proj),
                            pr.agent_line("assistant", "後")])
        real = pr.pv_make

        def slow(*a, **kw):
            time.sleep(0.4)
            return real(*a, **kw)
        with mock.patch.object(pr, "pv_make", slow):
            c = self._client(self._server(self._card(rec)), True)
            self._wait(c, lambda: self._cos(c) and any(" a " in x for x in c.lines if x.startswith("cb ")))
            order = [x.split(" ")[0] + (x.split(" ")[3] if x.startswith("cb ") else "") for x in c.lines if x.startswith(("cb ", "co "))]
            self.assertEqual(order, ["cbu", "cbt", "co", "cba"], "少し遅いだけなら順番を保つ")
            with mock.patch.object(pr, "PV_WAIT_S", 0.05):
                c2 = self._client(self._server(self._card(rec)), True)
                self._wait(c2, lambda: bool(self._cos(c2)))
                order = [x.split(" ")[0] + (x.split(" ")[3] if x.startswith("cb ") else "") for x in c2.lines if x.startswith(("cb ", "co "))]
                self.assertEqual(order, ["cbu", "cbt", "cba", "co"], "待ちきれない時は後ろへ")

    def test_log_has_no_names_or_titles(self):
        html = self.mk("hidden-name.html", "<title>題の秘密</title>")
        rec = self._record([_use("Write", {"file_path": html}, "t1", self.proj), _result("t1", cwd=self.proj),
                            _use("Write", {"file_path": os.path.join(self.home, ".ssh", "nm.html"), "content": "x"}, "t2"), _result("t2")])
        c = self._client(self._server(self._card(rec)), True)
        self._wait(c, lambda: bool(self._cos(c)) and any("プレビュー" in x for x in self.logs))
        text = "\n".join(self.logs)
        for word in ("hidden-name", "題の秘密", "nm.html", self.proj):
            self.assertNotIn(word, text)


class SampleTest(unittest.TestCase):
    def test_sample_bundle(self):
        """スマホ・PC 版の人が試す見本の束（css・js・画像・外の部品 1 つ）。"""
        with open(SAMPLE, "rb") as f:
            files = _unzip(f.read())
        self.assertTrue(all(n == "_waai.json" or pr.pv_name_ok(n) for n in files), "フォルダだけの項目・約束の外の名前は無い")
        self.assertEqual(sorted(files), ["_waai.json", "app.js", "img/mark.png", "index.html", "style.css"])
        head = json.loads(files.pop("_waai.json").decode("utf-8"))
        self.assertEqual((head["v"], head["entry"], head["ext"], head["kind"], head["url"]), (1, "index.html", 1, "html", ""))
        data, skipped = pr.pv_bundle(collections.OrderedDict(files), "index.html", head["title"], "", "html")
        self.assertEqual((_unzip(data)["_waai.json"], skipped), (pr.json.dumps(head, ensure_ascii=False).encode("utf-8"), 0))


if __name__ == "__main__":
    unittest.main()
