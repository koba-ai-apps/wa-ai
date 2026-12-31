# -*- coding: utf-8 -*-
"""試験だけ: pc-remote の本物のサーバー（Server）を試験の証明書で TLS にして待ち、番号を1行出す（NewCoreTest が Java の SSLSocket でつなぐ）。
SendInput の代わりに何もしない偽物。標準入力が閉じたら止まる。

    python3 tls_peer.py <pc-remote の場所>
"""
import os
import sys
import threading
import time

sys.path.insert(0, sys.argv[1])
import pc_remote as pr  # noqa: E402


class Nop:
    def __getattr__(self, name):
        if name == "guard":   # サーバーの1秒ごとの見回りは guard.fails を見る＝偽物は「無い」と答える（試験が1秒を超えると見回りが落ちていた）
            raise AttributeError(name)
        if name == "vdesk":   # 仮想の画面全体
            return lambda: (0, 0, 1920, 1080)
        return lambda *a, **k: True


class FakeGrab:
    """偽の撮り手（Claude のウィンドウ 1600×900・中身は替わらない・JPEG の代わりに印の字）。"""

    def region(self, mode):
        return (0, 0, 1600, 900) if mode == "app" else (0, 0, 1920, 1080)

    def shot(self, mode, maxw, even=False):
        reg = self.region(mode)
        return reg, pr.fit_size(reg[2], reg[3], maxw), b"same", mode

    @staticmethod
    def encode(im, q):
        return ("JPEG-%s-%d" % (im, q)).encode("ascii")

    @staticmethod
    def venc(im, sid, kbps, fps, key):
        """動画の代わり（改行・\\r・0・0xff を混ぜた二進＝行として読むと壊れる中身）。"""
        return b"\x00\x00\x00\x01\x65VID\n\r\x00\xff-" + im.encode("ascii"), True, False

    @staticmethod
    def vend(sid):
        pass


class FakeAudio(pr.AudioHub):
    """偽の音（撮り手の exe を起こさない・caps に audio を出す）。スマホが audio を言ったら、その接続へ決まった行を並べる（pc-remote の）
    : pcm 48000＝astate on p48・aframe pos 0（ms 1700000000000・k 1・960 バイト＝サンプル i が i×16）・aframe pos 480（k 0・同じ中身）・
    aend 960。aac 48000 128＝astate on a48・aframe pos 0（lens 5,7・0x01×5＋0x02×7）・aend 2048。off＝astate off。
    行の番号・印・二進の並べ方は本物の AudioSub とサーバーのまま。"""

    PCM = b"".join((i * 16).to_bytes(2, "little", signed=True) for i in range(480))

    def __init__(self):
        super().__init__(builder=lambda: None, write=lambda s: None)

    def ok(self):
        return True

    def set(self, sub, args):
        fmt = pr.audio_exe_fmt(args)
        with self.lock:
            sub.retarget(fmt)
        if fmt is None:
            return
        sub.exe_state(1)
        if fmt == "p48":
            sub.frame(0, 1700000000000, 1, [960], self.PCM)
            sub.frame(480, 1700000000010, 0, [960], self.PCM)
            sub.end(960)
        elif fmt == "a48-128":
            sub.frame(0, 1700000000000, 1, [5, 7], b"\x01" * 5 + b"\x02" * 7)
            sub.end(2048)   # 2 枠の次（aend の pos＝送った最後のサンプルの次）


def main():
    data = os.path.join(sys.argv[1], "testdata")
    srv = pr.Server(pr.Pad(Nop()), port=0, keys=lambda: {"x7pro": bytes(range(32)), "zf5": bytes(range(1, 33))},
                    ctx=pr.server_ctx(os.path.join(data, "test-cert.pem"), os.path.join(data, "test-key.pem")), screen=FakeGrab(),
                    audio=FakeAudio())
    # 住所の知らせを試すため、口の住所の表だけ差し替える（実際に 100.x で待つのではない）
    srv.addrs = lambda: {"wifi": "127.0.0.2", "ts": "100.100.100.100"}

    # 選択肢（番号 77・wrap_up）が出ていて、前のウィンドウは Claude のアプリ、という偽物（NewCoreTest が choose を送る）
    at = int(time.time() * 1000)

    class FakeChoices:
        def read(self):
            return pr.norm_choices({"id": 77, "session_id": "s", "title": "試験", "question": "進めますか",
                                    "options": ["はい", "いいえ"], "kind": "wrap_up", "at": at})

        poll = read
    srv.choices = FakeChoices()
    srv.front = lambda: (True, "claude.exe")
    # カードの担当の偽物（会話を開いて確かめ・打って・読み返して送った、とする）と会話のカードの引き
    srv.locate = lambda sid: "local_0123abcd-0000-4000-8000-0123456789ab" if sid == "s" else None
    srv.chooser = lambda target, kind, label, question, send, button=False: ("ok", [])
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    print(srv.port, flush=True)
    sys.stdin.read()
    srv.close()


if __name__ == "__main__":
    main()
