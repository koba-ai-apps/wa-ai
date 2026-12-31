# -*- coding: utf-8 -*-
"""サーバーの「組む時に決まる値」を1か所に集める（公開の既定＋自分用の値の上書き）。

- 公開の既定（このファイルの PUBLIC_DEFAULTS）: LAN の範囲・更新の配布サーバー・使用量の配布サーバーは空・Slack は無し・パッケージ名は仮・
  置き場は Windows ~/.waai（ホーム直下・AppData の下は MSIX の書き込みの振り替えで見えなくなる）・macOS ~/Library/Application Support/WaAi・Linux ~/.config/waai。
  公開のビルドは、入れ先の site.json（pcr_site.py）があれば配布サーバー・使用量・Slack・網の名前をそこから足す。LAN の範囲は config.json の覚えた網（pc_remote.wifi_prefixes）。
- 自分用の値（自分用の組み方だけ）: tact-private/defaults.properties（リポジトリの根・公開の写しには載せない）。
  組む時（installer/build.sh → installer/gen_defaults.py）にこれから pcr_defaults_private.py を書いて同梱する（生成物・追跡しない）。
- 軸 TACT_FLAVOR（own／public）: public か公開の写しの印 .waai-public-copy があれば公開版＝自分用の値を一切読まない。
  それ以外は、同梱の pcr_defaults_private.py → （固めていない時だけ）tact-private/defaults.properties の順。
  どちらも無い時: 固めていない（手元で直に動かす）なら公開の既定へ替えて標準エラーに1行出す・ビルドした exe なら止まる（起動しない）。
  組む台本（gen_defaults.py）は public でも印でもないのに tact-private/ が無ければ組まずに止まる。印があるのに TACT_FLAVOR=own なら止まる。
  組む台本は public でも FLAVOR="public" の生成物を必ず書く（ビルドした exe は焼いた物だけが正）。
- この段は値の置き場を移しただけ＝自分用の値は前と同じ（試験 test_pc_remote_defaults.py が前の版と丸ごと比べる）。
"""
import os
import re
import sys

FLAVORS = ("own", "public")
MARKER = ".waai-public-copy"
def gray_on(flavor=None):
    """Orca の内部の記録を読む機能（orca_codex・orca_term・orca_say＝Orca の会話の一覧と送信）の既定。公開版は切（使う人が config.json で入れる）
    ・自分用は入。Antigravity の会話の一覧（conv_antigravity）は公開版も入。"""
    return (FLAVOR if flavor is None else flavor) != "public"


VERSION_REL = ("tact-public", "version.properties")   # 公開版の版（name=）はこのファイル（PC 版も同じ物を読む）。ビルドした exe は組む時に焼いた値
PRIVATE_REL = ("tact-private", "defaults.properties")   # リポジトリの根から
LEGACY_ROOT = "~/.own"   # 自分用の置き場の名前（公開版でも守りの除外の道には残す＝両方の置き場）

