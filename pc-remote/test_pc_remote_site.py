# -*- coding: utf-8 -*-
"""公開のビルドの道: 入れ先の site.json（pcr_site）・覚えた網だけの LAN・防火壁・入れる時の問い・置き場の権限・
「鍵と記録も消す」・更新の断り・版のファイル（publish.sh は test_pc_remote_publish.py）。

防火壁は PowerShell の命令を偽の関数に差し替えて打つ（本物の規則には触らない）。網・Slack・配布サーバーへはつながない。
手元で（pc-remote の中で）: python -m unittest test_pc_remote_site
"""
import contextlib
import hashlib
import io
import json
import os
import re
import socket
import ssl
import subprocess
import sys
import tempfile
import time
import threading
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import pc_remote as pr  # noqa: E402
import pcr_defaults as pd  # noqa: E402
import pcr_install  # noqa: E402
import pcr_site  # noqa: E402
import setup_pc  # noqa: E402

WIN = sys.platform == "win32"
HOST = "http://192.168.1.10:8791"
GOOD = {"update_hosts": [HOST, "http://100.64.0.9:8791"], "usage_urls": [HOST + "/usage"],
        "slack": {"script": "~/notify/send.py", "hook": "~/notify/hook", "to": "room-1"},
        "lan_names": {"192.168.1.0/24": "家", "10.1.2.0/24": "仕事場"}}
MAC = "00-A0-DE-00-00-01"


BOXES = []   # 画面の知らせ・問い（本物のウィンドウは出さない）


def setUpModule():
    global _NO_BOX
    _NO_BOX = mock.patch.object(pcr_install, "_box", lambda text, flags, timeout_s: BOXES.append(text) or 0)
    _NO_BOX.start()


def tearDownModule():
    _NO_BOX.stop()


def done(cmd, **kw):
    return subprocess.CompletedProcess(cmd, 0, "" if kw.get("text") else b"", "" if kw.get("text") else b"")


def recorder():
    calls = []

    def run(cmd, **kw):
        calls.append(" ".join(str(c) for c in cmd))
        return done(cmd, **kw)
    return calls, run


def installed(pf):
    """入れた所の形（<pf>/pc-remote/pc-remote.exe）を作って道を返す。"""
    exe = os.path.join(pf, "pc-remote", "pc-remote.exe")
    os.makedirs(os.path.dirname(exe), exist_ok=True)
    open(exe, "wb").close()
    return exe


@contextlib.contextmanager
def receiver_folder(sid="S-1-5-21-1-2-3-1001"):
    """サーバーを動かす利用者のホームを一時の所に見せる → (ホーム, 置き場)。"""
    with tempfile.TemporaryDirectory() as prof, mock.patch.object(pcr_install, "profile_dir", lambda s: prof if s == sid else None), \
            mock.patch.object(pcr_install, "account_sid", lambda name: sid):
        yield prof, os.path.join(prof, ".waai")


def net(ip, name="office", category="Private", gwmac=MAC, alias="Wi-Fi"):
    return {"alias": alias, "ip": [ip], "name": name, "category": category, "gw": ip.rsplit(".", 1)[0] + ".1", "gwmac": gwmac}


def probe_runner(ifaces):
    return lambda cmd, timeout=15, input=None: (0, json.dumps(ifaces))


def mark(prefix, name="office"):
    return {"prefix": prefix, "profile": name, "gw_mac": MAC}


@contextlib.contextmanager
def public_home(cfg=None):
    """この過程を公開のビルドの形（組み込みの LAN なし）にし、置き場を一時の所へ。"""
    with tempfile.TemporaryDirectory() as d, \
            mock.patch.object(pd, "FLAVOR", "public"), mock.patch.object(pd, "LAN_NETS", ()), mock.patch.object(pd, "SITE_LAN_NAMES", {}), \
            mock.patch.object(pr, "WIFI_PREFIXES", ()), mock.patch.object(pr, "WIFI_PREFIX", ""), \
            mock.patch.dict(os.environ, {"PC_REMOTE_HOME": d}):
        pr._LAN_CACHE[0] = None
        if cfg is not None:
            write_cfg(d, cfg)
        try:
            yield d
        finally:
            pr._LAN_CACHE[0] = None


def write_cfg(home, cfg):
    with open(os.path.join(home, "config.json"), "w", encoding="utf-8") as f:
        json.dump(cfg, f)


def in_process(code, flavor="public", site=None, raw_site=None, cfg=None, files=()):
    """別の過程で pc_remote を読み込んで code を打つ（組み方と site.json は読み込みの時に決まる）。最後の行の JSON を返す。"""
    with tempfile.TemporaryDirectory() as d:
        home = os.path.join(d, "home")
        os.makedirs(os.path.join(home, ".waai"))
        for rel in files:
            p = os.path.join(home, *rel.split("/"))
            os.makedirs(os.path.dirname(p), exist_ok=True)
            open(p, "w").close()
        env = dict(os.environ, TACT_FLAVOR=flavor, USERPROFILE=home, HOME=home, PC_REMOTE_HOME=os.path.join(home, ".waai"),
                   PYTHONIOENCODING="utf-8", PYTHONDONTWRITEBYTECODE="1")
        env.pop(pcr_site.ENV, None)
        if cfg is not None:
            write_cfg(os.path.join(home, ".waai"), cfg)
        if site is not None:
            raw_site = json.dumps(site, ensure_ascii=False).encode("utf-8")
        if raw_site is not None:
            env[pcr_site.ENV] = os.path.join(d, "site.json")
            with open(env[pcr_site.ENV], "wb") as f:
                f.write(raw_site)
        head = "import json, os, sys\nimport pc_remote as pr, pcr_defaults as pd, pcr_update as up\n"
        r = subprocess.run([sys.executable, "-c", head + code], cwd=HERE, env=env, capture_output=True, timeout=120)
        if r.returncode != 0:
            raise AssertionError(r.stderr.decode("utf-8", "replace")[-1500:])
        return json.loads(r.stdout.decode("utf-8").strip().splitlines()[-1])


