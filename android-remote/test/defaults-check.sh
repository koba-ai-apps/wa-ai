#!/usr/bin/env bash
# 組む時の既定を書く defaults.sh が、悪い値（広すぎる網・私用でない網・許す網の外の配布サーバー・空の値・形の違うアプリ ID・tact-private/ が無い）で止まり、
# 公開の組み方（TACT_FLAVOR=public・公開用の写しの印）では空の既定と別のアプリ ID・cleartext false の manifest を書くか。
# 私たちの本物の tact-private/ からは、段1a の前に書いてあった値（Update.HOSTS・Addrs/Find/QrPair の網・manifest の名前）と同じ物が出るか。bash だけ。
# 値は試しの物（本物の網・住所ではない）。作りは android-callbridge/test/defaults-check.sh と同じ。
#   bash android-remote/test/defaults-check.sh      … test.sh が呼ぶ
set -u
unset TACT_FLAVOR   # 組み方は下の各試験が自分で指定する（TACT_FLAVOR=public の test.sh から持ち込まない）
src="$(cd "$(dirname "$0")/.." && pwd)"
T=$(mktemp -d "${TMPDIR:-/tmp}/tact-defaults.XXXXXX")
trap 'rm -r "$T"' EXIT
base='android.app_id=jp.example.tact
android.update.hosts=http://172.16.41.5:8791,http://100.64.0.67:8791
android.lan.nets=172.16.41.0/24=試しA,172.16.132.0/24=試しB
android.lan.where=試しの Wi-Fi
android.usage.src.p=試しの配り口
android.usage.src.t=試しのサーバー'
n=0; bad=0
mk() {   # 試しの木（android-remote/ と tact-private/・版のファイル）を作る
    rm -r "$T/p" 2>/dev/null; mkdir -p "$T/p/android-remote" "$T/p/tact-private" "$T/p/tact-public"
    cp "$src/defaults.sh" "$src/AndroidManifest.xml.in" "$T/p/android-remote/"
    cp "$src/../tact-public/version.properties" "$T/p/tact-public/"
}
try() {   # 期待（ok|ng）・置き換える行（鍵=値）…
    local want=$1 kv k got
    shift
    mk
    printf '%s\n' "$base" > "$T/p/tact-private/defaults.properties"
    for kv in "$@"; do
        k=${kv%%=*}
        grep -v "^$k=" "$T/p/tact-private/defaults.properties" > "$T/x"; echo "$kv" >> "$T/x"; mv "$T/x" "$T/p/tact-private/defaults.properties"
    done
    if bash "$T/p/android-remote/defaults.sh" "$T/g" "$T/m.xml" > "$T/out" 2>&1; then got=ok; else got=ng; fi
    n=$((n + 1))
    if [ "$got" = "$want" ]; then echo "ok   既定の書き出し: $want $*"; else echo "NG   既定の書き出し: 欲しい $want・出た $got: $* → $(tail -1 "$T/out")"; bad=$((bad + 1)); fi
}
has() { grep -qF -- "$2" "$1"; }          # ファイルに字がある
lacks() { ! grep -qF -- "$2" "$1"; }      # ファイルに字が無い
check() {   # 説明・条件（成り立てば ok）
    local what=$1
    shift
    n=$((n + 1))
    if "$@"; then echo "ok   $what"; else echo "NG   $what"; bad=$((bad + 1)); fi
}
D="$T/g/io/github/kobaaiapps/waai/core/Defaults.java"
try ok
try ok  "android.update.hosts=-"
try ok  "android.app_id=io.github.kobaaiapps.waai" "android.lan.nets=10.1.2.0/24" "android.update.hosts=http://10.1.2.3:8791"
try ng  "android.app_id="
try ng  "android.app_id=tact"
try ng  "android.app_id=Jp.example.tact"
try ng  "android.app_id=jp..tact"
try ng  "android.app_id=jp.example.1tact"
try ng  "android.app_id=jp.example.tact\"x"
try ng  "android.lan.nets="
try ng  "android.lan.nets=172.16.0.0/16"
try ng  "android.lan.nets=172.16.41.0/25"
try ng  "android.lan.nets=172.16.41.0/23"
try ng  "android.lan.nets=192.0.2.0/24"
try ng  "android.lan.nets=172.32.0.0/24"
try ng  "android.lan.nets=172.16.41.1/24"
try ng  "android.lan.nets=172.16.041.0/24"
try ng  "android.lan.nets=172.16.41.0/24,172.16.41.0/24"
try ng  "android.lan.nets=172.16.41.0/24=a\"b"
try ng  "android.lan.nets=172.16.41.0/24=a\\b"
try ng  "android.lan.nets=172.16.1.0/24,172.16.2.0/24,172.16.3.0/24,172.16.4.0/24,172.16.5.0/24"
try ng  "android.lan.where="
try ng  "android.usage.src.p="
try ng  "android.usage.src.t=a\"b"
try ng  "android.lan.where=a\\b"
try ng  "android.usage.src.p=0123456789012345678901234567890123456789012345678901234567890"
try ng  "android.update.hosts="
try ng  "android.update.hosts=https://172.16.41.5:8791"
try ng  "android.update.hosts=http://8.8.8.8:8791"
try ng  "android.update.hosts=http://172.16.11.5:8791"
try ng  "android.update.hosts=http://172.16.41.255:8791"
try ng  "android.update.hosts=http://172.16.41.5:99999"
try ng  "android.update.hosts=http://172.16.41.5:0"
try ng  "android.update.hosts=http://172.16.41.5"
try ng  "android.update.hosts=http://100.128.0.1:8791"
try ng  "android.update.hosts=http://172.16.41.1:1,http://172.16.41.2:1,http://172.16.41.3:1,http://172.16.41.4:1,http://172.16.41.5:1"
# 書いた中身（私たちの組み方の形）
try ok
check "既定の書き出し: 私たちの組み方の印" has "$D" 'PUBLIC = false'
check "既定の書き出し: アプリ ID" has "$D" 'APP_ID = "jp.example.tact";'
check "既定の書き出し: 配り口" has "$D" 'UPDATE_HOSTS = {"http://172.16.41.5:8791", "http://100.64.0.67:8791"};'
check "既定の書き出し: 網の頭" has "$D" 'LAN_PREFIXES = {"172.16.41.", "172.16.132."};'
check "既定の書き出し: 網の名前" has "$D" 'LAN_NAMES = {"試しA", "試しB"};'
check "既定の書き出し: 画面の文（網の言い方）" has "$D" 'WIFI_WHERE = "試しの Wi-Fi";'
check "既定の書き出し: 画面の文（使用量の元 p）" has "$D" 'USAGE_SRC_P = "試しの配り口";'
check "既定の書き出し: 画面の文（使用量の元 t）" has "$D" 'USAGE_SRC_T = "試しのサーバー";'
check "既定の manifest: package がアプリ ID" has "$T/m.xml" 'package="jp.example.tact"'
check "既定の manifest: authorities がアプリ ID の頭" has "$T/m.xml" 'authorities="jp.example.tact.objs"'
check "既定の manifest: action がアプリ ID の頭" has "$T/m.xml" '<action android:name="jp.example.tact.PAIR" />'
check "既定の manifest: cleartext は true" has "$T/m.xml" 'usesCleartextTraffic="true"'
check "既定の manifest: 書き替えていない印が残らない" lacks "$T/m.xml" '@APPID@'
# 名前の無い網は「網」・配布サーバー - は空
try ok  "android.lan.nets=172.16.41.0/24"
check "既定の書き出し: 名前の無い網の名前は「網」" has "$D" 'LAN_NAMES = {"網"};'
try ok  "android.update.hosts=-"
check "既定の書き出し: 配り口が - なら空" has "$D" 'UPDATE_HOSTS = {};'
# tact-private/ が無い＝止まる
rm -r "$T/p/tact-private"
n=$((n + 1))
if bash "$T/p/android-remote/defaults.sh" "$T/g" > "$T/out" 2>&1; then echo "NG   既定の書き出し: tact-private/ が無いのに通った"; bad=$((bad + 1)); else echo "ok   既定の書き出し: tact-private/ が無い＝止まる"; fi
n=$((n + 1))
if bash "$T/p/android-remote/defaults.sh" --flavor > "$T/out" 2>&1; then echo "NG   既定の書き出し: tact-private/ が無いのに --flavor が通った"; bad=$((bad + 1)); else echo "ok   既定の書き出し: tact-private/ が無い＝--flavor も止まる"; fi
# 公開の組み方
n=$((n + 1))
if TACT_FLAVOR=public bash "$T/p/android-remote/defaults.sh" "$T/g" "$T/pm.xml" > "$T/out" 2>&1 && [ "$(TACT_FLAVOR=public bash "$T/p/android-remote/defaults.sh" --flavor)" = public ]; then
    echo "ok   公開の組み方（TACT_FLAVOR=public）: tact-private/ が無くても書ける・--flavor は public"
