# -*- coding: utf-8 -*-
"""組む時の既定（pcr_defaults_private.py）を書く。installer/build.sh が一番先に呼ぶ。

  python gen_defaults.py <書く置き場>

- どちらの組み方か: TACT_FLAVOR=public か公開の写しの印 .waai-public-copy → 公開（FLAVOR="public"・公開の既定のままの生成物を書く）。
  それ以外は tact-private/defaults.properties から <置き場>/pcr_defaults_private.py を書く（無ければ組まずに止まる＝終わりのコード 1）。
  どちらでも生成物を必ず書く（ビルドした exe は焼いた物だけが正＝無ければ起動しない・古い物は書き直す）。
- 追跡外の pc-remote/pcr_defaults_private.py が置いてあれば止まる（pathex の先頭の手元の物が焼いた物に勝って自分用の値が公開のビルドへ入るのを防ぐ）。
- 段1b-1: 同じ置き場へ inst-defines.iss も書く（pc-remote.iss が /DDefsFile= で #include する＝AppId・AppName・発行者・予定作業の名前・置き場）。
- 標準出力の 1 行目は組み方（own か public）・2 行目は組む版（public は tact-public/version.properties の name=・own は pc_remote.py の `VERSION = "…"` の行）。build.sh が拾う。
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))   # pc-remote/
import pcr_defaults as pd  # noqa: E402

GEN_NAME = "pcr_defaults_private.py"
ISS_NAME = "inst-defines.iss"
VERSION_INFO_NAME = "version-info.txt"   # 公開版の exe の版の資料（PyInstaller の version=・spec が読む）


def version_info(version, description="Wa-Ai Server", product="Wa-Ai", company="Wa-Ai developers"):
    """exe の「ファイルの説明」等。タスク マネージャー・管理者の確認・ファイアウォールの確認は、ファイル名（pc-remote.exe）でなくこれを出す。"""
    nums = tuple(int(x) for x in (version.split(".") + ["0", "0", "0"])[:4])
    strings = (("CompanyName", company), ("FileDescription", description), ("FileVersion", version), ("InternalName", product),
               ("LegalCopyright", company), ("OriginalFilename", "pc-remote.exe"), ("ProductName", product), ("ProductVersion", version))
    return ("VSVersionInfo(\n"
            "  ffi=FixedFileInfo(filevers=%r, prodvers=%r, mask=0x3f, flags=0x0, OS=0x40004, fileType=0x1, subtype=0x0, date=(0, 0)),\n"
            "  kids=[StringFileInfo([StringTable('040904B0', [%s])]), VarFileInfo([VarStruct('Translation', [1033, 1200])])])\n"
            % (nums, nums, ", ".join("StringStruct(%r, %r)" % kv for kv in strings)))


VERSION_LINE = re.compile(r'^VERSION = "([0-9]+\.[0-9]+(?:\.[0-9]+)?)"$', re.M)   # build.sh・publish.sh の sed と同じ行（行末に注釈を付けない）


def source_version(here):
    """自分用の版＝pc_remote.py の `VERSION = "…"` の行。読めなければ ValueError。"""
    try:
        with open(os.path.join(here, "pc_remote.py"), encoding="utf-8") as f:
            m = VERSION_LINE.search(f.read())
    except OSError as e:
        raise ValueError("pc_remote.py が読めない: %s" % e)
    if not m:
        raise ValueError("pc_remote.py の VERSION の行が読めない（VERSION = \"1.2.3\" の形）")
    return m.group(1)


def main(argv, env=None, here=None):
    if len(argv) != 1:
        sys.stderr.write(__doc__)
        return 2
    out = argv[0]
    here = here or os.path.dirname(HERE)   # pc-remote/（印・tact-private/ はこの親＝リポジトリの根）
    stray = os.path.join(here, GEN_NAME)
    if os.path.exists(stray):
        sys.stderr.write("gen_defaults: 手元に %s がある（追跡外の置き物・組みに混ざるので消してから組む）\n" % stray)
        return 1
    try:
        flavor = pd.build_flavor(env, here)
        if flavor == "own":
            with open(pd.private_path(here), encoding="utf-8") as f:
                vals = pd.private_values(pd.parse_properties(f.read()))
        else:
            vals = dict(pd.PUBLIC_DEFAULTS)
        iss = pd.render_iss_defines(vals)   # 形が違えばここで ValueError（何も書かずに止まる）
        version = pd.read_public_version() if flavor == "public" else source_version(here)
    except ValueError as e:
        sys.stderr.write("gen_defaults: %s\n" % e)
        return 1
    os.makedirs(out, exist_ok=True)
    dst = os.path.join(out, GEN_NAME)
    if os.path.exists(dst):
        os.remove(dst)
    with open(dst, "w", encoding="utf-8", newline="\n") as f:
        f.write(pd.render_module(vals))
        if flavor == "public":   # ビルドした exe は版のファイルを持たない＝ここで焼く
            f.write("PUBLIC_VERSION = %r\n" % version)
    with open(os.path.join(out, ISS_NAME), "w", encoding="utf-8-sig", newline="\n") as f:   # iss（UTF-8 BOM・LF）と同じ形
        f.write(iss)
    info = os.path.join(out, VERSION_INFO_NAME)
    if os.path.exists(info):   # 前の組みの物を混ぜない
        os.remove(info)
    if flavor == "public":
        with open(info, "w", encoding="utf-8", newline="\n") as f:
            f.write(version_info(version))
    print(flavor)
    print(version)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