PUBLIC_DEFAULTS = {
    "FLAVOR": "public",
    "LAN_NETS": (),          # 口を開けてよい LAN の範囲（"a.b.c.0/24" か "a.b.c.0/24=名前"）。空＝決め打ちなし
    "UPDATE_BASES": (),      # サーバーの新しい版の配布サーバー（http://住所:口）。空＝更新の担当は見に行かない
    "USAGE_URLS": (),        # 使用量の配布サーバー（http://住所:口/usage）。空＝取りに行かない
    "SLACK": False,          # Slack へ知らせるか。公開版は入れない
    "SLACK_SCRIPT": "",      # 段1b-2: 知らせの台本の道（"~/…"）。自分用だけ tact-private の slack.script・公開版は空（送れない）
    "SLACK_HOOK": "",        # 同: 送り先の鍵の置き場（"~/…"・中身は読まない＝あるかだけ見る）。自分用だけ slack.hook
    "SLACK_TO": "",          # 同: 送り先の名前（台本の --to）。自分用だけ slack.to
    "LEGACY_LABELS": {},     # 旧い版が決め打ちで名乗っていた名前の写しの元（id → 名前）
    "PKG_REMOTE": "io.github.kobaaiapps.waai",           # 公開版は全アプリ共通の形 io.github.kobaaiapps.<アプリ名>・スマホ android-remote/defaults.sh の PUBLIC_APP_ID と同じ
    "PKG_UPDATE": "io.github.kobaaiapps.waai.pcremote",  # サーバーの更新（同上）
    "DATA_DIR": None,        # None＝OS の標準（os_data_dir）
    "DATA_ROOT": None,       # 置き場の親（鍵の置き場の守りの根）。None＝DATA_DIR そのもの
    "INST_APP_NAME": "Wa-Ai",     # 段1b-1: インストーラーの AppName（画面の見せる名前）
    "INST_PUBLISHER": "Wa-Ai",    # 同: AppPublisher（発行者）
    "INST_APP_ID": "FC4B3A47-D3B2-4974-9C6A-5F65A9034F3F",   # 同: AppId の GUID（自分用とは別の新しい物・{ } なし）
    "TASK_NAME": "WaAi",          # 段1b-1: サーバーの予定作業の名前（中の識別子＝ハイフンなし）
    "TASK_UPDATE": "WaAi-update", # 同: 使い捨ての更新の予定作業
    "SUG_PICK": True,        # 入力欄の上の選択ボタン（台本・caps sug）。公開版も自分用も既定は on（サーバーの config の "sug_pick" で切れる）
}

RELEASES_URL = "https://github.com/koba-ai-apps/wa-ai/releases"   # 公開版の新しい版の置き場（「更新を確認」が開くページ・勝手には見に行かない）

FW_RULES_PUBLIC = ("Wa-Ai Tailscale", "Wa-Ai Wi-Fi")   # 公開版のファイアウォールの規則の名前（setup_pc・pc_remote の確かめ）

_OPTIONAL = frozenset({"SUG_PICK"})   # 古い生成物（pcr_defaults_private.py）に無くてよい鍵（後から足した物だけ・足したらここへ）
_STR_KEYS = ("PKG_REMOTE", "PKG_UPDATE", "DATA_DIR", "DATA_ROOT", "INST_APP_NAME", "INST_PUBLISHER", "INST_APP_ID", "TASK_NAME", "TASK_UPDATE",
             "SLACK_SCRIPT", "SLACK_HOOK", "SLACK_TO")
SLACK_TO_RE = re.compile(r"[a-z0-9][a-z0-9_-]{0,31}")   # 送り先の名前（台本の --to に素で渡す＝英数と _ - だけ）
GUID_RE = re.compile(r"[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}")
TASK_RE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,63}")   # 予定作業の名前（schtasks /tn・URI に素で入れる＝空白・引用符・\ を含めない）
_TUP_KEYS = ("LAN_NETS", "UPDATE_BASES", "USAGE_URLS")


# ---- tact-private/defaults.properties を読む（組む台本と手元の試験が使う・組んだ exe は読まない）

def _csv(v):
    return tuple(x.strip() for x in (v or "").split(",") if x.strip())


def parse_properties(text):
    """key=value の行（# 以降は注釈の行）→ {key: value}（同じ key は後ろが勝つ）。"""
    d = {}
    for ln in (text or "").splitlines():
        s = ln.strip()
        if not s or s.startswith("#") or "=" not in s:
            continue
        k, v = s.split("=", 1)
        d[k.strip()] = v.strip()
    return d