else
    echo "NG   公開の組み方（TACT_FLAVOR=public）が通らない: $(tail -1 "$T/out")"; bad=$((bad + 1))
fi
check "公開の組み方: 公開の印" has "$D" 'PUBLIC = true'
check "公開の組み方: 別のアプリ ID" has "$D" 'APP_ID = "io.github.kobaaiapps.waai";'
check "公開の組み方: 配り口なし" has "$D" 'UPDATE_HOSTS = {};'
check "公開の組み方: 新しい版の行き先は公開のリポジトリ" has "$D" 'UPDATE_RELEASE_REPO = "koba-ai-apps/wa-ai";'
check "公開の組み方: manifest に更新の service" has "$T/pm.xml" '<service android:name="io.github.kobaaiapps.update.Daily"'
check "公開の組み方: manifest に更新の activity" has "$T/pm.xml" '<activity android:name="io.github.kobaaiapps.update.Fetch"'
check "公開の組み方: manifest に公開だけの印が残らない" lacks "$T/pm.xml" '@PUBLIC@'
check "私たちの組み方: 更新の service・activity は無い" bash -c "! grep -E 'update\.(Daily|Fetch)\b' '$T/m.xml'"
check "公開の組み方: 網なし" has "$D" 'LAN_NETS = "";'
check "公開の組み方: 網の頭・名前なし" has "$D" 'LAN_PREFIXES = {};'
check "公開の組み方: 画面の文は中立（自分用の言葉が出ない）" bash -c "grep -E 'WIFI_WHERE|USAGE_SRC' '$D' | grep -vE '工場|家|Pi5|試し' | grep -c . | grep -qx 3"
check "公開の組み方: manifest の package" has "$T/pm.xml" 'package="io.github.kobaaiapps.waai"'
check "公開の組み方: manifest の authorities" has "$T/pm.xml" 'authorities="io.github.kobaaiapps.waai.objs"'
check "公開の組み方: manifest の action" has "$T/pm.xml" '<action android:name="io.github.kobaaiapps.waai.PAIR_PC" />'
check "公開の組み方: manifest の cleartext は false" has "$T/pm.xml" 'usesCleartextTraffic="false"'
check "公開の組み方: manifest に cleartext true が無い" lacks "$T/pm.xml" 'usesCleartextTraffic="true"'
check "公開の組み方: manifest に自分用のアプリ ID の名前が残らない（authority・action）" bash -c "! grep -E 'jp\\.own\\.remote\\.(objs|PAIR|QR_TEXT|USB_HELLO)' '$T/pm.xml'"
check "公開の組み方: manifest に書き替えていない印が残らない" lacks "$T/pm.xml" '@APPID@'
# 更新の道（GitHub の Releases）: リポジトリが空なら切・入れれば書く・形が違えば止まる（defaults.sh の 1 行を写しで替える）
mk
relrun() {   # $1＝PUBLIC_RELEASE_REPO に入れる値
    sed "s|^PUBLIC_RELEASE_REPO=.*|PUBLIC_RELEASE_REPO=\"$1\"|" "$src/defaults.sh" > "$T/p/android-remote/defaults.sh"
    TACT_FLAVOR=public bash "$T/p/android-remote/defaults.sh" "$T/g" > "$T/out" 2>&1
}
check "更新の道: 空は書ける" relrun ""
check "更新の道: 空は切" has "$D" 'UPDATE_RELEASE_REPO = "";'
check "更新の道: apk の名前の頭" has "$D" 'UPDATE_RELEASE_APP = "waai";'
check "更新の道: リポジトリを入れれば書ける" relrun "koba-ai-apps/example-app"
check "更新の道: 入れたリポジトリ" has "$D" 'UPDATE_RELEASE_REPO = "koba-ai-apps/example-app";'
n=$((n + 1))
if relrun "example-app" || relrun "https://github.com/a/b"; then echo "NG   更新の道: 形の違うリポジトリが通った"; bad=$((bad + 1)); else echo "ok   更新の道: 形の違うリポジトリは止まる"; fi
# 公開の組み方の版は tact-public/version.properties の name= と android_code=。tact-private/ が無くても出る・無い／形が違えば止まる
mk
verout() { TACT_FLAVOR=public bash "$T/p/android-remote/defaults.sh" "$1"; }
verfile() { printf '%b' "$1" > "$T/p/tact-public/version.properties"; }
verfile '# x\r\nname=2.3.4\r\nandroid_code=9\r\n'
check "公開の版: --version-code はファイルの android_code=" [ "$(verout --version-code)" = 9 ]
check "公開の版: --version-name はファイルの name=" [ "$(verout --version-name)" = 2.3.4 ]
for v in 'android_code=1' 'name=1.0.0' 'name=1.0\nandroid_code=1' 'name=v1.0.0\nandroid_code=1' 'name=1.0.0\nandroid_code=0' 'name=1.0.0\nandroid_code=1a' ''; do
    verfile "$v\n"
    n=$((n + 1))
    if verout --version-name > "$T/out" 2>&1 || TACT_FLAVOR=public bash "$T/p/android-remote/defaults.sh" "$T/g" > "$T/out" 2>&1; then
        echo "NG   公開の版: 形の違うファイルが通った: $v"; bad=$((bad + 1))
    else
        echo "ok   公開の版: 形が違えば止まる: $v"
    fi
