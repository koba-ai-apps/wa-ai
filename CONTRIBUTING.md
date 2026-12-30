# 作る人向け（組み方・試験） / For developers

[日本語](#日本語) ・ [English](#english)

## 日本語

不具合の報告と要望は [Issues](https://github.com/koba-ai-apps/wa-ai/issues) で受け付けます。プルリクエストは、今は受け付けていません。守りの穴は [SECURITY.md](SECURITY.md) の方法で知らせてください。

ソースの中のファイルや設定の名前（`tact.exe`・`TACT_FLAVOR` など）には、作る途中の名前が残っています。

### 何が入っているか
| 置き場 | 中身 | 言語 |
|---|---|---|
| `pc-remote/` | **受け口**（PC のサーバー）。会話の一覧・記録・送信・許可の確認・通知・マウスとキーの操作を端末へ渡す | Python（標準ライブラリだけ） |
| `pc-client/` | **PC 版アプリ**（Windows） | Rust（egui） |
| `android-remote/` | **スマホのアプリ**（Android 11 以上） | Java（Gradle なしの `build.sh`） |
| `android-common/update/`・`android-common/style/` | スマホのアプリの共通の部品 | Java |
| `tact-icon/` | アイコンの絵（SVG）と作る台本 | Node.js |
| `licenses/`・`NOTICE.md`・`THIRD_PARTY_NOTICES.md` | よその部品の決まり | |

### 公開版の組み方の既定
`.waai-public-copy` の印があると、公開版の組み方になります（消さないでください）。
- 新しい版の配り口・使用量の配り口は、既定では持ちません。
- 接続を受けるネットワークは決め打ちしません。
- 自分で配り口や Slack を使う場合は、受け口の入れ先の `site.json` に書きます（形は `pc-remote/pcr_site.py` の頭）。守りたいフォルダは同じファイルの `guard_dirs`（例 `["~/.example"]`）に足せます。効くのは、受け口が起こす Claude の会話の読み書きの禁止、スマホへ送るファイル・フォルダと命令の結果、「この会話の間は許可」で覚えさせない置き場です。**Codex・Antigravity・ACP の会話と、受け口以外から起こした会話は止めません。**
- アプリ ID は `io.github.kobaaiapps.waai`（受け口の更新用は `io.github.kobaaiapps.waai.pcremote`）。
- 署名の鍵は同梱しません。自分で作ってください。

### 組み方
- **スマホのアプリ**: JDK 17 以上と Android SDK（`platforms/android-36`・`build-tools/36.0.0`）。`JAVA_HOME`・`ANDROID_SDK` で場所を渡します。
  ```bash
  export WAAI_KEYSTORE=<自分の鍵のファイル> WAAI_KEY_PASS=<合言葉> WAAI_KEY_ALIAS=<別名>
  bash android-remote/build.sh        # → android-remote/build/remote.apk
  ```
  鍵の既定は無く、3 つの値が無ければ組まずに止まります。
- **PC 版アプリ**（Windows）: Rust の `stable-x86_64-pc-windows-msvc` と Visual Studio Build Tools（C++）。
  ```bash
  bash pc-client/build.sh             # → pc-client/target/release/tact.exe
  bash pc-client/installer/build.sh   # → pc-client/target/installer/waai-pc-setup-<版>.exe（Inno Setup 7 が要ります）
  ```
- **受け口**: Python 3.11 以上があれば `pc-remote/pc_remote.py` をそのまま動かせます。インストーラー（Windows）は `bash pc-remote/installer/build.sh`（Python 3.14・PyInstaller・Inno Setup 7 が要ります）。

### 試験の回し方
```bash
(cd pc-remote && python3 -m unittest discover -s . -p "test_*.py")   # 受け口（Python）
bash android-remote/test.sh                                          # スマホの核（JDK と python3）
bash pc-client/build.sh test                                         # PC 版（Rust・Windows）
```
- 試験用の証明書と鍵（`pc-remote/testdata/*.pem`）は**試験専用の偽物**で、写しを作るたびに作り直します（秘密ではありません）。
- 作者の私用の設定ファイルが要る確かめは、この写しでは飛びます。
- 受け口の試験は Windows で回してください（Linux では Windows 向けの物が飛ばされます）。
- `android-remote/test.sh` は Windows では動きません。Linux で実行してください。

## English

Bug reports and requests go to [Issues](https://github.com/koba-ai-apps/wa-ai/issues). Pull requests are not accepted for now. Report vulnerabilities as described in [SECURITY.md](SECURITY.md). Some file and setting names (`tact.exe`, `TACT_FLAVOR`) still carry the earlier working name.

### Layout
| Folder | What | Language |
|---|---|---|
| `pc-remote/` | **Receiver** (PC server): chat list, records, sending, permission prompts, notifications, mouse/keyboard | Python (standard library only) |
| `pc-client/` | **Desktop client** (Windows) | Rust (egui) |
| `android-remote/` | **Android app** (11+) | Java (Gradle-free `build.sh`) |
| `android-common/update/`, `android-common/style/` | Shared Android pieces | Java |
| `tact-icon/` | Icon artwork (SVG) and render script | Node.js |
| `licenses/`, `NOTICE.md`, `THIRD_PARTY_NOTICES.md` | Third-party licenses | |

### Public defaults
The marker file `.waai-public-copy` selects the public build (do not delete it). No update or usage server and no baked-in networks. To use your own, describe them in `site.json` next to the installed receiver (format: top of `pc-remote/pcr_site.py`). `guard_dirs` there blocks reads and writes by Claude conversations started by the receiver, keeps those files and results from being sent to the phone, and stops "allow for this session" being remembered for them. **It does not stop Codex, Antigravity or ACP conversations, or conversations started outside the receiver.** Application ID `io.github.kobaaiapps.waai` (updater: `io.github.kobaaiapps.waai.pcremote`). No signing key is included.

### Build
- **Android**: JDK 17+, Android SDK (`platforms/android-36`, `build-tools/36.0.0`), located via `JAVA_HOME` and `ANDROID_SDK`.
  ```bash
  export WAAI_KEYSTORE=<your keystore> WAAI_KEY_PASS=<passphrase> WAAI_KEY_ALIAS=<alias>
  bash android-remote/build.sh        # -> android-remote/build/remote.apk
  ```
- **Desktop client**: Rust `stable-x86_64-pc-windows-msvc` and Visual Studio Build Tools (C++).
  ```bash
  bash pc-client/build.sh             # -> pc-client/target/release/tact.exe
  bash pc-client/installer/build.sh   # -> pc-client/target/installer/waai-pc-setup-<version>.exe (Inno Setup 7)
  ```
- **Receiver**: with Python 3.11+ run `pc-remote/pc_remote.py` directly. Installer: `bash pc-remote/installer/build.sh` (Python 3.14, PyInstaller, Inno Setup 7).

### Tests
```bash
(cd pc-remote && python3 -m unittest discover -s . -p "test_*.py")
bash android-remote/test.sh          # does not run on Windows; use Linux
bash pc-client/build.sh test         # Windows
```
Run the receiver tests on Windows (on Linux the Windows-only ones are skipped). The certificates and keys in `pc-remote/testdata/*.pem` are test-only fakes regenerated for each copy. Checks that need the author's private settings are skipped.
