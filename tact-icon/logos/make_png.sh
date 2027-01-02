#!/usr/bin/env bash
# 各社のロゴの SVG → 透明な地の PNG（128×128）を作る台本。SVG を替えた・足した時だけ打つ（できた PNG はコミットする）。
# 描くのは Microsoft Edge（か Chrome）の画面なし（headless）＝グラデーション・マスク・ぼかしまで SVG の通りに出る。
#   bash tact-icon/logos/make_png.sh            … 全部作り直す
#   TACT_LOGO_BROWSER=<msedge.exe や chrome の道> bash … … 使う browser を言う
# 出る物: <名前>.png（色の付いた画像）・<名前>.ink.png（currentColor の単色の所を白で描いた物＝端末が本文の色で塗る）。
# 公開の写しには載せない（tact-public/export.sh の ALLOW に無い・禁止の型でも見る）。
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"

browser="${TACT_LOGO_BROWSER:-}"   # BROWSER は別の道具が使う名前なので読まない
if [ -z "$browser" ]; then
    for c in "${PROGRAMFILES:-}/Microsoft/Edge/Application/msedge.exe" "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" \
        "C:/Program Files/Google/Chrome/Application/chrome.exe" "$(command -v chromium 2>/dev/null || true)" "$(command -v google-chrome 2>/dev/null || true)"; do
        [ -n "$c" ] && [ -x "$c" ] && { browser="$c"; break; }
    done
fi
[ -n "$browser" ] || { echo "止める: Edge か Chrome が見つからない（TACT_LOGO_BROWSER=道 で言う）" >&2; exit 2; }

work="$(mktemp -d "${TMPDIR:-/tmp}/tact-logos.XXXXXX")"
trap 'rm -r "$work" 2>/dev/null || true' EXIT
native() { command -v cygpath > /dev/null 2>&1 && cygpath -m "$1" || printf '%s' "$1"; }

# render <名前> <出す PNG> <足す CSS>
render() {
    local html="$work/$2.html" out="$here/$2"
    {
        printf '<!doctype html><meta charset="utf-8"><style>html,body{margin:0;padding:0;overflow:hidden;background:transparent}'
        printf 'svg{display:block;width:512px!important;height:512px!important;color:#fff}%s</style>\n' "$3"
        cat "$here/$1.svg"
    } > "$html"
    rm -f "$out"
    "$browser" --headless --disable-gpu --hide-scrollbars --no-first-run --user-data-dir="$(native "$work/profile")" \
        --default-background-color=00000000 --force-device-scale-factor=0.25 --window-size=512,512 \
        --screenshot="$(native "$out")" "file:///$(native "$html")" > /dev/null 2>&1 || true
    [ -s "$out" ] || { echo "止める: $2 ができていない" >&2; exit 1; }
    echo "作った: $2"
}

for n in claude gemini antigravity qwen; do render "$n" "$n.png" ""; done
for n in codex cursor opencode goose; do render "$n" "$n.ink.png" ""; done
# kimi は2色（青の点と currentColor の K）＝2枚に分ける
render kimi kimi.png 'path[fill="currentColor"]{display:none}'
render kimi kimi.ink.png 'path:not([fill="currentColor"]){display:none}'
