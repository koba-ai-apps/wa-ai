#!/usr/bin/env bash
# 段1a（Wa-Ai を公開前提に）: 組む時の既定（新しい版の配布サーバー・家・拠点の LAN・アプリ ID）を書き出す。android-remote の build.sh・test.sh が呼ぶ。作りは android-callbridge/defaults.sh と同じ。
#   bash android-remote/defaults.sh <gen の置き場> [<manifest を書く場所>]
#   bash android-remote/defaults.sh --flavor        … どちらの組み方かだけ（private か public）を出す（build.sh が使う）
#   bash android-remote/defaults.sh --version-code | --version-name
#                                                   … 公開の組み方の版（versionCode 1・versionName）を出す（build.sh が使う）。
#                                                      私たちの組み方の版は build.sh の VERSION_CODE・VERSION_NAME の行（配るたびに上げる所・今まで通り）＝ここでは出さず終了 1。
# 書く物: <gen>/io/github/kobaaiapps/waai/core/Defaults.java（Addrs・Find・QrPair・ObjProvider・RemoteActivity が読む定数）と、
#   2つ目の引数があれば、AndroidManifest.xml.in のアプリ ID の印と cleartext の印を書き替えた manifest。
# どちらの組み方か（先に当たった物）:
#   公開＝環境の TACT_FLAVOR=public、または公開用の写しの印（リポジトリの根の .waai-public-copy）がある。
#     アプリ ID は仮の名前 PUBLIC_APP_ID（下の1か所・パッケージ名は 利用者 が後で決める）・配布サーバーなし・網なし・cleartext は false。
#     更新は GitHub の Releases（PUBLIC_RELEASE_REPO・空＝切）・版は tact-public/version.properties（無い・形が違えば止める）。
#   私たち＝tact-private/defaults.properties（リポジトリの根・公開用の写しには載らない）の android.* を読む。
#     tact-private/ が無い・値が空・形が違う＝終了 1（止める。入れ忘れたまま組むと配布サーバーと網が空の apk ができる）。
# 値の形（tact-private/defaults.properties）: android.lan.where・android.usage.src.p・android.usage.src.t＝画面の文（私たちの組み方だけ・60 字まで）・android.app_id＝applicationId（小文字・数字・_ を「.」でつなぐ）・
#   android.update.hosts＝http://住所:口 の「,」区切り（1〜4 個・android.lan.nets の網か Tailscale の住所）か -（無し）・
#   android.lan.nets＝a.b.c.0/24[=名前] の「,」区切り（1〜4 個・私用の網の中の /24 だけ）。
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$here/.."
props="$root/tact-private/defaults.properties"

# 公開の組み方のアプリ ID（1か所・公開版は全アプリ共通の決め＝io.github.kobaaiapps.<アプリ名>・Wa-Ai は waai・利用者）
PUBLIC_APP_ID="io.github.kobaaiapps.waai"
# 公開の組み方の更新の道（GitHub の Releases・タグ v<版>・apk は <PUBLIC_RELEASE_APP>-<版>.apk）。
#   行き先はこの 1 か所（空＝更新の確かめは切・初めての案内の入手先も出さない）。公開の前は答えが 404＝「新しい版なし」と同じで画面に何も出ない
PUBLIC_RELEASE_REPO="koba-ai-apps/wa-ai"
PUBLIC_RELEASE_APP="waai"
# 公開の組み方の版の元（サーバー・PC 版と同じファイル・name= と android_code=・配るたびにそこを上げる・私たちの版 build.sh の行とは別）
VERSION_FILE="$root/tact-public/version.properties"
# 公開の組み方の画面の文: 自分用の言葉（拠点・家・配布サーバー）を公開版の画面へ出さない＝私たちの組み方は tact-private/defaults.properties の android.lan.where・android.usage.src.p・android.usage.src.t
#   使用量の元の言い方は公開のビルドでは字の表（core/Msg の usage.src_p・usage.src_t＝日本語・English）
PUBLIC_WIFI_WHERE="PC と同じ Wi-Fi"