class SiteFileTest(unittest.TestCase):
    def test_where_it_is_read(self):
        exe = os.path.join("X:\\" if WIN else "/x", "pc-remote", "pc-remote.exe")
        env = {pcr_site.ENV: "elsewhere.json"}
        self.assertEqual(pcr_site.site_path(True, env, exe), os.path.join(os.path.dirname(os.path.abspath(exe)), "site.json"), "固めた exe は環境変数を見ない")
        self.assertEqual(pcr_site.site_path(False, env), "elsewhere.json")
        self.assertIsNone(pcr_site.site_path(False, {}))
        self.assertIsNone(pcr_site.site_path(False, {pcr_site.ENV: ""}))

    def test_missing_is_silent(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(pcr_site.load(os.path.join(d, "none.json")), pcr_site.empty())
        with mock.patch.dict(os.environ):
            os.environ.pop(pcr_site.ENV, None)
            self.assertEqual(pcr_site.load(), pcr_site.empty())

    def test_good_values_and_bom(self):
        got = pcr_site.parse(b"\xef\xbb\xbf" + json.dumps(GOOD, ensure_ascii=False).encode("utf-8"))
        self.assertEqual(got["update_hosts"], tuple(GOOD["update_hosts"]))
        self.assertEqual(got["usage_urls"], (HOST + "/usage",))
        self.assertEqual(got["slack"], GOOD["slack"])
        self.assertEqual(got["lan_names"], {"192.168.1.": "家", "10.1.2.": "仕事場"})
        self.assertEqual(got["warnings"], [])
        py = dict(GOOD["slack"], python=sys.executable)
        self.assertEqual(pcr_site.parse(json.dumps({"slack": py}).encode())["slack"], py)

    def test_unreadable_file_turns_everything_off(self):
        big = json.dumps(dict(GOOD, pad="x" * pcr_site.MAX_BYTES)).encode()
        for raw in (b"{", b"[]", b"\xff\xfe\x00", big, b'"x"', b"[" * 60000):
            got = pcr_site.parse(raw)
            self.assertEqual(dict(got, warnings=[]), pcr_site.empty(), raw[:20])
            self.assertEqual(len(got["warnings"]), 1)
        with tempfile.TemporaryDirectory() as d:
            got = pcr_site.load(d)   # 道がフォルダ＝読めない
            self.assertEqual(len(got["warnings"]), 1)

    def test_bad_item_turns_off_only_that_item(self):
        bad = {
            "update_hosts": [
                "x", [HOST + "/"], [HOST + "/app"], ["https://192.168.1.10:8791"], ["http://192.168.1.10"], ["http://192.168.1.10:0"],
                ["http://192.168.1.10:65536"], ["http://example.com:80"], ["http://8.8.8.8:80"], ["http://127.0.0.1:80"], ["http://169.254.0.1:80"],
                ["http://100.128.0.1:80"], ["http://172.32.0.1:80"], ["http://10.0.0.01:80"], ["http://a@192.168.1.10:80"], [HOST, 5], [HOST] * 5, [HOST + "\n"]],
            "usage_urls": [[HOST], [HOST + "/usage/"], [HOST + "/usage?x=1"], ["http://8.8.8.8:80/usage"], "x", [HOST + "/usage"] * 5],
            "slack": ["x", {}, {"script": "~/a.py", "hook": "~/h"}, dict(GOOD["slack"], script="C:/a.py"), dict(GOOD["slack"], script="~/../a.py"),
                      dict(GOOD["slack"], hook="~/a/..\\b"), dict(GOOD["slack"], hook="~/"), dict(GOOD["slack"], to="A B"), dict(GOOD["slack"], to=""),
                      dict(GOOD["slack"], python="python"), dict(GOOD["slack"], python="\\\\host\\share\\python.exe"), dict(GOOD["slack"], python=5)],
            "lan_names": [[], {"192.168.1.0/16": "a"}, {"192.168.1.5/24": "a"}, {"8.8.8.0/24": "a"}, {"100.64.0.0/24": "a"}, {"192.168.1.0": "a"},
                          {"192.168.1.0/24": ""}, {"192.168.1.0/24": "x" * 17}, {"192.168.1.0/24": "a\nb"}, {"192.168.1.0/24": 5},
                          {"192.168.1.0/24": "a", ".0/24": "b"}],
        }
        clean = pcr_site.parse(json.dumps(GOOD).encode())
        for key, values in bad.items():
            for v in values:
                got = pcr_site.parse(json.dumps(dict(GOOD, **{key: v})).encode())
                self.assertEqual(got[key], pcr_site.empty()[key], (key, v))
                self.assertEqual(len(got["warnings"]), 1, (key, v))
                self.assertIn(key, got["warnings"][0])
                self.assertNotIn("8791", got["warnings"][0], "値は出さない")
                for other in bad:
                    if other != key:
                        self.assertEqual(got[other], clean[other], (key, v, other))

    def test_private_prefix(self):
        for good in ("192.168.1.", "10.0.0.", "172.16.0.", "172.31.255."):
            self.assertTrue(pcr_site.private_prefix(good), good)
        for bad in ("", ".", "1", "1.", "192.", "192.168.", "192.168.1", "8.8.8.", "172.32.0.", "100.64.0.", "0.0.0.", "127.0.0.", "10.0.0.0.",
                    "10.0.01.", None, 10, ["10.0.0."]):
            self.assertFalse(pcr_site.private_prefix(bad), repr(bad))


OFF = ("class O:\n def __call__(self, url, timeout=0):\n  seen.append(url); raise OSError\n"
       "seen = []\n"
       "pr.running_installed = lambda: True\n"
       "up.time.sleep = lambda s: None\n"
       "class S: pass\n"
       "res = up.fetch_latest(opener=O())\n"
       "started = up.start(S()) is not None if not pd.UPDATE_BASES else True\n"
       "n = pr.Notifier(pr.load_config())\n"
       "paths = n.slack_paths()\n"
       "print(json.dumps(dict(bases=up.BASES, usage=pr.USAGE_URLS, probe=pr.UsageSource().urls, slack=pd.SLACK, can=n.can_slack(),"
       " script=os.path.relpath(paths[1], os.path.expanduser('~')).replace(os.sep, '/') if paths else None, py=paths[0] if paths else None,"
       " to=pd.SLACK_TO, seen=seen, why=res[1], started=started, warn=pd.SITE_WARNINGS, lan=pr.wifi_prefixes(), usb=pr.USB_NEW_VERSION,"
       " name=pr.site_name('192.168.1.'), names=pr.site_names_text(), flavor=pd.FLAVOR)))\n")


class PublicProcessTest(unittest.TestCase):
    def test_without_site_json_everything_is_off(self):
        j = in_process(OFF)
        self.assertEqual((j["flavor"], j["bases"], j["usage"], j["probe"], j["slack"], j["can"], j["script"], j["to"]),
                         ("public", [], [], [], False, False, None, ""))
        self.assertEqual((j["seen"], j["started"], j["warn"], j["lan"]), ([], False, [], []))
        self.assertIn("設定されていません", j["why"])
        self.assertEqual((j["usb"], j["name"], j["names"]), (1, "網", "網"))

    def test_with_site_json_the_values_reach_every_user(self):
        j = in_process(OFF, site=GOOD, files=("notify/send.py", "notify/hook"))
        self.assertEqual(j["bases"], GOOD["update_hosts"])
        self.assertEqual((j["usage"], j["probe"]), (GOOD["usage_urls"], GOOD["usage_urls"]))
        self.assertEqual((j["slack"], j["can"], j["script"], j["to"]), (True, True, "notify/send.py", "room-1"))
        self.assertTrue(j["seen"] and all(u.startswith(tuple(GOOD["update_hosts"])) for u in j["seen"]), j["seen"])
        self.assertIn("io.github.kobaaiapps.waai.pcremote/latest", j["seen"][0])
        self.assertEqual((j["lan"], j["name"], j["names"]), ([], "家", "家・仕事場"), "lan_names は名前だけ＝LAN の範囲を足さない")

    def test_broken_item_only(self):
        j = in_process(OFF, site=dict(GOOD, update_hosts=["http://8.8.8.8:1"]), files=("notify/send.py", "notify/hook"))
        self.assertEqual((j["bases"], j["seen"], j["usage"], j["slack"]), ([], [], GOOD["usage_urls"], True))
        self.assertEqual(len(j["warn"]), 1)
        j = in_process(OFF, raw_site=b"{")
        self.assertEqual((j["bases"], j["usage"], j["slack"], len(j["warn"])), ([], [], False, 1))

    def test_config_notify_cannot_redirect_the_script(self):
        cfg = {"notify": {"slack_notify": sys.executable, "python": "C:/other/python.exe"}}
        j = in_process(OFF, cfg=cfg)
        self.assertEqual((j["script"], j["can"]), (None, False), "site.json が無ければ config では開かない")
        j = in_process(OFF, site=GOOD, cfg=cfg, files=("notify/send.py", "notify/hook"))
        self.assertEqual(j["script"], "notify/send.py")
        self.assertNotEqual(j["py"], "C:/other/python.exe")
        j = in_process(OFF, site=dict(GOOD, slack=dict(GOOD["slack"], python=sys.executable)), cfg=cfg, files=("notify/send.py", "notify/hook"))
        self.assertEqual(j["py"], sys.executable)

    def test_own_flavor_ignores_site_json(self):
        if not os.path.isfile(pd.private_path(HERE)):
            self.skipTest("自分用の値が無い（公開の写し）")
        code = "print(json.dumps(dict(f=pd.FLAVOR, hit=list(up.BASES)[:1] == ['%s'], warn=pd.SITE_WARNINGS)))" % HOST
        j = in_process(code, flavor="own", site=GOOD)
        self.assertEqual((j["f"], j["hit"], j["warn"]), ("own", False, []))

    def test_update_refuses_bad_signature_other_package_and_old_version(self):
        import test_pcr_install as ti
        if not ti.openssl() or not os.path.isfile(ti.TEST_KEY):
            self.skipTest("openssl か試験の鍵が無い")
        code = """
import io, base64, release_keys, test_pcr_install as ti
release_keys.KEYS.clear(); release_keys.KEYS[7] = ti.modulus(ti.TEST_KEY)
def latest(ver, pkg=up.PKG, signed_pkg=up.PKG, size=10, sent_size=None):
    code = up.version_code(ver)
    sig = ti.sign(ti.TEST_KEY, up.signed_text(code, ver, "ab" * 32, size, pkg=signed_pkg))
    raw = json.dumps(dict(package=pkg, version_code=code, version_name=ver, sha256="ab" * 32, size=sent_size or size,
                          sig="7:" + base64.b64encode(sig).decode())).encode()
    info, why = up.fetch_latest(opener=lambda url, timeout=0: io.BytesIO(raw))
    return info is not None
major = int(pr.VERSION.split(".")[0])
new = "%d.0.0" % (major + 1)
print(json.dumps(dict(pkg=up.PKG, ok=latest(new), size=latest(new, sent_size=11), signed_for_other=latest(new, signed_pkg="example.other.pkg"),
                      named_other=latest(new, pkg="example.other.pkg", signed_pkg="example.other.pkg"), same=latest(pr.VERSION), old=latest("0.9.0"))))
"""
        j = in_process(code, site=GOOD)
        self.assertEqual(j, dict(pkg="io.github.kobaaiapps.waai.pcremote", ok=True, size=False, signed_for_other=False,
                                 named_other=False, same=False, old=False))


class SlackLoweredTest(unittest.TestCase):
    """公開のビルドの管理者のサーバーは、利用者の書ける所の台本を普段の権限に落として起こす。"""

    def test_elevated_public_receiver_lowers_the_script(self):
        calls = []

        def low(argv, **kw):
            calls.append(argv)
            return subprocess.CompletedProcess(argv, 0)
        with mock.patch.object(pd, "FLAVOR", "public"), mock.patch.object(pd, "SLACK", True), mock.patch.object(pd, "SLACK_TO", "room-1"), \
                mock.patch.object(pr, "IS_WIN", True), mock.patch.object(pr, "self_elevated", lambda: True), \
                mock.patch.object(pr.Notifier, "slack_paths", return_value=("py.exe", "send.py")), \
                mock.patch.object(pr, "_lowered_capture", low), mock.patch("subprocess.run", side_effect=AssertionError("昇格のまま起こした")):
            pr.Notifier({}, pc="PC")._send_slack("ok", "t", "x")
            self.assertEqual(calls[0][:4], ["py.exe", "send.py", "--to", "room-1"])
            with mock.patch.object(pr, "_lowered_capture", side_effect=pr.TermSpawnError("none", "x")):
                with self.assertRaises(OSError):
                    pr.Notifier({}, pc="PC")._send_slack("ok", "t", "x")


class LanTest(unittest.TestCase):
    """公開のビルド: 覚えた網だけ通す。"""

    def server_accepts(self, ip):
        fake = type("S", (), {"keys": lambda self: {}})()
        return pr.Server._wifi_peer_ok(fake, ip)

    def test_nothing_remembered_means_nothing_allowed(self):
        with public_home():
            self.assertEqual(pr.wifi_prefixes(), ())
            for ip in ("192.168.1.5", "10.0.0.5", "8.8.8.8", "127.0.0.1"):
                self.assertFalse(pr.lan_peer(ip), ip)
                self.assertFalse(self.server_accepts(ip), ip)
            self.assertIsNone(pr.wifi_choice([net("192.168.1.9")], {"profile": "office", "gw_mac": MAC})[0])
            self.assertIsNone(pr.wifi_pick([net("192.168.1.9")], [{"profile": "office", "gw_mac": MAC}])[0])
            self.assertIsNone(pr.pc_wifi_addr(probe_runner([net("192.168.1.9")])))

    def test_broken_marks_never_open(self):
        for prefix in ("", "1", "192.", "192.168.", "8.8.8.", "100.64.0.", None, 5, ["10.0.0."], {"a": 1}):
            m = dict(mark("x"), prefix=prefix)
            with public_home({"wifi": m, "wifi_more": [m]}):
                self.assertEqual(pr.wifi_prefixes(), (), repr(prefix))
                self.assertFalse(pr.lan_peer("192.168.1.5"), repr(prefix))
                if isinstance(prefix, str):
                    self.assertIsNone(pr.wifi_choice([net("192.168.1.9")], m)[0], repr(prefix))
        for m in ({"prefix": "192.168.1."}, {"prefix": "192.168.1.", "profile": "office"}, {"prefix": "192.168.1.", "gw_mac": MAC}):
            with public_home({"wifi": m}):
                self.assertFalse(pr.lan_peer("192.168.1.5"), m)

    def test_remembered_network_only_and_changes_are_seen(self):
        with public_home({"wifi": mark("192.168.1.")}) as d:
            self.assertTrue(pr.lan_peer("192.168.1.5"))
            self.assertTrue(self.server_accepts("192.168.1.5"))
            self.assertFalse(pr.lan_peer("192.168.2.5"))
            self.assertEqual(pr.wifi_pick([net("192.168.1.9")], pr.cfg_marks(pr.load_config()))[:2], ("192.168.1.9", "ok"))
            self.assertIsNone(pr.wifi_pick([net("192.168.1.9", category="Public")], pr.cfg_marks(pr.load_config()))[0])
            write_cfg(d, {"wifi": mark("192.168.1."), "wifi_more": [mark("10.1.2.", "home")]})
            self.assertEqual(pr.wifi_prefixes(), ("192.168.1.", "10.1.2."))
            self.assertTrue(pr.lan_peer("10.1.2.7"))
            write_cfg(d, {})
            self.assertFalse(pr.lan_peer("192.168.1.5"))

    def test_wifi_here_remembers_the_private_network(self):
        with public_home() as d:
            cfg = os.path.join(d, "config.json")
            out = []
            ts = net("100.64.0.3", alias="Tailscale", category="Public", gwmac="")
            virtual = net("172.16.5.1", name="virtual", gwmac="")
            pr.wifi_here(True, runner=probe_runner([ts, virtual, net("192.168.1.9")]), out=out.append)
            with open(cfg, encoding="utf-8") as f:
                self.assertEqual(json.load(f)["wifi"], {"prefix": "192.168.1.", "profile": "office", "gw_mac": MAC})
            self.assertTrue(any("setup_pc.py --firewall-only" in s for s in out), out)
            pr.wifi_here(True, runner=probe_runner([net("10.1.2.9", name="home")]), out=out.append)
            self.assertEqual(pr.wifi_prefixes(), ("192.168.1.", "10.1.2."))

    def test_wifi_here_refuses(self):
        two = [net("192.168.1.9"), net("10.1.2.9", name="wired", alias="Ethernet")]
        with public_home() as d:
            cfg = os.path.join(d, "config.json")
            with self.assertRaises(SystemExit) as cm:
                pr.wifi_here(True, runner=probe_runner(two), out=lambda s: None)
            self.assertIn("192.168.1.", str(cm.exception))
            self.assertIn("10.1.2.", str(cm.exception))
            for ifaces in ([net("192.168.1.9", category="Public")], [net("192.168.1.9", name="")], [net("192.168.1.9", gwmac="")],
                           [net("8.8.8.8")], []):
                with self.assertRaises(SystemExit, msg=ifaces):
                    pr.wifi_here(True, runner=probe_runner(ifaces), out=lambda s: None)
            for prefix in ("8.8.8.", "192.168.", "1"):
                with self.assertRaises(SystemExit, msg=prefix):
                    pr.wifi_here(True, runner=probe_runner(two), prefix=prefix, out=lambda s: None)
            self.assertFalse(os.path.exists(cfg))
            pr.wifi_here(True, runner=probe_runner(two), prefix="10.1.2.", out=lambda s: None)
            self.assertEqual(pr.wifi_prefixes(), ("10.1.2.",))

    def test_command_line_accepts_any_private_prefix(self):
        with public_home(), mock.patch.object(pr, "probe", return_value=[net("192.168.1.9")]), mock.patch("sys.stdout", io.StringIO()):
            pr.main(["wifi-here", "--save", "--prefix", "192.168.1."])
            self.assertEqual(pr.wifi_prefixes(), ("192.168.1.",))


FAKES = r"""
if ((Get-Command New-NetFirewallRule).CommandType -ne 'Function') { exit 9 }
"""
STUBS = r"""
$exe = 'C:\Program Files\pc-remote\pc-remote.exe'
$global:rules = [ordered]@{
  'pc-remote Wi-Fi' = @{ a = 'old-wide'; p = $exe; d = 'Inbound' }
  'pc-remote Tailscale' = @{ a = 'old'; p = $exe; d = 'Inbound' }
  'prompt allow' = @{ a = 'Any'; p = $exe.ToLower(); d = 'Inbound' }
  'prompt block' = @{ a = 'Any'; p = $exe; d = 'Inbound' }
  'ours outbound' = @{ a = 'Any'; p = $exe; d = 'Outbound' }
  'another app' = @{ a = 'Any'; p = 'C:\Program Files\other\app.exe'; d = 'Inbound' }
}
function row($n) { [pscustomobject]@{ DisplayName = $n; Direction = $global:rules[$n].d } }
function Get-NetAdapter { param($Name, $ErrorAction) $true }
function New-NetFirewallRule { param($DisplayName, $Direction, $Protocol, $LocalPort, $RemoteAddress, $Program, $Action, $Profile, $InterfaceAlias)
  $global:rules[$DisplayName] = @{ a = ($RemoteAddress -join ','); p = $Program; d = $Direction } }
function Get-NetFirewallApplicationFilter { param($Program, $ErrorAction) [pscustomobject]@{ Filter = $Program } }
function Get-NetFirewallRule { param($DisplayName, $ErrorAction)
  process { if ($_) { $f = $_.Filter; @($global:rules.Keys) | Where-Object { $global:rules[$_].p -eq $f } | ForEach-Object { row $_ } }
            else { @($global:rules.Keys) | Where-Object { $_ -like $DisplayName } | ForEach-Object { row $_ } } } }
function Remove-NetFirewallRule { param($DisplayName, $ErrorAction)
  process { $n = if ($DisplayName) { $DisplayName } elseif ($_) { $_.DisplayName }; if ($n) { $global:rules.Remove($n) } } }
function Set-NetFirewallRule { param($DisplayName, $NewDisplayName)
  $global:rules[$NewDisplayName] = $global:rules[$DisplayName]; $global:rules.Remove($DisplayName) }
"""
OTHERS_LEFT = {"ours outbound": "Any", "another app": "Any"}   # よその規則と受信でない物は残る


@unittest.skipUnless(WIN, "Windows の防火壁")
class FirewallTest(unittest.TestCase):
    def run_script(self):
        with mock.patch.object(pr, "program_files", return_value=r"C:\Program Files"):
            script = setup_pc.firewall_script(r"C:\Program Files\pc-remote\pc-remote.exe")
        whole = STUBS + FAKES + script + "\n$global:rules.Keys | ForEach-Object { 'left:' + $_ + '=' + $global:rules[$_].a }\n"
        r = subprocess.run([pr.sys_exe("powershell"), "-NoProfile", "-NonInteractive", "-Command", whole], capture_output=True, text=True,
                           encoding="utf-8", errors="replace", timeout=120, creationflags=0x08000000)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stderr.strip(), "")
        left = dict(line[5:].split("=", 1) for line in r.stdout.splitlines() if line.startswith("left:"))
        return script, r.stdout, left

    def test_no_network_removes_the_old_lan_rule(self):
        with public_home():
            script, out, left = self.run_script()
        self.assertEqual(left, dict(OTHERS_LEFT, **{"Wa-Ai Tailscale": "100.64.0.0/10"}), "前の版の名前の規則も残さない")
        self.assertNotIn("-Profile Private", script)
        said = setup_pc.describe_firewall(out)
        self.assertIn("登録したネットワークが無い", said)
        self.assertIn("他の規則を 2 本消した", said)

    def test_only_remembered_networks(self):
        with public_home({"wifi": mark("192.168.1."), "wifi_more": [mark("10.1.2.", "home")]}):
            _, out, left = self.run_script()
        self.assertEqual(left.pop("Wa-Ai Wi-Fi"), "192.168.1.0/24,10.1.2.0/24")
        self.assertEqual(left, dict(OTHERS_LEFT, **{"Wa-Ai Tailscale": "100.64.0.0/10"}))
        self.assertNotIn("skip-lan", out)

    def test_own_build_and_python_do_not_remove_other_rules(self):
        with mock.patch.object(pr, "program_files", return_value=r"C:\Program Files"):
            with mock.patch.object(pd, "FLAVOR", "own"):
                s = setup_pc.firewall_script(r"C:\Program Files\pc-remote\pc-remote.exe")
                self.assertNotIn("ApplicationFilter", s)
                self.assertNotIn("PSModulePath", s)
            with public_home():
                s = setup_pc.firewall_script(r"C:\py\pythonw.exe")   # ほかの python のアプリの規則まで消さない
                self.assertNotIn("ApplicationFilter", s)


