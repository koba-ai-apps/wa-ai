#!/usr/bin/env bash
# 手元（PC の操作）の APK を Gradle 無しで組み立てる（通信は要らない）。作りは android-light/build.sh と同じ。
#   bash android-remote/build.sh [鍵の置き場所]
# 道具: JAVA_HOME（既定 ~/opt/jdk・JDK 17 以上）・ANDROID_SDK（既定 ~/android-sdk・platforms/android-36 と build-tools/36.0.0）。
# 鍵: 引数か REMOTE_KEYSTORE（既定は tact-private/sign.properties の android.keystore＝明かりと同じ ファイルサーバー の ~/.config/android-light/light.keystore＝publish-apk.sh の表の指紋）。
#     無ければ組まずに止める（明かりの build.sh と違って作らない＝試しの鍵の apk を作らない。試しに組むなら引数で別の鍵を渡す）。
# 段1a（Wa-Ai を公開前提に）: 2通りに組む（作りは android-callbridge/build.sh と同じ）。
#   私たちの組み方（既定）: tact-private/（リポジトリの根・公開用の写しには載らない）の defaults.properties（アプリ ID・配布サーバー・家・拠点の LAN）と
#     sign.properties（鍵の置き場・別名・合言葉）を読む。tact-private/ が無ければ組まずに止まる。環境の REMOTE_KEYSTORE・REMOTE_KEY_PASS・REMOTE_KEY_ALIAS が先。
#   公開の組み方: TACT_FLAVOR=public か、公開用の写しの印（リポジトリの根の .waai-public-copy）。アプリ ID は仮の名前・配布サーバーなし・cleartext は false。
#     署名の鍵に既定は無い＝環境の WAAI_KEYSTORE（か引数）・WAAI_KEY_PASS・WAAI_KEY_ALIAS が無ければ組まずに止まる。
#   組む時の既定は defaults.sh が core/Defaults.java と manifest（AndroidManifest.xml.in から）に書く。Java の package（io.github.kobaaiapps.waai）はどちらも同じ。
# できる物: android-remote/build/remote.apk
set -euo pipefail

here="$(cd "$(dirname "$0")" && { pwd -W 2>/dev/null || pwd; })"
JAVA_HOME="${JAVA_HOME:-$HOME/opt/jdk}"
ANDROID_SDK="${ANDROID_SDK:-$HOME/android-sdk}"
PLATFORM="${REMOTE_PLATFORM:-android-36}"
BUILD_TOOLS="${REMOTE_BUILD_TOOLS:-36.0.0}"

FLAVOR="$(bash "$here/defaults.sh" --flavor)"   # private か public（tact-private/ が無い私たちの組み方はここで止まる）
signprop() {   # tact-private/sign.properties の値（無ければ空）
    [ -f "$here/../tact-private/sign.properties" ] || return 0
    sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*//p" "$here/../tact-private/sign.properties" | tr -d '\r' | sed 's/[[:space:]]*$//' | tail -1
}
if [ "$FLAVOR" = public ]; then
    KEYSTORE="${1:-${WAAI_KEYSTORE:-}}"; KEY_PASS="${WAAI_KEY_PASS:-}"; KEY_ALIAS="${WAAI_KEY_ALIAS:-}"
    [ -n "$KEYSTORE" ] && [ -n "$KEY_PASS" ] && [ -n "$KEY_ALIAS" ] \
        || { echo "公開の組み方は署名の既定を持たない: WAAI_KEYSTORE（か引数）・WAAI_KEY_PASS・WAAI_KEY_ALIAS を渡す" >&2; exit 1; }
else
    ks_prop="$(signprop android.keystore)"; ks_prop="${ks_prop/#\~\//$HOME/}"
    KEYSTORE="${1:-${REMOTE_KEYSTORE:-$ks_prop}}"
    KEY_PASS="${REMOTE_KEY_PASS:-$(signprop android.key.pass)}"   # 端末に入れるための署名だけに使う鍵（明かりと同じ）
    KEY_ALIAS="${REMOTE_KEY_ALIAS:-$(signprop android.key.alias)}"
    [ -n "$KEYSTORE" ] && [ -n "$KEY_PASS" ] && [ -n "$KEY_ALIAS" ] \
        || { echo "署名の値が足りない（tact-private/sign.properties の android.keystore・android.key.alias・android.key.pass か、環境の REMOTE_KEYSTORE・REMOTE_KEY_PASS・REMOTE_KEY_ALIAS）" >&2; exit 1; }
