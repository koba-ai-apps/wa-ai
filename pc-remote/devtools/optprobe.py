"""サーバーへ試しの端末としてつなぎ、caps と「cli opts」の権限の表を出す。使い方: optprobe.py <塊のファイル>（pc-remote-cmd.exe pcclient-add probe-… の JSON・使った後は pcclient-del で消し、ファイルも消す）"""
import base64, hashlib, hmac, json, socket, ssl, sys, threading, time
import ssl,socket,threading,time,hmac,hashlib,json,sys,base64
sys.stdout.reconfigure(encoding="utf-8")
BL=json.load(open(sys.argv[1],encoding="utf-8")); PORT=BL.get("port") or 18777

class Conn:
    def __init__(self, tag, blob):
        self.tag = tag
        self.dev, self.key = blob["dev"], bytes.fromhex(blob["key"])
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE
        self.s = ctx.wrap_socket(socket.create_connection(("127.0.0.1", PORT), timeout=10))
        self.s.settimeout(0.3)
        self.buf = b""
        self.rx = []        # (time, line)
        self.lock = threading.Lock()
        self.seq = 0
        self.nonce = None
        self.alive = True
        threading.Thread(target=self._read, daemon=True).start()
        for _ in range(40):
            with self.lock:
                for _, ln in self.rx:
                    if ln.startswith("nonce "):
                        self.nonce = ln.split()[1]
            if self.nonce:
                break
            time.sleep(0.1)
        assert self.nonce, "nonce が来ない"

    def _read(self):
        while self.alive:
            try:
                d = self.s.recv(65536)
            except (socket.timeout, ssl.SSLWantReadError):
                continue
            except Exception:
                break
            if not d:
                with self.lock:
                    self.rx.append((time.time(), "<closed>"))
                break
            self.buf += d
            while b"\n" in self.buf:
                ln, self.buf = self.buf.split(b"\n", 1)
                with self.lock:
                    self.rx.append((time.time(), ln.decode("utf-8", "replace")))

    def send(self, cmd):
        self.seq += 1
        body = "%s %d %d %s" % (self.dev, self.seq, int(time.time() * 1000), cmd)
        mac = hmac.new(self.key, (self.nonce + "\n" + body).encode(), hashlib.sha256).hexdigest()
        self.s.sendall((body + " " + mac + "\n").encode())
        return time.time()

    def mark(self):
        with self.lock:
            return len(self.rx)

    def since(self, m):
        with self.lock:
            return list(self.rx[m:])

    def keep(self):
        def run():
            while self.alive:
                time.sleep(1.2)
                try:
                    self.send("ping")
                except Exception:
                    break
        threading.Thread(target=run, daemon=True).start()

    def close(self):
        self.alive = False
        try:
            self.s.close()
        except Exception:
            pass


c=Conn("c",BL); c.keep(); m=c.mark()
c.send("ping"); time.sleep(1)
for k in ("ccli","xcli","gcli"):
    c.send("cli opts "+k)
time.sleep(6)
for _,ln in c.since(m):
    if ln.startswith("caps") or ln.startswith("cli opts") or "perm" in ln[:40]:
        print(ln if not ln.startswith("cli opts") else (ln.split()[2], json.loads(base64.urlsafe_b64decode(ln.split()[3]+"=="*2)).get("perms")))
c.close()
