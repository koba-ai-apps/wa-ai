# -*- coding: utf-8 -*-
"""ビルドしたサーバー（pc-remote.exe・pc-remote-cmd.exe）の入口（PyInstaller の spec＝installer/pc-remote.spec が使う）。

先に振り分ける物（pc_remote.main は命令の指定が要る・__main__ と pc_remote の写しを2つ作らない）:
  --version         版（例 pc-remote（exe））
  qr-win            QR のウィンドウ（サーバーが子として起こす・pair_qr_win.main・終わりは os._exit）
  setup｜unsetup｜stop｜firewall｜use-network   インストーラーから・スタートメニューの近道（pcr_install）
  open-log          記録を開く（スタートメニュー）
  update [--yes] [--check]   更新（pcr_update）
それ以外は pc_remote.main へ（serve・list・revoke・pair-export…今の命令のまま）。
思わぬ例外は記録（<置き場>/pc-remote.log）へ書いて 1 で終える＝ウィンドウなしの exe が「Unhandled exception」のウィンドウで止まり続けない。
"""
import io
import os
import sys


def _unshare_dll_dir():
    """PyInstaller の起動部は DLL の探し先に _internal を足し、子のプロセスへ引き継ぐ＝サーバーが起こす adb・openssl・csc・claude 等が
    _internal の古い DLL を拾わないよう戻す。"""
    if getattr(sys, "frozen", False) and sys.platform == "win32":
        try:
            import ctypes
            ctypes.windll.kernel32.SetDllDirectoryW(None)
        except (AttributeError, OSError):
            pass


def _lock_env():
    """ビルドした公開のビルド（管理者で動く）: 環境変数の OpenSSL の設定（追加の DLL を読ませられる）を読まずに OpenSSL を起こしてから、
    値は元に戻す（起こす CLI・ターミナルは利用者の値を受け継ぐ。設定の読み込みはこの処理で 1 回だけ＝戻しても読み直さない）。
    SSLKEYLOGFILE だけは消したまま（この処理の通信の鍵を書き出させない）。ssl・hashlib を読み込む前に呼ぶ。"""
    if not getattr(sys, "frozen", False):
        return
    import pcr_defaults
    if pcr_defaults.FLAVOR != "public":
        return
    os.environ.pop("SSLKEYLOGFILE", None)
    old = {name: os.environ.pop(name, None) for name in ("OPENSSL_CONF", "OPENSSL_MODULES", "OPENSSL_ENGINES")}
    os.environ["OPENSSL_CONF"] = "NUL" if sys.platform == "win32" else os.devnull
    try:
        import hashlib
        import ssl
        ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        hashlib.sha256(b"")
    finally:
        os.environ.pop("OPENSSL_CONF", None)
        os.environ.update({name: value for name, value in old.items() if value is not None})


