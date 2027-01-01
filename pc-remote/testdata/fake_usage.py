"""以前の試験の偽の CLI（使用量を公式の道に聞く道の真似）。本物の claude・codex は試験で打たない（枠・ログインに触れない）。

使い方（test_pc_remote_usage.py が起こす）:
  python fake_usage.py claude -p --input-format stream-json …   ＝ Claude Code の制御の要求（control_request の get_usage）の真似
  python fake_usage.py codex app-server …                      ＝ Codex の app-server（JSON-RPC の account/rateLimits/read）の真似
受けた物は環境変数 FAKE_USAGE_LOG の道へ 1 行 1 件（JSON）で書く（起こした引数は {"argv": […]}）。振る舞いは FAKE_USAGE_MODE:
  ok        ＝ 正常（Claude: five_hour・seven_day・model_scoped／Codex: primary 300 分・secondary 10080 分）
  nofive    ＝ Claude の five_hour が null（実機以前の答えの形）
  na        ＝ Claude: rate_limits_available が false（API の鍵・Bedrock）
  login     ＝ Claude: 答えが error「Not logged in … 401 unauthorized」／Codex: -32600 authentication required
  unavail   ＝ Codex: -32600 usageUnavailable
  old       ＝ Codex: -32601 method not found
  error     ＝ 知らない失敗
  silent    ＝ 答えない（入力が閉じるまで待つ）
  crash     ＝ すぐ終わる
"""
import json
import os
import sys
import time

MODE = os.environ.get("FAKE_USAGE_MODE", "ok")
LOG = os.environ.get("FAKE_USAGE_LOG")
RESET_ISO = "2100-01-02T00:00:00+00:00"   # 試験が時計に左右されないよう遠い先（4102531200 秒）


def note(o):
    if LOG:
        with open(LOG, "a", encoding="utf-8") as f:
            f.write(json.dumps(o, ensure_ascii=False) + "\n")


def out(o):
    sys.stdout.write(json.dumps(o, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def claude():
    note({"argv": sys.argv[2:]})
    if MODE == "crash":
        sys.exit(2)
    for ln in sys.stdin:
        if not ln.strip():
            continue
        o = json.loads(ln)
        note(o)
        if MODE == "silent" or o.get("type") != "control_request":
            continue
        rid = o.get("request_id")
        if (o.get("request") or {}).get("subtype") != "get_usage":
            out({"type": "control_response", "response": {"subtype": "error", "request_id": rid, "error": "unsupported"}})
            continue
        if MODE == "login":
            out({"type": "control_response", "response": {"subtype": "error", "request_id": rid, "error": "Not logged in · 401 unauthorized"}})
            continue
        if MODE == "error":
            out({"type": "control_response", "response": {"subtype": "error", "request_id": rid, "error": "boom"}})
            continue
        rl = {"five_hour": {"utilization": 42, "utilization_precise": 41.6, "resets_at": "2100-01-01T05:00:00+00:00"},
              "seven_day": {"utilization": 66, "utilization_precise": 65.5, "resets_at": RESET_ISO},
              "seven_day_opus": None, "seven_day_sonnet": None,
              "model_scoped": [{"display_name": "Fable", "utilization": 4, "utilization_precise": 3.2, "resets_at": RESET_ISO}],
              "extra_usage": {"is_enabled": False}}
        if MODE == "nofive":
            rl["five_hour"] = None
        body = {"session": {"total_cost_usd": 0}, "subscription_type": "max", "rate_limits_available": MODE != "na",
                "rate_limits": None if MODE == "na" else rl, "behaviors": None}
        out({"type": "control_response", "response": {"subtype": "success", "request_id": rid, "response": body}})


def window(pct, mins, resets):
    return {"usedPercent": pct, "windowDurationMins": mins, "resetsAt": resets}


def codex():
    note({"argv": sys.argv[2:]})
    if MODE == "crash":
        sys.exit(2)
    for ln in sys.stdin:
        if not ln.strip():
            continue
        o = json.loads(ln)
        note(o)
        m, i = o.get("method"), o.get("id")
        if i is None:
            continue
        if m == "initialize":
            out({"id": i, "result": {"userAgent": "fake/0", "codexHome": "x"}})
        elif m == "account/rateLimits/read":
            if MODE == "silent":
                continue
            if MODE == "login":
                out({"id": i, "error": {"code": -32600, "message": "codex account authentication required to read rate limits"}})
            elif MODE == "unavail":
                out({"id": i, "error": {"code": -32600, "message": "usageUnavailable"}})
            elif MODE == "old":
                out({"id": i, "error": {"code": -32601, "message": "Method not found"}})
            elif MODE == "error":
                out({"id": i, "error": {"code": -32000, "message": "boom"}})
            else:
                snap = {"limitId": "codex", "limitName": None, "primary": window(13, 300, 4102462800), "secondary": window(2, 10080, 4102531200),
                        "credits": {"hasCredits": False, "unlimited": False, "balance": "0"}, "planType": "plus"}
                out({"id": i, "result": {"rateLimits": snap, "rateLimitsByLimitId": {"codex": snap}, "accountId": "fake-account-secret"}})
        else:
            out({"id": i, "error": {"code": -32601, "message": "Method not found"}})


if __name__ == "__main__":
    {"claude": claude, "codex": codex}[sys.argv[1]]()
