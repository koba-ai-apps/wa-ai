# セキュリティ（守りと危なさ）

[日本語](#日本語) ・ [English](#english)

## 日本語

### 一番大事な事
**連携した端末は、その PC をほぼ全部操作できます。** 端末を渡す事は、PC の前の席を渡す事と同じだと考えてください。

連携した端末にできる事:
- AI の会話を読み、文を送る
- AI の許可の確認に「許可」と答える（その結果、AI が PC で命令を実行します）
- 画面を見て、マウスとキーボードを操作する（PC の前にいる人とほぼ同じ事ができます）
- 端末の種類と設定によっては、ターミナル（命令を打つ画面）を開く

**受け口（PC のサーバー）の権限**: サーバーは、ふつうは**普段の権限**で動きます（管理者として動くアプリのウィンドウは操作できません）。インストールで「管理者のウィンドウも操作する」を選ぶと、Windows のタスクで「最上位の特権」で動き、あなたが管理者の場合、操作は**管理者として動いているアプリのウィンドウにも届きます**。その場合、連携した端末を奪われると被害が PC 全体に及びます。必要な時だけ選んでください。どちらでも、共用の PC や大事な業務の PC には入れないでください。

### 鍵の種類
| 鍵 | ターミナル | 画面の操作・送信・許可 |
|---|---|---|
| スマホの鍵 | 既定では使えない（PC で `admin` を付けた時だけ） | できる |
| PC 版の鍵（自分の端末） | 使える | できる |
| 人に渡す PC 版の鍵（`pcclient-add --guest`） | 使えない | **できる** |

**「ゲスト」の鍵は、見るだけの鍵ではありません。** ターミナルが使えないだけで、画面の操作や許可の返事はできます。信頼できない人には渡さないでください。見るだけの鍵はありません。このため、ゲストの鍵は**最初は作れません**。作る時は `%USERPROFILE%\.waai\config.json` に `"guest_keys": true` を足してから命令を実行します。

### 守りの作り
- 通信は **TLS 1.3** で暗号化します。
- スマホと PC 版は、サーバーの**証明書の指紋（SHA-256）を固定**します。別のサーバーになりすましにくくするためです。
- さらに、**1 行ごとに端末の鍵で署名（HMAC）**を付けます。
- **作者の中継サーバーはありません。** 端末と PC が直接つながります（USB・同じ Wi-Fi・Tailscale・Bluetooth）。
- Wi-Fi では、あなたが登録したネットワーク（プライベートのネットワーク）の中からの接続だけを受けます。
- 連携は PC の画面の QR コードで行います。1 つの QR コードで連携できるのは 1 台です。**先に読み取った端末が連携されます**。他の人に見せないでください。

これらは、次の危なさを防ぎません。
- 同じ Windows の利用者で動くほかのソフトやマルウェアが、鍵のファイルを読む事
- 連携した端末そのものが盗まれたり、乗っ取られたりする事
- AI が間違った操作をする事（許可を出す前に内容を読んでください）

**AI が作った画面のプレビュー**: 中のスクリプトは、会話・鍵・ファイル・カメラ・マイクに触れない箱の中で動かし、外への読み込みと送信は止めます。ただし、箱だけでは止まらない仕組み（WebRTC や、別のページへ移ろうとした時の接続）があり、ふつうの形は取り除いていますが、わざと隠した仕掛けがあると、開いた事や画面の中の字が外へ伝わる可能性は残ります。「外の部品を許す」は、作った相手が分からないページでは押さないでください。

鍵の置き場:
- PC のサーバー: `%USERPROFILE%\.waai`（暗号化していないファイル。本人・SYSTEM・管理者だけが読める設定にします）
- PC 版: Windows の仕組み（DPAPI）で暗号化して保存
- スマホ: アプリ専用の保存領域（アプリ独自の暗号化はしていません）。画面ロックを必ず設定してください

### 端末を失くした・盗まれた時
**すぐに、つないでいた PC すべてで次を行います。** 取り消すとすぐに、その鍵の通信は断られます。

PC の前で: スタートメニューの「**連携した端末**」を開き、その端末の「取り消す」を押します（QR コードの画面の「連携した端末」からも開けます）。

PowerShell でも同じ事ができます:

```powershell
& "C:\Program Files\pc-remote\pc-remote-cmd.exe" list
# スマホの鍵を取り消す
& "C:\Program Files\pc-remote\pc-remote-cmd.exe" revoke <名前>
# PC 版の鍵を取り消す
& "C:\Program Files\pc-remote\pc-remote-cmd.exe" pcclient-del <名前>
```

- 一覧に知らない名前があれば、それも取り消してください。
- 鍵がコピーされた疑いがある時は、名前に覚えがある端末でも取り消して、連携し直してください。
- どれか分からない時は、サーバーをアンインストールし、「鍵と記録も消す」で「はい」を選びます。すべての端末の連携が切れます。
- Tailscale を使っている場合は、Tailscale の管理画面でもその端末を削除します。
- **Bluetooth のマウス・キーボードとして使っていた端末は、取り消しても Windows とのペアリングが残ります。** Windows の「設定」→「Bluetooth とデバイス」からも、その端末を削除します。
- **端末に残っている会話の写しや保存したファイルは、取り消しても消えません。**
- スマホや PC 版のアプリの画面で接続先を削除しても、**PC 側の鍵は取り消されません**。

新しい端末が連携された時と、連携した端末が初めてのネットワークからつながった時は、PC の画面に通知が出ます。USB と、この PC の中の PC 版からの接続は通知しませんが、その鍵が別のネットワークから使われた最初の接続は通知します。この通知が無かった版から更新した時は、最初の起動で連携している端末の台数を一度だけ知らせ、各端末の最初の接続のネットワークは通知せずに覚えます。心当たりのない端末は一覧で取り消してください。通知はサーバーが動いている時だけで、守りの境目ではありません（同じ利用者で動くソフトは、鍵や覚えのファイルを書き換えられます）。ときどき「連携した端末」の一覧も確かめてください。

### 穴の知らせ方
**守りの穴は、公開の Issue に書かないでください。**

GitHub の非公開の報告機能を使ってください: [Report a vulnerability](https://github.com/koba-ai-apps/wa-ai/security/advisories/new)（リポジトリの「Security」タブからも開けます）。

書いてほしい事: 版、起きる手順、起こりうる被害。連携の鍵・QR コード・個人の情報は貼らないでください。

直すのは最新の版だけです。個人で作っているため、返事や直しの期限は約束できません。

---

## English

### The most important point
**A paired device can control nearly everything on that PC.** Handing over a device is like handing over the seat in front of your PC.

A paired device can read chats and send messages, approve the AI's permission prompts (which makes the AI run commands), view the screen and use the mouse and keyboard, and, depending on the kind of key, open a terminal.

**Server privileges**: the server normally runs with **ordinary user rights** (it cannot control windows of apps running as administrator). If you choose "Also control administrator windows" at install, its scheduled task runs with "highest privileges"; if you are an administrator, input then **also reaches windows of apps running as administrator**, so a stolen device can affect the whole PC. Choose it only when you need it. Either way, do not install Wa-Ai on shared or business-critical PCs.

### Kinds of keys
| Key | Terminal | Screen control, sending, approvals |
|---|---|---|
| Phone key | Off unless you grant `admin` on the PC | Yes |
| Desktop app key (your own device) | Yes | Yes |
| Desktop app key for someone else (`pcclient-add --guest`) | No | **Yes** |

**A "guest" key is not view-only.** It only lacks the terminal. There is no view-only key. For that reason guest keys **cannot be created by default**; add `"guest_keys": true` to `%USERPROFILE%\.waai\config.json` first.

### Protections
TLS 1.3; the clients pin the server certificate (SHA-256); every line is signed with the device key (HMAC); no relay server run by the author (USB, same Wi-Fi, Tailscale or Bluetooth); over Wi-Fi only networks you registered are accepted; pairing uses a QR code shown on the PC, and **the first device to scan it gets paired**.

These do not protect against other software or malware running as the same Windows user reading the key file, a stolen or compromised paired device, or the AI doing something wrong (read before you approve).

Keys are stored in `%USERPROFILE%\.waai` on the server (unencrypted files, restricted to you, SYSTEM and administrators), encrypted with Windows DPAPI in the desktop app, and in the app's private storage on the phone (no extra encryption; set a screen lock).

**Previews of pages made by the AI**: scripts run in a box that can't reach your chats, keys, files, camera or microphone, and loading from or sending to the outside is blocked. A few browser features (WebRTC, and the connection made when a page tries to navigate away) are not fully stopped by the box. Wa-Ai removes the ordinary forms, but a deliberately hidden trick could still reveal that you opened the page, or text shown in it. Don't press “Allow external resources” on a page whose origin you don't know.

### Lost or stolen device
Do this **on every PC it was paired with**. A revoked key is refused immediately.

At the PC: open **"Linked devices"** in the Start menu (or from the QR code window) and press "Remove". The same can be done in PowerShell:

```powershell
& "C:\Program Files\pc-remote\pc-remote-cmd.exe" list
& "C:\Program Files\pc-remote\pc-remote-cmd.exe" revoke <name>        # phone key
& "C:\Program Files\pc-remote\pc-remote-cmd.exe" pcclient-del <name>  # desktop app key
```

Revoke any name you do not recognise. If you suspect a key was copied, remove that device even though you know its name, and link it again. If unsure, uninstall the server and choose to delete keys and logs. Remove the device in Tailscale too. **If it was used as a Bluetooth mouse and keyboard, the Windows pairing remains after you revoke the key: also remove it in Windows Settings → "Bluetooth & devices".** Chats and files already on the device are not erased. Deleting a connection inside the phone or desktop app **does not revoke the key on the PC**. The PC shows a message when a new device is linked and when a linked device connects from a network it has not used before. Connections over USB and from the desktop app on the same PC are not announced, but the first time such a key is used from another network is. When you update from a version without these notices, the server tells you once how many devices are linked and records the network of each device's first connection without a notice; remove any device you don't recognise. These notices appear only while the server is running and are not a security boundary (software running as the same user can rewrite the key and record files), so check "Linked devices" now and then.

### Reporting a vulnerability
**Do not open a public issue.** Use GitHub private vulnerability reporting: [Report a vulnerability](https://github.com/koba-ai-apps/wa-ai/security/advisories/new). Include the version, steps and impact; never paste keys, QR codes or personal data. Only the latest version gets fixes, and as a personal project no response time is promised.