def selftest():
    """ビルドした中身が後から読む部品まで動くか（build.sh の 3）: tkinter のウィンドウ・PIL.ImageGrab・ssl・qr・msg・.cs と task.xml・署名の確かめ。"""
    ok = True

    def check(name, f):
        nonlocal ok
        try:
            f()
            print("ok   " + name)
        except Exception as e:   # noqa: BLE001
            ok = False
            print("FAIL %s: %s: %s" % (name, type(e).__name__, e))
    import pc_remote as pr

    def tk():
        import tkinter
        r = tkinter.Tk()
        r.withdraw()
        r.update()
        r.destroy()

    def grab():
        from PIL import Image, ImageGrab
        Image.new("RGB", (8, 8)).save(io.BytesIO(), "JPEG")   # 中の DLL（_imaging・JPEG）が読める
        try:
            ImageGrab.grab(bbox=(0, 0, 8, 8))
        except OSError:   # 画面が描かれていない（誰もログオンの画面を見ていない・リモートの切れた後）＝部品は読めている
            print("     （画面を撮れない＝描かれていない画面。部品は読めています）")

    def tls():
        import ssl
        ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER).minimum_version = ssl.TLSVersion.TLSv1_3

    def cert():   # 証明書を同梱の OpenSSL で作れて、TLS の待ち受けに使える
        import ssl
        import tempfile
        import pcr_cert
        with tempfile.TemporaryDirectory() as d:
            c, k = os.path.join(d, "c.pem"), os.path.join(d, "k.pem")
            pcr_cert.make(c, k, "selftest", 1)
            ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER).load_cert_chain(c, k)

    def qrmsg():
        import msg
        import qr
        assert qr.encode("KR1 test") if hasattr(qr, "encode") else qr
        assert msg

    def files():
        for p in (pr.CAP_SRC, pr.CHOOSER_SRC):
            assert os.path.isfile(p), p
        import make_task
        assert os.path.isfile(os.path.join(make_task.HERE, "task.xml"))

    def sig():
        import pcr_update
        import release_keys
        assert not pcr_update.rsa_verify(b"x", b"\x00" * 384, release_keys.KEYS[1])
    def defaults():   # 組む時に焼いた既定（自分用 own か公開 public）が読めている
        import pcr_defaults
        assert pcr_defaults.FLAVOR in pcr_defaults.FLAVORS and pcr_defaults.PKG_REMOTE and pcr_defaults.data_dir()
        print("     defaults: flavor=%s data_dir=%s" % (pcr_defaults.FLAVOR, pcr_defaults.data_dir()))   # build.sh が拾う＝字の並びは変えない
    for n, f in (("tkinter", tk), ("PIL.ImageGrab", grab), ("ssl TLS1.3", tls), ("証明書", cert), ("qr・msg", qrmsg), (".cs・task.xml", files), ("署名", sig), ("組む時の既定", defaults)):
        check(n, f)
    print(pr.version_text())
    return 0 if ok else 1


def run(argv):
    import pc_remote
    pc_remote.safe_console()   # setup・update 等の exe の命令もウィンドウの字の表で落ちない
    head = argv[0] if argv else ""
    if head in ("--version", "-V", "version"):
        import pc_remote
        if sys.stdout is not None:
            print(pc_remote.version_text())
        else:
            import pcr_update
            pcr_update._box(pc_remote.version_text())
        return 0
    if head == "qr-win":
        import pair_qr_win
        sys.argv = [sys.argv[0]] + argv[1:]
        rc = pair_qr_win.main()
        try:
            sys.stdout.flush()
        except (OSError, ValueError, AttributeError):
            pass
        os._exit(rc)   # pair_qr_win の __main__ と同じ（読むスレッドの残りで終わり際に落ちない）
    if head == "open-log":   # スタートメニューの「記録を開く」（サーバーを動かす利用者の記録・まだ無ければその置き場）
        log = os.path.join(pc_remote.home(), "pc-remote.log")
        os.startfile(log if os.path.isfile(log) else pc_remote.home())
        return 0
    if head == "selftest":
        return selftest()
    if head in ("setup", "unsetup", "stop", "firewall", "use-network"):
        import pcr_install
        return pcr_install.main(argv)
    if head == "update":
        import pcr_update
        return pcr_update.main(argv[1:])
    import pc_remote
    return pc_remote.main(argv)


def main():
    _unshare_dll_dir()
    try:
        _lock_env()   # 失敗しても「Unhandled exception」のウィンドウで止まらず、下の受けで記録して 1 で終える
        return run(sys.argv[1:])
    except SystemExit:
        raise
    except BaseException as e:   # noqa: BLE001
        try:
            import traceback
            import pc_remote
            pc_remote.log("受け口の入口で落ちました（%s）: %s" % (
                type(e).__name__, pc_remote.mask_secrets(traceback.format_exc())[-1500:]))
        except Exception:   # noqa: BLE001
            pass
        return 1


if __name__ == "__main__":
    sys.exit(main())