class InstallNetworkTest(unittest.TestCase):
    """入れる時: 画面があれば今の網を使うか聞く・無人は聞かない。"""

    def setup_once(self, home, pf, ask, ifaces, said=None):
        exe = installed(pf)
        calls, run = recorder()
        outs = []
        with mock.patch.object(pr, "program_files", return_value=pf), mock.patch("setup_pc.is_admin", return_value=True), \
                mock.patch.object(pr, "build_screencap", return_value="sc"), mock.patch.object(pr, "build_chooser", return_value="ch"):
            rc = pcr_install.setup(run, outs.append, exe=exe, user="PC\\u", wait=lambda: True, ask=ask, net_runner=probe_runner(ifaces),
                                   say=None if said is None else said.append)
        self.assertEqual(rc, 0, outs)
        return next(c for c in calls if "New-NetFirewallRule" in c), outs

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_yes_remembers_and_opens_the_firewall(self):
        asked, said = [], []
        with public_home() as home, tempfile.TemporaryDirectory() as pf:
            fw, _ = self.setup_once(home, pf, lambda name: asked.append(name) or True, [net("192.168.1.9")], said)
            self.assertEqual((asked, said), (["office"], []))
            self.assertIn("-RemoteAddress 192.168.1.0/24 ", fw)
            self.assertEqual(pr.wifi_prefixes(), ("192.168.1.",))
            self.assertTrue(os.path.isfile(os.path.join(home, "cert.pem")), "起こす前に証明書を作る")
            self.setup_once(home, pf, lambda name: self.fail("覚えた網がある時は聞かない"), [net("10.1.2.9")], said)

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_no_and_silent(self):
        for ask in (lambda n: False, None):
            said = []
            with public_home() as home, tempfile.TemporaryDirectory() as pf:
                fw, outs = self.setup_once(home, pf, ask, [net("192.168.1.9")], said)
                self.assertNotIn("-Profile Private", fw)
                self.assertEqual((pr.wifi_prefixes(), said), ((), []))
                self.assertFalse(os.path.exists(os.path.join(home, "config.json")))
                self.assertTrue(any("wifi-here --save" in s for s in outs), outs)

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_public_network_is_explained_on_screen_only_with_a_screen(self):
        ifaces = [net("192.168.1.9", category="Public")]
        said = []
        with public_home() as home, tempfile.TemporaryDirectory() as pf:
            self.setup_once(home, pf, lambda n: self.fail("パブリックは聞かない"), ifaces, said)
            self.assertEqual(len(said), 1, said)
            self.assertIn("パブリック", said[0])
            self.assertIn("プライベート ネットワーク", said[0])
            self.assertEqual(pr.wifi_prefixes(), ())
            said = []
            self.setup_once(home, pf, None, ifaces, said)
            self.assertEqual(said, [], "無人の時は出さない")

    def test_command_words(self):
        got = []
        with mock.patch.object(pcr_install, "setup", lambda runner, out, ask=None: got.append(ask) or 0), \
                mock.patch.object(pcr_install, "unsetup", lambda runner, out, purge=False: got.append(purge) or 0), \
                mock.patch.object(pcr_install, "firewall", lambda runner, out: got.append("fw") or 0), \
                mock.patch.object(pcr_install, "use_network", lambda runner, out: got.append("use") or 0):
            for argv in (["setup"], ["setup", "--ask-network"], ["unsetup"], ["unsetup", "--purge"], ["firewall"], ["use-network"]):
                pcr_install.main(argv, out=lambda s: None)
        self.assertEqual(got, [None, pcr_install.ask_network, False, True, "fw", "use"])
        with mock.patch("pc_remote.safe_console"), mock.patch.object(pcr_install, "main", return_value=7):
            import pcr_entry
            self.assertEqual((pcr_entry.run(["firewall"]), pcr_entry.run(["use-network"])), (7, 7))

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_firewall_command(self):
        with public_home({"wifi": mark("192.168.1.")}), tempfile.TemporaryDirectory() as pf:
            installed(pf)
            calls, run = recorder()
            outs = []
            with mock.patch.object(pr, "program_files", return_value=pf), mock.patch("setup_pc.is_admin", return_value=True), \
                    mock.patch.object(pcr_install, "_task_user", return_value="PC\\u"):
                self.assertEqual(pcr_install.firewall(run, outs.append), 0, outs)
            self.assertIn("-RemoteAddress 192.168.1.0/24 ", calls[-1])
            with mock.patch.object(pr, "program_files", return_value=pf), mock.patch("setup_pc.is_admin", return_value=False):
                self.assertEqual(pcr_install.firewall(run, outs.append), 2)


