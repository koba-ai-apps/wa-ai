# -*- mode: python ; coding: utf-8 -*-
# サーバーを固める（PyInstaller 6.22.3・onedir・exe 2 本で中身を共有）。組むのは installer/build.sh から。
#   pc-remote.exe      ウィンドウなし（予定作業の serve・デスクトップの pair-qr・QR のウィンドウの子 qr-win・スタートメニューの update）
#   pc-remote-cmd.exe  黒いウィンドウあり（ssh で打つ list・revoke・--version・update --yes／インストーラーの setup・unsetup・stop）
# dxcam・numpy は入れない（撮るのは screencap.exe が一番手・dxcam は控え＝無ければ ImageGrab・大きさを 64MB の内に）。
import os

HERE = os.path.dirname(os.path.abspath(SPECPATH))   # pc-remote/
# build.sh が gen_defaults.py で pcr_defaults_private.py（組み方どおりの既定・公開の組み方でも FLAVOR="public" で書く）を書いた置き場
GEN = os.environ.get("PCR_GEN_DIR") or ""

a = Analysis(
    [os.path.join(HERE, "pcr_entry.py")],
    pathex=([GEN] if GEN else []) + [HERE],   # 生成物（焼いた既定）を先に＝手元の同名の物に負けない
    datas=[(os.path.join(HERE, n), ".") for n in ("chooser.cs", "screencap.cs", "task.xml")]
    + [(os.path.join(HERE, "installer", "pc-remote.ico"), ".")],
    hiddenimports=["pc_remote", "msg", "qr", "pair_qr_win", "make_task", "setup_pc", "pcr_install", "pcr_update", "release_keys", "pcr_defaults", "pcr_site", "pcr_cert", "pcr_devices",
                   ] + (["pcr_defaults_private"] if GEN and os.path.isfile(os.path.join(GEN, "pcr_defaults_private.py")) else []) + [
                   "PIL.Image", "PIL.ImageGrab", "tkinter", "tkinter.font"],
    excludes=["dxcam", "numpy", "cv2", "comtypes", "unittest", "pydoc", "test", "_zstd", "compression.zstd"],   # zstd は使わない（許諾の要る部品を増やさない）
    noarchive=False,
)
pyz = PYZ(a.pure)
common = dict(exclude_binaries=True, debug=False, strip=False, upx=False, disable_windowed_traceback=True,
              target_arch="x86_64", icon=os.path.join(HERE, "installer", "pc-remote.ico"))
# 公開版: タスク マネージャー・管理者の確認に出る名前（gen_defaults.py が書く）
if GEN and os.path.isfile(os.path.join(GEN, "version-info.txt")):
    common["version"] = os.path.join(GEN, "version-info.txt")
gui = EXE(pyz, a.scripts, [], name="pc-remote", console=False, **common)
cmd = EXE(pyz, a.scripts, [], name="pc-remote-cmd", console=True, **common)
coll = COLLECT(gui, cmd, a.binaries, a.datas, strip=False, upx=False, name="pc-remote")