def private_values(props):
    """parse_properties の結果 → 自分用の値の表（PUBLIC_DEFAULTS と同じ鍵）。足りない鍵・形が違う物は ValueError。"""
    need = ("lan.nets", "update.hosts", "usage.urls", "slack", "labels", "pkg.remote", "pkg.update", "data.dir", "data.root",
            "inst.app_name", "inst.publisher", "inst.app_id", "task.name", "task.update")
    miss = [k for k in need if not props.get(k)]
    if miss:
        raise ValueError("tact-private/defaults.properties に無い・空の鍵: " + " ".join(miss))
    labels = {}
    for p in _csv(props["labels"]):
        if p == "-":
            continue
        k, sep, v = p.partition("=")
        if not sep or not k.strip() or not v.strip():
            raise ValueError("labels の形が違う（id=名前 の , 区切り・無しは -）: " + p)
        labels[k.strip()] = v.strip()
    if props["slack"] not in ("0", "1"):
        raise ValueError("slack は 0 か 1")
    slack_keys = {"SLACK_SCRIPT": props.get("slack.script", ""), "SLACK_HOOK": props.get("slack.hook", ""), "SLACK_TO": props.get("slack.to", "")}
    # 送り先の3つ（台本・鍵の置き場・送り先の名前）。slack=1 なら3つとも要る（どれかが空なら組まずに止める）・書いてあれば形を確かめる
    if props["slack"] == "1":
        miss = [k for k in ("slack.script", "slack.hook", "slack.to") if not props.get(k)]
        if miss:
            raise ValueError("slack=1 なのに tact-private/defaults.properties に無い・空の鍵: " + " ".join(miss))
    for k in ("slack.script", "slack.hook"):
        if props.get(k) and (not props[k].startswith("~/") or ".." in props[k].split("/")):
            raise ValueError("%s は ~/… の形だけ: %r" % (k, props[k]))
    if props.get("slack.to") and not SLACK_TO_RE.fullmatch(props["slack.to"]):
        raise ValueError("slack.to は英数字と _ - だけ（送り先の名前）: %r" % props["slack.to"])
    check_inst({"INST_APP_NAME": props["inst.app_name"], "INST_PUBLISHER": props["inst.publisher"], "INST_APP_ID": props["inst.app_id"],
                "TASK_NAME": props["task.name"], "TASK_UPDATE": props["task.update"]})
    return {
        "FLAVOR": "own",
        "LAN_NETS": () if props["lan.nets"] == "-" else _csv(props["lan.nets"]),
        "UPDATE_BASES": () if props["update.hosts"] == "-" else _csv(props["update.hosts"]),
        "USAGE_URLS": () if props["usage.urls"] == "-" else _csv(props["usage.urls"]),
        "SLACK": props["slack"] == "1",
        **slack_keys,
        "LEGACY_LABELS": labels,
        "PKG_REMOTE": props["pkg.remote"],
        "PKG_UPDATE": props["pkg.update"],
        "DATA_DIR": props["data.dir"],
        "DATA_ROOT": props["data.root"],
        "INST_APP_NAME": props["inst.app_name"],
        "INST_PUBLISHER": props["inst.publisher"],
        "INST_APP_ID": props["inst.app_id"],
        "TASK_NAME": props["task.name"],
        "TASK_UPDATE": props["task.update"],
        "SUG_PICK": props.get("sug.pick", "1") != "0",   # 無い・1 は on・0 は off（caps sug・properties を足さなくても前と同じ組み方が通る）
    }


def check_inst(values):
    """インストーラー・予定作業の値の形を確かめる（形が違えば ValueError＝組まずに止まる）。"""
    if not GUID_RE.fullmatch(values["INST_APP_ID"]):
        raise ValueError("inst.app_id は大文字の GUID（{ } なし・8-4-4-4-12）: %s" % values["INST_APP_ID"])
    for k in ("INST_APP_NAME", "INST_PUBLISHER"):
        v = values[k]
        if not v or v != v.strip() or '"' in v or any(ord(c) < 32 for c in v):
            raise ValueError("%s は空でなく、引用符・改行を含まない（iss の文字列に入れる）: %r" % (k, v))
    for k in ("TASK_NAME", "TASK_UPDATE"):
        if not TASK_RE.fullmatch(values[k]):
            raise ValueError("%s は英数字と . _ - だけ（schtasks の名前）: %r" % (k, values[k]))
    if values["TASK_NAME"].lower() == values["TASK_UPDATE"].lower():
        raise ValueError("TASK_NAME と TASK_UPDATE が同じ名前")


