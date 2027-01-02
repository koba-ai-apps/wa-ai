# プライバシー

[日本語](#日本語) ・ [English](#english)

## 日本語

### まとめ
- **作者へは何も送りません。** 利用状況の収集・広告・不具合の自動送信はありません。作者のサーバーもアカウントもありません。
- ただし、Wa-Ai が起動する **AI ツールは、各社のサーバーと通信します**。会話の中身の扱いは各社の規約と設定に従います。

### 通信する相手
| 相手 | いつ | 何を |
|---|---|---|
| あなたの端末どうし | 使っている時 | 会話・操作・画面の画像・ファイル |
| 各社の AI（AI ツールが通信） | AI を使う時 | 会話の内容など。各社が定める物 |
| 各社の AI（使用量の表示） | 定期的（およそ 5 分に 1 回まで） | Claude・Codex・Antigravity の公式のツールに使用量を問い合わせます。会話の文は送りません |
| 各社の AI（ログインの確認） | 起動の時と数時間ごと | `claude auth status`・`codex login status` を実行します |
| 各社の AI（入力の候補） | 入れた場合に、会話を開いて見ている時 | **最初は切**です。入れると、AI が次に打つ文の候補を作るため、AI の返事（長い場合は末尾の 2000 字まで）を同じ会社の AI に渡す事があります。**使用量の枠を使います** |
| GitHub | スマホのアプリ | 新しい版の確認（アプリを開いた時など。確認の通知は設定で切れます）と、あなたが更新を押した時のダウンロード。更新の確認先を組み込んだ版だけです |
| Tailscale | 使う場合 | Tailscale の通信（Tailscale 社の規約に従います） |
| Web サイト | リンクを押した時 | そのサイトを開きます |
| 音声入力 | 使う場合 | スマホは Android の音声認識、PC 版は Windows の音声入力（Win+H）を呼びます。音声の扱いはそれぞれの設定に従います |
| 選んだ PC（SSH） | 「ほかの PC をつなぐ」を押した時 | 選んだ PC にだけ接続して登録します |

- PC のサーバーと PC 版は、既定では更新の確認をしません。
- Slack への通知などの機能は、最初は空（無効）です。自分で設定した場合だけ送ります。

### 通信を減らす設定
`%USERPROFILE%\.waai\config.json` に書き、PC を再起動します。

| 設定 | 止まる事 |
|---|---|
| `"sug_ai": "off"` | AI の入力の候補（最初から切。入れた後で戻す時） |
| `"claude_usage_sdk": false`・`"codex_usage_rpc": false`・`"agy_usage": false` | 使用量の問い合わせ（順に Claude・Codex・Antigravity） |
| `"auth_probe": false` | ログインの確認の命令 |
| `"auth_state": false` | ログイン切れの表示（そのための期限の読み取りも） |

### AI ツールのログインのファイルを、どこまで読むか
対象: `~/.claude/.credentials.json`・`~/.codex/auth.json`・`~/.gemini/oauth_creds.json`（`~` は利用者のフォルダ）。

1. **ログインしているかの確認**: ファイルがあって、空でないかを見ます。
2. **期限切れの表示**: ファイルを読み込み、**期限の日時と、鍵があるかどうかだけ**を取り出します。Codex は、期限の日時が鍵の文字の中にあるため、鍵の文字を一時的にメモリで扱います。Codex は鍵を更新した日時も見ます。
3. 読んだ内容はすぐ捨てます。**鍵そのものを保存する・記録に書く・どこかへ送る事はしません。** 残すのは「切れているか」と時刻などの数値だけです。

環境変数の API キーは、あるかどうかだけを見ます。
使用量の問い合わせは公式の AI ツールが行い、そのツールが自分のログイン情報を使います。

### 会話の記録を読む事
一覧や内容を出すために、AI ツールが PC に残す会話の記録を読みます。読んだ内容は、連携した端末へ送ります。Antigravity の会話の記録も読みます（`config.json` に `"conv_antigravity": false` を足すと読みません）。Orca の内部の記録を読む機能は、最初は切ってあります（[README](README.md)）。

### PC とスマホに残る物
| 場所 | 残る物 |
|---|---|
| PC: `%USERPROFILE%\.waai`（サーバー） | 連携の鍵と証明書、設定、記録（ログ）、AI が作った画面の見本とアーティファクトの控え（プレビュー用・合計 300MB まで・古い物から消えます）、預かって送る前の文、質問や許可の情報、会話の整理（プロジェクト・名前・アーカイブ）、スマホから送った要望、連携した端末がつないだ事のあるネットワーク（住所の頭。初めての接続を通知するため） |
| PC: `%USERPROFILE%\.waai`（PC 版） | 設定、登録（鍵は暗号化）、**書きかけの文**、**「後で送る」の文**、異常終了の記録（時刻・版・落ちた場所だけ）、既読の位置、画面の並び、追加した書体や見た目 |
| PC: そのほか | 添付して送ったファイル、各 AI ツールの会話の記録 |
| スマホ | 接続先と鍵、設定、書きかけの文、異常終了の記録（時刻・版・機種・落ちた場所だけ）、既読の位置、受け取ったファイルの一時保存、「ダウンロード」の `Wa-Ai` フォルダに保存したファイル |

画面共有の画像は、表示するために使い、Wa-Ai はファイルに保存しない作りです。
消し方は [README](README.md) を見てください。

### カメラなどの許可（スマホ）
カメラは QR コードの読み取り、Bluetooth はマウス・キーボードの代わりと接続、通知は AI の返事や許可の知らせ、生体認証は本人確認に使います。

---

## English

### Summary
- **Nothing is sent to the author.** No analytics, ads or automatic crash reports; there is no author-run server or account.
- However, **the AI tools that Wa-Ai starts talk to their vendors**, under each vendor's terms and settings.

### Network connections
| Destination | When | What |
|---|---|---|
| Your own devices | While in use | Chats, input, screen images, files |
| AI vendors (by the AI tools) | When you use the AI | Chat content and whatever the vendor specifies |
| AI vendors (usage display) | Periodically (at most about every 5 minutes) | Asks the official tools for usage figures; no chat text |
| AI vendors (login check) | At start and every few hours | Runs `claude auth status` and `codex login status` |
| AI vendors (suggested replies) | If you turn it on, while you are viewing a chat | **Off by default.** When on, the last reply (up to its last 2000 characters) may be given to the same vendor's AI to suggest your next message. **This uses your quota** |
| GitHub | Android app | Checks for a new version (for example when opened; notifications can be turned off) and downloads when you choose to update. Only in builds with an update source configured |
| Tailscale | If used | Tailscale traffic |
| Websites | When you press a link | Opens the site |
| Voice input | If used | Android speech recognition on the phone, Windows voice typing (Win+H) on the desktop |
| PCs you pick (SSH) | "Connect other PCs" | Only those PCs |

The PC server and desktop app do not check for updates by default. Slack notification and similar features are empty (off) unless you configure them.

### Turning connections off
Add to `%USERPROFILE%\.waai\config.json` and restart: `"sug_ai": "off"` (suggestions; already off unless you turned them on); `"claude_usage_sdk": false`, `"codex_usage_rpc": false`, `"agy_usage": false` (usage queries); `"auth_probe": false` (login check commands); `"auth_state": false` (expired-login display and the expiry reading it needs).

### What is read from the AI tools' login files
Files: `~/.claude/.credentials.json`, `~/.codex/auth.json`, `~/.gemini/oauth_creds.json`.

1. To tell whether you are signed in: only whether the file exists and is not empty.
2. To show an expired login: the file is read and **only the expiry times and whether a key is present** are extracted. For Codex the expiry is inside the token, so the token is handled briefly in memory; the last refresh time is also checked.
3. The content is discarded at once. **The keys are never stored, logged or sent.** Only an expired flag and numbers such as timestamps are kept.

For API keys in environment variables, only their presence is checked. Usage queries are made by the official tools with their own credentials.

### Chat records
Wa-Ai reads the chat records that AI tools keep on your PC and sends them to your paired devices. This includes Antigravity's chat records (add `"conv_antigravity": false` to `config.json` to stop that). Reading Orca's internal records is off by default.

### What stays on your devices
- **PC, `%USERPROFILE%\.waai` (server)**: keys and certificate, settings, logs, copies of mock-ups and artifacts made by the AI (for previews, up to 300 MB in total, oldest removed first), messages held for later delivery, question and permission data, chat organisation, feedback sent from the phone, and the networks each linked device has connected from (address prefix, used to notify you about a new one).
- **PC, same folder (desktop app)**: settings, connections (keys encrypted), **unsent drafts**, **"send later" messages**, crash records (time, version and code location only), read positions, layout, added fonts and themes.
- **PC, elsewhere**: files you attached, and each AI tool's own records.
- **Phone**: connections and keys, settings, drafts, crash records (time, version, model and code location only), read positions, temporary copies of received files, files saved to `Download/Wa-Ai`.

Screen-sharing images are used for display and are not designed to be saved to files.

### Phone permissions
Camera for QR codes, Bluetooth for mouse/keyboard mode and connections, notifications for replies and permission prompts, biometrics for confirming it is you.
