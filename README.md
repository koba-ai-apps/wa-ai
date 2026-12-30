# Wa-Ai（和・エーアイ）

[日本語](#日本語) ・ [English](#english)

## 日本語

**和（わ）と輪（わ）、そして AI。** 人と、いくつもの AI が、ひとつの輪になって働くための道具です。

PC で動かしている AI のコーディング支援ツールを、**スマホ（Android）や別の PC から見て、送って、許可の確認に答える**ためのソフトです。**ベータ版**です。

紹介と使い方: <https://koba-ai-apps.github.io/wa-ai/> ・ 機能と設定: [Wiki](https://koba-ai-apps.github.io/wa-ai/wiki.html)

- **3 社の AI の会話をまとめて**: Claude Code・Codex・Antigravity（ほかに、ACP という共通の方式で話す AI ツールの一部）
- **PC の画面も操作**: スマホから、または Wa-Ai の PC 版から別の PC を操作します
- **自分の PC と直接つながる**: 作った人の中継サーバーはありません。アカウント登録もありません（AI ツールと Tailscale は、それぞれのアカウントを使います）

> 非公式のソフトです。Anthropic・OpenAI・Google・Tailscale などの会社とは提携・後援の関係にありません。画面に出る各社の名前とロゴは各社の商標で、**どの AI の会話かを示すためだけ**に使っています。権利者から求めがあれば外します。

**使う前に、[守りと危なさ（SECURITY.md）](SECURITY.md) を読んでください。連携した端末からは、その PC をほぼ何でも操作できます。**

![PC 版の画面。左に会話の一覧、右の Claude の会話で git push の許可を待っていて、「拒否」と「許可」のボタンがある](docs/img/pc-waiting-ja.webp)

*PC 版の画面（中身は見本の会話です）。AI が許可を待っています。*
<!-- 写しに出さない: 画面の写真をここに 1 スマホと PC 版を並べた全体の写真 -->

### できる事
- 会話の一覧を見る・続きを送る・新しい会話を始める
- AI が出す許可の確認や質問に、スマホや別の PC から答える
- スマホを PC のマウスとキーボードの代わりに使う
- PC の画面を見て操作する
- AI の使用量の目安を見る

AI ごとに、できる事に差があります。できない時は画面にその理由が出る作りです。

<!-- 写しに出さない: 画面の写真をここに 2 スマホの会話と、許可の確認のカード -->

### 必要な物
| 物 | 条件 |
|---|---|
| AI を動かす PC | Windows 11 |
| AI ツール | 使う物を自分で入れて、ログインしておく（Claude Code・Codex など） |
| スマホ | Android 11 以上 |
| 外出先で使う場合 | Tailscale（PC とスマホの両方） |

Windows 11 以外の Windows では確かめていません。iPhone・Mac・Linux 向けの配布物はありません。

### 入れ方（3 手）
配布物は [Releases](https://github.com/koba-ai-apps/wa-ai/releases) にあります。手順で迷ったら、[AI に手伝ってもらえます](#分からない時はai-に手伝ってもらう)。

| ファイル | 入れる先 |
|---|---|
| `waai-receiver-setup-<版>.exe` | PC（サーバー。**受け口**とも呼びます） |
| `waai-pc-setup-<版>.exe` | PC（画面のあるアプリ。**PC 版**） |
| `waai-<版>.apk` | スマホ |

1. **PC にサーバーを入れる。** `waai-receiver-setup` を実行します。「Windows によって PC が保護されました」と出たら、下の「[「Windows によって PC が保護されました」が出る訳](#windows-によって-pc-が保護されましたが出る訳)」の手順でファイルを確かめてから実行します。管理者の確認が出ます。「管理者のウィンドウも操作する」は、**ふつうは入れないままにします**（下の「管理者のウィンドウ」）。今のネットワークを Wi-Fi 接続に使うかを聞かれます。自宅など信頼できるネットワークでだけ「はい」を選びます。インストーラーとサーバーの画面は、Windows の表示言語が日本語なら日本語、それ以外は英語です。
2. **PC に PC 版を入れる。** `waai-pc-setup` を実行し、最初の画面「はじめに」で「この PC とつなぐ」を押します。
3. **スマホに apk を入れる。** スマホで apk を開きます。「提供元不明のアプリ」の許可を求められたら、入れる時だけ許可します。

スマホだけで使う場合、2 は省けます。

### 連携のし方
**スマホ**
1. PC で QR コードを出す。PC 版の「スマホを連携」か、スタートメニューの「Wa-Ai を連携（QR）」を押します。
2. スマホの Wa-Ai で読み取ります。初めて開いた時は、最初の画面「はじめに」の「QR コードを読み取る」を押します。後からは「⚙」→「接続先と経路」→「QR で連携」です。
3. スマホに **4 桁の番号**が出ます。PC の QR コードの画面にその番号を入れて、「決める」を押します。

QR コードは出してから 2 分以内に読み取り、番号も 2 分以内に入れます。1 つの QR コードは 1 回だけ使えます。時間が過ぎた時は、QR コードを出し直してください。

QR コードには連携の鍵の受け渡しが含まれます。**他の人に見せたり、写真や画面共有に写したりしないでください。**

<img src="docs/img/phone-start-ja.webp" width="300" alt="スマホの最初の画面「はじめに」。PC の準備の手順と「QR コードを読み取る」のボタン">

*スマホの最初の画面「はじめに」。*

新しい端末が連携された時と、連携した端末が初めてのネットワーク（外出先の回線など）からつながった時は、PC の画面に通知が出ます。

**連携した端末を見る・取り消す**: スタートメニューの「連携した端末」、または QR コードの画面の「連携した端末」を押します。心当たりのない端末は「取り消す」を押します。

**ほかの PC**
PC 版の「ほかの PC をつなぐ」は、SSH で入れる PC が対象です。つなぎ先の PC にもサーバーを入れておきます。一覧で選んで押した PC にだけ接続します。

<p>
<img src="docs/img/pc-working-ja.webp" width="49%" alt="PC 版の画面。Codex が README を英語にしている途中の会話">
<img src="docs/img/pc-done-ja.webp" width="49%" alt="PC 版の画面。Antigravity がタスクを締め切り順に並べ終えた会話">
</p>

*連携すると、会話の様子が見られます。左は Codex が作業中、右は Antigravity が終わった会話です（中身は見本です）。*
<!-- 写しに出さない: 画面の写真をここに 4 PC 版の「はじめに」の画面 -->
<!-- 写しに出さない: 画面の写真をここに 5 スマホの「QR で連携」の画面（QR コードは写さない・ぼかす） -->

### ターミナルで始めた Claude の会話の許可も出す
Wa-Ai から始めた会話の許可は、そのままスマホと PC 版に出ます。ターミナルなどで始めた Claude の会話の許可や質問も出したい時は、PC の PowerShell で次を 1 回だけ実行します。

```powershell
& "C:\Program Files\pc-remote\pc-remote-cmd.exe" hookperm-install
```

Claude Code の設定ファイル（`~/.claude/settings.json`）に Wa-Ai の連携を足します（先に控えを取り、ほかの設定には触りません）。新しく始めた会話から効きます。やめる時は、最後を `hookperm-uninstall` に替えて実行します。

### 外出先で使う（Tailscale）
[Tailscale](https://tailscale.com/download) は、自分の端末どうしを安全につなぐ別の会社のサービスです。

1. PC とスマホに Tailscale を入れ、同じアカウントでログインします。
2. Wa-Ai の連携をします（済んでいれば、そのまま使える場合があります。つながらない時は QR で連携し直します）。

Tailscale をサーバーより**後から**入れた時は、サーバーのインストーラーをもう一度実行してください（Windows のファイアウォールの許可が足されます）。

同じ Wi-Fi で使うだけなら要りません。

### 管理者のウィンドウ
サーバーは、ふつうは**普段の権限**で動きます。タスク マネージャーや「管理者として実行」したアプリのウィンドウは操作できず、操作しようとすると PC の画面に理由が出ます。

そのウィンドウも操作したい時だけ、サーバーのインストーラーをもう一度実行して「管理者のウィンドウも操作する」を選びます。外す時は、もう一度実行して選択を外します。上書きの更新では、今の設定のまま変わりません。危なさは [SECURITY.md](SECURITY.md) を見てください。

### 画面共有
- **スマホ → PC**: PC の画面を見て、指で操作します。
- **PC 版 → 別の PC**: 「リモート」を開いて PC を選びます。マウスとキーボードで操作します。`Ctrl+Alt+Q` で操作を終えます。全画面は `Ctrl+Alt+Enter` で終わります。しばらく操作しないと一時停止します。

**文字の入力（PC 版）**: 操作している間のキーは、そのまま相手の PC に届きます。`半角/全角` も届くので、相手の PC の日本語入力でふつうに打てます（日本語キーボードの Windows どうし）。`Alt+Tab` や Windows キーも相手に届きます（設定で変えられます）。手元で打った文をまとめて送る方式も選べます。

**映り方（PC 版）**: 動画（H.264）で送り、画面が止まるとくっきりした静止画に替わります。回線の速さに合わせて大きさと枚数を変えます。動画を使えない PC や、サーバーの版が古い PC では、静止画を続けて送ります。

**できない事（今の版）**
- ロック画面・ログイン画面の操作
- 管理者の確認（UAC）の画面の操作
- Antigravity のアプリの会話の許可を、スマホや PC 版から答えること（PC の画面で答えます。画面共有で PC の画面を押すことはできます）。Wa-Ai から始めた Antigravity の会話と、Wa-Ai から続きを送った Antigravity の CLI の会話の許可は、スマホと PC 版から答えられます
- PC のターミナルで開いている Antigravity の CLI の会話へ、続きを送ること（ターミナルを閉じると送れます。元のモデルで続けられない会話には送りません）。ターミナルで始めた Antigravity の会話は、Wa-Ai から続きを送ると「毎回確認する」で動きます。plan（計画だけ）で使っていた会話も、許可すればファイルを編集できるようになります。
- 管理者として動くアプリのウィンドウの操作（インストールで「管理者のウィンドウも操作する」を選んだ場合を除く）
- PC 版の画面共有で音を聞く
- コピーした内容を自動で共有する（PC 版には「手元の字を貼り付け」があります）
- 相手の画面の解像度を自動で合わせる
- PC 版で自分の PC の画面を映す

<!-- 写しに出さない: 画面の写真をここに 6 PC 版の「リモート」の窓 -->
<!-- 写しに出さない: 画面の写真をここに 7 スマホの画面共有 -->

### 「Windows によって PC が保護されました」が出る訳
このソフトのインストーラーには**コード署名（発行元を証明する電子署名）がありません**。そのため、Windows の SmartScreen が警告を出します。

実行する前に、ファイルが Releases の物と同じかを確かめてください。

1. ダウンロードしたフォルダで PowerShell を開きます。
2. 次を実行します（最初に実行するサーバーのインストーラーの例です。PC 版の時はファイル名を替えます）。

   ```powershell
   Get-FileHash .\waai-receiver-setup-<版>.exe -Algorithm SHA256
   ```
3. 出た値が、Releases に書いてある sha256 と同じか比べます（大文字と小文字の違いは無視します）。
4. 同じなら、警告の画面で「詳細情報」→「実行」を押します。**違う場合は実行せず、削除してください。**

sha256 の一致で分かるのは「公開した物と同じファイルである」事だけです。安全を保証する物ではありません。

<!-- 写しに出さない: 画面の写真をここに 8 SmartScreen の警告と「詳細情報」の場所 -->

### 分からない時は、AI に手伝ってもらう
Wa-Ai を使う PC には、AI のソフトが入っています。下の文をそのまま貼ると、手順を 1 手ずつ案内してもらえます。最後の（ここに書く）は、自分の言葉に書き替えます。AI は間違える事があります。

```text
Wa-Ai（https://github.com/koba-ai-apps/wa-ai）を入れたいです。
README.md と SECURITY.md を読んで、一度に 1 手ずつ、日本語で案内してください。
今の状態を調べる時は、読むだけの方法で先に確かめてください。
設定を変える・ファイルを消す・管理者の権限が要る操作は、何をするかを説明して、私が「はい」と言ってからにしてください。
ウイルス対策やファイアウォールを切ること、ポートをインターネットに開けることはしないでください。
QR コード・4 桁の番号・鍵（.waai フォルダの keys.json など）は、表示も送信もしないでください。
困っていること: （ここに書く）
```

- 警告の画面の「実行」や、管理者の確認（UAC）の「はい」は、自分で中身を確かめてから押します。
- 記録（ログ）を AI に貼る前に、名前やフォルダの場所などを消します。

### 困った時
| 症状 | 確かめる事 |
|---|---|
| PC 版のボタンが押せず「サーバーが入っていません」と出る | 先にサーバーのインストーラーを実行する |
| Wi-Fi でつながらない | PC とスマホが同じ Wi-Fi か。Windows のネットワークの種類が「プライベート」か。そのネットワークにつないだまま、スタートメニューの「このネットワークを使う（Wi-Fi）」を開く（8 個まで） |
| AI の会話が出ない | その AI ツールが PC に入っていて、ログインできているか。一度、ツールを直接起動して確かめる |
| 画面の「操作する」が押せない | 相手の PC のサーバーを新しい版にする |
| 管理者として動くアプリ（タスク マネージャーなど）だけ操作できない | 上の「管理者のウィンドウ」を見る |
| 原因が分からない | 記録を見る: `%USERPROFILE%\.waai\pc-remote.log`・`install.log` |

記録を不具合の報告に貼る前に、名前やフォルダの場所などを消してください。

### 最初は切ってある機能
- **AI の入力の候補**（次に打つ文を AI が提案する機能）: AI の使用量の枠を使うので、最初は切ってあります。使う時は `%USERPROFILE%\.waai\config.json` に `"sug_ai": "all"`（使える AI すべて）か `"sug_ai": "own"`（Wa-Ai から始めた Claude・Codex の会話だけ）を足し、PC を再起動します。
- **Orca の内部の記録を読む機能**（Orca というアプリで開いている会話の一覧と送信）: Orca の利用規約を確かめてから、同じファイルに `"orca_codex": true`・`"orca_term": true`・`"orca_say": true` のうち必要な物を足し、PC を再起動します。

### 更新
PC のサーバーと PC 版は、新しいインストーラーを [Releases](https://github.com/koba-ai-apps/wa-ai/releases) から取って、上書きで実行します。自動では更新しません。スタートメニューの「更新を確認」で、今の版の確認とこのページを開く事ができます。

### 消し方と、残る物
| 消す物 | 手順 |
|---|---|
| サーバー | Windows の「設定」→「アプリ」で「Wa-Ai サーバー」をアンインストール。途中で「連携の鍵と記録も消すか」を聞かれます |
| PC 版 | 同じ画面で「Wa-Ai」をアンインストール |
| スマホ | アプリをアンインストール |

次の物は残ります。要らなければ手で消してください。
- `%USERPROFILE%\.waai`（PC 版の物＝設定 `settings.json`・PC の一覧 `pcs.json`・書きかけの文など。サーバーの「鍵と記録も消す」を選んでも残ります。「残す」を選んだ場合は鍵と記録もそのまま）
- スマホの「ダウンロード」の `Wa-Ai` フォルダに保存したファイル
- 各 AI ツールが持つ会話の記録（Wa-Ai から始めた会話も含みます）

### ベータ版である事
- 予告なく動きや設定の形が変わります。不具合が残っています。
- **このソフトは、作者が AI のコーディング支援ツール（主に Claude Code）を使って作りました。** コードも説明書も、多くは AI が書いた物です。
- AI ツールの記録の形や使い方の決まりは各社が決めていて、予告なく変わります。変わると Wa-Ai が動かなくなる事があります。
- **自分の責任で使ってください。** 利用中に起きた損害について、作者は責任を負えません（[LICENSE](LICENSE)）。

### 各社の AI ツールとの関係
- Wa-Ai は、**あなたが自分で入れてログインした AI ツールを起動して使うだけ**です。
- ログインの鍵を作者へ集める・保存する・送る事はしません（PC の中で期限を調べる事はあります。[PRIVACY.md](PRIVACY.md)）。
- **各社の利用規約を守るのは、使う人の責任です。** 使う前に確かめてください。
- 人が画面の前にいない状態での自動の送信は、規約で制限される場合があります。大量の送信や無人の運転には使わないでください。

### 不具合の報告・要望
[Issues](https://github.com/koba-ai-apps/wa-ai/issues) で受け付けます。プルリクエスト（直しの提案）は、今は受け付けていません。**守りの穴は Issue に書かず、[SECURITY.md](SECURITY.md) の方法で知らせてください。**

### 作る人向け・ライセンス
組み方と試験は [CONTRIBUTING.md](CONTRIBUTING.md) にあります。ライセンスは MIT（[LICENSE](LICENSE)）です。使っている他の部品は [NOTICE.md](NOTICE.md)・`THIRD_PARTY_NOTICES.md`・`licenses/` にあります。

---

## English

*Wa-Ai* is read "wa A.I." — **wa** means both harmony (和) and a circle (輪) in Japanese.

Wa-Ai lets you **watch, answer and approve the AI coding assistants running on your PC from an Android phone or from another PC**. This is a **beta**.

Website: <https://koba-ai-apps.github.io/wa-ai/> · Features and settings: [Wiki](https://koba-ai-apps.github.io/wa-ai/wiki.html)

- **Chats from three vendors in one place**: Claude Code, Codex and Antigravity (plus some tools that speak ACP, a common agent protocol)
- **Control the PC screen too**: from your phone, or from the Wa-Ai desktop app on another PC
- **Direct connection to your own PC**: there is no relay server run by the author and no Wa-Ai account (the AI tools and Tailscale use their own accounts)

> Unofficial software. Not affiliated with, endorsed by or sponsored by Anthropic, OpenAI, Google, Tailscale or any other vendor. Company names and logos shown in the app are trademarks of their owners and are used **only to show which AI a chat belongs to**. They will be removed if the owner asks.

**Read [SECURITY.md](SECURITY.md) first. A paired device can do almost anything on that PC.**

![Desktop app: chat list on the left, a Claude chat on the right waiting for permission to run git push, with Deny and Allow buttons](docs/img/pc-waiting-en.webp)

*The desktop app, showing sample chats. The AI is waiting for your permission.*
<!-- 写しに出さない: 画面の写真をここに（英語）1 スマホと PC 版を並べた全体の写真 -->

### What you can do
- Browse chats, send follow-ups, start new chats
- Answer permission prompts and questions from the AI
- Use your phone as the PC's mouse and keyboard
- See and control the PC screen
- Check approximate AI usage

Features differ by AI. When something is unavailable, the app is designed to say why.

### Requirements
| Item | Requirement |
|---|---|
| PC that runs the AI | Windows 11 |
| AI tools | Install and sign in yourself (Claude Code, Codex and so on) |
| Phone | Android 11 or later |
| Away from home | Tailscale on both the PC and the phone |

Other Windows versions have not been tested. There are no builds for iPhone, Mac or Linux.

### Install in three steps
Download from [Releases](https://github.com/koba-ai-apps/wa-ai/releases). If a step is unclear, [your AI can walk you through it](#stuck-let-your-ai-help).

1. **Server on the PC**: run `waai-receiver-setup-<version>.exe` (needs administrator approval). If you see "Windows protected your PC", check the file first as described in [that section](#windows-protected-your-pc). **Usually leave "Also control administrator windows" off** (see "Administrator windows" below). It asks whether to use the current network for Wi-Fi; say yes only on a network you trust. The installer and the server's screens are in Japanese on a Japanese Windows and in English otherwise.
2. **Desktop app on the PC**: run `waai-pc-setup-<version>.exe`, then choose "Connect this PC" on the "Get started" screen.
3. **Phone**: open `waai-<version>.apk` on the phone and allow installing from that source for this install only.

If you only use the phone, you can skip step 2.

### Pairing
- **Phone**: show the QR code with "Link a phone" in the desktop app (or the "Link Wa-Ai (QR)" Start menu item). Scan it with Wa-Ai on the phone: the first time, press "Scan the QR code" on the "Get started" screen; later, use ⚙ → "Connections and routes" → "Link with QR". The phone then shows a **4-digit number**: type it into the QR code window on the PC and press "OK". Scan within 2 minutes and enter the number within 2 minutes; each QR code works once. **Do not let anyone else see or photograph the QR code.**
- **Notices**: the PC shows a message when a new device is linked, and when a linked device connects from a network it has not used before.
- **See and remove linked devices**: open "Linked devices" in the Start menu (or on the QR code window) and press "Remove" for any device you don't recognise.
- **Other PCs**: "Connect other PCs" works for PCs you can reach by SSH. Install the server on them first. Only the PCs you pick are contacted.

<img src="docs/img/phone-start-en.webp" width="300" alt="The phone's first screen, “Get started”, with the steps to set up the PC and a “Scan the QR code” button">

*The phone's "Get started" screen.*

<p>
<img src="docs/img/pc-working-en.webp" width="49%" alt="Desktop app: a Codex chat that is working on translating a README">
<img src="docs/img/pc-done-en.webp" width="49%" alt="Desktop app: an Antigravity chat that has finished sorting tasks by due date">
</p>

*Once linked, you can follow your chats: Codex working (left) and Antigravity done (right). Sample chats.*

### Prompts from Claude chats started in a terminal
Prompts from chats you start in Wa-Ai appear on the phone and desktop app right away. To also see prompts and questions from Claude chats started elsewhere, such as a terminal, run this once in PowerShell on the PC:

```powershell
& "C:\Program Files\pc-remote\pc-remote-cmd.exe" hookperm-install
```

It adds the Wa-Ai hook to Claude Code's settings file (`~/.claude/settings.json`), after making a backup and without touching other settings. It applies to chats you start afterwards. To remove it, run the same command with `hookperm-uninstall`.

### Away from home
Install [Tailscale](https://tailscale.com/download) on the PC and the phone and sign in with the same account. If it does not connect, pair again with the QR code. If you installed Tailscale **after** the server, run the server installer again (it adds the Windows Firewall permission). You do not need Tailscale on the same Wi-Fi.

### Administrator windows
The server normally runs with **ordinary user rights**. It cannot control Task Manager or apps started with "Run as administrator"; if you try, the PC shows why. If you want to control those windows too, run the server installer again and choose "Also control administrator windows" (run it again and clear it to turn it off). Updating over the top keeps your current choice. See [SECURITY.md](SECURITY.md) for the risk.

### Screen sharing
- **Phone to PC**: view and control with touch.
- **Desktop app to another PC**: open "Remote" and pick a PC. `Ctrl+Alt+Q` stops controlling, and `Ctrl+Alt+Enter` leaves full screen. It pauses after a period without input.

**Typing (desktop app)**: while you are controlling, keys go straight to the other PC, including the Japanese `Hankaku/Zenkaku` key, so you type with the other PC's own input method (tested between Windows PCs with Japanese keyboards). `Alt+Tab` and the Windows key go there too; you can change this in Settings. You can also type text on your own PC and send it.

**Picture (desktop app)**: the screen is sent as H.264 video and switches to a sharp still image when it stops moving. Size and frame rate follow the speed of your connection. PCs that can't use video, or that run an older server, get a series of still images instead.

**Not supported yet**: the lock and sign-in screens, administrator (UAC) prompts, administrator windows unless you chose that option at install, sound in the desktop app, automatic clipboard sharing, matching the remote resolution, showing a PC's own screen in its own desktop app, and answering permission prompts of chats in the Antigravity app from the phone or desktop app (answer on the PC; you can click it through screen sharing). Permission prompts of Antigravity chats that you start from Wa-Ai, and of Antigravity CLI chats that you continue from Wa-Ai, can be answered from the phone and desktop app. An Antigravity CLI chat that is open in a terminal on the PC can't be continued until you close the terminal (nothing is sent if the original model can't be used). An Antigravity chat started in a terminal runs in ask-every-time mode when you continue it from Wa-Ai, so a chat you used in plan mode can edit files once you approve.

### "Windows protected your PC"
The installers are **not code-signed**, so Windows SmartScreen warns you. Before running one, check that it matches the release:

```powershell
Get-FileHash .\waai-receiver-setup-<version>.exe -Algorithm SHA256
```

Compare the result with the sha256 on the release page. If it matches, choose "More info" then "Run anyway". **If it differs, delete the file.** A matching hash only shows the file is the one that was published; it does not guarantee safety.

### Stuck? Let your AI help
The PC you use Wa-Ai with already has an AI tool. Paste the text below into it and it can guide you one step at a time. Replace "(write here)" at the end with your own words. AI can be wrong.

```text
I want to install Wa-Ai (https://github.com/koba-ai-apps/wa-ai).
Please read README.md and SECURITY.md and guide me in English, one step at a time.
When you need to check the current state, check it first in a read-only way.
Before anything that changes settings, deletes files or needs administrator rights, explain what it will do and wait until I say "yes".
Do not turn off antivirus or the firewall, and do not open any port to the internet.
Do not display or send the QR code, the 4-digit number or keys (such as keys.json in the .waai folder).
My problem: (write here)
```

- Check for yourself before pressing "Run anyway" on a warning, or "Yes" on an administrator (UAC) prompt.
- Remove names and folder paths from logs before pasting them into the AI.

### Troubleshooting
- **"The server isn't installed"**: run the server installer first.
- **No Wi-Fi connection**: same Wi-Fi, Windows network type "Private", then open "Use this network (Wi-Fi)" in the Start menu while connected to it (up to 8 networks).
- **No chats**: check that the AI tool is installed and signed in.
- **"Control" is greyed out**: update the server on the other PC.
- **Only apps running as administrator don't respond**: see "Administrator windows" above.
- **Logs**: `%USERPROFILE%\.waai\pc-remote.log` and `install.log`. Remove personal names and paths before posting them.

### Features that are off by default
- **Suggested replies** (the AI proposes your next message): off at first because it uses your AI quota. Add `"sug_ai": "all"` (every supported AI) or `"sug_ai": "own"` (only Claude and Codex chats started from Wa-Ai) to `%USERPROFILE%\.waai\config.json` and restart the PC.
- **Reading Orca's internal records** (listing and sending to chats open in Orca): after checking Orca's terms, add `"orca_codex": true`, `"orca_term": true` or `"orca_say": true` to the same file and restart the PC.

### Updating
Download the new installers from Releases and run them over the old ones. The PC server and desktop app do not update themselves. "Check for updates" in the Start menu shows the installed version and opens that page.

### Uninstalling
Uninstall "Wa-Ai Server" (the server; it asks whether to delete keys and logs) and "Wa-Ai" (the desktop app) from Windows Settings, and the app from your phone. These remain: `%USERPROFILE%\.waai` (the desktop app's files, such as `settings.json` and `pcs.json`, stay even if you choose to delete the server's keys and logs), files saved in the phone's `Download/Wa-Ai` folder, and the chat records kept by each AI tool.

### Beta notice
Behaviour and settings may change without notice and there are bugs. **The author built this with AI coding assistants (mainly Claude Code)**; much of the code and documentation was written by AI. Vendors can change their record formats and rules at any time. **Use it at your own risk**; the author is not liable for damages ([LICENSE](LICENSE)).

### Relationship to AI vendors
Wa-Ai only **starts the AI tools you installed and signed in to yourself**. It does not collect, store or send your login keys to the author (it does check expiry dates locally; see [PRIVACY.md](PRIVACY.md)). **You are responsible for following each vendor's terms.** Terms may restrict automated or unattended use; do not use Wa-Ai for bulk or unattended sending.

### Bugs and requests
Use [Issues](https://github.com/koba-ai-apps/wa-ai/issues). Pull requests are not accepted for now. **Report vulnerabilities privately** as described in [SECURITY.md](SECURITY.md).

### Developers and license
Build and test notes: [CONTRIBUTING.md](CONTRIBUTING.md). MIT license. Third-party components: [NOTICE.md](NOTICE.md), `THIRD_PARTY_NOTICES.md`, `licenses/`. Most comments and some screen text in the source are in Japanese.