def data_rel_win(data_dir_value):
    """置き場（DATA_DIR の値・~/… か None）→ %USERPROFILE% からの相対の道（'/' 区切り）。インストーラーは Windows 専用＝None は公開版の Windows の置き場。"""
    if data_dir_value is None:
        data_dir_value = "~/" + os.path.relpath(os_data_dir("win32", {}, "/h"), "/h").replace("\\", "/")
    if not data_dir_value.startswith("~/") or len(data_dir_value) <= 2 or ".." in data_dir_value.split("/"):
        raise ValueError("インストーラーに渡せる置き場は ~/… の形だけ: %r" % (data_dir_value,))
    return data_dir_value[2:]


def render_iss_defines(values):
    """自分用／公開の値の表 → inst-defines.iss の本文（installer/pc-remote.iss が #include する・gen_defaults.py が書く）。"""
    check_inst(values)
    rel = data_rel_win(values["DATA_DIR"])
    public = ['#define PublicBuild "1"'] if values["FLAVOR"] == "public" else []   # iss の #ifdef（公開のビルドだけの画面）
    lines = [
        "; installer/gen_defaults.py が組む時に書いた物（追跡しない・手で直さない）。読むのは pc-remote.iss だけ。",
        '#define AppIdValue "{{%s}"' % values["INST_APP_ID"],   # Inno の AppId は「{{」で「{」1字
        '#define AppNameValue "%s"' % values["INST_APP_NAME"],
        '#define PublisherValue "%s"' % values["INST_PUBLISHER"],
        '#define TaskName "%s"' % values["TASK_NAME"],
        '#define DataRel "%s"' % rel.replace("/", "\\"),      # {%USERPROFILE}\{#DataRel}・'%USERPROFILE%\{#DataRel}'
        '#define DataTilde "~/%s"' % rel,                      # 記録の文の「~/…」
    ] + public
    return "\n".join(lines) + "\n"


def render_module(values):
    """自分用の値の表 → pcr_defaults_private.py の本文（gen_defaults.py が書く）。"""
    out = ["# -*- coding: utf-8 -*-",
           "# installer/gen_defaults.py が組む時に書いた物（tact-private/defaults.properties から・追跡しない・手で直さない）。",
           "# 読むのは pcr_defaults.py だけ。"]
    for k in ("FLAVOR",) + _TUP_KEYS + ("SLACK", "LEGACY_LABELS") + _STR_KEYS + ("SUG_PICK",):
        out.append("%s = %r" % (k, values[k]))
    return "\n".join(out) + "\n"


# ---- どちらの組み方か

def here_dir():
    return os.path.dirname(os.path.abspath(__file__))


def repo_root(here=None):
    return os.path.dirname(here or here_dir())


def is_public(env=None, here=None):
    """public か公開の写しの印があるか（あれば自分用の値を読まない）。"""
    env = os.environ if env is None else env
    if env.get("TACT_FLAVOR") == "public":
        return True
    return has_marker(here)


def has_marker(here=None):
    h = here or here_dir()
    return os.path.exists(os.path.join(h, MARKER)) or os.path.exists(os.path.join(repo_root(h), MARKER))


def private_path(here=None):
    return os.path.join(repo_root(here), *PRIVATE_REL)


def build_flavor(env=None, here=None):
    """組む台本の問い: 'public'・'own'（tact-private/ がある）。public でも印でもなく tact-private/ も無ければ ValueError（組まずに止まる）。"""
    env = os.environ if env is None else env
    f = env.get("TACT_FLAVOR") or ""
    if f and f not in FLAVORS:
        raise ValueError("TACT_FLAVOR は own か public: %r" % f)
    if has_marker(here) and f and f != "public":   # pc-client/build.sh と同じ: 公開の写しでは public だけ
        raise ValueError("公開の写し（%s）では TACT_FLAVOR=public だけ（今は %s）" % (MARKER, f))
    if is_public(env, here):
        return "public"
    if not os.path.isfile(private_path(here)):
        raise ValueError("tact-private/defaults.properties が無い（自分用の値が要る組み方・公開の組み方なら TACT_FLAVOR=public）: %s" % private_path(here))
    return "own"


