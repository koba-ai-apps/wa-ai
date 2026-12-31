#!/usr/bin/env bash
# PC 版（Rust）の組み立て。道具は pc-client/rust-toolchain.toml（MSVC 版）＋ Microsoft の Visual Studio Build Tools（C++）。
# 利用者の PATH は書き換えない（この組み立ての間だけ ~/.cargo/bin を足す）。
# 使い方:
#   bash pc-client/build.sh            … まとめ（core・app）を組む
#   bash pc-client/build.sh test       … まとめの試験（cargo test）
#   bash pc-client/build.sh flavor-test … app/build.rs の「組みの種類」の判定だけの試験（rustc --test・数秒）
#   bash pc-client/build.sh <試作の箱>  … 段P0 の試作（spike-egui 等）を組む
# 組みの種類（flavor）: 環境変数 TACT_FLAVOR（own＝自分用・public＝公開版）を app/build.rs へ渡す。
#   既定は own。公開の写しの印（リポジトリの直下の .waai-public-copy）があれば public（印があるのに public 以外を言われたら止まる）。
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
tc=+stable-x86_64-pc-windows-msvc
if [ -e "$here/../.waai-public-copy" ]; then
    if [ -n "${TACT_FLAVOR:-}" ] && [ "$TACT_FLAVOR" != "public" ]; then
        echo "error: 公開の写し（.waai-public-copy）では TACT_FLAVOR=public だけです（今は ${TACT_FLAVOR}）" >&2
        exit 1
    fi
    export TACT_FLAVOR=public
else
    export TACT_FLAVOR="${TACT_FLAVOR:-own}"
fi
case "${1:-}" in
    "")
        cd "$here"
        if [ "$TACT_FLAVOR" = public ]; then
            # 配る exe に、組んだ人の利用者名とフォルダの道を残さない（cargo の道が 412 か所入っていた）
            home="$(cygpath -w "$HOME")"; ch="$(cygpath -w "${CARGO_HOME:-$HOME/.cargo}")"; root="$(cygpath -w "$(cd "$here/.." && pwd)")"
            # 後ろに書いた方が勝つ＝広い道（ホーム）を先に
            export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$home=~"$'\x1f'"--remap-path-prefix=$ch=cargo"$'\x1f'"--remap-path-prefix=$root=waai"
        fi
        cargo $tc build --release
        if [ "$TACT_FLAVOR" = public ]; then
            for f in target/release/*.exe; do
                for w in "$home" "${home//\\//}"; do
                    if LC_ALL=C grep -aqiF -- "$w" "$f"; then echo "error: $f に組んだ人のホームの道が残っている" >&2; exit 1; fi
                done
            done
        fi ;;
    test) shift; cd "$here" && cargo $tc test "$@" ;;
    flavor-test)
        out="$here/target/flavor-test"
        mkdir -p "$out"
        rustc $tc --edition 2024 --test "$here/app/build.rs" -o "$out/build-rs-test.exe"
        "$out/build-rs-test.exe" ;;
    *) crate="$1"; shift; cd "$here/$crate" && cargo $tc build --release "$@" ;;
esac
