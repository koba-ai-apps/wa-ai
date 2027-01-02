"""以前の試験の偽の agy（`agy usage --json` の真似）。本物の agy は試験で打たない（user の枠・ログインに触れない）。

使い方（test_pc_remote.py の Agy179Test が起こす）:
  python fake_agy.py usage --json
振る舞いは環境変数 FAKE_AGY_MODE で変える:
  ok      ＝ 正常（T3 Code の antigravityUsageLimits.ts が読む形: groups[].buckets[]・window・remaining_fraction・reset_time）
  epoch   ＝ 使い始めていない枠（reset_time が 1970 年・remaining_fraction 1）が混ざる
  signin  ＝ ログイン切れ（標準エラー "Please sign in"・終了 1）
  auth    ＝ ログイン切れ（標準エラー "Authentication required"・終了 1）
  old     ＝ 古い版（標準エラー `unexpected argument "usage"`・終了 2）
  hang    ＝ 孫を起こして（FAKE_AGY_PIDFILE へ孫の pid）止められるまで眠る（打ち切りの試験）
  bad     ＝ 壊れた JSON
  huge    ＝ 600KB の出力（上限 256KB の試験）
  env     ＝ 渡された環境変数の様子を JSON で（stdin が閉じているかも）
  fail    ＝ 終了 3・標準エラーに知らない文
  extra   ＝ 枠が 6 つ・知らない id の枠が混ざる
版は `--version`（FAKE_AGY_VERSION）。usage だけでなく版の問い合わせにも環境変数 FAKE_AGY_CALLS の道へ作業フォルダと NoDefaultCurrentDirectoryInExePath を書く。
"""
import json
import os
import subprocess
import sys
import time

MODE = os.environ.get("FAKE_AGY_MODE", "ok")
RESET = "2026-12-11T10:00:00.123456789Z"   # 小数が 9 桁（Go の形）
EPOCH = "1970-01-01T00:00:00Z"


def bucket(i, window, frac, reset):
    return {"id": i, "name": i, "window": window, "remaining_fraction": frac, "reset_time": reset}


def doc(groups):
    return {"status": "SUCCESS", "command": {"name": "usage", "data": {"groups": groups}}}


def emit(o):
    sys.stdout.write(json.dumps(o))
    sys.stdout.flush()


if "--version" in sys.argv[1:]:   # FAKE_AGY_VERSION（既定）。FAKE_AGY_VERSION=none は版を出さずに終わる（読めない版）・FAKE_AGY_CALLS は呼ばれた引数を足す
    if os.environ.get("FAKE_AGY_CALLS"):
        with open(os.environ["FAKE_AGY_CALLS"], "a") as f:
            f.write("--version cwd=%s nodef=%s\n" % (os.getcwd(), os.environ.get("NoDefaultCurrentDirectoryInExePath")))
    v = os.environ.get("FAKE_AGY_VERSION", "1.5.30")
    if v == "none":
        sys.exit(1)
    sys.stdout.write("agy %s\n" % v)
    sys.exit(0)

if os.environ.get("FAKE_AGY_CALLS"):
    with open(os.environ["FAKE_AGY_CALLS"], "a") as f:
        f.write("%s cwd=%s nodef=%s\n" % (" ".join(sys.argv[1:]), os.getcwd(), os.environ.get("NoDefaultCurrentDirectoryInExePath")))