def resolve(env=None, here=None, frozen=None, baked=None):
    """今の値の表を決める。baked は pcr_defaults_private の値の表（試験が渡す）・None なら import を試す・False なら「無い」とする（試験）。"""
    frozen = bool(getattr(sys, "frozen", False)) if frozen is None else frozen
    if not frozen and is_public(env, here):   # ビルドした物は組む時に焼いた物だけが正（実行時の環境・印では替わらない）
        return dict(PUBLIC_DEFAULTS)
    if baked is False:
        baked = None
    elif baked is None:
        try:
            import pcr_defaults_private as _p   # 組む時に書いた物（ビルドした exe の中にもある）
            # 古い生成物に無くてよいのは新しく足した鍵（_OPTIONAL）だけ＝公開の既定のまま。ほかの鍵が欠けた生成物は前のとおり止まる（AttributeError）
            baked = {k: getattr(_p, k) for k in PUBLIC_DEFAULTS if k not in _OPTIONAL or hasattr(_p, k)}
        except ImportError:
            baked = None
    if baked is not None:
        v = dict(PUBLIC_DEFAULTS)
        v.update(baked)
        return v
    if frozen:   # ビルドした物は組む時に焼いた物（gen_defaults.py が public でも書く）だけが正＝無ければ公開の既定へ黙って替えず止まる
        raise RuntimeError("pcr_defaults_private.py が同梱されていない固めた物（組み直す: installer/build.sh）")
    p = private_path(here)
    if os.path.isfile(p):
        with open(p, encoding="utf-8") as f:
            return private_values(parse_properties(f.read()))
    sys.stderr.write("pcr_defaults: 自分用の値（pcr_defaults_private.py・%s）が無い＝公開の既定で動く\n" % "/".join(PRIVATE_REL))
    return dict(PUBLIC_DEFAULTS)


def read_public_version(here=None):
    """tact-public/version.properties の name=（x.y.z）。無い・形が違えば ValueError。"""
    p = os.path.join(repo_root(here), *VERSION_REL)
    try:
        with open(p, encoding="utf-8-sig") as f:
            v = parse_properties(f.read()).get("name", "")
    except (OSError, UnicodeDecodeError) as e:
        raise ValueError("版のファイルを読めない（%s）: %s" % (type(e).__name__, p))
    if not re.fullmatch(r"[0-9]{1,3}(\.[0-9]{1,3}){2}", v):
        raise ValueError("版は name=x.y.z の形: %s" % p)
    return v


def _public_version(flavor, frozen=None):
    """公開版の版。ビルドした exe は焼いた値・手元で直に動かす時はファイル。自分用のビルドは使わない（無ければ ""）。"""
    frozen = bool(getattr(sys, "frozen", False)) if frozen is None else frozen
    try:
        if frozen:
            import pcr_defaults_private as _p
            return _p.PUBLIC_VERSION
        return read_public_version()
    except (ImportError, AttributeError, ValueError) as e:
        if flavor != "public":
            return ""
        if frozen:
            raise RuntimeError("公開版の版が同梱されていない固めた物（組み直す: installer/build.sh）")
        sys.stderr.write("pcr_defaults: %s＝版 0.0.0 で動く\n" % e)
        return "0.0.0"


def with_site(values, site):
    """公開のビルドの値の表へ入れ先の site.json の値を重ねる（配布サーバー・使用量・Slack。LAN の範囲は足さない＝覚えた網だけ）。"""
    v = dict(values)
    s = site["slack"] or {}
    v.update(UPDATE_BASES=site["update_hosts"], USAGE_URLS=site["usage_urls"], SLACK=bool(s),
             SLACK_SCRIPT=s.get("script", ""), SLACK_HOOK=s.get("hook", ""), SLACK_TO=s.get("to", ""))
    return v


