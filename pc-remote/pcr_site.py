# -*- coding: utf-8 -*-
"""公開のビルドで読む、入れ先の設定 `site.json`。全部任意・無いのがふつう＝更新の確かめ・使用量・Slack は切。

- 置き場: ビルドした exe は入れ先のフォルダ（sys.executable の隣＝管理者だけが書ける）。固めていない時は環境変数 PC_REMOTE_SITE の道だけ。
  ビルドした exe は環境変数を見ない（利用者の環境で管理者のサーバーの行き先を替えさせない）。
- 形（PC 版と共有する取り決め・変えない）:
  {"update_hosts":["http://192.168.1.10:8791"], "usage_urls":["http://192.168.1.10:8791/usage"],
   "slack":{"script":"~/…","hook":"~/…","to":"名前","python":"C:/…（任意）"}, "lan_names":{"192.168.1.0/24":"家"},
   "guard_dirs":["~/.example"]}
  guard_dirs は守るフォルダ（"~/…"・8 個まで・既定の守りは減らない）。効くのは、このサーバーが起こす Claude の会話の読み書きの禁止、
  スマホへ送るファイル・フォルダと命令の結果、「この会話の間は許可」で覚えさせない置き場だけ。Codex・Antigravity・ACP の会話と、
  このサーバー以外から起こした会話（手元の端末・各社のアプリ）の読み書きは止めない。
  UTF-8（BOM 可）・64KB まで。形の違う項目はその項目だけ「無し」にして訳を1行（値は出さない）・ファイルが読めなければ全部「無し」。
  guard_dirs だけは形の違う 1 件を落として残りを効かせる（区切りの \\ と末尾の / は直して受ける）。
"""
import ipaddress
import json
import os
import re
import sys

NAME = "site.json"
ENV = "PC_REMOTE_SITE"
MAX_BYTES = 64 * 1024
MAX_HOSTS = 4
NAME_MAX = 16   # lan_names の名前の字数
MAX_GUARDS = 8
GUARD_BAD = "\\*?[]{}()<>|:\"'`,"   # 禁止の一覧の型・命令の字に化ける字（guard_dirs では断る）
PRIVATE_NETS = tuple(ipaddress.ip_network(n) for n in ("10.0.0.0/8", "172.16.0.0/12", (0xC0A80000, 16)))   # 私用の網（3 つ目は 192.168/16）
TAILNET = ipaddress.ip_network("100.64.0.0/10")
_URL_RE = re.compile(r"http://([0-9]{1,3}(?:\.[0-9]{1,3}){3}):([1-9][0-9]{0,4})")


def private_prefix(p):
    """p が私用の網の /24 の頭（"a.b.c."）ちょうどか。空や短い頭は全部の住所に当たる＝必ずここで落とす。"""
    if not isinstance(p, str) or not p.endswith("."):
        return False
    try:
        a = ipaddress.IPv4Address(p + "0")
    except ValueError:
        return False
    return str(a) == p + "0" and any(a in n for n in PRIVATE_NETS)


def site_path(frozen=None, env=None, exe=None):
    """読む道（無ければ None）。"""
    frozen = bool(getattr(sys, "frozen", False)) if frozen is None else frozen
    if frozen:
        return os.path.join(os.path.dirname(os.path.abspath(exe or sys.executable)), NAME)
    return (os.environ if env is None else env).get(ENV) or None


def empty(warnings=()):
    return {"update_hosts": (), "usage_urls": (), "slack": None, "lan_names": {}, "guard_dirs": (), "warnings": list(warnings)}


def _url_ok(u, tail):
    """http://<私用の網か Tailscale の住所>:<口><tail> ちょうどか。"""
    if not isinstance(u, str) or not u.endswith(tail):
        return False
    m = _URL_RE.fullmatch(u[:len(u) - len(tail)])
    if not m or int(m.group(2)) > 65535:
        return False
    try:
        a = ipaddress.IPv4Address(m.group(1))
    except ValueError:
        return False
    return any(a in n for n in PRIVATE_NETS + (TAILNET,))


def _urls(v, tail):
    if not isinstance(v, list) or len(v) > MAX_HOSTS or not all(_url_ok(u, tail) for u in v):
        raise ValueError
    return tuple(v)


