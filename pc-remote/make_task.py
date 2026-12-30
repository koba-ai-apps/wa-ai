"""予定作業「pc-remote」を登録する（task.xml の __USER__・__PYTHONW__・__DIR__ を埋めた写しを作り、schtasks で入れる）。

使い方（どのウィンドウからでも同じ）:
  python pc-remote/make_task.py <pythonw.exe の本当の置き場> [利用者・既定は今の利用者 PC名\\USERNAME（ドメインの PC はドメイン名）]
  --dry-run を付けると写しを作るだけで登録しない。
- 写しは <置き場>/task-filled.xml（schtasks /xml は UTF-16 でないと「エンコードを切り替えることができません」で断る＝UTF-16 で書く）。
- schtasks はこの台本の中から直接呼ぶ（PowerShell の %USERPROFILE% が展開されない・Git Bash が /create を道に書き換える問題を避ける）。
- 値は XML の決まりで包む（利用者名やフォルダ名の & < など）。pythonw は「ある・名前が pythonw.exe・WindowsApps の呼び出し口でない」を確かめる。
"""
import os
import subprocess
import sys
from xml.sax.saxutils import escape

import pcr_defaults

HERE = os.path.dirname(os.path.abspath(__file__))


def check_pythonw(path):
    if not os.path.isfile(path):
        sys.exit("pythonw が無い: %s" % path)
    if os.path.basename(path).lower() != "pythonw.exe":
        sys.exit("pythonw.exe を渡してください（python.exe だと黒い窓が出っぱなしになる）: %s" % path)
    if "windowsapps" in path.lower():
        sys.exit("WindowsApps の呼び出し口は使わない（本当の置き場を渡す）: %s" % path)


def _sam_name():
    """Windows が答える今の利用者の「PC名\\利用者」（ドメインの PC は「ドメイン\\利用者」）。分からなければ None。"""
    try:
        import ctypes
        from ctypes import wintypes
        f = ctypes.windll.secur32.GetUserNameExW
        f.restype = wintypes.BOOLEAN   # 本物は BOOLEAN（1 バイト）＝既定の int で読むと上の桁の残りを「成功」と読みうる
    except (ImportError, AttributeError, OSError):
        return None
    n = wintypes.DWORD(0)
    f(2, None, ctypes.byref(n))   # 2＝NameSamCompatible（まず大きさを聞く）
    if not n.value:
        return None
    buf = ctypes.create_unicode_buffer(n.value + 1)
    return buf.value if f(2, buf, ctypes.byref(n)) else None


def default_user(env=None, sam=_sam_name):
    """ワークグループの PC で USERDOMAIN が「WORKGROUP」になっていることがある（PC）＝それを入れると利用者が見つからない。
    Windows に「PC名\\利用者」を聞き、聞けなければ USERDOMAIN（空か WORKGROUP なら COMPUTERNAME）\\USERNAME。"""
    env = os.environ if env is None else env
    name = sam() if sam is not None else None
    if name and "\\" in name and not name.upper().startswith("WORKGROUP\\"):
        return name
    dom = env.get("USERDOMAIN", "")
    if not dom or dom.upper() == "WORKGROUP":
        dom = env.get("COMPUTERNAME", "") or dom
    return "%s\\%s" % (dom, env.get("USERNAME", ""))


RUN_HIGHEST = "<RunLevel>HighestAvailable</RunLevel>"
RUN_LIMITED = "<RunLevel>LeastPrivilege</RunLevel>"
# タスク スケジューラに出る説明。公開のビルドは task.xml の中の古い名前を出さない
DESC_OWN = "<Description>pc-remote (hand remote from the phone over adb reverse, 127.0.0.1:18777)</Description>"
DESC_PUBLIC = "<Description>Wa-Ai server (lets your phone and the Wa-Ai desktop app reach this PC)</Description>"


def _swap(text, old, new):
    if old not in text:
        sys.exit("task.xml に無い: " + old)
    return text.replace(old, new, 1)


def build(user, pythonw, workdir=None, args=None, highest=True):
    """workdir・args を渡せる（入れた pc-remote.exe は「serve」だけ・作業の場所は入れた所）。既定は今までの python の形。
    highest が偽＝普段の権限で常駐する（公開版の既定）。"""
    workdir = workdir or HERE
    if args is None:
        args = '"%s" serve' % os.path.join(workdir, "pc_remote.py")
    with open(os.path.join(HERE, "task.xml"), encoding="utf-8") as f:
        text = f.read()
    if not highest:
        text = _swap(text, RUN_HIGHEST, RUN_LIMITED)
    if pcr_defaults.FLAVOR == "public":
        text = _swap(text, DESC_OWN, DESC_PUBLIC)
    for k, v in (("__ARGS__", args), ("__USER__", user), ("__PYTHONW__", pythonw), ("__DIR__", workdir), ("__TASK__", pcr_defaults.TASK_NAME)):   # 段1b-1: 予定作業の名前（自分用は pc-remote）
        if k not in text:
            sys.exit("task.xml に無い: " + k)
        text = text.replace(k, escape(v, {'"': "&quot;"}))
    return text.replace('encoding="UTF-8"', 'encoding="UTF-16"', 1)


def register(xml_text, dst, runner=subprocess.run):
    """埋めた xml を dst へ UTF-16 で書いて schtasks で入れる（終わりのコードを返す）。"""
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    with open(dst, "w", encoding="utf-16") as f:
        f.write(xml_text)
    return runner(["schtasks", "/create", "/tn", pcr_defaults.TASK_NAME, "/xml", dst, "/f"]).returncode


def main(argv):
    dry = "--dry-run" in argv
    args = [a for a in argv if a != "--dry-run"]
    if not 1 <= len(args) <= 2:
        sys.exit(__doc__)
    pythonw = os.path.abspath(args[0])
    user = args[1] if len(args) == 2 else default_user()
    check_pythonw(pythonw)
    dst = os.path.join(pcr_defaults.data_dir(), "task-filled.xml")   # 自分用は <置き場>（前と同じ）
    if dry:
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        with open(dst, "w", encoding="utf-16") as f:
            f.write(build(user, pythonw))
        print("写し: %s（利用者 %s）" % (dst, user))
        return 0
    print("写し: %s（利用者 %s）" % (dst, user))
    return register(build(user, pythonw), dst)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