_R = resolve()
PUBLIC_VERSION = _public_version(_R["FLAVOR"])
SLACK_PYTHON = ""        # site.json の slack.python（公開のビルドだけ）
SITE_LAN_NAMES = {}      # site.json の lan_names（網の頭 → 名前・公開のビルドだけ）
SITE_WARNINGS = ()       # site.json の形の違いの訳（サーバーが起きる時に記録へ）
SITE_GUARD_DIRS = ()     # site.json の guard_dirs（"~/…"・守りの根に足すだけ＝guard_roots）
SITE_PRESENT = False     # 公開のビルドで site.json に使える値がある（作り手の家の台・自分で配布サーバーなどを持つ台）
if _R["FLAVOR"] == "public":
    import pcr_site   # 公開のビルドだけ（自分用の一部の写しには要らない）
    _SITE = pcr_site.load(to_re=SLACK_TO_RE)
    _R = with_site(_R, _SITE)
    SLACK_PYTHON = (_SITE["slack"] or {}).get("python", "")
    SITE_LAN_NAMES = dict(_SITE["lan_names"])
    SITE_WARNINGS = tuple(_SITE["warnings"])
    SITE_GUARD_DIRS = tuple(_SITE["guard_dirs"])
    SITE_PRESENT = any(_SITE[k] for k in ("update_hosts", "usage_urls", "slack", "lan_names", "guard_dirs"))
FLAVOR = _R["FLAVOR"]
LAN_NETS = tuple(_R["LAN_NETS"])
UPDATE_BASES = tuple(_R["UPDATE_BASES"])
USAGE_URLS = tuple(_R["USAGE_URLS"])
SLACK = bool(_R["SLACK"])
SLACK_SCRIPT = _R["SLACK_SCRIPT"]
SLACK_HOOK = _R["SLACK_HOOK"]
SLACK_TO = _R["SLACK_TO"]
LEGACY_LABELS = dict(_R["LEGACY_LABELS"])
PKG_REMOTE = _R["PKG_REMOTE"]
PKG_UPDATE = _R["PKG_UPDATE"]
DATA_DIR = _R["DATA_DIR"]
DATA_ROOT = _R["DATA_ROOT"]
INST_APP_NAME = _R["INST_APP_NAME"]
INST_PUBLISHER = _R["INST_PUBLISHER"]
INST_APP_ID = _R["INST_APP_ID"]
TASK_NAME = _R["TASK_NAME"]       # サーバーの予定作業（pcr_install・setup_pc・make_task・task.xml の URI）
TASK_UPDATE = _R["TASK_UPDATE"]   # 使い捨ての更新の予定作業（pcr_update・pcr_install の unsetup）
SUG_PICK = bool(_R["SUG_PICK"])
# サーバーの版の上書き: 公開の組み方だけ PUBLIC_VERSION・自分用は None＝pc_remote.py の VERSION の文字（配るたびに上げる所）がそのまま版。
# FLAVOR はビルドした物では焼いた物なので、版も組み方で決まる（実行時の環境では替わらない）。
APP_VERSION = PUBLIC_VERSION if FLAVOR == "public" else None


def plain_public():
    """公開版で site.json の無い台（ふつうに入れた人の台）。初めての人向けの既定（普段の権限・AI の入力の候補は切・ゲストの鍵は作らない）はここで決める
    ＝作り手の家の台（site.json あり）と自分用のビルドは今まで通り。"""
    return FLAVOR == "public" and not SITE_PRESENT


def lan_prefixes(nets=None):
    """LAN_NETS の /24 → 頭の字（"<網A>.0/24=拠点" → "<網A>."）。/24 でない物は 1a では持たない（1b で自動検出）。"""
    out = []
    for n in LAN_NETS if nets is None else nets:
        cidr = n.split("=", 1)[0]
        base, _, ln = cidr.partition("/")
        parts = base.split(".")
        if ln == "24" and len(parts) == 4 and parts[3] == "0":
            out.append(".".join(parts[:3]) + ".")
    return tuple(out)


def lan_names(nets=None):
    """lan_prefixes と同じ並びの置き場の名前（"a.b.c.0/24=名前" の「=名前」・無い網は「網」）。画面・記録の「拠点／家」の言葉はここから出す（決め打ちしない）。"""
    out = []
    for n in LAN_NETS if nets is None else nets:
        cidr, _, name = n.partition("=")
        base, _, ln = cidr.partition("/")
        parts = base.split(".")
        if ln == "24" and len(parts) == 4 and parts[3] == "0":
            out.append(name.strip() or "網")
    return tuple(out)


# ---- 置き場（<置き場の親> の道はここ1か所）

