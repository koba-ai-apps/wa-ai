#!/usr/bin/env bash
# サーバーのインストーラーを組む（組む台＝PC か PC の Git Bash で）。
#   bash pc-remote/installer/build.sh            → <置き場>-build/out/pc-remote-setup-<版>.exe と sha256
# 1. 組む道具の venv（<置き場>-build/venv・リポジトリの外）に requirements-build.txt を --require-hashes で入れる
# 2. PyInstaller（pc-remote.spec）→ dist/pc-remote（pc-remote.exe・pc-remote-cmd.exe・_internal）
# 3. ビルドした物の確かめ（--version が pc_remote.VERSION と同じ・qr-win の部品がある・.cs と task.xml が中にある）
# 4. Defender で dist を検める（誤って消される物を配らない）
# 5. Inno Setup 7 の ISCC で setup を組む（jrsoftware.org の公式・PC は利用者だけの形＝%LOCALAPPDATA%\Programs\Inno Setup 7）→ 64MB 以下・Defender
# 配るのは publish.sh（署名して 配布サーバー へ）。
# 組む時の既定は gen_defaults.py が書く。軸 TACT_FLAVOR（own＝既定／public）か公開の写しの印 .waai-public-copy で
#   公開の組み方（自分用の値を読まない・同梱は公開の既定）。それ以外で tact-private/defaults.properties が無ければ組まずに止まる。
#   自分用の組み方は tact-private/defaults.properties から pcr_defaults_private.py を書いて同梱する（$B/gen・リポジトリの外・追跡しない）。
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
src="$(cd "$here/.." && pwd)"
B="${PC_REMOTE_BUILD:-$HOME/.own/pc-remote-build}"
PY="${PY:-$LOCALAPPDATA/Python/pythoncore-3.14-64/python.exe}"
ISCC="${ISCC:-}"
if [ -z "$ISCC" ]; then   # PC は利用者だけの形で入れた（%LOCALAPPDATA%\Programs）・Program Files の物もある時はそちら
  for c in "/c/Program Files/Inno Setup 7/ISCC.exe" "$(cygpath -u "$LOCALAPPDATA")/Programs/Inno Setup 7/ISCC.exe"; do
    [ -f "$c" ] && { ISCC="$c"; break; }
  done
fi
[ -f "$PY" ] || { echo "Python 3.14 がありません: $PY（PY= で渡す）" >&2; exit 1; }
[ -f "$ISCC" ] || { echo "Inno Setup 7 がありません: $ISCC（README の 1.66「組む台の用意」）" >&2; exit 1; }
# 0: どちらの組み方か決め、自分用なら既定（pcr_defaults_private.py）を書く＝無ければここで止まる
export PCR_GEN_DIR="$B/gen"
gen_out="$("$PY" "$here/gen_defaults.py" "$(cygpath -w "$PCR_GEN_DIR")")" || { echo "組む既定を決められない（上の理由）" >&2; exit 1; }
flavor="$(printf '%s\n' "$gen_out" | tr -d '\r' | sed -n 1p)"
case "$flavor" in own|public) ;; *) echo "gen_defaults の答えが変: $flavor" >&2; exit 1;; esac
echo "組み方 $flavor"
# 版: gen_defaults.py の 2 行目＝自分用は pc_remote.py の VERSION の行・公開の組み方は pcr_defaults.PUBLIC_VERSION。ビルドした物の --version と照らす（下の 3）
ver="$(printf '%s\n' "$gen_out" | tr -d '\r' | sed -n 2p)"
case "$ver" in [0-9]*.[0-9]*) ;; *) echo "pc_remote.py の VERSION を読めません（gen_defaults の答え: $ver）" >&2; exit 1;; esac
echo "版 $ver"

