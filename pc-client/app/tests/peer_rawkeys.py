# -*- coding: utf-8 -*-
"""試験だけ: `core/tests/peer.py` の screen を、直接入力（caps `rawkeys`）の試験に使う形にしたサーバー。本物のキーは打たない。

    python peer_rawkeys.py <pc-remote の場所> <peer.py の場所>

- `rawkeys`・`rkey`・`rheld` の行は、受けた形を `RAW <行>` で標準出力へ出す。
- サーバーが直接入力を持つ版なら、行は**本物のサーバー**が受けて打つ（入れ手は偽＝`INJ scan <番号> <押すか>` を出す・日本語入力は入）。
- 持たない版なら、caps に `rawkeys` を足し、印を確かめて受けるだけにする（`rawkeys 1` には `ime on` を返す）。
"""
import hmac
import runpy
import sys
import threading

ROOT, PEER = sys.argv[1], sys.argv[2]
sys.path.insert(0, ROOT)
import pc_remote as pr  # noqa: E402
import test_pc_remote as T  # noqa: E402

REAL = hasattr(pr.Server, "raw_ok")     # サーバーが直接入力を持つ版
RAW = ("rawkeys", "rkey", "rheld")
_LOCK = threading.RLock()
_SRV = []
_LIVE = {}              # 接続 → (鍵, 合言葉)
_LAST = threading.local()


def emit(line):
    sys.stdout.write(line + "\n")
    sys.stdout.flush()


orig_parse, orig_init, orig_caps, orig_sign = pr.parse, pr.Server.__init__, pr.Server.caps, pr.sign_reply


def sign_reply(key, nonce, body):
    _LAST.kn = (key, nonce)
    return orig_sign(key, nonce, body)


def init(self, *a, **k):
    orig_init(self, *a, **k)
    _SRV.append(self)
    send = self._send

    def kept(c, s):
        with _LOCK:
            if getattr(_LAST, "kn", None):
                _LIVE[c] = _LAST.kn
            return send(c, s)

    self._send = kept
    self._raw_send = send


def push(body):
    with _LOCK:
        for srv in _SRV:
            for c in [c for c in list(_LIVE) if c in srv.conns]:
                key, nonce = _LIVE[c]
                srv._raw_send(c, "%s %s" % (body, orig_sign(key, nonce, body)))


def scan(self, sc, down):
    self.ev.append(("scan", sc, down))
    return True


def parse(line, keys, nonce, last_seq, now_ms, loose=False):
    p = line.split(" ")
    if REAL and len(p) >= 5 and p[3] in RAW:
        emit("RAW " + " ".join(p[3:-1]))
    elif len(p) >= 5 and p[3] in RAW:
        dev, seq, mac = p[0], int(p[1]), p[-1]
        body = line[: -(len(mac) + 1)]
        if not hmac.compare_digest(pr.sign(pr._key_of(keys[dev]), nonce, body), mac):
            raise pr.Bad("key")
        cmd = " ".join(p[3:-1])
        emit("RAW " + cmd)
        if cmd == "rawkeys 1":
            push("ime on")
        return dev, seq, "ping", []
    return orig_parse(line, keys, nonce, last_seq, now_ms, loose)


pr.parse = parse
if REAL:
    T.FakeInj.SCAN = True
    T.FakeInj.scan = scan
    T.FakeInj.ime_state = lambda self: "on"
else:
    pr.sign_reply = sign_reply
    pr.Server.__init__ = init
    pr.Server.caps = lambda self, *a, **k: orig_caps(self, *a, **k) + " rawkeys"
sys.argv = [PEER, ROOT, "screen"]
runpy.run_path(PEER, run_name="__main__")
