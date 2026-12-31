#!/usr/bin/env bash
# PC 版のインストーラーを組む（公開の写しの中で・Inno Setup 7 のある台の Git Bash で）。先に `bash pc-client/build.sh`。
#   bash pc-client/installer/build.sh [<組んだ tact.exe>]   → pc-client/target/installer/waai-pc-setup-<版>.exe と sha256
# 入れる先・決めは waai-pc.iss の頭。
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
[ -e "$root/.waai-public-copy" ] || { echo "インストーラーは公開の組みだけ＝公開の写しの中で組む" >&2; exit 1; }
exe="${1:-$root/pc-client/target/release/tact.exe}"
[ -f "$exe" ] || { echo "組んだ exe がありません: $exe（bash pc-client/build.sh で組む）" >&2; exit 1; }
ISCC="${ISCC:-}"
if [ -z "$ISCC" ]; then
    for c in "/c/Program Files/Inno Setup 7/ISCC.exe" "$(cygpath -u "$LOCALAPPDATA")/Programs/Inno Setup 7/ISCC.exe"; do
        [ -f "$c" ] && { ISCC="$c"; break; }
    done
fi
[ -f "$ISCC" ] || { echo "Inno Setup 7 がありません（ISCC= で渡す）" >&2; exit 1; }
ver="$(sed -n 's/^name=//p' "$root/tact-public/version.properties" | tr -d '\r ')"
[[ "$ver" =~ ^[0-9]{1,3}(\.[0-9]{1,3}){2}$ ]] || { echo "版が読めない: '$ver'" >&2; exit 1; }
# 版を答えない exe は画面が開くので、中に印があるのを見てから起こす
grep -aq "tact-pc-version:" "$exe" || { echo "この exe は版を答えない＝組み直す" >&2; exit 1; }
got="$(TACT_NO_ENROLL=1 "$exe" --version | tr -d '\r')"
case "$got" in "tact-pc-version: $ver public "*) ;; *) echo "組んだ物（$got）が、版 $ver の公開の組みでない" >&2; exit 1 ;; esac
out="$root/pc-client/target/installer"
mkdir -p "$out"
"$ISCC" //Q "//DAppVersion=$ver" "//DExe=$(cygpath -aw "$exe")" "//DRoot=$(cygpath -w "$root")" "//O$(cygpath -w "$out")" "$(cygpath -w "$here/waai-pc.iss")"
setup="$out/waai-pc-setup-$ver.exe"
mp="/c/Program Files/Windows Defender/MpCmdRun.exe"
if [ -f "$mp" ]; then
    "$mp" -Scan -ScanType 3 -File "$(cygpath -w "$setup")" -DisableRemediation >/dev/null || { echo "Defender が見つけた物がある（配らない）" >&2; exit 1; }
    echo "Defender: 見つけた物なし"
fi
echo "setup: $setup（$(stat -c %s "$setup") バイト）sha256 $(sha256sum "$setup" | cut -d' ' -f1)"