die() { echo "defaults.sh: $*" >&2; exit 1; }

if [ "${TACT_FLAVOR:-}" = public ] || [ -f "$root/.waai-public-copy" ]; then
    FLAVOR=public
else
    [ -f "$props" ] || die "tact-private/defaults.properties が無い（私たちの組み方の既定・公開の組み方で組むなら TACT_FLAVOR=public）"
    FLAVOR=private
fi
if [ "${1:-}" = "--flavor" ]; then echo "$FLAVOR"; exit 0; fi
PUBLIC_VERSION_CODE=""; PUBLIC_VERSION_NAME=""
if [ "$FLAVOR" = public ]; then
    [ -f "$VERSION_FILE" ] || die "公開の版のファイルが無い: tact-public/version.properties（name=1.0.0 と android_code=1 の行）"
    vprop() { sed -n -e '1s/^\xef\xbb\xbf//' -e "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*//p" "$VERSION_FILE" | tr -d '\r' | sed 's/[[:space:]]*$//' | tail -1; }
    PUBLIC_VERSION_NAME="$(vprop name)"; PUBLIC_VERSION_CODE="$(vprop android_code)"
    [[ "$PUBLIC_VERSION_NAME" =~ ^[0-9]{1,3}(\.[0-9]{1,3}){2}$ ]] || die "公開の版の name= が x.y.z の形でない（tact-public/version.properties）"
    [[ "$PUBLIC_VERSION_CODE" =~ ^[1-9][0-9]{0,8}$ ]] || die "公開の版の android_code= が正の整数でない（tact-public/version.properties）"
fi
case "${1:-}" in
    --version-code|--version-name)
        [ "$FLAVOR" = public ] || die "$1 は公開の組み方だけ（私たちの版は build.sh の VERSION_CODE・VERSION_NAME の行）"
        if [ "$1" = "--version-code" ]; then echo "$PUBLIC_VERSION_CODE"; else echo "$PUBLIC_VERSION_NAME"; fi
        exit 0 ;;
esac

gen="${1:?gen の置き場}"
mfout="${2:-}"

