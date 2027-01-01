#!/usr/bin/env bash
# publish.sh が、組みとパッケージ名・版の食い違いを断るかの試験（Git Bash）。偽の置き場・偽の exe・その場で作る試験だけの鍵で --out を回す＝配布サーバーにも本物の鍵にも触らない。
#   bash pc-client/test_publish.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
[ -f "$here/publish.sh" ] || { echo "publish.sh が無い置き場（公開の写し）＝飛ばす"; exit 0; }
tmp="$(mktemp -d)"
trap 'rm -r "$tmp"' EXIT
t="$tmp/tree"
mkdir -p "$t/pc-client/app" "$t/tact-private" "$t/tact-public" "$tmp/home/.own/pc-remote-release"
cp "$here/publish.sh" "$t/pc-client/"
cp "$here/app/build.rs" "$t/pc-client/app/"
printf 'version = "0.9.1"\n' > "$t/pc-client/app/Cargo.toml"
openssl genrsa -out "$tmp/home/.own/pc-remote-release/sign-key-1.pem" 2048 2> /dev/null
own_props() { printf 'pc.pkg.update=%s\n' "$1" > "$t/tact-private/defaults.properties"; }
fake_exe() { printf '#!/bin/sh\necho "tact-pc-version: %s %s abc1234 2026-01-01 00:00"\n' "$2" "$3" > "$1"; chmod +x "$1"; }
own_props test.tact.pc
printf '# version\nname=1.2.3\ncode=4\n' > "$t/tact-public/version.properties"
fake_exe "$tmp/own.exe" 0.9.1 own
fake_exe "$tmp/pub.exe" 1.2.3 public
fake_exe "$tmp/oldpub.exe" 1.2.2 public
pub_pkg=io.github.kobaaiapps.waai.pc
fails=0
n=0
run() {   # 組み exe → 終わりのコード（置き場は $tmp/out$n）
    n=$((n + 1))
    HOME="$tmp/home" KEY=1 TACT_FLAVOR="$1" bash "$t/pc-client/publish.sh" --out "$tmp/out$n" --exe "$2" > "$tmp/log" 2>&1
}
ok() {   # 名前 組み exe パッケージ名 版
    if run "$2" "$3" && grep -q "\"version_name\": \"$5\".*\"package\": \"$4\"" "$tmp/out$n/app/$4/latest"; then echo "ok   $1"; else echo "FAIL $1"; cat "$tmp/log"; fails=1; fi
}
refused() {   # 名前 組み exe
    if ! run "$2" "$3" && [ ! -e "$tmp/out$n" ]; then echo "ok   $1"; else echo "FAIL $1"; cat "$tmp/log"; fails=1; fi
}
ok "自分用の組みは自分用の名前で置ける" own "$tmp/own.exe" test.tact.pc 0.9.1
ok "公開の組みは公開の名前と版で置ける" public "$tmp/pub.exe" "$pub_pkg" 1.2.3
refused "自分用の名前に公開の exe は置かない" own "$tmp/pub.exe"
refused "公開の名前に自分用の exe は置かない" public "$tmp/own.exe"
refused "版のファイルと違う公開の exe は置かない" public "$tmp/oldpub.exe"
refused "知らない組みは止める" both "$tmp/own.exe"
own_props "$pub_pkg"
refused "自分用の既定に公開の名前が書いてあれば止める" own "$tmp/own.exe"
own_props test.tact.pc
rm "$t/tact-public/version.properties"
refused "版のファイルが無ければ公開の組みは置かない" public "$tmp/pub.exe"
[ "$fails" = 0 ] && echo "全部通った" || exit 1
