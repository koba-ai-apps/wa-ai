# 各社の AI のロゴ

一覧・使用量・会話の頭で「どの AI か」を示すためだけに使う。各社の名前とロゴは各社の商標で、この道具は各社と提携・後援の関係にない。
会社から取り下げの求めがあれば外す（この置き場を消して組めば、会社ごとの色の丸と頭文字で出る）。

絵の元: LobeHub の lobehub/icons（MIT）と Orca（MIT）。取った日: 2026-12-21。

| ファイル | 会社・道具 | 元のファイル | 取った所 | 塗り |
|---|---|---|---|---|
| `claude.svg` | Claude | `Claude_orca.svg` | Orca の `docs/assets/claude-logo.svg` | 単色の星形 #D97757 |
| `codex.svg` | Codex（OpenAI） | `OpenAI_mono.svg` | lobehub/icons-static-svg | currentColor（本文の色） |
| `gemini.svg` | Gemini | `Gemini.svg` | lobehub/icons-static-svg | 色つき |
| `antigravity.svg` | Antigravity | `Antigravity.svg` | lobehub/icons-static-svg | 色つき |
| `cursor.svg` | Cursor | `Cursor_lobehub_mono.svg` | lobehub/icons-static-svg | currentColor（本文の色） |
| `qwen.svg` | Qwen Code | `Qwen.svg` | lobehub/icons-static-svg | 色つき #082dff |
| `opencode.svg` | OpenCode | `OpenCode_lobehub.svg` | lobehub/icons-static-svg | currentColor（本文の色） |
| `goose.svg` | Goose | `Goose.svg` | lobehub/icons-static-svg | currentColor（本文の色） |
| `kimi.svg` | Kimi | `Kimi.svg` | lobehub/icons-static-svg | 青の点 #1783FF ＋ currentColor（本文の色） |

## PNG
端末が読むのは `make_png.sh` が SVG から作る 128×128 の透明な PNG（`bash tact-icon/logos/make_png.sh`・SVG は変えない）。

- `<名前>.png`: 色の付いた所。そのまま貼る。
- `<名前>.ink.png`: currentColor の単色の所を白で描いた物。端末が本文の色で塗る（暗い画面でも見える）。
- `kimi` は両方（青の点と K）。

PC 版は `pc-client/app/build.rs`、スマホは `android-remote/build.sh` が入れる。