def _plain(s):
    return isinstance(s, str) and bool(s) and s == s.strip() and not any(ord(c) < 32 or ord(c) == 127 for c in s)


def _home_path(s):
    parts = re.split(r"[\\/]", s) if _plain(s) else []
    return len(parts) > 1 and s.startswith("~/") and bool(parts[-1]) and ".." not in parts


def _slack(v, to_re):
    if not isinstance(v, dict):
        raise ValueError
    script, hook, to, py = v.get("script"), v.get("hook"), v.get("to"), v.get("python")
    if not (_home_path(script) and _home_path(hook) and isinstance(to, str) and to_re.fullmatch(to)):
        raise ValueError
    out = {"script": script, "hook": hook, "to": to}
    if py is not None:
        if not (_plain(py) and os.path.isabs(py) and not py.startswith(("\\\\", "//"))):   # 網の向こうの exe は起こさない
            raise ValueError
        out["python"] = py
    return out


def _lan_names(v):
    if not isinstance(v, dict):
        raise ValueError
    out = {}
    for net, name in v.items():
        base, _, ln = net.partition("/")
        prefix = base[:-1] if base.endswith(".0") else ""
        if ln != "24" or not private_prefix(prefix) or not _plain(name) or len(name) > NAME_MAX:
            raise ValueError
        out[prefix] = name
    return out


def _guard_dirs(v):
    """"~/…" のフォルダの並び → (使う物, 落とした数)。区切りの \\ と末尾の / は直して受ける。
    形の違う物は 1 件ずつ落とす（項目ごと落とすと守りが外れる）。ホームそのもの（"~/"・"~/."）・".."・区切りの重なりは落とす。"""
    if not isinstance(v, list):
        raise ValueError
    good = []
    for d in v:
        s = d.replace("\\", "/").rstrip("/") if isinstance(d, str) else None
        if s and _home_path(s) and not any(c in GUARD_BAD for c in s) and all(part.rstrip(". ") for part in s[2:].split("/")):
            good.append(s)
    return tuple(good), len(v) - len(good)


def parse(raw, to_re=None):
    """site.json の中身（bytes）→ 値の表（empty() と同じ鍵）。"""
    if to_re is None:
        import pcr_defaults
        to_re = pcr_defaults.SLACK_TO_RE
    try:
        if len(raw) > MAX_BYTES:
            raise ValueError
        j = json.loads(raw.decode("utf-8-sig"))
        if not isinstance(j, dict):
            raise ValueError
    except (ValueError, UnicodeDecodeError, RecursionError):
        return empty(["site.json を読めない（UTF-8 の JSON の {…}・64KB まで）＝全部使わない"])
    out = empty()
    for key, check in (("update_hosts", lambda v: _urls(v, "")), ("usage_urls", lambda v: _urls(v, "/usage")),
                       ("slack", lambda v: _slack(v, to_re)), ("lan_names", _lan_names)):
        if key not in j:
            continue
        try:
            out[key] = check(j[key])
        except (ValueError, TypeError, AttributeError):
            out["warnings"].append("site.json の %s の形が違う＝この項目は使わない" % key)
    if "guard_dirs" in j:   # 守りは外れる側に倒さない＝使える物は全部使う
        try:
            out["guard_dirs"], dropped = _guard_dirs(j["guard_dirs"])
        except ValueError:
            out["warnings"].append("site.json の guard_dirs が並び（[…]）でない＝この項目は使わない")
        else:
            if dropped:
                out["warnings"].append("site.json の guard_dirs に形の違う物が %d 件＝その分は効かせない" % dropped)
            if len(out["guard_dirs"]) > MAX_GUARDS:
                out["warnings"].append("site.json の guard_dirs は %d 個まで（越えた分も効かせる）" % MAX_GUARDS)
    return out


def load(path=None, to_re=None):
    """path（既定は site_path()）を読む。無ければ黙って全部「無し」。"""
    p = path or site_path()
    if not p:
        return empty()
    try:
        with open(p, "rb") as f:
            raw = f.read(MAX_BYTES + 1)
    except FileNotFoundError:
        return empty()
    except OSError as e:
        return empty(["site.json を読めない（%s）＝全部使わない" % type(e).__name__])
    return parse(raw, to_re)