fi

MIN_SDK=30      # Android 11 のスマホも使う。API 31 以上だけの物は Build.VERSION.SDK_INT >= 31 の守りの中（BtHid・RemoteActivity・Updater）＝新しい API を足したら platforms/android-30 の android.jar で javac して無い記号を数える
TARGET_SDK=34   # 明かり・アンプと同じ。★36 以上に上げる時は ACCESS_LOCAL_NETWORK（拠点の LAN の PC へつなぐ許し）が要る（以前の16）
VERSION_CODE="${REMOTE_VERSION_CODE:-202}"
VERSION_NAME="${REMOTE_VERSION_NAME:-1.89.64}"
# 公開の組み方の版は defaults.sh の 1 か所（versionCode 1 から＝環境の REMOTE_VERSION_* は私たちの組み方だけ）
if [ "$FLAVOR" = public ]; then
    VERSION_CODE="$(bash "$here/defaults.sh" --version-code)"
    VERSION_NAME="$(bash "$here/defaults.sh" --version-name)"
fi
COMMON="$here/../android-common/update/src"
STYLE="$here/../android-common/style/src"   # 字と色の役（io.github.kobaaiapps.style.Tokens）
[ -d "$COMMON" ] || { echo "見つからない: $COMMON（android-common も一緒に写す）" >&2; exit 1; }
[ -d "$STYLE" ] || { echo "見つからない: $STYLE（android-common も一緒に写す）" >&2; exit 1; }
ZXING="$here/libs/zxing-core-3.5.3.jar"   # 連携の QR を読む（Apache-2.0・Maven Central の物そのまま・sha256 は libs/README.md）
[ -f "$ZXING" ] || { echo "見つからない: $ZXING" >&2; exit 1; }
CPSEP=":"; case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) CPSEP=";" ;; esac   # javac の -classpath の区切り（Windows は ;）
[ -f "$KEYSTORE" ] || { echo "鍵がありません: $KEYSTORE（組むのは鍵のある台で）" >&2; exit 1; }

jar="$ANDROID_SDK/platforms/$PLATFORM/android.jar"
bt="$ANDROID_SDK/build-tools/$BUILD_TOOLS"
bat=""; [ -e "$bt/d8.bat" ] && bat=".bat"
D8="$bt/d8$bat"; APKSIGNER="$bt/apksigner$bat"
for f in "$JAVA_HOME/bin/javac" "$jar" "$bt/aapt2" "$D8" "$bt/zipalign" "$APKSIGNER"; do
    [ -e "$f" ] || { echo "見つからない: $f（JAVA_HOME・ANDROID_SDK を確かめる）" >&2; exit 1; }
done
export JAVA_HOME PATH="$JAVA_HOME/bin:$PATH"