# 1
pyv() { "$1" -c 'import sys; print(sys.version)' 2>/dev/null | tr -d '\r'; }
# Python を替えたら作り直す（前の venv を使い回すと、古い Python のまま固まる）
if [ "$(pyv "$B/venv/Scripts/python.exe")" != "$(pyv "$PY")" ]; then "$PY" -m venv --clear "$B/venv" || exit 1; fi
echo "Python $("$B/venv/Scripts/python.exe" -V | tr -d '\r')"
"$B/venv/Scripts/python.exe" -m pip install -q --disable-pip-version-check --require-hashes --only-binary=:all: \
  -r "$(cygpath -w "$here/requirements-build.txt")"

# 2
rm -rf "$B/dist" "$B/work"
( cd "$B" && "$B/venv/Scripts/pyinstaller.exe" --noconfirm --log-level WARN --distpath "$(cygpath -w "$B/dist")" \
    --workpath "$(cygpath -w "$B/work")" "$(cygpath -w "$here/pc-remote.spec")" )
d="$B/dist/pc-remote"

# 3
got="$("$d/pc-remote-cmd.exe" --version | tr -d '\r')"
case "$got" in "pc-remote $ver"*) ;; *) echo "固めた物の版が違う: $got" >&2; exit 1;; esac
for f in chooser.cs screencap.cs task.xml; do [ -f "$d/_internal/$f" ] || { echo "中に $f が無い" >&2; exit 1; }; done
[ ! -e "$d/_internal/numpy" ] || { echo "numpy が入っている（spec の excludes）" >&2; exit 1; }
# ビルドした中身（Python・PyInstaller・Pillow・Tcl/Tk）の許諾の全文を dist の licenses/ へ（インストーラーは dist を丸ごと入れる）
"$B/venv/Scripts/python.exe" "$(cygpath -w "$here/collect_licenses.py")" "$(cygpath -w "$d")" || { echo "許諾の全文が足りない（上の理由）" >&2; exit 1; }
"$d/pc-remote-cmd.exe" selftest || { echo "固めた物の selftest が通らない" >&2; exit 1; }   # tkinter・ImageGrab・ssl・qr・.cs・署名
# 同梱の既定が組み方どおりか（selftest の「defaults: flavor=」の行＝自分用なら own・公開なら public・日本語の字を含まない形で拾う）
st_out="$("$d/pc-remote-cmd.exe" selftest | tr -d '\r')" || true   # 一度変数に受けてから照らす（grep -q が先に閉じて pipefail で誤止めするのを避ける）
grep -aq "defaults: flavor=$flavor " <<<"$st_out" || { echo "同梱の既定が組み方（$flavor）と違う" >&2; exit 1; }
echo "固めた物: $(du -sh "$d" | cut -f1)・$got・既定 $flavor"

# 4
mp="/c/Program Files/Windows Defender/MpCmdRun.exe"
if [ -f "$mp" ]; then
  "$mp" -Scan -ScanType 3 -File "$(cygpath -w "$d")" -DisableRemediation >/dev/null || { echo "Defender が見つけた物がある（配らない）" >&2; exit 1; }
  echo "Defender: 見つけた物なし"
else
  echo "★Defender の MpCmdRun が無い＝検めていない"
fi

# 5
mkdir -p "$B/out"
"$ISCC" //Q "//DAppVersion=$ver" "//DSrc=$(cygpath -w "$d")" "//DDefsFile=$(cygpath -w "$PCR_GEN_DIR/inst-defines.iss")" "//O$(cygpath -w "$B/out")" "$(cygpath -w "$here/pc-remote.iss")"
out="$B/out/pc-remote-setup-$ver.exe"
size=$(stat -c %s "$out")
[ "$size" -le $((64 * 1024 * 1024)) ] || { echo "setup が 64MB を越えた（$size）＝配布サーバーが受けない" >&2; exit 1; }
if [ -f "$mp" ]; then
  "$mp" -Scan -ScanType 3 -File "$(cygpath -w "$out")" -DisableRemediation >/dev/null || { echo "Defender が setup に見つけた物がある（配らない）" >&2; exit 1; }
fi
echo "setup: $out（$size バイト）sha256 $(sha256sum "$out" | cut -d' ' -f1)"