def _expand(p, home=None):
    home = home or os.path.expanduser("~")
    if p == "~":
        return home
    if p.startswith("~/"):
        return os.path.join(home, *p[2:].split("/"))
    return p


def os_data_dir(plat=None, env=None, home=None):
    """公開版の置き場。Windows ~/.waai（ホーム直下: AppData の下は Claude のアプリ（MSIX）の書き込みの振り替えで「ng key」が起きた所）・
    macOS ~/Library/Application Support/WaAi・Linux ~/.config/waai。env は今は使わない（引数の形を保つ）。"""
    plat = sys.platform if plat is None else plat
    env = os.environ if env is None else env
    home = home or os.path.expanduser("~")
    if plat == "win32":
        return os.path.join(home, ".waai")
    if plat == "darwin":
        return os.path.join(home, "Library", "Application Support", "WaAi")
    return os.path.join(home, ".config", "waai")


def data_dir():
    """サーバーの置き場（鍵・証明書・記録・config）。自分用は <置き場>（前と同じ・移さない）。PC_REMOTE_HOME は pc_remote.home() が先に見る。"""
    return _expand(DATA_DIR) if DATA_DIR else os_data_dir()


def data_root():
    """置き場の親（自分用 <置き場の親>・公開版は置き場そのもの）。"""
    return _expand(DATA_ROOT) if DATA_ROOT else data_dir()


def inbox_dir():
    """スマホから来たファイルの置き場（鍵のある置き場の外＝AI に読ませてよい）。自分用は <置き場の親>/inbox（前と同じ）・公開版は置き場の隣 <置き場>-inbox（Windows は ~/.waai-inbox）。"""
    if DATA_ROOT:
        return os.path.join(data_root(), "inbox")
    return data_dir() + "-inbox"


# ---- 守りの除外の道（pc_remote の LIVE_DENY_*・HOOKPERM_GUARD_*・OBJ_*・SIDE_* が足す分）

def _tilde(path, home=None):
    home = os.path.normcase(os.path.abspath(home or os.path.expanduser("~")))
    p = os.path.abspath(path)
    n = os.path.normcase(p)
    if n == home:
        return "~"
    if n.startswith(home + os.sep):
        return "~/" + p[len(home) + 1:].replace(os.sep, "/")
    return p.replace(os.sep, "/")


def guard_roots(home=None):
    """鍵の置き場の根（"~/…" の形）。いつも <置き場の親> が先・公開版はこの組み方の置き場の根を足す（両方）。自分用は <置き場の親> だけ。"""
    roots = [LEGACY_ROOT]
    r = _tilde(data_root(), home)
    if r not in roots:
        roots.append(r)
    roots += [g for g in SITE_GUARD_DIRS if g not in roots]   # site.json の guard_dirs（足すだけ）
    return tuple(roots)


def guard_extra_roots(home=None):
    """<置き場の親> の他に守る根（"~/…"）。自分用は空。"""
    return tuple(r for r in guard_roots(home) if r != LEGACY_ROOT)


def guard_extra_tops(home=None):
    """extra の根の「ホーム直下の名前」（OBJ_DENY_HOME 用・~ の外の根は除く）。自分用は空。
    guard_dirs の深いフォルダは、頭でなくその道ちょうど（"a/b"）を返す（親の a ごと断らない）。"""
    return tuple(dict.fromkeys(r[2:] if r in SITE_GUARD_DIRS else r[2:].split("/")[0] for r in guard_extra_roots(home) if r.startswith("~/")))


def guard_extra_names(home=None):
    """extra の根の最後の名前の小文字（OBJ_KEY_DIRS・SIDE_KEY_DIRS・HOOKPERM_GUARD_WORDS 用）。自分用は空。
    guard_dirs の深いフォルダは "a/b" のまま（同じ名前のよそのフォルダまで断らない・道の照らしで当たる）。"""
    return tuple(dict.fromkeys(r[2:].lower() if r in SITE_GUARD_DIRS else r.rstrip("/").rsplit("/", 1)[-1].lower()
                               for r in guard_extra_roots(home)))