# IPv4 の字を数に（形が違えば空）。0 始まりの桁・256 以上は断る。
ip2n() {
    local s="$1" a b c d
    [[ "$s" =~ ^(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$ ]] || return 1
    a=${BASH_REMATCH[1]}; b=${BASH_REMATCH[2]}; c=${BASH_REMATCH[3]}; d=${BASH_REMATCH[4]}
    [ "$a" -le 255 ] && [ "$b" -le 255 ] && [ "$c" -le 255 ] && [ "$d" -le 255 ] || return 1
    echo $(( (a << 24) | (b << 16) | (c << 8) | d ))
}
inside() { local n=$1 base=$2 len=$3; [ $(( (n ^ base) >> (32 - len) )) -eq 0 ]; }   # n が base/len の中か
private_net() { local n=$1; inside "$n" $((10 << 24)) 8 || inside "$n" $(((172 << 24) | (16 << 16))) 12 || inside "$n" $(((192 << 24) | (168 << 16))) 16; }
is_ts() { local n; n=$(ip2n "$1") || return 1; inside "$n" $(((100 << 24) | (64 << 16))) 10; }

PUBLIC=false; CLEARTEXT=true
WIFI_WHERE="$PUBLIC_WIFI_WHERE"; USAGE_SRC_P=""; USAGE_SRC_T=""; RELEASE_REPO=""; RELEASE_APP=""
APP_ID=""; LAN_NETS=""; jupdate=""; jpre=""; jnam=""; nupdate=0; nlan=0; domains=()
if [ "$FLAVOR" = public ]; then
    PUBLIC=true; CLEARTEXT=false; APP_ID="$PUBLIC_APP_ID"
    # 形は共通の部品 io.github.kobaaiapps.update.Release.use と同じ（違うと起動で落ちる）
    [ -z "$PUBLIC_RELEASE_REPO" ] || [[ "$PUBLIC_RELEASE_REPO" =~ ^[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}$ ]] || die "PUBLIC_RELEASE_REPO の形が違う（owner/repo）: $PUBLIC_RELEASE_REPO"
    [[ "$PUBLIC_RELEASE_APP" =~ ^[a-z0-9][a-z0-9-]{0,62}$ ]] || die "PUBLIC_RELEASE_APP の形が違う: $PUBLIC_RELEASE_APP"
    RELEASE_REPO="$PUBLIC_RELEASE_REPO"; RELEASE_APP="$PUBLIC_RELEASE_APP"
else
    get() { sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*//p" "$props" | tail -1 | tr -d '\r' | sed 's/[[:space:]]*$//'; }
    APP_ID="$(get android.app_id)"; update="$(get android.update.hosts)"; LAN_NETS="$(get android.lan.nets)"
    [ -n "$APP_ID" ] || die "android.app_id が空（tact-private/defaults.properties）"
    [ -n "$update" ] || die "android.update.hosts が空（無しにするなら -）"
    [ -n "$LAN_NETS" ] || die "android.lan.nets が空"
    # 画面の文（Java の文字列に入る＝空でなく・" と \ と改行を含まない・60 字まで）
    for k in android.lan.where android.usage.src.p android.usage.src.t; do
        v="$(get "$k")"
        [ -n "$v" ] || die "$k が空（tact-private/defaults.properties）"
        [ "${#v}" -le 60 ] && [[ "$v" != *\"* ]] && [[ "$v" != *\\* ]] || die "$k の形が違う（60 字まで・引用符と \\ は使えない）: $v"
        case "$k" in android.lan.where) WIFI_WHERE="$v" ;; android.usage.src.p) USAGE_SRC_P="$v" ;; android.usage.src.t) USAGE_SRC_T="$v" ;; esac
    done
    [[ "$APP_ID" =~ ^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$ ]] && [ "${#APP_ID}" -le 100 ] || die "android.app_id の形が違う: $APP_ID（小文字・数字・_ を「.」でつなぐ）"

    bases=(); lens=()
    IFS=',' read -r -a parts <<< "$LAN_NETS"
    [ "${#parts[@]}" -ge 1 ] && [ "${#parts[@]}" -le 4 ] || die "android.lan.nets は 1〜4 個"
    for p in "${parts[@]}"; do
        [[ "$p" =~ ^([0-9.]+)/24(=([^,=\"\\]{1,16}))?$ ]] || die "android.lan.nets の形が違う: $p（a.b.c.0/24 か a.b.c.0/24=名前・/24 だけ）"
        b=$(ip2n "${BASH_REMATCH[1]}") || die "android.lan.nets の住所が違う: $p"
        [ $(( b & 255 )) -eq 0 ] || die "android.lan.nets の住所が網の頭でない: $p"
        private_net "$b" || die "android.lan.nets は私用の網（10/8・172.16/12・192.168/16）の中だけ: $p"
        name="${BASH_REMATCH[3]:-網}"
        pre="${BASH_REMATCH[1]%.*}."
        for q in "${bases[@]:-}"; do [ "$q" = "$b" ] && die "android.lan.nets に同じ網が2つ: $p"; done
        bases+=("$b"); lens+=(24)
        jpre+="${jpre:+, }\"$pre\""; jnam+="${jnam:+, }\"$name\""; nlan=$((nlan + 1))
    done
    lan_ok() {   # 許す網の LAN の住所か（.0・.255 は入れない）
        local n; n=$(ip2n "$1") || return 1
        [ $((n & 255)) -ne 0 ] && [ $((n & 255)) -ne 255 ] || return 1
        local i; for i in "${!bases[@]}"; do inside "$n" "${bases[$i]}" "${lens[$i]}" && return 0; done
        return 1
    }
    if [ "$update" != - ]; then
        IFS=',' read -r -a us <<< "$update"
        [ "${#us[@]}" -le 4 ] || die "android.update.hosts は 4 個まで"
        for u in "${us[@]}"; do
            [[ "$u" =~ ^http://([0-9.]+):([1-9][0-9]{0,4})$ ]] || die "android.update.hosts の形が違う: $u（http://住所:口）"
            h=${BASH_REMATCH[1]}
            [ "${BASH_REMATCH[2]}" -le 65535 ] || die "android.update.hosts の口が違う: $u"
            lan_ok "$h" || is_ts "$h" || die "android.update.hosts に許す網の外の住所: $u"
            jupdate+="${jupdate:+, }\"$u\""; nupdate=$((nupdate + 1))
        done
    fi
fi

mkdir -p "$gen/io/github/kobaaiapps/waai/core"
{
    echo "package io.github.kobaaiapps.waai.core;"
    echo ""
    echo "/** defaults.sh が書く: 組む時の既定。私たちの組み方は tact-private/defaults.properties から・公開の組み方は空（アプリ ID は仮の名前）。 */"
    echo "public final class Defaults {"
    echo "    private Defaults() { }"
    echo ""
    echo "    /** 公開の組み方か。 */"
    echo "    public static final boolean PUBLIC = $PUBLIC;"
    echo "    /** applicationId（manifest の package・authorities・action の頭）。Java の package（io.github.kobaaiapps.waai）とは別。 */"
    echo "    public static final String APP_ID = \"$APP_ID\";"
    echo "    /** 新しい版の配布サーバー（http://住所:口・拠点の LAN か Tailscale）。空＝読む先なし。 */"
    echo "    public static final String[] UPDATE_HOSTS = {$jupdate};"
    echo "    /** GitHub の Releases の道（owner/repo と apk の名前の頭・空＝切＝io.github.kobaaiapps.update.Release.use へ渡す）。 */"
    echo "    public static final String UPDATE_RELEASE_REPO = \"$RELEASE_REPO\";"
    echo "    public static final String UPDATE_RELEASE_APP = \"$RELEASE_APP\";"
    echo "    /** 拠点の LAN（android.lan.nets の写し・空＝網の決めなし）。 */"
    echo "    public static final String LAN_NETS = \"$LAN_NETS\";"
    echo "    /** LAN_NETS の網の頭（/24 の「a.b.c.」）と置き場の名前（同じ並び）。 */"
    echo "    public static final String[] LAN_PREFIXES = {$jpre};"
    echo "    public static final String[] LAN_NAMES = {$jnam};"
    echo "    /** 画面の文: 「<ここ>につないでから押してください」の網の言い方（Wi-Fi の説明）。 */"
    echo "    public static final String WIFI_WHERE = \"$WIFI_WHERE\";"
    echo "    /** 使用量の元の言い方（Model.ageWord・「12 分前に読んだ・<ここ>」）。p＝配り口の機器が読む・t＝サーバーが読む。 */"
    echo "    public static final String USAGE_SRC_P = \"$USAGE_SRC_P\";"
    echo "    public static final String USAGE_SRC_T = \"$USAGE_SRC_T\";"
    echo "}"
} > "$gen/io/github/kobaaiapps/waai/core/Defaults.java"

if [ -n "$mfout" ]; then
    mkdir -p "$(dirname "$mfout")"
    # 印 <!--@PUBLIC@--> の行は公開のビルドだけに残す（私たちの組みは行ごと外す）
    if $PUBLIC; then pubrule='s/<!--@PUBLIC@-->//'; else pubrule='/<!--@PUBLIC@-->/d'; fi
    sed -e "$pubrule" -e "s/@APPID@/$APP_ID/g" -e "s/@CLEARTEXT@/$CLEARTEXT/g" "$here/AndroidManifest.xml.in" > "$mfout"
    ! grep -q '@[A-Z]*@' "$mfout" || die "manifest に書き替えていない印が残った"
fi

if $PUBLIC; then
    echo "   （既定: 公開の組み方＝アプリ ID $APP_ID（仮）・配り口なし・網なし・cleartext は false・版 $PUBLIC_VERSION_NAME（$PUBLIC_VERSION_CODE）・更新は ${RELEASE_REPO:-切}）"
else
    echo "   （既定: 私たちの組み方＝tact-private/defaults.properties・アプリ ID $APP_ID・配り口 $nupdate 個・網 $nlan 個）"
fi
