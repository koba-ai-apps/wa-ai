//! アプリ PC 版の画面。
//! - `model`: 画面へ渡すデータの形（Claude が決める・画面側は変えない）
//! - `fake`: 偽のデータ（登録した PC が無い間はこれで動く）
//! - `fonts`: 日本語の字・色付きの絵文字の読み込み
//! - `ui`: 3枚のパネルの画面（Antigravity が書く所）
//! - `settings_store`・`autostart`・`notify_gate`: 設定の保存・Windows の起動で立ち上げる・通知の入り切り
//! - `read_store`: 会話ごとの「どこまで読んだか」の保存（未読から開く・一覧の未読の印）
//! - `draft_store`: 入力欄・新しい会話の画面の書きかけの保存（強制終了・再起動で消えない）
//! - `pointer`: 指（タッチ画面）とマウスの見分け（指の事象を egui に覚えさせない・長押しは右クリック）
//! - `pane_store`: 真ん中の枠の並び（どの会話をどの枠に・境目の位置）と、Wa-Ai のウィンドウの外へ出した会話のウィンドウの保存
//! - `winpos`: ウィンドウの位置まわり（外へ出したウィンドウの置き場所・モニターの縁・ウィンドウどうしへの吸い付き・覚えた位置が見えない時の戻し方）
//! - `preset_store`: 新しい会話のプリセット（よく使う選びの組み合わせ）の保存
//! - `preview`: HTML・アーティファクトのプレビュー（束を記憶の中で開き、この PC の中だけの小さな配布サーバーからブラウザへ出す）
//! - `enroll`: 自分の台の自動登録（ssh の設定の Host を探してサーバーに鍵を作らせて取り込む・裏のスレッドで1回・設定の「台を探す」のボタン）
//! - `dwm`: ウィンドウの一番上のバー（OS のタイトルバー）の色をスキンに合わせる（Windows 11 の DWM・効かない OS では何もしない）
//! - `syslang`: 端末の言葉（Windows の表示言語）を読む（設定の「言葉」の「端末に合わせる」）
//! - `update`: PC 版の更新（配布サーバーを裏で見て、新しい版を取って確かめ、画面へ知らせる・公開のビルドの配布サーバーはサーバーの `site.json`）
//! - `voice`: 声で入力（Windows の音声入力 Win+H を呼ぶ・自前の音声認識は無い）
//! - `hello`: 本人の確かめ（Windows Hello・PC のターミナルを開く前・自前の認証は無い）
//! - `queue_store`: 並んだ文（後で送る）の保存（アプリを閉じても消えない）
//! - `consts`: 組みの種類（自分用／公開）で変わる値（トーストの名前・単一起動の名前・置き場）を1か所に集めた物
//! - `bridge`: 画面と core（サーバーとの通信）をつなぐ所（Claude が書く・画面側は触らない）
//! - `rawkeys`: 画面共有の直接入力（低水準キーボードフックで拾った物理キーをそのまま相手へ送る・落ちた道はウィンドウの手続き）
//! - `crash`: 落ちた記録（PC の中だけ・場所と版だけ・設定の「アプリ情報」に出す）
//! - `bad_file`: 上の保存ファイルが壊れていて読めない時に、隣の `.bad` へ写しを残してから読む
//! - `hidden_drive`: ウィンドウが見えない（最小化した）間もサーバーの処理を回すための決め
//! - `pairing`: 「はじめに」の画面と設定の「連携」の裏の仕事（この PC とつなぐ・スマホの QR・選んだ PC・様子の確かめ）
//! - `tailscale`: この PC で Tailscale がつながっているか（口の一覧を読むだけ）
//! - `video`: 画面共有の動画（H.264）の戻し（Windows の Media Foundation・戻せなければ静止画）
pub mod autostart;
pub mod bad_file;
pub mod bridge;
pub mod consts;
pub mod crash;
pub mod draft_store;
pub mod dwm;
pub mod enroll;
pub mod fake;
pub mod fonts;
pub mod hello;
pub mod hidden_drive;
pub mod model;
pub mod notify_gate;
pub mod pairing;
pub mod pane_store;
pub mod pointer;
pub mod preset_store;
pub mod preview;
pub mod queue_store;
pub mod rawkeys;
pub mod read_store;
pub mod settings_store;
pub mod syslang;
pub mod tailscale;
pub mod ui;
pub mod update;
pub mod video;
pub mod voice;
pub mod weight;
pub mod winpos;