out="$here/build"
rm -rf "$out/res" "$out/gen" "$out/classes" "$out/dex" "$out/assets" "$out"/*.apk
mkdir -p "$out/res" "$out/gen" "$out/classes" "$out/dex"

# 各社の AI のロゴ（tact-icon/logos の PNG・PC 版と同じ物）を assets/logos に入れる（公開の組み方にも）。無ければ色の丸に頭文字で組む。
#   状態の印（tact-icon/marks の PNG・和紙スキン用）は公開の組み方にも assets/marks へ入れる。
assets="$here/assets"
logos="$here/../tact-icon/logos"
marks="$here/../tact-icon/marks"
ensure_out_assets() {
    if [ "$assets" != "$out/assets" ]; then
        assets="$out/assets"
        cp -r "$here/assets" "$assets"
    fi
}
if compgen -G "$logos/*.png" > /dev/null; then
    ensure_out_assets
    mkdir -p "$assets/logos"
    cp "$logos"/*.png "$assets/logos/"
    echo "（AI のロゴ $(ls "$assets/logos" | wc -l) 枚を入れる）"
else
    echo "（tact-icon/logos に PNG が無い＝AI は色の丸に頭文字で出る）"
fi
if compgen -G "$marks/*.png" > /dev/null; then
    ensure_out_assets
    mkdir -p "$assets/marks"
    cp "$marks"/*.png "$assets/marks/"
    echo "（状態の印 $(ls "$assets/marks" | wc -l) 枚を入れる）"
fi

# 許諾の全文（設定の「ライセンス」・core/Licenses）を assets/licenses へ。公開用の写しは根の licenses/ と LICENSE・私たちの組み方は tact-public/licenses
lic="$here/../licenses"
[ -f "$lic/Apache-2.0.txt" ] || lic="$here/../tact-public/licenses"
ensure_out_assets
mkdir -p "$assets/licenses"
for f in Apache-2.0.txt LobeHub-icons-MIT.txt Orca-MIT.txt; do
    [ -f "$lic/$f" ] || { echo "許諾の全文が無い: $lic/$f（apk に入れられないので組まない）" >&2; exit 1; }
    cp "$lic/$f" "$assets/licenses/$f"
done
if [ -f "$here/../LICENSE" ]; then cp "$here/../LICENSE" "$assets/licenses/LICENSE.txt"; fi

echo "== 0/6 組む時の既定（defaults.sh・$FLAVOR）"
bash "$here/defaults.sh" "$out/gen" "$out/AndroidManifest.xml"

echo "== 1/6 aapt2 compile（res）"
"$bt/aapt2" compile --dir "$here/res" -o "$out/res/res.zip"
"$bt/aapt2" compile --dir "$STYLE/../res" -o "$out/res/style.zip"   # 書体 BIZ UDPGothic と OFL（android-common/style/res・共通の置き場）

echo "== 2/6 aapt2 link（AndroidManifest・R.java）"
"$bt/aapt2" link -I "$jar" \
    --manifest "$out/AndroidManifest.xml" --custom-package io.github.kobaaiapps.waai \
    --min-sdk-version "$MIN_SDK" --target-sdk-version "$TARGET_SDK" \
    --version-code "$VERSION_CODE" --version-name "$VERSION_NAME" \
    --java "$out/gen" \
    -A "$assets" \
    -o "$out/unsigned.apk" "$out/res/res.zip" "$out/res/style.zip"   # assets＝書体の選びに同梱した Klee One・Kaisei Opti（SIL OFL 1.1）

echo "== 3/6 javac"
find "$here/src" "$COMMON" "$STYLE" "$out/gen" -name '*.java' > "$out/sources.txt"
"$JAVA_HOME/bin/javac" -encoding UTF-8 -source 8 -target 8 -Xlint:-options -Xlint:-deprecation \
    -bootclasspath "$jar" -classpath "$jar$CPSEP$ZXING" \
    -d "$out/classes" @"$out/sources.txt"

echo "== 4/6 d8"
"$JAVA_HOME/bin/jar" cf "$out/classes.jar" -C "$out/classes" .
"$D8" --release --min-api "$MIN_SDK" --lib "$jar" --output "$out/dex" "$out/classes.jar" "$ZXING"
if command -v zip >/dev/null; then
    (cd "$out/dex" && zip -q -X "$out/unsigned.apk" classes.dex)
else
    "$JAVA_HOME/bin/jar" uf0M "$out/unsigned.apk" -C "$out/dex" classes.dex
fi

echo "== 5/6 zipalign"
"$bt/zipalign" -f -p 4 "$out/unsigned.apk" "$out/aligned.apk"

echo "== 6/6 apksigner"
# 合言葉は環境で渡す（引数だと、動いているプロセスの一覧から読める）
WAAI_SIGN_PASS="$KEY_PASS" "$APKSIGNER" sign --ks "$KEYSTORE" --ks-pass env:WAAI_SIGN_PASS --ks-key-alias "$KEY_ALIAS" \
    --min-sdk-version "$MIN_SDK" --out "$out/remote.apk" "$out/aligned.apk"
"$APKSIGNER" verify "$out/remote.apk"
rm -f "$out/unsigned.apk" "$out/aligned.apk" "$out/remote.apk.idsig"

echo "できた: $out/remote.apk（$(stat -c %s "$out/remote.apk") バイト）"
