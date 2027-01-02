"""手元の連携の QR のウィンドウ（サーバー pc_remote.py の QrWin が子のプロセスとして起こす・標準入出力で JSON の1行ずつ）。
受ける: {"show": QR の字, "label", "host", "sec", "where"}・{"error": 文}・{"claimed": 機種名, "where"}・{"wrong": 残り}・
        {"done": 名前}・{"fail": used|expired|wrong|replaced|gone|phone|no}・{"close": true}
送る:   {"code": "1234"}（スマホに出た 4 桁）・{"cancel": true}（やめる・✕・Esc）
ウィンドウは前面・画面の写し（サーバーの「映して」・画面写し）に写らない（SetWindowDisplayAffinity WDA_EXCLUDEFROMCAPTURE）。
試し: python pc-remote/pair_qr_win.py --demo（サーバーなしでウィンドウだけ・写しに写る）。"""

import json
import os
import queue
import subprocess
import sys
import threading
try:
    import tkinter as tk
    import tkinter.font
except ImportError:
    tk = None

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qr  # noqa: E402
from msg import L  # noqa: E402

FAIL = {
    "used": L("この QR は別のスマホが先に使いました（写真を撮られたかもしれません）。\n閉じて、もう一度「Wa-Ai を連携」から作り直してください。",
              "Another phone used this QR code first (someone may have photographed it).\nClose this and create a new one from \"Link Wa-Ai\"."),
    "expired": L("時間切れです。もう一度「Wa-Ai を連携」から作り直してください。", "Time ran out. Create a new code from \"Link Wa-Ai\"."),
    "wrong": L("番号が 3 回違ったのでやめました。もう一度「Wa-Ai を連携」から作り直してください。",
               "The number was wrong 3 times, so linking was cancelled. Create a new code from \"Link Wa-Ai\"."),
    "replaced": L("新しい QR を作ったので、この QR は使えません。", "A new QR code was created, so this one no longer works."),
    "gone": L("スマホとのつながりが切れました。もう一度「Wa-Ai を連携」から作り直してください。",
              "The connection to the phone was lost. Create a new code from \"Link Wa-Ai\"."),
    "phone": L("スマホの側で保存できませんでした（スマホの画面の通知を見てください）。", "The phone couldn't save the link (check the message on the phone)."),
    "no": L("やめました。", "Cancelled."),
}


