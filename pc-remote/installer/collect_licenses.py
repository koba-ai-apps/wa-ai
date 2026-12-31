# -*- coding: utf-8 -*-
"""サーバーのインストーラーに一緒に入れる、ビルドした中身（Python・PyInstaller・Pillow・Tcl/Tk など）の許諾の全文を集める。

  <組む venv の python> collect_licenses.py <dist/pc-remote>   → <dist/pc-remote>/licenses/ に書く（installer/build.sh が呼ぶ）

全文は組む台に入っている物から写す（版と必ず合う）。1 つでも見つからなければ終わりのコード 1＝組まない。ビルドした中身に知らない DLL が
増えた時も 1（下の DLLS に、どの許諾で入っているかを足してから）。
"""
import fnmatch
import html
import importlib.metadata
import os
import re
import sys

# ビルドした中身の DLL・pyd → その許諾がどの全文に入るか（ここに無い DLL があれば組まない）
DLLS = {
    "python3*.dll": "Python", "*.pyd": "Python", "libcrypto-3*.dll": "Python", "libssl-3*.dll": "Python", "libffi-*.dll": "Python",
    "zlib1.dll": "Python", "vcruntime140*.dll": "Python",   # vcruntime は Python の LICENSE の Microsoft Distributable Code の節
    "sqlite3.dll": "Python",   # SQLite はパブリックドメイン
    "tcl86t.dll": "TclTk", "tk86t.dll": "TclTk", "tcl9*.dll": "TclTk",
    "libtommath.dll": "TclTk",   # Tcl 9 の大きい数の計算。パブリックドメイン（The LibTom license）
    "api-ms-win-*.dll": "Python", "ucrtbase.dll": "Python",
}
# Python の LICENSE に入らない部品の節がある「取り込んだ部品の許諾」の頁（Doc/html/license.html）に、必ず在るはずの見出し
INCORPORATED = ("OpenSSL", "expat", "libffi", "zlib", "libmpdec", "mimalloc")


def plain(page):
    """license.html → 文。本文の頭（最初の h1）から脇の欄の手前まで。"""
    start = page.find("<h1")
    end = page.find('<div class="sphinxsidebar"', start)
    body = page[start:end if end > 0 else len(page)]
    body = re.sub(r"<(script|style)\b.*?</\1>", "", body, flags=re.S)
    body = re.sub(r"</(p|pre|h1|h2|h3|h4|li|tr|div|section)>", "\n\n", body)
    body = html.unescape(re.sub(r"<[^>]+>", "", body)).replace("¶", "")
    return re.sub(r"\n{3,}", "\n\n", body).strip() + "\n"


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


def dist_file(name, pattern):
    """入っている部品 name の中の pattern（小文字で照らす）の最初のファイル。無ければ OSError。"""
    for f in importlib.metadata.files(name) or ():
        if fnmatch.fnmatch(str(f).replace("\\", "/").lower(), pattern):
            return str(f.locate())
    raise OSError("%s の許諾のファイル（%s）が無い" % (name, pattern))


def tcltk(base):
    """Tcl/Tk の許諾の全文。8.6 は Python の tcl フォルダ・9 は DLL の中（zipfs）にある。"""
    old = os.path.join(base, "tcl", "tk8.6", "license.terms")
    if os.path.isfile(old) or base != sys.base_prefix:
        return read(old)
    import tkinter
    got = []
    for dll in ("tcl90.dll", "tcl9tk90.dll"):
        try:
            tcl = tkinter.Tcl()
            tcl.call("zipfs", "mount", os.path.join(base, "DLLs", dll).replace("\\", "/"), "lic-" + dll)
            root = tcl.eval("lindex [glob //zipfs:/lic-%s/*_library/license.terms] 0" % dll)
            got.append(tcl.eval("set f [open {%s}]; set d [read $f]; close $f; set d" % root))
        except tkinter.TclError as e:
            raise OSError("%s の許諾を読めない（%s）" % (dll, e)) from None
    return "\n\n".join("%s\n\n%s" % x for x in zip(("Tcl", "Tk"), got))


def texts(base=None):
    """→ {書く名前: 本文}。無い物があれば OSError。"""
    base = base or sys.base_prefix
    page = plain(read(os.path.join(base, "Doc", "html", "license.html")))
    lost = [w for w in INCORPORATED if w not in page]
    if lost:
        raise OSError("Python の取り込んだ部品の許諾の頁に %s が無い" % " ".join(lost))
    return {
        "Python-LICENSE.txt": read(os.path.join(base, "LICENSE.txt")),
        "Python-incorporated-software.txt": page,
        "Tcl-Tk-license.terms.txt": tcltk(base),
        "Pillow-LICENSE.txt": read(dist_file("pillow", "pillow-*.dist-info/licenses/license")),
        "PyInstaller-COPYING.txt": read(dist_file("pyinstaller", "pyinstaller-*.dist-info/*copying.txt")),
    }


def unknown_dlls(dist):
    """ビルドした中身の DLL・pyd で、DLLS にも Pillow にも当たらない物。"""
    bad = []
    for top, _dirs, names in os.walk(dist):
        rel = os.path.relpath(top, dist).replace("\\", "/").split("/")
        for n in names:
            low = n.lower()
            if not low.endswith((".dll", ".pyd")) or "PIL" in rel or "pillow.libs" in rel:
                continue
            if not any(fnmatch.fnmatch(low, p) for p in DLLS):
                bad.append(n)
    return sorted(bad)


def main(argv):
    if len(argv) != 1 or not os.path.isdir(argv[0]):
        sys.stderr.write(__doc__)
        return 2
    bad = unknown_dlls(argv[0])
    if bad:
        sys.stderr.write("collect_licenses: 許諾の分からない DLL がある: %s\n" % " ".join(bad))
        return 1
    try:
        got = texts()
    except (OSError, importlib.metadata.PackageNotFoundError) as e:
        sys.stderr.write("collect_licenses: 許諾の全文を集められない（%s）\n" % e)
        return 1
    out = os.path.join(argv[0], "licenses")
    os.makedirs(out, exist_ok=True)
    for name, body in got.items():
        if len(body) < 200:
            sys.stderr.write("collect_licenses: %s が短すぎる\n" % name)
            return 1
        with open(os.path.join(out, name), "w", encoding="utf-8", newline="\r\n") as f:
            f.write(body)
    print("許諾の全文: %d 個" % len(got))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
