# -*- coding: utf-8 -*-
"""アプリ（android-remote）の開発用の偽のサーバー（本物の pc-remote には繋がない・本物の Slack には送らない）。

アプリ自動連携 Step 1 の API（紹介状 vouch・vouchok・agents の値 3・cli dirs の ~）を、本物の pc_remote.Server のコードのまま、
一時のフォルダ・偽の鍵・偽の CLI の状態で動かす。Android の画面の試験（エミュレータ・実機）用。

    python pc-remote/dev_fake_server.py [--port 18777] [--host 127.0.0.1] [--home DIR] [--agents claude=3,codex=1,gemini=2,agy=1]

起動すると最初の1行に JSON（ポート・証明書の値・偽の鍵）を出す。端末からは adb reverse tcp:<port> tcp:<port> で届く。
標準入力に「claude=3」のように打つと、その担当のログインの見え方を動かしている間に替えられる（0 未導入・1 利用可・2 未ログイン・3 ログイン切れ）。
知らせ（新しいスマホの登録など）は Slack へは送らず標準出力へ「NOTIFY …」と出すだけ。鍵は試験用の偽物（本物の鍵ではない）。
"""
import argparse
import json
import os
import sys
import tempfile
import threading

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pc_remote as pr  # noqa: E402

FAKE_ADMIN = ("fake-admin", bytes([0x11] * 32))     # 紹介状を出せる偽のスマホ（メイン役）
FAKE_PHONE = ("fake-phone", bytes([0x22] * 32))     # admin でない偽のスマホ
EXE = {"claude": "claude", "codex": "codex", "gemini": "gemini", "agy": "agy"}


class NullInj:
    """入力は何もしない（偽のサーバーは本物の PC を動かさない）。"""

    def __getattr__(self, name):
        if name.startswith("_") or name in ("guard", "fails"):   # Server が「あれば使う」物（監視）は無いまま
            raise AttributeError(name)
        return lambda *a, **k: True

    def vdesk(self):
        return (0, 0, 1920, 1080)


def parse_states(text):
    st = {"claude": 1, "codex": 1, "gemini": 0, "agy": 1}
    for part in (text or "").split(","):
        if "=" in part:
            who, v = part.split("=", 1)
            if who.strip() in st and v.strip() in ("0", "1", "2", "3"):
                st[who.strip()] = int(v)
    return st


def _out_line(s):
    print(s, flush=True)   # 管（パイプ）でも溜めずに出す（試験が NOTIFY の行を待つ）


def build(home, port=0, host="127.0.0.1", states=None, out=_out_line):
    """→ (Server, states, info)。試験からも呼べる（out＝知らせの出し先）。"""
    os.environ["PC_REMOTE_HOME"] = home
    os.makedirs(home, exist_ok=True)
    states = states if states is not None else parse_states("")
    pin = pr.ensure_cert()
    cert, keyfile = pr.cert_paths()
    if not os.path.isfile(pr.key_path()):
        pr.save_keys({FAKE_ADMIN[0]: pr.Entry(FAKE_ADMIN[1], None, None, None, True), FAKE_PHONE[0]: pr.Entry(FAKE_PHONE[1], None, None, None)})
    who_of = pr.LOGIN_OF
    agents = pr.Agents(root=os.path.join(home, "agents"), which=lambda k: "C:/fake/" + k if states.get(k, 0) != 0 else None,
                       runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("no llm")),
                       login=lambda k: states.get(who_of.get(k), 1) != 2, expired=lambda k: states.get(who_of.get(k), 1) == 3)
    srv = pr.Server(pr.Pad(NullInj()), port=port, host=host, ctx=pr.server_ctx(cert, keyfile), keys=pr.KeyCache(), idle=300.0,
                    cards=pr.CcdCards(dirs=lambda: [], every=0), agents=agents, conv_say=True, model=False)
    srv.vouch = pr.VouchDesk(srv.keys, notify=lambda kind, **kw: out("NOTIFY %s %s" % (kind, json.dumps(kw, ensure_ascii=False))))
    info = {"port": srv.port, "pin": pin, "home": home,
            "admin": {"name": FAKE_ADMIN[0], "key": FAKE_ADMIN[1].hex()}, "phone": {"name": FAKE_PHONE[0], "key": FAKE_PHONE[1].hex()},
            "note": "試験用の偽の鍵・偽の受け口（本物の PC・Slack には繋がない）"}
    return srv, states, info


def main(argv=None):
    ap = argparse.ArgumentParser(description="手元アプリの開発用の偽の受け口")
    ap.add_argument("--port", type=int, default=18777)
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--home", help="置き場（既定は一時のフォルダ）")
    ap.add_argument("--agents", default="", help="claude=3,codex=1,gemini=2,agy=1（0 未導入・1 利用可・2 未ログイン・3 ログイン切れ）")
    a = ap.parse_args(argv)
    home = a.home or tempfile.mkdtemp(prefix="pcr-fake-")
    srv, states, info = build(home, a.port, a.host, parse_states(a.agents))
    print(json.dumps(info, ensure_ascii=False), flush=True)

    def stdin_loop():
        for ln in sys.stdin:
            for who, v in (p.split("=", 1) for p in ln.strip().split(",") if "=" in p):
                if who.strip() in states and v.strip() in ("0", "1", "2", "3"):
                    states[who.strip()] = int(v)
                    print("STATE %s=%s" % (who.strip(), v.strip()), flush=True)
    threading.Thread(target=stdin_loop, daemon=True).start()
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        srv.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