if sys.argv[1:2] == ["models"]:   # `agy models`（実機以前の 20 本・順も実機のまま＝強さの並びは弱い順でない）。FAKE_AGY_MODELS＝fail・hang・junk
    mm = os.environ.get("FAKE_AGY_MODELS", "ok")
    sys.stderr.write("\u280b Fetching available models...\r")   # 進み具合は標準エラー
    if mm == "fail":
        sys.stderr.write("Error: Authentication required\n")
        sys.exit(1)
    if mm == "hang":
        time.sleep(600)
    if mm == "junk":
        sys.stdout.write("not a table\n\tno id\nBAD ID\tx\n")
        sys.exit(0)
    rows = [("gemini-4-neon-high", "Gemini 4 Neon (High)"), ("gemini-4-neon-xhigh", "Gemini 4 Neon (XHigh)"), ("gemini-4-neon-medium", "Gemini 4 Neon (Medium)"),
            ("gemini-4-neon-low", "Gemini 4 Neon (Low)"), ("gemini-4-carbon-medium", "Gemini 4 Carbon (Medium)"), ("gemini-4-carbon-high", "Gemini 4 Carbon (High)"),
            ("gemini-4-carbon-low", "Gemini 4 Carbon (Low)"), ("gemini-4-hydrogen-high", "Gemini 4 Hydrogen (High)"), ("gemini-4-hydrogen-xhigh", "Gemini 4 Hydrogen (XHigh)"),
            ("gemini-4-hydrogen-medium", "Gemini 4 Hydrogen (Medium)"), ("gemini-4-hydrogen-low", "Gemini 4 Hydrogen (Low)"),
            ("gemini-pro-orchestrator-neon", "Orchestrator (Neon)"), ("gemini-pro-orchestrator", "Orchestrator (Carbon)"), ("gemini-pro-orchestrator-argon", "Orchestrator (Argon)"),
            ("claude-opus-5-5-low", "Claude Opus 5.5 (Low)"), ("claude-opus-5-5-medium", "Claude Opus 5.5 (Medium)"), ("claude-opus-5-5-high", "Claude Opus 5.5 (High)"),
            ("claude-sonnet-5-5-low", "Claude Sonnet 5.5 (Low)"), ("claude-sonnet-5-5-medium", "Claude Sonnet 5.5 (Medium)"), ("claude-sonnet-5-5-high", "Claude Sonnet 5.5 (High)")]
    sys.stdout.write("".join("%s\t%s\n" % r for r in rows))
    sys.exit(0)

if "usage" not in sys.argv[1:]:
    sys.stderr.write('error: unexpected argument "%s" found\n' % (sys.argv[1] if len(sys.argv) > 1 else ""))
    sys.exit(2)

if MODE == "ok":
    emit(doc([{"name": "Gemini", "buckets": [bucket("gemini-5h", "5h", 0.7, RESET), bucket("gemini-weekly", "weekly", 0.25, "2026-12-15T00:00:00Z")]},
              {"name": "Claude/GPT", "buckets": [bucket("3p-5h", "5h", 1.0, RESET), bucket("3p-weekly", "weekly", 0.5, "2026-12-16T00:00:00+09:00")]}]))
elif MODE == "epoch":
    emit(doc([{"name": "Gemini", "buckets": [bucket("gemini-5h", "5h", 0.9, RESET), bucket("gemini-weekly", "weekly", 1.0, EPOCH)]},
              {"name": "Claude/GPT", "buckets": [bucket("3p-5h", "5h", 1.0, EPOCH), bucket("3p-weekly", "weekly", 1.0, EPOCH)]}]))
elif MODE in ("signin", "auth"):
    sys.stderr.write("Please sign in to Antigravity first.\n" if MODE == "signin" else "Error: Authentication required\n")
    sys.exit(1)
elif MODE == "old":
    sys.stderr.write('error: unexpected argument "usage" found\n\nUsage: agy [OPTIONS] [PROMPT]\n')
    sys.exit(2)
elif MODE == "hang":
    child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"], stdin=subprocess.DEVNULL)
    with open(os.environ["FAKE_AGY_PIDFILE"], "w") as f:
        f.write(str(child.pid))
    time.sleep(600)
elif MODE == "bad":
    sys.stdout.write('{"status": "SUCC')
elif MODE == "huge":
    sys.stdout.write('{"status":"SUCCESS","pad":"' + "x" * (600 * 1024) + '"}')
    sys.stdout.flush()
elif MODE == "env":
    emit({"has": sorted(k for k in ("AGY_CLI_DISABLE_AUTO_UPDATE", "ANTHROPIC_API_KEY", "CLAUDE_CODE_SESSION_ID", "FAKE_SECRET_TOKEN", "FAKE_SESSION_ID",
                                    "SESSIONNAME", "PATH", "SYSTEMROOT") if k in {x.upper() for x in os.environ}),
          "auto_update": os.environ.get("AGY_CLI_DISABLE_AUTO_UPDATE"),
          "stdin_eof": sys.stdin.read() == ""})
elif MODE == "extra":
    emit(doc([{"name": "Gemini", "buckets": [bucket("gemini-5h", "5h", 0.5, RESET), bucket("gemini-weekly", "weekly", 0.5, RESET),
                                              bucket("new-daily", "daily", 0.4, RESET)]},
              {"name": "Claude/GPT", "buckets": [bucket("3p-5h", "5h", 0.5, RESET), bucket("3p-weekly", "weekly", 0.5, RESET),
                                                 {"id": "x", "remaining_fraction": "bad"}, "oops", {"id": "y", "remaining_fraction": True}]},
              "not a group"]))
else:
    sys.stderr.write("something unexpected happened\n")
    sys.exit(3)
