# 第三者の表示（Third-party notices）

このリポジトリには、下のソフトウェアの決まり（表・考え方）を訳して取り込んだ所があります。コードそのものは写していません。

## Orca

- 元: https://github.com/stablyai/orca（`src/shared/native-chat/tools/native-chat-tool-icon.ts`・`native-chat-tool-run-sentence.ts`・`native-chat-tool-line-label.ts`）
- 使った所: ツールの名前から種類を決める表と、ツールの束の見出しの文の作り方
  - `android-remote/src/io/github/kobaaiapps/waai/core/ToolRun.java`（Wa-Ai スマホ 1.89.21）
  - `pc-client/core/src/tool_run.rs`（Wa-Ai PC 版 0.9.9）
- 使った所（2026-12-14）: ACP（Agent Client Protocol）で話す CLI の起動の仕様の表の値（起こす命令・引数・環境変数・権限の型の値・Gemini の 401＝ログインが要る）
  - `pc-remote/pc_remote.py` の `ACP_AGENTS`（元: `src/main/antigravity/antigravity-acp-launch-spec.ts`・`src/main/gemini/gemini-acp-launch-spec.ts`・
    `src/main/cursor/cursor-acp-launch-spec.ts`・`src/main/qwen-code/qwen-code-acp-launch-spec.ts`・`src/main/goose/goose-acp-launch-spec.ts`・
    `src/main/kimi/kimi-acp-launch-spec.ts`・`src/main/acp/acp-dialects/gemini-dialect.ts`・commit `945d8e5c`）
- ライセンス: MIT

```
MIT License

Copyright (c) 2026 Lovecast Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