def sddl(path):
    """path の DACL を SDDL の字で。"""
    import ctypes
    from ctypes import wintypes as w
    a, k = ctypes.WinDLL("advapi32"), ctypes.WinDLL("kernel32")
    a.GetNamedSecurityInfoW.argtypes = [w.LPCWSTR, ctypes.c_int, w.DWORD] + [ctypes.c_void_p] * 5
    a.ConvertSecurityDescriptorToStringSecurityDescriptorW.argtypes = [ctypes.c_void_p, w.DWORD, w.DWORD, ctypes.c_void_p, ctypes.c_void_p]
    k.LocalFree.argtypes = [ctypes.c_void_p]
    sd, text = ctypes.c_void_p(), ctypes.c_void_p()
    assert a.GetNamedSecurityInfoW(path, 1, 4, None, None, None, None, ctypes.byref(sd)) == 0
    assert a.ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, 1, 4, ctypes.byref(text), None)
    s = ctypes.wstring_at(text)
    k.LocalFree(text)
    k.LocalFree(sd)
    return s


def aces(path):
    return re.findall(r"\(([^)]*)\)", sddl(path))


@unittest.skipUnless(WIN, "Windows の権限")
class DataDirRightsTest(unittest.TestCase):
    def me(self):
        name = subprocess.run([pr.sys_exe("whoami")], capture_output=True, text=True, creationflags=0x08000000).stdout.strip()
        sid = pcr_install.account_sid(name)
        self.assertTrue(sid and sid.startswith("S-1-"), name)
        return name, sid

    def test_accounts(self):
        name, sid = self.me()
        self.assertEqual(pcr_install.account_sid(sid), sid)
        for bad in ("BUILTIN\\Users", "PC\\no-such-user-x", "", None, "S-1-1-0"):
            self.assertIsNone(pcr_install.account_sid(bad), bad)
        self.assertTrue(os.path.isdir(pcr_install.profile_dir(sid)))
        self.assertIsNone(pcr_install.profile_dir("S-1-5-21-1-2-3-4"))

    def test_only_owner_system_admins_and_links_are_not_followed(self):
        import _winapi
        _, sid = self.me()
        with receiver_folder(sid) as (d, root):
            outside = os.path.join(d, "outside")
            os.makedirs(os.path.join(root, "agents", "deep"))
            os.makedirs(outside)
            for p in (os.path.join(root, "keys.json"), os.path.join(root, "agents", "deep", "a.json"), os.path.join(outside, "other.txt")):
                with open(p, "w") as f:
                    f.write("x")
            _winapi.CreateJunction(outside, os.path.join(root, "link"))
            os.link(os.path.join(outside, "other.txt"), os.path.join(root, "hard.txt"))
            before = [sddl(outside), sddl(os.path.join(outside, "other.txt"))]
            try:
                self.assertEqual(pcr_install.restrict_tree(root, sid), 2, "ジャンクションとハードリンクは触らない")
                self.assertEqual([sddl(outside), sddl(os.path.join(outside, "other.txt"))], before)
                for p in (root, os.path.join(root, "keys.json"), os.path.join(root, "agents"), os.path.join(root, "agents", "deep", "a.json")):
                    self.assertTrue(sddl(p).startswith("D:P"), sddl(p))
                    self.assertEqual(len(aces(p)), 4, sddl(p))
                    self.assertEqual({a.rsplit(";", 1)[1] for a in aces(p)} & {"SY", "BA", "OW"}, {"SY", "BA", "OW"}, sddl(p))
                    self.assertEqual([a.split(";")[2] for a in aces(p) if a.endswith(";OW")], ["RC"], "持ち主の権利は読むだけ")
                new = os.path.join(root, "settings.json")   # PC 版（普段の権限の本人）が後から作って読み書きする
                with open(new, "w") as f:
                    f.write("a")
                with open(new, "a") as f:
                    f.write("b")
                with open(new) as f:
                    self.assertEqual(f.read(), "ab")
                self.assertEqual(len(aces(new)), 4, sddl(new))
                pr._write_json({"k": 1}, os.path.join(root, "keys.json"))
            finally:
                os.rmdir(os.path.join(root, "link"))

    def test_only_the_users_own_data_folder(self):
        import _winapi
        _, sid = self.me()
        with receiver_folder(sid) as (d, root):
            other = os.path.join(d, "other")
            os.makedirs(other)
            before = sddl(other)
            for bad in (other, d, os.path.join(d, ".waai-inbox")):
                with self.assertRaises(OSError, msg=bad):
                    pcr_install.restrict_tree(bad, sid)
            _winapi.CreateJunction(other, root)   # 置き場がよそを指している
            try:
                with self.assertRaises(OSError):
                    pcr_install.restrict_tree(root, sid)
            finally:
                os.rmdir(root)
            self.assertEqual(sddl(other), before)

    def test_setup_fails_without_keys_when_the_folder_points_elsewhere(self):
        name, sid = self.me()
        with public_home() as elsewhere, receiver_folder(sid), tempfile.TemporaryDirectory() as pf:
            exe = installed(pf)
            calls, run = recorder()
            outs = []
            with mock.patch.object(pr, "program_files", return_value=pf), mock.patch("setup_pc.is_admin", return_value=True):
                rc = pcr_install.setup(run, outs.append, exe=exe, user=name, wait=lambda: self.fail("受け口は起こさない"),
                                       ask=lambda n: self.fail("聞かない"), net_runner=probe_runner([net("192.168.1.9")]))
            self.assertEqual(rc, 1, outs)
            self.assertEqual(files_in(elsewhere), [], "鍵も証明書も作らない")
            self.assertFalse([c for c in calls if "New-NetFirewallRule" in c or "/create" in c])
            self.assertTrue(any("鍵と証明書は作らずに中止" in s for s in outs), outs)
            self.assertIn("/enable", calls[-1])

    def test_secure_data_dir_reports_failure_in_one_line(self):
        name, sid = self.me()
        with receiver_folder(sid) as (_, root), mock.patch.dict(os.environ, {"PC_REMOTE_HOME": root}):
            outs = []
            self.assertTrue(pcr_install.secure_data_dir(name, outs.append), outs)
            self.assertEqual((outs, len(aces(pr.home()))), ([], 4))
            with mock.patch.object(pcr_install, "account_sid", return_value=None):
                self.assertFalse(pcr_install.secure_data_dir("PC\\no-such-user-x", outs.append))
            with mock.patch.object(pcr_install, "restrict_tree", side_effect=OSError("x")):
                self.assertFalse(pcr_install.secure_data_dir(name, outs.append))
            self.assertEqual(len(outs), 2)

    def test_another_admin_uses_the_receiver_users_folder(self):
        with public_home(), receiver_folder() as (_, root):
            os.environ.pop("PC_REMOTE_HOME")
            with pcr_install.user_home("PC\\other"):
                self.assertEqual(pr.home(), root)
            self.assertEqual(pr._HOME_FOR, [])
            self.assertNotIn("PC_REMOTE_HOME", os.environ)
        with mock.patch.object(pd, "FLAVOR", "own"), mock.patch.object(pcr_install, "account_sid", side_effect=AssertionError("見た")):
            with pcr_install.user_home("PC\\other"):
                pass


PC_APP = ("settings.json", "pcs.json", "drafts.json", "read.json", "panes.json", "presets.json", "queue.json", "update-tried.txt",
          "skins/mine.toml", "fonts/a.ttf")
RECEIVER = ("keys.json", "keys.json.12.34.tmp", "config.json", "cert.pem", "cert-key.pem", "pc-remote.log", "pc-remote.log.2", "install.log",
            "projects.json", "projects.json.pending", "aliases.json.bad-20260101-000000", "chooser.exe.new", "agents/threads.json",
            "usage-probe/x", "hookperm.key", "choices.json", "choices.seq", "replies.json", "replies.sids", "codex-queue.json", "codex-queue-gone.json")


def make(home, rels):
    for rel in rels:
        p = os.path.join(home, *rel.split("/"))
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w") as f:
            f.write("x")


def files_in(home):
    return sorted(os.path.relpath(os.path.join(r, n), home).replace(os.sep, "/") for r, _, ns in os.walk(home) for n in ns)


class PurgeTest(unittest.TestCase):
    """「鍵と記録も消す」はサーバーが作る物だけ。"""

    SID = "S-1-5-21-1-2-3-1001"

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_pc_app_files_stay(self):
        with receiver_folder(self.SID) as (_, home):
            make(home, PC_APP + RECEIVER)
            pcr_install.purge_data(home, self.SID, self.fail)
            self.assertEqual(files_in(home), sorted(PC_APP))
            self.assertFalse(os.path.exists(os.path.join(home, "agents")))

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_folder_goes_when_only_receiver_files(self):
        with receiver_folder(self.SID) as (_, home):
            make(home, RECEIVER)
            pcr_install.purge_data(home, self.SID, self.fail)
            self.assertFalse(os.path.exists(home))

    def test_only_the_users_own_data_folder(self):
        with receiver_folder(self.SID) as (prof, _):
            other = os.path.join(prof, "elsewhere")
            make(other, RECEIVER)
            said = []
            for sid in (self.SID, None, "S-1-5-21-9-9-9-9999"):
                pcr_install.purge_data(other, sid, said.append)
            self.assertEqual(files_in(other), sorted(RECEIVER))
            self.assertEqual(len(said), 3, said)

    @unittest.skipUnless(WIN, "ジャンクション")
    def test_links_are_not_followed(self):
        import _winapi
        with receiver_folder(self.SID) as (prof, home):
            outside = os.path.join(prof, "outside")
            make(outside, ("keep.txt", "keys.json"))
            os.makedirs(home)
            _winapi.CreateJunction(outside, os.path.join(home, "agents"))
            try:
                pcr_install.purge_data(home, self.SID, lambda s: None)
                self.assertEqual(files_in(outside), ["keep.txt", "keys.json"])
            finally:
                os.rmdir(os.path.join(home, "agents"))
            os.rmdir(home) if os.path.isdir(home) else None
            _winapi.CreateJunction(outside, home)   # 置き場そのものがよそを指す
            try:
                pcr_install.purge_data(home, self.SID, lambda s: None)
                self.assertEqual(files_in(outside), ["keep.txt", "keys.json"])
            finally:
                os.rmdir(home)

    def unsetup(self, argv):
        calls, run = recorder()
        with mock.patch.object(pcr_install, "_task_user", return_value="PC\\u"), mock.patch("sys.stdout", io.StringIO()):
            self.assertEqual(pcr_install.main(argv, runner=run), 0)

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_uninstall_purges_only_in_public_build(self):
        with public_home(), receiver_folder(self.SID) as (_, home), mock.patch.dict(os.environ, {"PC_REMOTE_HOME": home}):
            make(home, PC_APP + RECEIVER)
            self.unsetup(["unsetup"])
            self.assertIn("keys.json", files_in(home))
            self.unsetup(["unsetup", "--purge"])
            self.assertEqual(files_in(home), sorted(PC_APP))
            self.unsetup(["unsetup"])
            self.assertEqual(files_in(home), sorted(PC_APP), "消した後の外しで記録を作り直さない")
        with tempfile.TemporaryDirectory() as d, mock.patch.dict(os.environ, {"PC_REMOTE_HOME": d}), mock.patch.object(pd, "FLAVOR", "own"):
            make(d, RECEIVER)
            self.unsetup(["unsetup", "--purge"])
            self.assertIn("keys.json", files_in(d))

    def test_list_covers_the_names_the_receiver_uses(self):
        """置き場に作る物を足したら PURGE_FILES／PURGE_DIRS にも足す。"""
        names = set()
        for mod in ("pc_remote.py", "pcr_install.py", "pcr_update.py"):
            with open(os.path.join(HERE, mod), encoding="utf-8") as f:
                src = f.read()
            for base in (r"(?:pr\.)?home\(\)", r"os\.path\.dirname\((?:kpath or key_path\(\)|replies\._paths\(\)\[0\]|config_path\(\)|self\.root)\)"):
                names.update(re.findall(r"os\.path\.join\(%s, \"([^\"]+)\"" % base, src))
        names.discard(".codex")   # Codex のホームを見に行くだけ（作らない）
        self.assertGreater(len(names), 20)
        self.assertEqual(sorted(names - set(pcr_install.PURGE_FILES) - set(pcr_install.PURGE_DIRS)), [])


@unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（入れた exe の道・Claude の設定の置き場）")
class UninstallHookTest(unittest.TestCase):
    """アンインストール: 利用者の Claude の settings.json から、消える exe を指す許可のフックだけを外す。本物の設定には触らない（全部一時の置き場）。"""

    SID = "S-1-5-21-1-2-3-1001"

    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.pf = os.path.join(d.name, "Program Files")
        self.prof = os.path.join(d.name, "home")
        os.makedirs(os.path.join(self.prof, ".claude"))
        self.path = os.path.join(self.prof, ".claude", "settings.json")
        self.inside = os.path.join(self.pf, "pc-remote")
        for p in (mock.patch.object(pr, "program_files", return_value=self.pf), mock.patch.object(pcr_install, "profile_dir", lambda s: self.prof),
                  mock.patch.object(pcr_install, "account_sid", lambda n: self.SID), mock.patch.object(pcr_install, "_task_user", return_value="PC\\u"),
                  mock.patch.dict(os.environ)):
            p.start()
            self.addCleanup(p.stop)
        os.environ.pop("CLAUDE_CONFIG_DIR", None)
        self.boxes = []
        box = mock.patch.object(pcr_install, "show_box", lambda text, timeout_s=300: self.boxes.append((text, timeout_s)))
        box.start()
        self.addCleanup(box.stop)

    def hook(self, command, *args):
        return {"type": "command", "command": command, "args": list(args), "timeout": 5}

    def settings(self):
        ours = self.hook(os.path.join(self.inside, "pc-remote-cmd.exe"), "hookperm", "--global")
        self.other = self.hook("C:\\tools\\other.exe", "hookperm", "--global")   # 同じ引数でもほかの道具の物は残す
        self.dev = self.hook("C:\\py\\python.exe", "C:\\src\\pc_remote.py", "hookperm", "--global")   # 台本から動かす物は残す
        self.alone = self.hook("C:\\orca\\hook.cmd")
        return {"model": "x", "env": {"A": "1"}, "hooks": {
            "PermissionRequest": [{"matcher": "*", "hooks": [ours, self.alone]}, {"matcher": "*", "hooks": [ours]},
                                  {"matcher": "Bash", "hooks": [self.other, self.dev]}],
            "Stop": [{"hooks": [self.alone]}]}}

    def write(self, text):
        with open(self.path, "w", encoding="utf-8") as f:
            f.write(text)

    def read(self):
        with open(self.path, "rb") as f:
            return f.read()

    def unsetup(self, frozen=True):
        calls, run = recorder()
        outs = []
        with mock.patch.object(pr, "FROZEN", frozen):
            self.assertEqual(pcr_install.unsetup(run, outs.append), 0)
        return outs

    def baks(self):
        return [n for n in os.listdir(os.path.dirname(self.path)) if n.endswith(".bak")]

    def test_only_our_hook_is_removed(self):
        self.write(json.dumps(self.settings(), indent=8))   # 元の方が長い＝切り詰めないと後ろに残る
        before = self.read()
        outs = self.unsetup()
        got = json.loads(self.read())
        self.assertEqual(got, {"model": "x", "env": {"A": "1"}, "hooks": {
            "PermissionRequest": [{"matcher": "*", "hooks": [self.alone]}, {"matcher": "Bash", "hooks": [self.other, self.dev]}],
            "Stop": [{"hooks": [self.alone]}]}})
        self.assertEqual(len(self.baks()), 1)
        with open(os.path.join(os.path.dirname(self.path), self.baks()[0]), "rb") as f:
            self.assertEqual(f.read(), before, "控えは元のまま")
        self.assertEqual(self.boxes, [])
        self.assertTrue([x for x in outs if "フックを外しました" in x])
        self.unsetup()
        self.assertEqual(len(self.baks()), 1, "2 回目は何も書かない")

    def test_a_broken_file_is_left_alone_and_told(self):
        self.write('{"hooks": {"PermissionRequest": [ "hookperm" ')
        before = self.read()
        self.unsetup()
        self.assertEqual((self.read(), self.baks()), (before, []))
        self.assertEqual(len(self.boxes), 1)
        self.assertIn(self.path, self.boxes[0][0])
        self.write("{broken")   # こちらのフックが無ければ知らせない
        del self.boxes[:]
        self.unsetup()
        self.assertEqual(self.boxes, [])

    def test_no_file_and_the_development_build(self):
        self.unsetup()
        self.assertFalse(os.path.exists(self.path), "無ければ作らない")
        self.write(json.dumps(self.settings()))
        before = self.read()
        self.unsetup(frozen=False)
        self.assertEqual(self.read(), before, "固めていない受け口（開発の台）は設定に触らない")