done
rm "$T/p/tact-public/version.properties"
n=$((n + 1))
if TACT_FLAVOR=public bash "$T/p/android-remote/defaults.sh" "$T/g" > "$T/out" 2>&1; then echo "NG   公開の版: ファイルが無いのに通った"; bad=$((bad + 1)); else echo "ok   公開の版: ファイルが無ければ止まる"; fi
mk
# 私たちの組み方では版を出さず止まる（私たちの版は build.sh の行・defaults.sh は触らない）
mkdir -p "$T/p/tact-private"; printf '%s\n' "$base" > "$T/p/tact-private/defaults.properties"
n=$((n + 1))
if bash "$T/p/android-remote/defaults.sh" --version-code > "$T/out" 2>&1 || bash "$T/p/android-remote/defaults.sh" --version-name > "$T/out" 2>&1; then
    echo "NG   私たちの組み方なのに --version-* が通った"; bad=$((bad + 1))
else
    echo "ok   私たちの組み方では --version-* は止まる（私たちの版は build.sh の行）"
fi
# build.sh の版の決め方（VERSION_CODE の行から fi まで）を取り出して組み方ごとに回す: 私たちの組み方は build.sh の行の値（環境の REMOTE_VERSION_* が先）・公開は 1／（環境の値は効かない）
sed -n '/^VERSION_CODE=/,/^fi$/p' "$src/build.sh" > "$T/vblock.sh"
cat > "$T/vrun.sh" <<EOS
here='$src'; FLAVOR=\$1
[ "\$FLAVOR" = public ] && export TACT_FLAVOR=public   # build.sh では FLAVOR は defaults.sh --flavor の答え（同じ軸）
. '$T/vblock.sh'
echo "\$VERSION_CODE \$VERSION_NAME"
EOS
vrun() { env -u REMOTE_VERSION_CODE -u REMOTE_VERSION_NAME -u TACT_FLAVOR "$@"; }
lit_code="$(sed -n 's/^VERSION_CODE="${REMOTE_VERSION_CODE:-\([0-9]*\)}"$/\1/p' "$src/build.sh")"
lit_name="$(sed -n 's/^VERSION_NAME="${REMOTE_VERSION_NAME:-\([0-9.]*\)}"$/\1/p' "$src/build.sh")"
check "版: build.sh に私たちの版の行がある（$lit_code・$lit_name）" [ -n "$lit_code" -a -n "$lit_name" ]
check "私たちの組み方の版は build.sh の行の値のまま" [ "$(vrun bash "$T/vrun.sh" private)" = "$lit_code $lit_name" ]
check "私たちの組み方は環境の REMOTE_VERSION_* が先（今まで通り）" [ "$(REMOTE_VERSION_CODE=999 REMOTE_VERSION_NAME=9.9.9 bash "$T/vrun.sh" private)" = "999 9.9.9" ]
pub_ver="$(sed -n 's/^android_code=\([0-9]*\).*/\1/p' "$src/../tact-public/version.properties") $(sed -n 's/^name=\([0-9.]*\).*/\1/p' "$src/../tact-public/version.properties")"
check "公開の組み方の版は版のファイル（$pub_ver・環境の REMOTE_VERSION_* は効かない）" [ "$(REMOTE_VERSION_CODE=999 REMOTE_VERSION_NAME=9.9.9 bash "$T/vrun.sh" public)" = "$pub_ver" ]
# 公開用の写しの印
mk; : > "$T/p/.waai-public-copy"; rm -r "$T/p/tact-private"
n=$((n + 1))
if bash "$T/p/android-remote/defaults.sh" "$T/g" > "$T/out" 2>&1 && has "$D" 'PUBLIC = true'; then echo "ok   公開用の写しの印（.waai-public-copy）があれば公開の組み方"; else echo "NG   公開用の写しの印で公開の組み方にならない"; bad=$((bad + 1)); fi

