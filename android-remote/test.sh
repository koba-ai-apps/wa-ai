#!/usr/bin/env bash
# Android に頼らない処理（core/Proto＝行と印・Touch・Link・Tls・Hid・Out・Router・Layout）と
# 新しい版の共通の部品（android-common/update）の試験。javac と java だけ（python3 があれば Python の TLS サーバーとつなぐ試験も）。
#   bash android-remote/test.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && { pwd -W 2>/dev/null || pwd; })"
JAVA_HOME="${JAVA_HOME:-$HOME/opt/jdk}"
out="$here/build/test"
rm -rf "$out" && mkdir -p "$out"
# 組む時の既定（core/Defaults）を build.sh と同じ defaults.sh で書く（この試験は私たちの組み方の値＝tact-private/ が要る）。
# 悪い値で止まるか・公開の組み方の中身・前と同じ値かは defaults-check.sh が見る
bash "$here/defaults.sh" "$out/gen"
bash "$here/test/defaults-check.sh"
"$JAVA_HOME/bin/javac" -encoding UTF-8 -d "$out" "$here"/src/io/github/kobaaiapps/waai/core/*.java "$out/gen/io/github/kobaaiapps/waai/core/Defaults.java" "$here/test/CoreTest.java" \
    "$here/test/NewCoreTest.java" "$here/test/ReplyTest.java" "$here/test/ConvTest.java" "$here/test/QrTest.java" \
    "$here/test/BulkIntegrationTest.java" "$here/test/DockTest.java" "$here/test/NoteTest.java" "$here/test/NoteIntegrationTest.java" \
    "$here/src/io/github/kobaaiapps/waai/NewConvLogic.java" "$here/test/NewConvTest.java" \
    "$here/test/SkinTableTest.java" "$here/test/AgentMarkTest.java" "$here/test/StateMarkTest.java" "$here/test/BtPeerTest.java" "$here/test/ConvListTest.java" "$here/test/ReadTest.java" "$here/test/BarTest.java" "$here/test/AskTest.java" "$here/test/ObjsTest.java" "$here/test/ListGroupTest.java" "$here/test/FrontTest.java" "$here/test/ResumeTest.java" "$here/test/CliSayTest.java" "$here/test/CliKeepTest.java" "$here/test/TermTest.java" \
    "$here/test/HintHoldTest.java" "$here/test/SideTest.java" "$here/test/SrvQTest.java" "$here/test/PreviewTest.java" \
    "$here/test/FoldTest.java" "$here/test/PhoneAuditTest.java" "$here/test/CtrlTest.java" "$here/test/SettingsKeepTest.java" \
    "$here/test/ToolRunTest.java" "$here/test/WordsTest.java" "$here/test/ComposerGateTest.java" "$here/test/CopyTest.java" "$here/test/JumpTest.java" "$here/test/MkdirTest.java" "$here/test/CapTest.java" "$here/test/CanTest.java" "$here/test/FwdTest.java" "$here/test/SugTest.java" "$here/test/ProjTest.java" "$here/test/OfflineTest.java" "$here/test/HandoffTest.java" "$here/test/ConvTabsTest.java" "$here/test/ArchTest.java" "$here/test/UsageBarTest.java" "$here/test/GroupCardTest.java" "$here/test/MsgTest.java" "$here/test/TextScaleTest.java" \
    "$here/../android-common/update/src/io/github/kobaaiapps/update/Update.java" "$here/../android-common/update/test/UpdateTest.java" "$here/test/DefaultsTest.java" \
    "$here/../android-common/update/src/io/github/kobaaiapps/update/Release.java" "$here/../android-common/update/test/ReleaseTest.java" "$here/test/OwnNetTest.java" "$here/test/UpdateWayTest.java" "$here/test/CtxRingTest.java" "$here/test/FirstRunTest.java" "$here/test/HeaderFitTest.java" "$here/test/MenuFitTest.java" "$here/test/OrderTest.java" "$here/test/CoalesceTest.java" "$here/test/CardWiringTest.java" "$here/test/CrashLogTest.java" "$here/test/RowFitTest.java" \
    "$here/../android-common/style/src/io/github/kobaaiapps/style/Tokens.java" "$here/../android-common/style/test/TokensTest.java" \
    "$here/../android-common/style/src/io/github/kobaaiapps/style/Kit.java" "$here/../android-common/style/test/KitTest.java"
"$JAVA_HOME/bin/java" -cp "$out" CoreTest
"$JAVA_HOME/bin/java" -cp "$out" ReplyTest   # 返事のカード・本文の読み
"$JAVA_HOME/bin/java" -cp "$out" ConvTest "$here/../pc-remote/testdata/perm_mark_table.tsv"    # 会話のパネル
"$JAVA_HOME/bin/java" -cp "$out" DockTest    # 案A ドック（縦のドック・横の片側レールの幾何）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" NoteTest   # 通知（読み・出す／消す／まとめる／鳴らす）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" NewConvTest   # 新しい会話の画面（プリセット・フォルダの並び・モデル／強さ／権限の整合・スキン）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" SkinTableTest   # スキンの役割の表（4 スキン × 明暗 × テーマの全ペア・字 4.5:1・輪郭 3.0:1・旧キーの引き継ぎ）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" AgentMarkTest "$here/.."   # AI の種類のアイコン（担当→鍵・丸の頭文字と色・使用量の担当・tact-icon/logos の PNG の名前）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" StateMarkTest "$here/.."   # 会話の状態の印（5 つ・先に当たる順・和紙の明暗・画像の PNG・説明の日本語／英語）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" BtPeerTest "$here/.."   # Bluetooth の相手は PC ごと（前の 9 欄のカードを読む・1台目にする／pair／import／QR で相手がその PC と移る・経路の選び）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ConvListTest   # 一覧の題の表示（絵文字と＠略名を外す）・区分と並べ方（保つ・触っている間は動かさない）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ReadTest   # 読んだ所・追従の意思（事象の列）・開く位置・書きかけの保存
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" BarTest   # 止めるの誤タップの守り（0.4 秒）・ステータスバーに出す物（つながり・要対応・使用量）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" AskTest   # 許可・質問のカードの誤タップの守り（出てから・キー入力から）・カードの大きさ・低いパネルの詰め方・道具の行の種類と印・使用量の字の長さ
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ObjsTest   # 物の塊（co・oget・oput・odat・oend・oerr・sha256・記憶の上限）・sessions 11・slash2・agyboost・Antigravity の使用量・Link の受け渡し
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ListGroupTest   # 一覧の分け方・並べる順（状態・AI 別・日付別・作業フォルダ別・星・smeta なし）・sm の読み・持ち物・smeta 1 の出し分け・Link の受け渡し
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" FrontTest   # 起動の最初の画面・画面を映すか・下のバーの使用量の担当の決め・頼み直し（ConvSay）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ResumeTest "$here"   # 開き直したら同じ会話（覚える字・画面を写す決め・PC の切り替え・あきらめる訳・入れ替えの時・開く位置・画面のつなぎ）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CliSayTest   # 一覧の CLI の会話の日数（cliall）・CLI の会話へ文字を送る（clisay）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CliKeepTest   # CLI の会話の送れる覚え（印 b が外れても入力欄を出し続ける）・送れない間の預かり
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" HintHoldTest   # 打っている間（変換中も）は入力欄の案内文を替えない（欄の高さが動かない）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" FoldTest   # 折りたたみを開け閉めした時の位置の守り（開く＝上端を動かさず下へ伸びる・閉じる＝上端を同じ所に・ウィンドウの上へ出ていればウィンドウの上端へ）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" SideTest   # 会話のサイドバー（サーバーの side・ctx／todo／term の読み・項目と並び・流れから作る物・向きでの出し方）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" SrvQTest   # サーバーの預かり（caps srvq・q／qn／qed の読み・会話ごとの今・Out の門・作業中でもすぐ送る・通知の qfail・Link の受け渡し）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" TermTest  # ターミナル（サーバーの term2・tnew／tin／tout・画面の写し）・どの AI の会話でもモデルを替える（cmt・cmset2）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ToolRunTest   # ツールの束の見出しの文（種類ごと・済んだ／動いている間）と 1 行（動詞・対象）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" WordsTest   # 共通の言葉の表（PC 版と同じ字）・入力欄の字・作業中の送信・サイドバーの作り直し
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ComposerGateTest   # 会話を開いている間は入力欄を隠さない（送れない訳は 1 行）・フックの問いの間のカード（印 a＋l＋o）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" JumpTest   # 会話の飛び先（目次）・user の発言と返事の区切り線・前へ／次への選び方・端
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CopyTest   # 会話の流れでコピーする字（元の Markdown のまま・コードの枠・ツールの行・見えない字を外す）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" MkdirTest   # 新しい会話の作業フォルダを作る（cli mkdir・cli mkdird・名前の決まり・caps climkdir・送る口の関所）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CapTest "$here/.."   # AI の種類ごとの「できる事の表」（サーバーの caps clicap・clicap 1・cap の行の文法と上限・知らない鍵を捨てる・login／usg／perm／pk／ask／pd_*_t・使用量の群の引き〈段②〉・権限の説明の表先／LEGACY〈段③〉・表の色のコントラスト・表あり／なしで見た目が同じ・clicap を言わないサーバーへ送らない・Link の受け渡し・RemoteService の言う順と表を忘れる時機）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CanTest "$here/.."   # 会話のカードごとの can（サーバーの一本の表 pc-remote/testdata/can_table.tsv で「can あり」と「can 無し」の全部の判断が一致・読み手・上限・接続ごとに忘れる・一覧から消えたカードを捨てる・印と can の食い違いは厳しい方・can 無しは今のまま・印と can が一致すれば判断は同じ・Link の関所）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" FwdTest   # 会話の転送（cfwd の行・cfwdd の読みと帯の字・送り先の候補〈can の send・今の会話を除く・一覧の並び〉・Out の門・Link の caps と受け渡し）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" SugTest   # 入力欄の上の候補（段①台本・cli sug の読み〈壊れた行・4 件超・40 字超〉・持ち方・出し分け〈caps・can・欄が空・変換中・低いパネル〉・sugv の送り分け・Out の門・Link の caps と受け渡し・署名違いは切る）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ProjTest   # 手で分けるプロジェクト（行の読み〈pj・pjx・pa・projs・projd〉・版の飛び／古い版／版なし pa・命令の組み立てと送る口の門・same の入れ直し・ListGroup の Manual・64 本を越える一覧・can の語 proj・Link の受け渡し）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" OfflineTest   # オフライン（今動いていない会話）を隠す・ピン留め（判定〈印 r/l〉・要対応/星でも隠れる・ピンと開いている会話は出る・件数・プロジェクト別・ピンの覚えの上限 200・90 日）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" HandoffTest   # 引き継いで新しい会話（最初の値＝今のモデル・強さ・権限・作業フォルダ／別の AI は既定／表に無い値は使える物へ・引き継ぎ書は 1000 字以内）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ArchTest "$here/.."   # 会話のアーカイブ（行の読み・版・隠す〈一覧・タブ・返事待ち・オフラインの件数・ピンに勝つ・開いている会話は出す〉・「アーカイブ」の群・命令と門・訳・stale の聞き直し・can の語・Link・画面のつなぎ）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ConvTabsTest "$here/.."   # プロジェクトのタブ（中身＝一覧の群と同じ並び・2 本以上・オフライン・ピン・今の会話はいつも出す・未分類と古いサーバーで出ない・星付きも並ぶ・「開く」の会話の選び・隣のタブは端で止まる・スワイプの判定〈縦が横の 1/3 以下〉・切り替えで確かめを出さない・決まったら子へ CANCEL・自動で送る）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" TextScaleTest   # 字の大きさ 5 つのスライド（80〜150%・5% 刻み・倍率計算）・太さのスライド（SemiBold への替わり・縁取り）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" MsgTest "$here"   # 字の表（全キーに日本語と English・穴が揃う・English に日本語の字が無い・ソースのキーが全部表にある・日本語へ戻すと今の字）・日付の English・言葉の選び・書体の選び（Face）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" UsageBarTest   # 使用量の数字の裏の薄いバー（割合→幅・0%・最小・100%・色の段 80/95・濃さの上限・字 4.5:1〈3 スキン×明暗×テーマ〉・スキンごとの形）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" GroupCardTest   # 会話の一覧の群のカード（スキンごとの角・半透明・外枠・帯の字と件数バッジの 4.5:1〈3 スキン×明暗×テーマ〉・畳んだ群の動いている点）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" PhoneAuditTest "$here"   # （通知の許可・打ちかけと PC の切り替え・字の共有・Bluetooth の止め時・訳の字・開発者の言葉）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CtrlTest "$here"   # 画面共有の「Ctrl」の列（キーの表と覚え・開け閉め・並び・送る行）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" SettingsKeepTest "$here"   # 設定の頁（位置を保つ・スキンごとの書体・画面の明るさ・並び）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" FirstRunTest "$here"   # 初めての案内・QR を読めない時の次の手・apk の中の許諾の全文・画面のつなぎ
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" PreviewTest "$here"   # プレビュー（zip の束・CSP・住所の判断・型・caps と宣言・WebView の守りがソースにある事）
"$JAVA_HOME/bin/java" -cp "$out" UpdateTest
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" ReleaseTest   # 公開版の更新の道（GitHub の Releases）の部品
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" OwnNetTest    # 自分の網（自分用は組む時の網のまま）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" UpdateWayTest   # 更新の道（自分用は配布サーバー）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CtxRingTest   # 会話の頭のコンテキストの輪（出す・出さない・字・段）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" HeaderFitTest   # 会話の頭が狭い時に畳む順
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" MenuFitTest   # メニューを使える高さに枠ごと収める
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" OrderTest   # 画面の並び
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CoalesceTest "$here/src/io/github/kobaaiapps/waai/RemoteActivity.java"   # 待ちの印が残らない（字の太さ）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CrashLogTest "$here/src/io/github/kobaaiapps/waai/App.java" "$here/src/io/github/kobaaiapps/waai/RemoteActivity.java" "$here/AndroidManifest.xml.in"   # 落ちた記録（例外の文は残さない・3 回分）
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" CardWiringTest "$here/src/io/github/kobaaiapps/waai/AskCard.java" "$here/src/io/github/kobaaiapps/waai/RemoteActivity.java" "$here/src/io/github/kobaaiapps/waai/RemoteService.java" "$here/../android-common/update/src/io/github/kobaaiapps/update/Fetch.java" "$here/build.sh"   # カードの守りが画面につながっている
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" RowFitTest   # 横 1 行の見出しを枠に収める
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" DefaultsTest "$here/.."   # 私たちの組み方の既定が前の決め打ち（Addrs.place・QrPair の網・Find.OURS・Update.HOSTS・アプリ ID）と同じ答え（本物の住所の期待は tact-private/golden.properties から・自分用のビルドで無ければ落ちる）
# 公開の組み方（空の既定）で同じ core を組んで回す＝網の決めが無くても壊れず（私用の網へ広がる・探さない・読む先なし）・別のアプリ ID
TACT_FLAVOR=public bash "$here/defaults.sh" "$out/gen-public" > /dev/null
mkdir -p "$out/public"
"$JAVA_HOME/bin/javac" -encoding UTF-8 -d "$out/public" "$here"/src/io/github/kobaaiapps/waai/core/*.java "$out/gen-public/io/github/kobaaiapps/waai/core/Defaults.java" \
    "$here/../android-common/update/src/io/github/kobaaiapps/update/Update.java" "$here/../android-common/style/src/io/github/kobaaiapps/style/Tokens.java" "$here/test/DefaultsTest.java" \
    "$here/../android-common/update/src/io/github/kobaaiapps/update/Release.java" "$here/test/OwnNetTest.java" "$here/test/UpdateWayTest.java"
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out/public" DefaultsTest "$here/.."   # 本物の網の頭の確かめ（tact-private/golden.properties があれば）も公開のビルドで回す
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out/public" OwnNetTest    # 公開のビルド: 連携した PC の /24 だけを探す
"$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out/public" UpdateWayTest   # 公開のビルド: 空の設定＝切・入の設定で偽の Release
"$JAVA_HOME/bin/java" -cp "$out" TokensTest   # 字と色の役（コントラスト）
"$JAVA_HOME/bin/java" -cp "$out" KitTest      # 開き方・閉じ方の共通の決まり（起動時の確認の間隔・⚙ の頁の積み重ね）
if [ -f "$here/../pi5/dashboard/tools/make_ud_css.sh" ]; then   # pi5/ の無い写し（公開用）では飛ばす
    JAVA_HOME="$JAVA_HOME" bash "$here/../pi5/dashboard/tools/make_ud_css.sh" --check   # Web の ud.css が Tokens.UD のまま
else
    echo "（pi5/ が無いので ud.css の確かめは飛ばす）"
fi

pcr="$here/../pc-remote"
py="${PYTHON:-python3}"
if command -v "$py" >/dev/null 2>&1; then
    # Python の本物のサーバー（TLS・試験の証明書）を立て、Java の SSLSocket でつなぐ（値の違う証明書なら断る）
    fifo="$out/peer.in"
    mkfifo "$fifo"
    "$py" "$here/test/tls_peer.py" "$pcr" < "$fifo" > "$out/peer.port" 2> "$out/peer.log" &
    peer=$!
    exec 3> "$fifo"
    for _ in $(seq 50); do [ -s "$out/peer.port" ] && break; sleep 0.1; done
    port="$(head -1 "$out/peer.port")"
    "$JAVA_HOME/bin/java" -Dpeer.port="$port" -cp "$out" NewCoreTest "$pcr/testdata"
    exec 3>&-
    wait "$peer" || true
    "$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" QrTest "$pcr" "$(command -v "$py")" "$out"   # 本物のサーバーと QR の連携
    "$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" BulkIntegrationTest "$pcr" "$(command -v "$py")"   # dev_fake_server.py との一括コピー結合試験
    "$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" NoteIntegrationTest "$pcr" "$(command -v "$py")"   # 本物のサーバーと監視（NoteWatch）の結合試験
else
    "$JAVA_HOME/bin/java" -cp "$out" NewCoreTest "$pcr/testdata"
    "$JAVA_HOME/bin/java" -Dfile.encoding=UTF-8 -cp "$out" QrTest
fi