class AdbFolderTest(unittest.TestCase):
    """adb のサーバーは起こした側の作業フォルダを握り続ける＝サーバーの入れた所で起こさない。"""

    def cwd_of(self, exe):
        got = {}

        def fake(cmd, **kw):
            got.update(kw)
            return subprocess.CompletedProcess(cmd, 0, "", "")
        with mock.patch.object(pr.subprocess, "run", fake):
            pr.run([exe, "devices"])
        return got["cwd"]

    def test_adb_starts_outside_the_working_folder(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(self.cwd_of(os.path.join(d, "adb.exe")), d)
        for exe in ("adb", os.path.join(d, "gone", "adb.exe")):
            self.assertEqual(self.cwd_of(exe), tempfile.gettempdir())


class VersionFileTest(unittest.TestCase):
    def test_file_shape(self):
        with tempfile.TemporaryDirectory() as t:
            here = os.path.join(t, "pc-remote")
            with self.assertRaises(ValueError):
                pd.read_public_version(here)
            os.makedirs(os.path.join(t, "tact-public"))
            p = os.path.join(t, "tact-public", "version.properties")
            for body, want in (("# x\r\nname=2.3.4\r\nandroid_code=9\r\n", "2.3.4"), ("\ufeffname=1.0.1\n", "1.0.1")):
                with open(p, "w", encoding="utf-8", newline="") as f:
                    f.write(body)
                self.assertEqual(pd.read_public_version(here), want)
            for body in ("name=1.0\n", "name=v1.0.0\n", "android_code=1\n", "name=1.0.0;x\n"):
                with open(p, "w", encoding="utf-8") as f:
                    f.write(body)
                with self.assertRaises(ValueError, msg=body):
                    pd.read_public_version(here)

    def test_frozen_uses_the_baked_value(self):
        fake = type(sys)("pcr_defaults_private")
        fake.PUBLIC_VERSION = "7.8.9"
        with mock.patch.dict(sys.modules, {"pcr_defaults_private": fake}):
            self.assertEqual(pd._public_version("public", frozen=True), "7.8.9")
        with mock.patch.dict(sys.modules, {"pcr_defaults_private": None}):
            with self.assertRaises(RuntimeError):
                pd._public_version("public", frozen=True)
            self.assertEqual(pd._public_version("own", frozen=True), "")

    def test_build_writes_it(self):
        import installer.gen_defaults as gen
        with tempfile.TemporaryDirectory() as t, mock.patch("sys.stdout", io.StringIO()):
            self.assertEqual(gen.main([t], {"TACT_FLAVOR": "public"}), 0)
            ns = {}
            with open(os.path.join(t, "pcr_defaults_private.py"), encoding="utf-8") as f:
                exec(compile(f.read(), "gen", "exec"), ns)
        self.assertEqual(ns["PUBLIC_VERSION"], pd.read_public_version())


INSIDE_WORDS = ("受け口", "防火壁", "網", "窓")   # 公開の画面に出さない内向きの言葉
OUTWARD = ("PC_REMOTE_HOME", "PC_REMOTE_INBOX", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "LOCALAPPDATA", "APPDATA")


def plain_words(test, text):
    for w in INSIDE_WORDS:
        test.assertNotIn(w, text)


@unittest.skipUnless(WIN, "固めた Windows の受け口の道")
class EnvLockedTest(unittest.TestCase):
    """ビルドした公開のビルド（管理者で動く）は、置き場と道を環境変数で替えられない。"""

    @contextlib.contextmanager
    def frozen(self):
        sid = pr.token_sid()
        with public_home(), tempfile.TemporaryDirectory() as prof, tempfile.TemporaryDirectory() as outside, \
                mock.patch.object(pr, "FROZEN", True), mock.patch.object(pr, "profile_dir", lambda s: prof if s == sid else None), \
                mock.patch.dict(pr._PROFILE, clear=True), mock.patch.object(pcr_install, "profile_dir", lambda s: prof if s == sid else None), \
                mock.patch.object(pcr_install, "account_sid", lambda name: sid), \
                mock.patch.dict(os.environ, {k: os.path.join(outside, k) for k in OUTWARD}):
            yield prof, outside

    def test_token_sid_is_this_user(self):
        name = subprocess.run([pr.sys_exe("whoami")], capture_output=True, text=True, creationflags=0x08000000).stdout.strip()
        self.assertEqual(pr.token_sid(), pcr_install.account_sid(name))
        self.assertTrue(os.path.isdir(pr.profile_dir(pr.token_sid())))

    def test_paths_ignore_the_environment(self):
        with self.frozen() as (prof, _):
            self.assertEqual(pr.home(), os.path.join(prof, ".waai"))
            self.assertEqual(pr.inbox_root(), os.path.join(prof, ".waai-inbox"))
            self.assertEqual(pr.config_path(), os.path.join(prof, ".waai", "config.json"))
            self.assertEqual(pr.Notifier._in_home("~/notify/send.py"), os.path.join(prof, "notify", "send.py"))
            py = os.path.join(prof, "AppData", "Local", "Python", "pythoncore-3.14-64", "python.exe")
            os.makedirs(os.path.dirname(py))
            open(py, "w").close()
            sn = os.path.join(prof, "notify", "send.py")
            os.makedirs(os.path.dirname(sn))
            open(sn, "w").close()
            with mock.patch.object(pd, "SLACK_SCRIPT", "~/notify/send.py"), mock.patch.object(pd, "SLACK_PYTHON", ""):
                self.assertEqual(pr.Notifier({}).slack_paths(), (py, sn))

    def test_no_profile_means_no_fallback(self):
        with public_home(), mock.patch.object(pr, "FROZEN", True), mock.patch.object(pr, "profile_dir", lambda s: None), \
                mock.patch.dict(pr._PROFILE, clear=True):
            with self.assertRaises(OSError):
                pr.home()

    def test_setup_firewall_and_purge_stay_in_the_users_folder(self):
        with self.frozen() as (prof, outside), tempfile.TemporaryDirectory() as pf:
            exe = installed(pf)
            home = os.path.join(prof, ".waai")
            calls, run = recorder()
            outs = []
            with mock.patch.object(pr, "program_files", return_value=pf), mock.patch("setup_pc.is_admin", return_value=True), \
                    mock.patch.object(pr, "build_screencap", return_value="sc"), mock.patch.object(pr, "build_chooser", return_value="ch"), \
                    mock.patch("sys.stdout", io.StringIO()):
                self.assertEqual(pcr_install.setup(run, outs.append, exe=exe, user="PC\\u", wait=lambda: True), 0, outs)
                self.assertTrue(os.path.isfile(os.path.join(home, "cert.pem")), outs)
                self.assertFalse([s for s in outs if "権限" in s or "証明書を作れません" in s], outs)
                write_cfg(home, {"wifi": mark("192.168.1.")})
                self.assertEqual(pcr_install.main(["firewall"], runner=run), 0)
                self.assertIn("-RemoteAddress 192.168.1.0/24 ", calls[-1])
                self.assertEqual(pcr_install.main(["unsetup", "--purge"], runner=run), 0)
            self.assertFalse(os.path.exists(home))
            self.assertEqual(os.listdir(outside), [], "環境変数の指す所には何も作らない")


class OpenSslEnvTest(unittest.TestCase):
    """ビルドした公開のビルドは、環境変数の OpenSSL の設定を読まない（追加の DLL を読み込ませない）。"""

    def test_environment_config_is_ignored(self):
        with tempfile.TemporaryDirectory() as d:
            cnf = os.path.join(d, "x.cnf")
            with open(cnf, "w") as f:   # 既定の部品を読まない設定＝効けば TLS が作れない
                f.write("openssl_conf = a\n[a]\nproviders = p\n[p]\nnull = n\n[n]\nactivate = 1\n")
            code = ("import os, subprocess, sys\nimport pcr_defaults, pcr_entry\nsys.frozen = %s\npcr_entry._lock_env()\n"
                    "import hashlib, ssl\nssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)\nhashlib.sha256(b'x')\n"
                    "print(os.environ.get('OPENSSL_CONF'))\nprint(os.environ.get('SSLKEYLOGFILE'), flush=True)\n"
                    "subprocess.run([sys.executable, '-I', '-c', 'import os; print(os.environ.get(\"OPENSSL_CONF\"))'])\n")
            env = dict(os.environ, TACT_FLAVOR="public", OPENSSL_CONF=cnf, SSLKEYLOGFILE=os.path.join(d, "keys.log"), PYTHONDONTWRITEBYTECODE="1")
            run = lambda frozen: subprocess.run([sys.executable, "-c", code % frozen], cwd=HERE, env=env, capture_output=True, timeout=120)
            self.assertNotEqual(run(False).returncode, 0, "固めていない時は今まで通り（この試験の物差し）")
            r = run(True)
            self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace")[-800:])
            self.assertEqual(r.stdout.decode("utf-8").splitlines(), [cnf, "None", cnf], "値は戻して子へ渡す・鍵の書き出し先は消したまま")


class CertTest(unittest.TestCase):
    """公開のビルド: Git の openssl なしで、今までと同じ形の証明書を作る。"""

    def handshake(self, cert, key):
        ls = socket.socket()
        ls.bind(("127.0.0.1", 0))
        ls.listen(1)
        ls.settimeout(20)

        def serve():
            conn, _ = ls.accept()
            with pr.server_ctx(cert, key).wrap_socket(conn, server_side=True) as s:
                s.sendall(b"ok")
        t = threading.Thread(target=serve, daemon=True)
        t.start()
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        ctx.check_hostname, ctx.verify_mode = False, ssl.CERT_NONE
        with socket.create_connection(ls.getsockname(), timeout=20) as raw, ctx.wrap_socket(raw) as s:
            got = (hashlib.sha256(s.getpeercert(True)).hexdigest(), s.version(), s.recv(2))
        t.join(20)
        ls.close()
        return got

    @unittest.skipUnless(WIN, "同梱の libcrypto で作るのは Windows")
    def test_made_with_the_bundled_openssl(self):
        with public_home(), mock.patch.object(pr, "openssl_path", side_effect=AssertionError("PATH の openssl を探した")):
            pin = pr.ensure_cert()
            cert, key = pr.cert_paths()
            info = ssl._ssl._test_decode_cert(cert)
            self.assertEqual((info["version"], info["subject"], info["issuer"]),
                             (3, ((("commonName", "pc-remote"),),), ((("commonName", "pc-remote"),),)))
            self.assertEqual(ssl.cert_time_to_seconds(info["notAfter"]) - ssl.cert_time_to_seconds(info["notBefore"]), 3650 * 86400)
            with open(key, encoding="ascii") as f:
                self.assertEqual(f.readline().split(), ["-----BEGIN", "PRIVATE", "KEY-----"])   # PKCS#8（暗号なし）の見出し
            self.assertEqual(self.handshake(cert, key), (pin, "TLSv1.3", b"ok"))
            self.assertEqual(pr.ensure_cert(), pin, "あれば作り直さない")
            import test_pcr_install as ti
            if ti.openssl():
                text = subprocess.run([ti.openssl(), "x509", "-in", cert, "-noout", "-text"], capture_output=True, text=True,
                                      creationflags=0x08000000).stdout
                for word in ("prime256v1", "ecdsa-with-SHA256", "CA:TRUE"):
                    self.assertIn(word, text)


@unittest.skipUnless(WIN, "入れる手順は Windows")
class EmptyFolderToListeningTest(unittest.TestCase):
    """空の置き場から setup → 本物のサーバー（別の口・一時の置き場）が待つ所まで。"""

    def test_setup_then_serve(self):
        with public_home(), tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as box:
            home, pf, fake = (os.path.join(box, n) for n in ("data", "PF", "fake"))
            os.makedirs(fake)
            with socket.socket() as s:
                s.bind(("127.0.0.1", 0))
                port = s.getsockname()[1]
            log = os.path.join(box, "serve.log")
            procs = []

            def start_receiver():
                write_cfg(home, {"conv": False, "priority": False})   # この台の AI の道具には触らない
                system32 = pr.system_dir()
                env = {"SystemRoot": os.path.dirname(system32), "PATH": system32, "TEMP": box, "TMP": box, "USERPROFILE": fake, "HOME": fake,
                       "APPDATA": fake, "LOCALAPPDATA": fake, "PC_REMOTE_HOME": home, "PC_REMOTE_INBOX": os.path.join(box, "inbox"),
                       "TACT_FLAVOR": "public", "PYTHONDONTWRITEBYTECODE": "1", "PYTHONIOENCODING": "utf-8"}
                with open(log, "wb") as f:
                    procs.append(subprocess.Popen([sys.executable, os.path.join(HERE, "pc_remote.py"), "serve", "--port", str(port),
                                                   "--no-watch", "--no-wifi"], cwd=HERE, env=env, stdin=subprocess.DEVNULL, stdout=f,
                                                  stderr=f, creationflags=0x08000000))
                return pcr_install.wait_port(port, 90)
            exe = installed(pf)
            calls, run = recorder()
            outs = []
            try:
                with mock.patch.dict(os.environ, {"PC_REMOTE_HOME": home}), mock.patch.object(pr, "program_files", return_value=pf), \
                        mock.patch("setup_pc.is_admin", return_value=True), mock.patch.object(pr, "build_screencap", return_value="sc"), \
                        mock.patch.object(pr, "build_chooser", return_value="ch"):
                    self.assertFalse(os.path.exists(home))
                    rc = pcr_install.setup(run, outs.append, exe=exe, user="PC\\u", wait=start_receiver)
                until = time.monotonic() + 10   # 口が開いてから「待っています」の行を書くまで少し間がある
                while True:
                    with open(log, encoding="utf-8", errors="replace") as f:
                        said = f.read()
                    if "待っています" in said or rc or time.monotonic() > until:
                        break
                    time.sleep(0.1)
                self.assertEqual(rc, 0, (outs, said[-2000:]))
                self.assertIn("待っています 127.0.0.1:%d" % port, said)
                ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
                ctx.check_hostname, ctx.verify_mode = False, ssl.CERT_NONE
                with socket.create_connection(("127.0.0.1", port), timeout=20) as raw, ctx.wrap_socket(raw) as s:
                    self.assertEqual(hashlib.sha256(s.getpeercert(True)).hexdigest(), pr.cert_pin(os.path.join(home, "cert.pem")))
            finally:
                for p in procs:
                    p.kill()
                    p.wait(30)


LAN_STUBS = r"""
function Get-NetFirewallRule { param($DisplayName, $ErrorAction)
  [pscustomobject]@{ Enabled = 'True'; Direction = 'Inbound'; Action = 'Allow'; Profile = 'Private' } }
function Get-NetFirewallPortFilter { process { [pscustomobject]@{ Protocol = 'TCP'; LocalPort = @('18777') } } }
function Get-NetFirewallAddressFilter { process { [pscustomobject]@{ RemoteAddress = @('192.168.1.0/255.255.255.0', '10.1.2.0/24') } } }
function Get-NetFirewallApplicationFilter { process { [pscustomobject]@{ Program = 'C:\Program Files\pc-remote\pc-remote.exe' } } }
"""
EXE = r"C:\Program Files\pc-remote\pc-remote.exe"


class LanRuleTest(unittest.TestCase):
    """公開のビルド: ファイアウォールの許可を確かめてから LAN の口を開ける。"""

    def allows(self, lines, prefix="192.168.1.", rc=0):
        return pr.lan_rule_allows(prefix, 18777, [EXE], runner=lambda cmd, timeout=15, input=None: (rc, "\n".join(lines)))

    def test_reading_the_rule(self):
        ok = "rule|Private|TCP|18777|192.168.1.0/255.255.255.0|" + EXE
        self.assertTrue(self.allows([ok, "done"]))
        self.assertTrue(self.allows(["rule|Domain, Private|TCP|18777|192.168.1.0/16|" + EXE.lower(), "done"]) or not WIN)
        for bad in ([], [ok.replace("Private", "Domain")], [ok.replace("18777", "18778")], [ok.replace("TCP", "UDP")],
                    [ok.replace("192.168.1.0/255.255.255.0", "192.168.2.0/24")], [ok.replace("192.168.1.0/255.255.255.0", "LocalSubnet")],
                    [ok.replace(EXE, r"C:\other\pc-remote.exe")]):
            self.assertIs(self.allows(bad + ["done"]), False, bad)
        for lines, rc in (([ok], 0), (["error"], 0), ([ok, "done"], 1)):
            self.assertIsNone(self.allows(lines, rc=rc), (lines, rc))

    @unittest.skipUnless(WIN, "PowerShell")
    def test_the_powershell_text_itself(self):
        def run(cmd, timeout=15, input=None):
            r = subprocess.run([pr.sys_exe("powershell")] + cmd[1:-1] + [LAN_STUBS + cmd[-1]], capture_output=True, text=True,
                               encoding="utf-8", errors="replace", timeout=120, creationflags=0x08000000)
            return r.returncode, r.stdout + r.stderr
        self.assertIs(pr.lan_rule_allows("192.168.1.", 18777, [EXE], runner=run), True)
        self.assertIs(pr.lan_rule_allows("10.1.2.", 18777, [EXE], runner=run), True)
        self.assertIs(pr.lan_rule_allows("192.168.2.", 18777, [EXE], runner=run), False)

    def test_gate_opens_only_with_the_rule(self):
        class Srv:
            closed, wifi_ip, wifi_block = False, None, ""

            def open_wifi(self, ip):
                opened = self.wifi_ip != ip
                self.wifi_ip = ip
                return opened

            def close_wifi(self, why=""):
                self.wifi_ip = None

            def open_net(self, route, ip):
                return False

            def close_net(self, route, why=""):
                return False
        answers, asked, now = [False], [], [1000.0]
        with public_home(), mock.patch.object(pr, "FROZEN", False), mock.patch.object(pr, "log"):
            srv = Srv()
            gate = pr.WifiGate(srv, cfg=lambda: {"wifi": mark("192.168.1.")}, runner=probe_runner([net("192.168.1.9")]),
                               clock=lambda: now[0], rule=lambda p: asked.append(p) or answers[0])
            gate.once()
            self.assertIsNone(srv.wifi_ip)
            self.assertIn("ファイアウォール", srv.wifi_block)
            gate.once()
            self.assertEqual(len(asked), 1, "毎回は確かめない")
            answers[0], now[0] = True, now[0] + pr.LAN_RULE_NG_S
            gate.once()
            self.assertEqual((srv.wifi_ip, srv.wifi_block, len(asked)), ("192.168.1.9", "", 2))
            answers[0], now[0] = None, now[0] + pr.LAN_RULE_OK_S
            gate.once()
            self.assertEqual(srv.wifi_ip, "192.168.1.9", "調べられない時は前の答え")
            answers[0], now[0] = False, now[0] + pr.LAN_RULE_OK_S
            gate.once()
            self.assertIsNone(srv.wifi_ip, "許可が消えたら閉じる")
            fresh = pr.WifiGate(Srv(), cfg=gate.cfg, runner=gate.run, rule=lambda p: None)
            fresh.once()
            self.assertIsNone(fresh.server.wifi_ip, "一度も確かめられていなければ開けない")

    def test_why_wifi_is_closed_in_everyday_words(self):
        with public_home(), mock.patch.object(pr, "FROZEN", True):
            public = [net("192.168.1.9", category="Public")]
            texts = [pr.lan_block_text([net("192.168.1.9")], [], None, pr.LAN_NO_RULE),
                     pr.lan_block_text(public, [mark("192.168.1.")], None, "x"),
                     pr.lan_block_text([net("192.168.1.9")], [], None, "x"),
                     pr.lan_block_text([net("192.168.1.9")], [mark("10.1.2.")], None, "x")]
            self.assertEqual(pr.lan_block_text(public, [], "192.168.1.9", "ok"), "")
        self.assertIn("パブリック", texts[1])
        for t in texts[:1] + texts[2:]:
            self.assertIn(pr.NET_SHORTCUT, t)
        for t in texts:
            plain_words(self, t)
            self.assertNotIn("pc-remote-cmd", t)

    def test_qr_screen_shows_the_reason(self):
        sent = []

        class Win:
            def send(self, m):
                pass

            def close(self):
                pass
        with public_home(), mock.patch.object(pr, "log"):
            for addrs, why in (({"ts": "100.64.0.9"}, "理由"), ({}, "理由"), ({}, ""), ({"wifi": "192.168.1.9"}, "理由")):
                desk = pr.QrDesk(lambda a=addrs: a, 18777, lambda: "a" * 64, ("pc-x", "x"), why=lambda w=why: w,
                                 spawn=lambda m, on: sent.append(m) or Win())
                desk.request()
        self.assertEqual(sent[0].get("note"), "理由")
        self.assertEqual(sent[1], {"error": "理由"})
        self.assertIn("つながっていません", sent[2]["error"])
        plain_words(self, sent[2]["error"])
        self.assertNotIn("note", sent[3])


class UseNetworkTest(unittest.TestCase):
    """スタートメニューの「このネットワークを使う（Wi-Fi）」。"""

    def use(self, pf, ifaces, ask=True, forget=False, fail=False, admin=True, allowed=True, drop=None):
        calls, run = recorder()
        said, lifted = [], []
        self.asked, self.forgets = [], []
        if fail:
            def run(cmd, **kw):   # noqa: F811 — 防火壁だけ失敗させる
                calls.append(" ".join(str(c) for c in cmd))
                bad = "New-NetFirewallRule" in calls[-1]
                return subprocess.CompletedProcess(cmd, 1 if bad else 0, "" if kw.get("text") else b"", "" if kw.get("text") else b"")
        with mock.patch.object(pr, "program_files", return_value=pf), mock.patch("setup_pc.is_admin", return_value=admin), \
                mock.patch.object(pcr_install, "_task_user", return_value="PC\\u"):
            rc = pcr_install.use_network(run, lambda s: None, ask=lambda n, old="": self.asked.append((n, old)) or ask,
                                         forget=lambda n: self.forgets.append(n) or forget, say=said.append,
                                         net_runner=probe_runner(ifaces), elevate=lambda argv: lifted.append(argv) or ask,
                                         drop=drop or (lambda text: False), check=lambda prefix: allowed)
        for s in said:
            plain_words(self, s)
        fw = [c for c in calls if "New-NetFirewallRule" in c or "Remove-NetFirewallRule" in c]
        return rc, said, fw, lifted

    def test_asks_for_administrator_first(self):
        with public_home(), tempfile.TemporaryDirectory() as pf:
            installed(pf)
            self.assertEqual(self.use(pf, [], admin=False, ask=True), (0, [], [], [["use-network"]]))
            rc, said, fw, lifted = self.use(pf, [], admin=False, ask=False)
            self.assertEqual((rc, len(said), fw), (1, 1, []))
            self.assertIn("管理者として実行", said[0])

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_remember_then_stop_using(self):
        with public_home() as home, tempfile.TemporaryDirectory() as pf:
            installed(pf)
            here = [net("192.168.1.9")]
            rc, said, fw, _ = self.use(pf, here)
            self.assertEqual((rc, len(said), pr.wifi_prefixes()), (0, 1, ("192.168.1.",)))
            self.assertIn("つながるようになりました", said[0])
            self.assertIn("-RemoteAddress 192.168.1.0/24 ", fw[-1])
            rc, said, fw, _ = self.use(pf, here, ask=False, forget=False)
            self.assertEqual((rc, said, fw, pr.wifi_prefixes()), (1, [], [], ("192.168.1.",)))
            rc, said, fw, _ = self.use(pf, here, ask=False, forget=True)
            self.assertEqual((rc, pr.wifi_prefixes()), (0, ()))
            self.assertIn("登録を削除しました", said[0])
            self.assertNotIn("-Profile Private", fw[-1])

    def test_same_numbers_on_another_network(self):
        """家の 192.168.1.x を登録した後、よその 192.168.1.x で: 「削除しますか」は聞かず、置き換える前に知らせて聞く。"""
        home = [net("192.168.1.9", name="home")]
        cafe = [net("192.168.1.20", name="cafe", gwmac="00-11-22-33-44-55")]
        twin = [net("192.168.1.9", name="home", gwmac="00-11-22-33-44-55")]   # 名前は同じで別のルーター
        cable = [net("192.168.1.30", name="home 2")]   # 同じルーターの有線
        with public_home(), tempfile.TemporaryDirectory() as pf:
            installed(pf)
            self.use(pf, home)
            for here, asked in ((cafe, [("cafe", "home")]), (twin, [("home", "home")]), (cable, [("home 2", "")])):
                rc, said, fw, _ = self.use(pf, here, ask=False, forget=True)
                self.assertEqual((rc, self.asked, self.forgets, said, fw), (1, asked, [], [], []), here)
                self.assertEqual(pr.mark_of("192.168.1.")["profile"], "home")
            self.use(pf, home, ask=False, forget=False)
            self.assertEqual(self.forgets, ["home"], "登録した網そのものでは聞く")
            out = []
            pr.wifi_here(True, runner=probe_runner(cafe), out=out.append)
            self.assertEqual([s for s in out if "使えなくなります" in s and "「home」" in s], [s for s in out if "使えなくなります" in s])
            self.assertEqual(len([s for s in out if "使えなくなります" in s]), 1, out)
            self.assertEqual(pr.mark_of("192.168.1.")["profile"], "cafe")
        del BOXES[:]
        pcr_install.ask_network("cafe", "home")
        pcr_install.ask_network("cafe")
        self.assertIn("前に登録した「home」は使えなくなります", BOXES[0])
        self.assertNotIn("使えなくなります", BOXES[1])

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_full_list_can_be_trimmed_from_the_shortcut(self):
        eight = {"wifi": mark("10.0.0.", "n0"), "wifi_more": [mark("10.0.%d." % i, "n%d" % i) for i in range(1, 8)]}
        here = [net("192.168.1.9", name="new")]
        with public_home(eight), tempfile.TemporaryDirectory() as pf:
            installed(pf)
            texts = []
            rc, said, fw, _ = self.use(pf, here, drop=lambda t: texts.append(t) or False)
            self.assertEqual((rc, len(texts), said, fw, len(pr.wifi_prefixes())), (1, 8, [], [], 8))
            for t in texts:
                plain_words(self, t)
            self.assertIn("「n0」（10.0.0.x）を削除しますか", texts[0])
            rc, said, fw, _ = self.use(pf, here, drop=lambda t: "「n3」" in t)
            self.assertEqual(rc, 0, said)
            self.assertIn("つながるようになりました", said[0])
            self.assertEqual(len(pr.wifi_prefixes()), 8)
            self.assertNotIn("10.0.3.", pr.wifi_prefixes())
            self.assertIn("192.168.1.", pr.wifi_prefixes())
            self.assertIn("192.168.1.0/24", fw[-1])
            self.assertNotIn("10.0.3.0/24", fw[-1])

    @unittest.skipUnless(sys.platform == "win32", "Windows の道の決まりが前提（C:\\…・入れた exe の道・置き場の確かめ）")
    def test_success_is_said_only_after_the_rule_is_checked(self):
        for allowed in (False, None):
            with public_home(), tempfile.TemporaryDirectory() as pf:
                installed(pf)
                rc, said, _, _ = self.use(pf, [net("192.168.1.9")], allowed=allowed)
                self.assertEqual((rc, len(said)), (0, 1))
                self.assertIn("確かめられませんでした", said[0])
                self.assertNotIn("つながるようになりました", said[0])
        with public_home(), tempfile.TemporaryDirectory() as pf, mock.patch.object(pr, "lan_rule_allows", return_value=True) as checked, \
                mock.patch.object(pr, "program_files", return_value=pf), mock.patch("setup_pc.is_admin", return_value=True), \
                mock.patch.object(pcr_install, "_task_user", return_value="PC\\u"):
            exe = installed(pf)
            _, run = recorder()
            said = []
            self.assertEqual(pcr_install.use_network(run, lambda s: None, ask=lambda n: True, say=said.append,
                                                     net_runner=probe_runner([net("192.168.1.9")])), 0)
            self.assertEqual(checked.call_args[0], ("192.168.1.", pr.PORT, [exe]))
            self.assertIn("つながるようになりました", said[0])

    def test_public_category_no_network_and_failure(self):
        with public_home() as home, tempfile.TemporaryDirectory() as pf:
            installed(pf)
            rc, said, fw, _ = self.use(pf, [net("192.168.1.9", category="Public")])
            self.assertEqual((rc, fw, pr.wifi_prefixes()), (1, [], ()))
            self.assertIn("「office」の種類が「パブリック」", said[0])
            self.assertIn("プライベート ネットワーク", said[0])
            rc, said, fw, _ = self.use(pf, [])
            self.assertIn("つながっていません", said[0])
            rc, said, fw, _ = self.use(pf, [net("192.168.1.9")], fail=True)
            self.assertEqual(rc, 1)
            self.assertIn("ファイアウォールを設定できませんでした", said[-1])

    def test_installer_screens_use_the_same_name_and_everyday_words(self):
        import test_pc_remote_defaults as td
        with open(os.path.join(HERE, "installer", "pc-remote.iss"), encoding="utf-8-sig") as f:
            code = "\n".join(td._no_comments(td._iss_expand(f.read(), pd.render_iss_defines(dict(pd.PUBLIC_DEFAULTS)))))
        self.assertIn('Name: "{group}\\%s"' % pr.NET_SHORTCUT, code)
        self.assertIn('Parameters: "use-network"', code)
        self.assertNotIn("DirExists", code, "別の管理者で外す時も聞く")
        self.assertIn("unsetup --purge", code)
        plain_words(self, code)


class ManyNetworksTest(unittest.TestCase):
    def save(self, i):
        pr.wifi_here(True, runner=probe_runner([net("10.0.%d.9" % i, name="n%d" % i)]), out=lambda s: None)

    def test_up_to_eight_then_forget(self):
        with public_home() as d:
            for i in range(pr.WIFI_MAX):
                self.save(i)
            cfg = os.path.join(d, "config.json")
            with open(cfg, "rb") as f:
                before = f.read()
            with self.assertRaises(SystemExit) as cm:
                self.save(20)
            self.assertIn("8 個まで", str(cm.exception))
            with open(cfg, "rb") as f:
                self.assertEqual(f.read(), before)
            self.save(3)   # 覚え直しはできる
            self.assertEqual(len(pr.wifi_prefixes()), 8)
            out = []
            pr.wifi_list(out.append)
            self.assertEqual(len(out), 8)
            self.assertFalse(pr.wifi_forget("10.0.99.", out=out.append))
            self.assertTrue(pr.wifi_forget("10.0.0.", out=out.append))
            self.assertEqual(len(pr.wifi_prefixes()), 7)
            write_cfg(d, {"wifi": mark("10.9.0."), "wifi_more": [mark("10.9.%d." % i) for i in range(1, 12)]})
            self.assertEqual(len(pr.wifi_prefixes()), 8, "手で書き足しても増えない")

    def test_commands(self):
        with public_home({"wifi": mark("192.168.1.")}), mock.patch.object(pcr_install, "reapply_firewall") as again, \
                mock.patch("sys.stdout", io.StringIO()) as so:
            pr.main(["wifi-here", "--list"])
            self.assertIn("192.168.1.0/24", so.getvalue())
            pr.main(["wifi-here", "--forget", "192.168.1."])
            self.assertEqual((again.call_count, pr.wifi_prefixes()), (1, ()))
        with mock.patch.object(pd, "FLAVOR", "own"), mock.patch("sys.stderr", io.StringIO()), self.assertRaises(SystemExit):
            pr.main(["wifi-here", "--list"])   # 自分用のビルドの命令は変わらない


GUARD_CODE = """
home = os.path.expanduser("~")
for rel in ("zonefolder", "work/keys", "work/other", "keys"):
    os.makedirs(os.path.join(home, rel), exist_ok=True)
    open(os.path.join(home, rel, "note.md"), "w").close()
def denied(rel):
    try:
        pr.obj_resolve(os.path.join(home, *rel.split("/")) , [home], "cwd", home)
        return False
    except pr.ObjErr:
        return True
cmds = ["cat ~/zonefolder/a.txt", "type %USERPROFILE%\\\\zonefolder\\\\a", "ls ~/work/keys", "cd ~ && cat ZONEFO~1/a",
        "cat ~/work/other/a.txt", "ls ~/keys", "cat ~/.waai/keys.json"]
print(json.dumps(dict(
    read=pr.LIVE_DENY_READ, edit=pr.LIVE_DENY_EDIT,
    side=[bool(pr.side_secret_cmd(c)) for c in cmds],
    hook_dir=[pr._hp_dir_ok(p, pr._hp_guard_dirs()) for p in ("~/zonefolder/a", "~/work/keys", "~/work/other")],
    hook_rule=[pr._hp_rule_ok("Read", p) for p in ("~/zonefolder/a", "C:/x/work/keys/a", "~/work/other/a")],
    obj=[denied(p + "/note.md") for p in ("zonefolder", "work/keys", "work/other", "keys")],
    root=[pr.obj_root_ok(os.path.join(home, *p.split("/")), "cwd", home) for p in ("zonefolder", "work/keys", "work", "work/other")],
    warn=pd.SITE_WARNINGS)))
"""


class GuardDirsTest(unittest.TestCase):
    """site.json の guard_dirs: 置き場の鍵と同じ所で断る・足すだけ。"""

    def parse(self, value):
        got = pcr_site.parse(json.dumps({"guard_dirs": value, "lan_names": {"192.168.1.0/24": "a"}}).encode())
        self.assertTrue(got["lan_names"])
        return got["guard_dirs"], got["warnings"]

    def test_form(self):
        ok = ["~/.example", "~/work/keys", "~/a b/秘密"]
        self.assertEqual(self.parse(ok), (tuple(ok), []))
        self.assertEqual(self.parse(["~/a/", "~\\b\\c", "~/d\\e//"]), (("~/a", "~/b/c", "~/d/e"), []), "末尾の / と \\ は直して受ける")
        for bad in ("~", "~/", "~/.", "~/. ", "~/a/..", "~/../a", "/abs", "C:/a", "~//a", "~/*", "~/a(1)", "~/a'b", "~/a\nb", 5, None, "x"):
            dirs, warns = self.parse(["~/.example", bad, "~/keys"])
            self.assertEqual((dirs, len(warns)), (("~/.example", "~/keys"), 1), bad)
            self.assertIn("1 件", warns[0])
        secret = self.parse(["~/.example", "C:/very-private"])[1]
        self.assertNotIn("very-private", "".join(secret), "値は出さない")
        for bad in ("~/x", {"a": 1}, 5):
            self.assertEqual((self.parse(bad)[0], len(self.parse(bad)[1])), ((), 1), bad)
        many = ["~/d%d" % i for i in range(9)]
        dirs, warns = self.parse(many)
        self.assertEqual((dirs, len(warns)), (tuple(many), 1), "数が多くても守りは外さない")

    def test_guarded_folders_are_refused_like_the_key_folder(self):
        base = in_process(GUARD_CODE)
        got = in_process(GUARD_CODE, site={"guard_dirs": ["~/zonefolder", "~/work/keys"]})
        self.assertEqual(got["warn"], [])
        for tool, key in (("Read", "read"), ("Edit", "edit"), ("Write", "edit")):
            for d in ("~/zonefolder/**", "~/work/keys/**"):
                self.assertIn("%s(%s)" % (tool, d), got[key])
        self.assertTrue(set(base["read"]) < set(got["read"]) and set(base["edit"]) < set(got["edit"]), "足すだけ")
        self.assertEqual(base["side"], [False] * 6 + [True])
        self.assertEqual(got["side"], [True] * 4 + [False, False, True])
        self.assertEqual((base["hook_dir"], got["hook_dir"]), ([True] * 3, [False, False, True]))
        self.assertEqual((base["hook_rule"], got["hook_rule"]), ([True] * 3, [False, False, True]))
        self.assertEqual((base["obj"], got["obj"]), ([False] * 4, [True, True, False, False]), "深いフォルダは親や同じ名前のよそを断らない")
        self.assertEqual((base["root"], got["root"]), ([True] * 4, [False, False, True, True]))


class UsbPublicVersionTest(unittest.TestCase):
    def test_version_1_app_is_paired_over_usb(self):
        code = """
import test_pc_remote as t
c = t.UsbAutoPairTest("test_off_is_unchanged")
c.setUp()
c.ver = "1"
r = c.runner()
c.plug(r, c.usb(r))
print(json.dumps(dict(v=pr.USB_NEW_VERSION, asked=len(c.asked), hello=len(c.sends(r, ".USB_HELLO")), sent=len(c.sends(r)),
                      keys=len(pr.load_keys(c.keys)))))
c.doCleanups()
"""
        self.assertEqual(in_process(code), {"v": 1, "asked": 1, "hello": 1, "sent": 1, "keys": 1})


if __name__ == "__main__":
    unittest.main()
