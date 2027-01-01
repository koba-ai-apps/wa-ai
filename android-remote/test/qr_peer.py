"""QrTest の相手＝本物のサーバー（pc_remote.Server・TLS なしの素の TCP）と QR の申し出（QrDesk・ウィンドウは偽物）。
標準出力: 1 行目「<口の番号> <QR の字>」。標準入力の 1 行＝ウィンドウに打つ番号（「cancel」ならやめる）。終わると「end <結果> <keys.json の名前…>」。
  python qr_peer.py <pc-remote のフォルダ> <keys.json の置き場>"""
import os
import sys
import threading
import time

sys.path.insert(0, sys.argv[1])
import pc_remote as pr  # noqa: E402

pr.log = lambda m: None
kpath = sys.argv[2]
pr.save_keys({}, kpath)
srv = pr.Server(pr.Pad(pr.NullInj()), port=0, keys=pr.KeyCache(kpath), idle=10.0)
wins = []
res = []


class Win:
    def __init__(self, msg, on):
        self.got, self.on = [msg], on

    def send(self, m):
        self.got.append(m)
        if "done" in m or "fail" in m:
            res.append(m)

    def close(self):
        pass


def spawn(msg, on):
    w = Win(msg, on)
    wins.append(w)
    return w


d = os.path.dirname(kpath)
srv.qr = pr.QrDesk(lambda: {"wifi": "10.0.41.6", "ts": "100.127.255.108"}, srv.port, lambda: "ab" * 32, ("pc-bravo", "加工"),
                   spawn=spawn, req_path=os.path.join(d, "qr-req.json"), path=kpath, phones=os.path.join(d, "phones.json"),
                   ppath=os.path.join(d, "pending.json"))
threading.Thread(target=srv.serve_forever, daemon=True).start()
srv.qr.request()
print("%d %s" % (srv.port, wins[0].got[0]["show"]), flush=True)
end = time.monotonic() + 20
for code in sys.stdin.readline().split():   # 1 行に空白で区切った番号（ウィンドウに順に打つ）か cancel
    while not any("claimed" in m for m in wins[0].got) and time.monotonic() < end:
        time.sleep(0.02)
    wins[0].on({"cancel": True} if code == "cancel" else {"code": code})
    time.sleep(0.3)
while not res and time.monotonic() < end:
    time.sleep(0.02)
time.sleep(0.2)
r = res[0] if res else {}
print("end %s %s" % (r.get("done") and "done" or r.get("fail", "none"), " ".join(sorted(pr.load_keys(kpath)))), flush=True)
srv.close()