def devices_cmd():
    """「連携した端末」のウィンドウの起こし方（ビルドした物は pc-remote.exe devices）。"""
    if getattr(sys, "frozen", False):
        return [os.path.join(os.path.dirname(os.path.abspath(sys.executable)), "pc-remote.exe"), "devices"]
    return [sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc_remote.py"), "devices"]


def open_devices(popen=subprocess.Popen):
    """連携した端末の一覧を別のウィンドウで開く（この QR のウィンドウが閉じても残る）。"""
    try:
        popen(devices_cmd(), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
              creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except OSError:
        pass


def dark_mode():
    t = os.environ.get("PC_REMOTE_QR_THEME")   # 試し: light｜dark
    if t in ("light", "dark"):
        return t == "dark"
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as k:
            return winreg.QueryValueEx(k, "AppsUseLightTheme")[0] == 0
    except (OSError, ImportError):
        return False


# 和紙の地（明るい）・墨の地（暗い）・朱（強め）＝ android-common の Tokens.UD 正本
LIGHT = {"bg": "#f3efe7", "card": "#fbf8f2", "fg": "#222226", "muted": "#5c574d", "line": "#d8d0c0",
         "accent": "#b4472f", "accent_text": "#a8402a", "on": "#ffffff"}
DARK = {"bg": "#121315", "card": "#1e2025", "fg": "#f3f1ed", "muted": "#b8b5af", "line": "#3a3d45",
        "accent": "#b8503a", "accent_text": "#ee8a6f", "on": "#ffffff"}


class Win:
    def __init__(self, inq, out, demo=False):
        self.inq, self.out = inq, out
        self.c = DARK if dark_mode() else LIGHT
        self.root = tk.Tk()
        self.scale = max(1.0, self.root.winfo_fpixels("1i") / 96.0)
        self.root.title(L("Wa-Ai を連携", "Link Wa-Ai"))
        self.root.configure(bg=self.c["bg"])
        self.root.resizable(False, False)
        for _ico in (
            os.path.join(getattr(sys, "_MEIPASS", ""), "pc-remote.ico"),
            os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc-remote.ico"),
            os.path.join(os.path.dirname(os.path.abspath(__file__)), "installer", "pc-remote.ico"),
        ):
            if _ico and os.path.isfile(_ico):
                try:
                    self.root.iconbitmap(_ico)
                    break
                except Exception:
                    pass
        self.root.attributes("-topmost", True)
        self.root.protocol("WM_DELETE_WINDOW", self.cancel)
        self.root.bind("<Escape>", lambda e: self.cancel())
        fams = set(tk.font.families()) if hasattr(tk, "font") else set()
        self.fam = "BIZ UDPGothic" if "BIZ UDPGothic" in fams else "Yu Gothic UI"
        self.left = 0
        self.ended = False
        self.body = tk.Frame(self.root, bg=self.c["bg"], padx=int(24 * self.scale), pady=int(20 * self.scale))
        self.body.pack(fill="both", expand=True)
        self.root.after(100, self.poll)
        if not demo:
            self.root.after(50, self.guard)

    # -- ウィンドウの扱い
    def guard(self):
        """前に出し、画面の写しから外す（Windows 10 2004 から）。"""
        try:
            import ctypes
            hwnd = int(self.root.wm_frame(), 16)
            if os.environ.get("PC_REMOTE_QR_CAPTURE") != "1":   # 試しで写す時だけ外す
                ctypes.windll.user32.SetWindowDisplayAffinity(hwnd, 0x11)   # WDA_EXCLUDEFROMCAPTURE
            ctypes.windll.user32.SetForegroundWindow(hwnd)
        except (AttributeError, OSError, ValueError, ImportError):
            pass
        self.root.lift()
        self.root.focus_force()

    def send(self, m):
        try:
            self.out.write((json.dumps(m) + "\n").encode("ascii"))
            self.out.flush()
        except (OSError, ValueError, AttributeError):
            pass

    def cancel(self):
        if not self.ended:
            self.send({"cancel": True})
        self.root.destroy()

    def clear(self):
        for w in self.body.winfo_children():
            w.destroy()

    def label(self, text, size=12, bold=False, color=None, **kw):
        w = tk.Label(self.body, text=text, bg=self.c["bg"], fg=color or self.c["fg"], justify="left",
                     font=(self.fam, size, "bold" if bold else "normal"), wraplength=int(420 * self.scale), **kw)
        w.pack(anchor="w", pady=(0, int(8 * self.scale)))
        return w

    def button(self, parent, text, cmd, strong=False):
        b = tk.Button(parent, text=text, command=cmd, font=(self.fam, 11, "bold" if strong else "normal"),
                      bg=self.c["accent"] if strong else self.c["card"], fg=self.c["on"] if strong else self.c["fg"],
                      activebackground=self.c["line"], relief="flat",
                      padx=int(14 * self.scale), pady=int(4 * self.scale), bd=0, highlightthickness=1,
                      highlightbackground=self.c["line"])
        return b

    def footer(self, parent):
        """下の段の「連携した端末」。"""
        self.button(parent, L("連携した端末", "Linked devices"), open_devices).pack(side="left", padx=(int(8 * self.scale), 0))

    # -- 画面
    def show(self, m):
        self.clear()
        self.label(L("Wa-Ai で読み取ってください", "Scan with Wa-Ai"), 15, True)
        self.label(L("スマホの Wa-Ai → ⚙ → 接続先と経路 → 「QR で連携」で、下の QR を読み取ります。\n"
                     "初めて使うスマホは、最初の画面「はじめに」の「QR コードを読み取る」からも読み取れます。\n",
                     "On the phone: Wa-Ai → ⚙ → Connections and routes → \"Link with QR\", then scan the code below.\n"
                     "On a new phone you can also use \"Scan the QR code\" on the \"Get started\" screen.\n")
                   + L("つなぐ PC: %s（%s）　%s", "This PC: %s (%s)  %s") % (m.get("label", ""), m.get("host", ""), m.get("where", "")),
                   10, color=self.c["muted"])
        mods = qr.encode(m["show"])
        n = len(mods)
        max_qr = min(int(360 * self.scale), max(160, int(self.root.winfo_screenheight() * 0.55)))
        cell = max(4, min(int(8 * self.scale), max_qr // (n + 8)))
        size = (n + 8) * cell
        cv = tk.Canvas(self.body, width=size, height=size, bg="#ffffff", highlightthickness=0)   # QR はいつも白地に黒（読む側のため）
        for y, row in enumerate(mods):
            for x, v in enumerate(row):
                if v:
                    cv.create_rectangle((x + 4) * cell, (y + 4) * cell, (x + 5) * cell, (y + 5) * cell, fill="#000000", width=0)
        cv.pack(pady=(4, 10))
        if m.get("note"):   # 公開のビルド: Wi-Fi でつながらない訳（Tailscale の分だけの QR の時）
            self.label(str(m["note"]), 10, color=self.c["accent_text"])
        self.timer = self.label("", 10, color=self.c["muted"])
        self.left = int(m.get("sec", 120))
        self.tick()
        row = tk.Frame(self.body, bg=self.c["bg"])
        row.pack(fill="x", pady=(6, 0))
        self.button(row, L("やめる", "Cancel"), self.cancel).pack(side="left")
        self.footer(row)

    def tick(self):
        if self.left <= 0 or not getattr(self, "timer", None) or not self.timer.winfo_exists():
            return
        self.timer.config(text=L("この QR は あと %d 秒・1 回だけ使えます", "This code works once, for %d more seconds") % self.left)
        self.left -= 1
        self.root.after(1000, self.tick)

    def claimed(self, m):
        self.clear()
        self.timer = None
        self.label(L("スマホに出ている 4 桁を入れてください", "Enter the 4 digits shown on your phone"), 15, True)
        self.label(L("接続してきたスマホ: %s（%s）\n自分のスマホに出ている番号と同じ物を入れます。覚えのないスマホなら「やめる」。",
                     "Phone asking to link: %s (%s)\nEnter the number shown on your own phone. If you don't know this phone, press \"Cancel\".")
                   % (m.get("claimed", ""), m.get("where", "")), 10, color=self.c["muted"])
        self.var = tk.StringVar()
        e = tk.Entry(self.body, textvariable=self.var, font=(self.fam, 28, "bold"), width=6, justify="center",
                     bg=self.c["card"], fg=self.c["fg"], insertbackground=self.c["fg"], relief="flat",
                     highlightthickness=1, highlightbackground=self.c["line"], highlightcolor=self.c["accent"])
        e.pack(pady=(4, 6))
        e.bind("<Return>", lambda ev: self.decide())
        e.focus_set()
        self.note = self.label(" ", 10, color=self.c["accent_text"])
        row = tk.Frame(self.body, bg=self.c["bg"])
        row.pack(fill="x", pady=(6, 0))
        self.button(row, L("やめる", "Cancel"), self.cancel).pack(side="left")
        self.button(row, L("決める", "OK"), self.decide, strong=True).pack(side="right")
        self.guard()

    def decide(self):
        s = "".join(ch for ch in self.var.get() if ch.isdigit())
        s = s.translate(str.maketrans("０１２３４５６７８９", "0123456789"))
        if len(s) != 4 or not s.isascii():
            self.note.config(text=L("4 桁の数字を入れてください", "Enter a 4-digit number"))
            return
        self.send({"code": s})
        self.var.set("")

    def end(self, text, ok=False):
        self.ended = True
        self.clear()
        self.label(L("連携しました", "Linked") if ok else L("連携できませんでした", "Linking failed"), 15, True,
                   color=None if ok else self.c["accent_text"])
        self.label(text, 11)
        row = tk.Frame(self.body, bg=self.c["bg"])
        row.pack(fill="x", pady=(6, 0))
        self.button(row, L("閉じる", "Close"), self.root.destroy, strong=ok).pack(side="right")
        self.footer(row)
        if ok:
            self.root.after(8000, self.root.destroy)

    def handle(self, m):
        if "show" in m:
            self.show(m)
        elif "error" in m:
            self.end(str(m["error"]))
        elif "claimed" in m:
            self.claimed(m)
        elif "wrong" in m:
            if getattr(self, "note", None) is not None and self.note.winfo_exists():
                self.note.config(text=L("番号が違います（あと %s 回）", "Wrong number (%s tries left)") % m["wrong"])
        elif "done" in m:
            self.end(L("スマホの名前は %s です。スマホはこの PC につながります。", "The phone is named %s and will connect to this PC.") % m["done"], ok=True)
        elif "fail" in m:
            self.end(FAIL.get(m["fail"], FAIL["no"]))
        elif m.get("close"):
            self.ended = True
            self.root.destroy()

    def poll(self):
        try:
            while True:
                m = self.inq.get_nowait()
                if m is None:   # サーバーが止まった
                    if not self.ended:
                        self.end(L("Wa-Ai が停止しました。", "Wa-Ai stopped."))
                    break
                self.handle(m)
        except queue.Empty:
            pass
        except tk.TclError:
            return
        try:
            self.root.after(100, self.poll)
        except tk.TclError:
            pass


def reader(inp, q):
    try:
        for raw in inp:
            try:
                m = json.loads(raw.decode("utf-8"))
            except ValueError:
                continue
            if isinstance(m, dict):
                q.put(m)
    except (OSError, ValueError):
        pass
    q.put(None)


def _enable_dpi():
    if sys.platform == "win32":
        try:
            import ctypes
            ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
        except Exception:
            try:
                ctypes.windll.user32.SetProcessDPIAware()
            except Exception:
                pass


def main():
    _enable_dpi()
    q = queue.Queue()
    demo = "--demo" in sys.argv
    inp = getattr(sys.stdin, "buffer", None)
    out = getattr(sys.stdout, "buffer", None)
    if demo:
        q.put({"show": "KR1 mypc 5Yqg5bel qa1b2c3 " + "A" * 43 + " 18777 " + "B" * 43 + " 192.0.2.6 100.64.0.8",
               "label": "試し", "host": "mypc", "sec": 120, "where": "Wi-Fi 192.0.2.6 ・ Tailscale 100.64.0.8"})
    elif inp is not None:
        threading.Thread(target=reader, args=(inp, q), daemon=True).start()
    else:
        return 2
    w = Win(q, out, demo=demo)
    w.root.mainloop()
    return 0


if __name__ == "__main__":
    rc = main()
    try:
        sys.stdout.flush()
    except (OSError, ValueError, AttributeError):
        pass
    # 標準入力を読むスレッドが読みかけのまま終わり際に入ると Python が落ちる（_enter_buffered_busy・0xC0000005）＝ウィンドウを閉じたら後片付けせずに終える
    os._exit(rc)