# 私たちの本物の tact-private/ から: 段1a の前に書いてあった値と同じ物が出る（Update.HOSTS・Addrs/Find/QrPair の網・manifest の名前・cleartext）
real="$src/../tact-private"
if [ -f "$real/defaults.properties" ]; then
    n=$((n + 1))
    if bash "$src/defaults.sh" "$T/rg" "$T/rm.xml" > "$T/out" 2>&1; then
        RD="$T/rg/io/github/kobaaiapps/waai/core/Defaults.java"
        check "本物の既定: 私たちの組み方" has "$RD" 'PUBLIC = false'
        check "本物の既定: アプリ ID は io.github.kobaaiapps.waai（前と同じ）" has "$RD" 'APP_ID = "io.github.kobaaiapps.waai";'
        check "本物の既定: tact-private/golden.properties がある（自分用の組みでは必須・公開の写しには無い）" [ -f "$real/golden.properties" ]
        if [ -f "$real/golden.properties" ]; then   # 本物の住所の期待は tact-private/golden.properties
            gv() { sed -n "s/^$1=//p" "$real/golden.properties" | head -n 1 | tr -d '\r'; }
            jlist() { local o="" x IFS=,; for x in $1; do o="${o:+$o, }\"$x\""; done; printf '{%s}' "$o"; }
            check "本物の既定: 配り口は前の Update.HOSTS と同じ並び" has "$RD" "UPDATE_HOSTS = $(jlist "$(gv android_update_hosts)");"
            check "本物の既定: 網の頭は前の Find.OURS と同じ" has "$RD" "LAN_PREFIXES = $(jlist "$(gv android_lan_prefixes)");"
        fi
        check "本物の既定: 網の名前は前の Addrs.place と同じ" has "$RD" 'LAN_NAMES = {"工場の網", "家の網"};'
        check "本物の既定: 画面の文は前の RemoteActivity と同じ（網の言い方）" has "$RD" 'WIFI_WHERE = "工場か家の Wi-Fi";'
        check "本物の既定: 画面の文は前の Model.ageWord と同じ（使用量の元）" has "$RD" 'USAGE_SRC_P = "Pi5（工場サーバーが 1 時間ごとに読む）";'
        check "本物の既定: 画面の文は前の Model.ageWord と同じ（使用量の元 t）" has "$RD" 'USAGE_SRC_T = "工場サーバー";'
        check "本物の manifest: package は io.github.kobaaiapps.waai" has "$T/rm.xml" 'package="io.github.kobaaiapps.waai"'
        check "本物の manifest: authorities は io.github.kobaaiapps.waai.objs" has "$T/rm.xml" 'authorities="io.github.kobaaiapps.waai.objs"'
        for a in PAIR QR_TEXT PAIR_PC USB_HELLO; do
            check "本物の manifest: action io.github.kobaaiapps.waai.$a" has "$T/rm.xml" "<action android:name=\"io.github.kobaaiapps.waai.$a\" />"
        done
        check "本物の manifest: cleartext は true（前と同じ）" has "$T/rm.xml" 'usesCleartextTraffic="true"'
        # 部品の名前は完全な形（io.github.kobaaiapps.waai.X）で、全部 Java の class がある（package の頭がアプリ ID に替わっても落ちない）。「.X」の略が残っていない
        check "manifest の部品の名前に「.」始まりの略が無い" lacks "$T/rm.xml" 'android:name=".'
        miss=""
        for c in $(grep -v '<action' "$T/rm.xml" | grep -o 'android:name="jp\.own\.remote\.[A-Za-z]*"' | sed 's/.*remote\.//; s/"//'); do
            [ -f "$src/src/io/github/kobaaiapps/waai/$c.java" ] || miss="$miss $c"
        done
        check "manifest の部品の名前は全部 src に class がある${miss:+（無い:$miss）}" [ -z "$miss" ]
    else
        echo "NG   本物の tact-private/ から既定が書けない: $(tail -1 "$T/out")"; bad=$((bad + 1))
    fi
fi
echo "既定の書き出しの試験: $([ "$bad" = 0 ] && echo "全部通った（$n）" || echo "$bad 件 NG（$n）")"
[ "$bad" = 0 ]
