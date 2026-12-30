//! Wa-Ai（アプリ）PC 版の core（画面を持たない）。
//!
//! - `tls`: サーバーとの TLS 1.3（証明書の値の固定・値の違いは `BadPin`）。
//! - `proto`: 行の印（HMAC）・送る命令の作り（打つ・押す・始める）・サーバーから来る行の型・能力の宣言から出来る事。入出力なし。
//! - `screen`: PC のターミナルの出力（VT の印つき）を画面の字にする小さな端末の写し（caps `term2`）。
//! - `keys`: ターミナルへ直に打つキー → 送る字（VT の印・Ctrl＋字・貼り付けの型・欄の大きさから列と行）。
//! - `link`: つなぎのスレッド（nonce→1行ごとの印→返事の印の確かめ→ping→つなぎ直し）。画面へは `Event` を `mpsc` で渡す。
//! - `frames`: 画面共有の画像の置き場（一番新しい 1 枚だけ・caps `screen`）。`Event` の列には積まない。
//! - `store`: 登録の塊の取り込みと、鍵・登録の置き場（`<置き場>\pcs.json`・鍵は DPAPI で包む）。
//! - `tool_run`: 会話の流れのツールの束の見出しの文（種類ごと・済んだ／動いている間）と1行（動詞・対象）。入出力なし。
//! - `terms`: 画面に出す共通の言葉の表（許可／拒否・エフォートの名前と値・接続の様子）。スマホの表と同じ字。
//! - `i18n`: 画面の字の表（キー → 日本語・英語）と言葉の切り替え（端末に合わせる・日本語・English）。画面の字は全部ここから引く。
//! - `copy`: コピーする字（会話の文1つ・コードの枠・ツールの行）。元の Markdown のまま・見えない字は外す。入出力なし。
//! - `enroll`: 自分の台（ssh の設定の Host のうちサーバーがある台）を見つけ、サーバーに鍵を作らせて `store` へ取り込む（`pcclient-add`＋`import`）。
//!
//! - `update`: PC 版の更新（配布サーバーの版のカード・署名の確かめ・取得・exe の入れ替え）。口・名前・鍵は呼ぶ側が渡す。
//!
//! 取り決めの正は `pc-remote/README.md`。ライブラリの名前は `pc_core`（パッケージ名 `core` は Rust 標準の `core` と紛れるため）。

pub mod copy;
pub mod enroll;
pub mod frames;
pub mod i18n;
pub mod keys;
pub mod link;
pub mod proto;
pub mod screen;
pub mod store;
pub mod terms;
pub mod tls;
pub mod tool_run;
pub mod update;
mod wait;
