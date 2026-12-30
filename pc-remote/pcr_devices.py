# -*- coding: utf-8 -*-
"""連携した端末の一覧と取り消しのウィンドウ（PC の前で使う・`pc-remote.exe devices`）。

スタートメニューの「連携した端末」と、QR のウィンドウの「連携した端末」から開く。消すのは今ある取り消し（スマホの鍵は revoke・PC 版の鍵は
pcclient-del と同じ）＝サーバーは keys.json を読み直して、つながっていてもすぐ切る。鍵そのものは画面に出さない。
"""
import os
import sys
import threading

import pc_remote as pr
from msg import L


def rows(kpath=None, ppath=None):
    """→ [(名前, 種類の "pc"｜"phone", 機種名か "")]（名前の順）。keys.json を読めない時は OSError。"""
    path = kpath or pr.key_path()
    keys = pr._read_keys(path)
    if keys is None:
        if os.path.exists(path):
            raise OSError("keys.json を読めません")
        return []
    phones = pr.read_phones(ppath)
    return [(n, "pc" if e.kind == "pc" else "phone", str((phones.get(n) or {}).get("model") or "")) for n, e in sorted(keys.items())]


def revoke(name, kpath=None):
    """name の鍵を取り消す → 消した True・もう無い False。keys.json を読めない時は書かずに OSError。"""
    path = kpath or pr.key_path()
    with pr.KEYS_LOCK:
        keys = pr._read_keys(path)
        if keys is None:
            if os.path.exists(path):
                raise OSError("keys.json を読めません")
            return False
        ent = keys.pop(name, None)
        if ent is None:
            return False
        pr.save_keys(keys, path)
    if ent.kind == "pc":
        pr.pc_seen_forget(name, path)
    return True


def kind_text(kind, model):
    what = "PC" if kind == "pc" else L("スマホ", "Phone")
    return "%s（%s）" % (what, model) if model else what


class Win:
    def __init__(self, root, kpath=None, ppath=None, confirm=None, say=None):
        import tkinter as tk
        from tkinter import messagebox
        self.tk, self.root, self.kpath, self.ppath = tk, root, kpath, ppath
        self.confirm = confirm or (lambda title, text: messagebox.askyesno(title, text, default="no", icon="warning", parent=root))
        self.say = say or (lambda title, text: messagebox.showerror(title, text, parent=root))
        self.scale = max(1.0, root.winfo_fpixels("1i") / 96.0)
        root.title(L("Wa-Ai の連携した端末", "Wa-Ai linked devices"))
        root.resizable(False, False)
        self.body = tk.Frame(root, padx=int(20 * self.scale), pady=int(16 * self.scale))
        self.body.pack(fill="both", expand=True)
        self.draw()

    def label(self, parent, text, **kw):
        return self.tk.Label(parent, text=text, justify="left", wraplength=int(460 * self.scale), **kw)

    def draw(self):
        for w in self.body.winfo_children():
            w.destroy()
        self.label(self.body, L("この PC を操作できる端末の一覧です。心当たりのない端末は取り消してください。",
                                "These devices can control this PC. Remove any you don't recognise.")).pack(anchor="w", pady=(0, 10))
        try:
            got = rows(self.kpath, self.ppath)
        except OSError:
            self.label(self.body, L("一覧を読めませんでした。少し待ってから「更新」を押してください。",
                                    "Couldn't read the list. Wait a moment and press \"Refresh\".")).pack(anchor="w")
            got = []
        else:
            if not got:
                self.label(self.body, L("連携した端末はありません。", "No devices are linked.")).pack(anchor="w")
        for name, kind, model in got:
            line = self.tk.Frame(self.body)
            line.pack(fill="x", pady=2)
            self.tk.Button(line, text=L("取り消す", "Remove"), command=lambda n=name: self.remove(n)).pack(side="right", padx=(16, 0))
            self.label(line, "%s　－　%s" % (name, kind_text(kind, model))).pack(side="left")
        foot = self.tk.Frame(self.body)
        foot.pack(fill="x", pady=(12, 0))
        self.tk.Button(foot, text=L("閉じる", "Close"), command=self.root.destroy).pack(side="right")
        self.tk.Button(foot, text=L("更新", "Refresh"), command=self.draw).pack(side="left")

    def remove(self, name):
        title = L("端末の取り消し", "Remove device")
        if not self.confirm(title, L("「%s」を取り消しますか？\nこの端末はこの PC につながらなくなります。もう一度使うには連携し直します。",
                                     "Remove \"%s\"?\nThis device will no longer connect to this PC. Link it again to use it.") % name):
            return
        try:
            revoke(name, self.kpath)
        except OSError:
            self.say(title, L("取り消せませんでした。少し待ってから、もう一度お試しください。",
                              "Couldn't remove the device. Wait a moment and try again."))
        else:
            pr.log("連携した端末: %s を取り消した（画面の一覧から）" % name)
        self.draw()


def main():
    try:
        import tkinter as tk
    except ImportError:
        sys.stderr.write("tkinter が無いので窓を出せません（pc-remote-cmd.exe list / revoke を使ってください）\n")
        return 2
    pr.dpi_aware()
    root = tk.Tk()
    Win(root)
    root.lift()
    root.focus_force()
    root.mainloop()
    return 0
