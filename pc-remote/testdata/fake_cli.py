"""以前の試験の偽の CLI（Claude Code の stream-json の出入り・Codex の app-server の JSON-RPC）。

使い方（test_pc_remote.py の LiveCliTest が起こす）:
  python fake_cli.py claude -p ... --session-id <番号>|--resume <番号>   ＝ Claude Code の真似（記録を FAKE_PROJ/<番号>.jsonl へ）
  python fake_cli.py codex app-server                                  ＝ Codex の真似
  python fake_cli.py agy acp                                           ＝Antigravity の ACP の真似（呼ばれた頼みを FAKE_PROJ/agy-calls.txt へ）
  python fake_cli.py gemini --acp …（qwen・cursor-agent・opencode・goose・kimi も）＝ほかの ACP の CLI の真似（同じ真似を
                                                                       <名前>-calls.txt・起こした引数を <名前>-argv.txt へ・FAKE_ACP_MODELS＝
                                                                       モデルを configOptions でなく models〈session/set_model〉で言う）
文の中の言葉で振る舞いを変える: 「道具」＝許可を聞く・「長く」＝止められるまで待つ・「落ちて」＝途中で終わる・「問い」＝選択式の問い。
環境 FAKE_SLASH があれば「/」の一覧を言う（Claude＝initialize の返事の commands と番ごとの init の skills・slash_commands・
terminal_slash_commands／Codex＝skills/list／agy＝available_commands_update）。形は自宅の claude 2.1.345・codex 0.173.0・agy 1.5.28 の実物。
本物の形は pc_remote.py の LiveClaude・LiveCodex の説明（PC の claude 2.1.331・openai/codex rust-v0.169.1 のソース）。
"""
import json
import os
import sys
import time


def out(o):
    sys.stdout.write(json.dumps(o, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def read():
    ln = sys.stdin.readline()
    if not ln:
        sys.exit(0)
    return json.loads(ln)


def stamp():
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime()) + ".000Z"


FAKE_MODELS = [   # 本物の initialize の返事の models の形（2.1.340・段0の見本）。value default の行は既定＝表に入らない
    {"value": "default", "resolvedModel": "claude-opus-5-5", "displayName": "Default (recommended)", "supportsEffort": True,
     "supportedEffortLevels": ["low", "medium", "high", "xhigh", "max"]},
    {"value": "opus", "resolvedModel": "claude-opus-5-5", "displayName": "Opus 5.5", "supportsEffort": True,
     "supportedEffortLevels": ["low", "medium", "high", "xhigh", "max"]},
    {"value": "sonnet", "resolvedModel": "claude-sonnet-5-5", "displayName": "Sonnet 5.5", "supportsEffort": True,
     "supportedEffortLevels": ["low", "medium", "high"]},
    {"value": "claude-haiku-4-5-20251001", "resolvedModel": "claude-haiku-4-5-20251001", "displayName": "Haiku 4.5", "overflow": True},
]
FAKE_ACCOUNT = {"email": "fake-person@example.invalid", "organization": "Fake-Org-Secret", "subscriptionType": "fake-plan-secret"}


SLASH_SKILLS = ["handoff", "deploy", "plug:one", "doctor", "schedule"]
SLASH_CMDS = SLASH_SKILLS + ["context", "usage", "model", "effort", "clear", "compact", "login", "resume", "goal", "init"]


def claude_commands():
    """本物の initialize の返事の commands の形（name・description・argumentHint・descriptionEnding・builtin）。"""
    return [{"name": n, "description": "説明 %s。 (user)" % n, "argumentHint": "", "descriptionEnding": " (user)"} for n in SLASH_SKILLS] + \
           [{"name": n, "description": "builtin %s" % n, "argumentHint": "", "builtin": True} for n in SLASH_CMDS[len(SLASH_SKILLS):]]


def claude_probe(argv):
    """表を作る時の Claude（--session-id も --resume も無い）＝initialize だけ答える（models と、読まれてはならない偽の account を返す）。"""
    with open(os.path.join(os.environ["FAKE_PROJ"], "probe-argv.txt"), "a", encoding="utf-8") as f:
        f.write(" ".join(argv) + "\n")
    time.sleep(float(os.environ.get("FAKE_PROBE_DELAY", "0")))
    while True:
        o = read()
        if o.get("type") == "control_request" and o["request"].get("subtype") == "initialize":
            if os.environ.get("FAKE_PROBE_HANG"):
                time.sleep(120)
            models = json.loads(os.environ["FAKE_PROBE_MODELS"]) if os.environ.get("FAKE_PROBE_MODELS") else FAKE_MODELS
            out({"type": "control_response", "response": {"subtype": "success", "request_id": o["request_id"], "response": {
                "models": models, "account": FAKE_ACCOUNT, "claude_code_version": os.environ.get("FAKE_PROBE_VER", "2.1.340"),
                "current_permission_mode": "default", "pid": 1}}})


def claude(argv):
    if "--session-id" not in argv and "--resume" not in argv:
        return claude_probe(argv)
    sid = argv[argv.index("--session-id") + 1] if "--session-id" in argv else argv[argv.index("--resume") + 1]
    rec = os.path.join(os.environ["FAKE_PROJ"], sid + ".jsonl")
    with open(os.path.join(os.environ["FAKE_PROJ"], "argv-" + sid + ".txt"), "a", encoding="utf-8") as f:
        f.write(" ".join(argv) + "\n")

    def record(kind, text):
        if kind == "user":
            o = {"type": "user", "message": {"role": "user", "content": text}, "timestamp": stamp(), "sessionId": sid,
                 "cwd": os.getcwd()}
        else:
            o = {"type": "assistant", "timestamp": stamp(), "message": {"role": "assistant", "stop_reason": "end_turn",
                                                                         "content": [{"type": "text", "text": text}]}}
        with open(rec, "a", encoding="utf-8") as f:
            f.write(json.dumps(o, ensure_ascii=False) + "\n")

    def answer(text):
        out({"type": "stream_event", "event": {"type": "message_start"}})
        for part in (text[:2], text[2:]):
            out({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": part}}})
            time.sleep(0.3)
        record("assistant", text)
        out({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}})
        out({"type": "result", "subtype": "success", "is_error": False, "session_id": sid})

    while True:
        o = read()
        if o.get("type") == "control_request" and o["request"].get("subtype") == "initialize":
            # 本物 2.1.345 の initialize の返事は current_permission_mode（起こした旗の型）を持つ＝FAKE_CLAUDE_MODE でその値を変えられる
            #   （auto が使えない時は manual＝default に落ちる・知らない型で始まる等の試験）
            flag = argv[argv.index("--permission-mode") + 1] if "--permission-mode" in argv else "default"
            time.sleep(float(os.environ.get("FAKE_CLAUDE_INIT_DELAY", "0")))   # initialize の返事を遅らせる（最初の文は返事と型の照らしが済むまで渡さない試験）
            inner = {"commands": claude_commands()} if os.environ.get("FAKE_SLASH") else {}
            inner["current_permission_mode"] = os.environ.get("FAKE_CLAUDE_MODE") or flag
            out({"type": "control_response", "response": {"subtype": "success", "request_id": o["request_id"], "response": inner}})
            continue
        if o.get("type") != "user":
            continue
        text = o["message"]["content"]
        record("user", text)
        with open(os.path.join(os.environ["FAKE_PROJ"], "claude-user-" + sid + ".txt"), "a", encoding="utf-8") as f:   # 受けた文そのまま
            f.write(json.dumps(text, ensure_ascii=False) + "\n")
        if "--replay-user-messages" in argv:   # 本物は文を取り込んだ時に user の行（isReplay）を返す
            out({"type": "user", "message": {"role": "user", "content": text}, "isReplay": True, "session_id": sid})
        init = {"type": "system", "subtype": "init", "session_id": sid, "cwd": os.getcwd(),
                "permissionMode": os.environ.get("FAKE_CLAUDE_TURN_MODE") or (argv[argv.index("--permission-mode") + 1] if "--permission-mode" in argv else "default")}
        if os.environ.get("FAKE_SLASH"):
            init.update(skills=SLASH_SKILLS, slash_commands=SLASH_CMDS, terminal_slash_commands=["doctor"])
        out(init)
        if "落ちて" in text:
            out({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "途中"}}})
            sys.exit(3)
        if text.startswith("実行:"):   # 禁止の一覧の試験＝その命令の許可を聞く（返事の語を答えにする）
            out({"type": "control_request", "request_id": "r-cmd", "request": {"subtype": "can_use_tool", "tool_name": "Bash",
                                                                               "input": {"command": text[3:]}}})
            r = read()["response"]["response"]
            answer("結果:" + r["behavior"] + ":" + r.get("message", ""))
            continue
        if text.startswith("計画承認"):   # ExitPlanMode の許可を聞く（返事の updatedPermissions を答えにする）
            out({"type": "control_request", "request_id": "r-plan", "request": {"subtype": "can_use_tool", "tool_name": "ExitPlanMode",
                                                                                "input": {"plan": "調べて直す"}}})
            r = read()["response"]["response"]
            answer("計画:" + r["behavior"] + ":" + json.dumps(r.get("updatedPermissions"), ensure_ascii=False))
            continue
        if "問い" in text:
            out({"type": "control_request", "request_id": "q1", "request": {"subtype": "can_use_tool", "tool_name": "AskUserQuestion",
                                                                             "input": {"questions": []}}})
            r = read()
            answer("問いは" + r["response"]["response"]["behavior"])
            continue
        if "道具" in text:
            out({"type": "control_request", "request_id": "r-tool", "request": {"subtype": "can_use_tool", "tool_name": "Bash",
                                                                                "input": {"command": "echo hi > x.txt"}}})
            out({"type": "control_request", "request_id": "h1", "request": {"subtype": "hook_callback"}})
            got = {}
            while "r-tool" not in got:
                r = read()
                if r.get("type") == "control_response":
                    got[r["response"]["request_id"]] = r["response"]
            rr = got["r-tool"]["response"]
            answer("許された" + rr["updatedInput"]["command"] if rr["behavior"] == "allow" else "断られた:" + rr["message"])
            continue
        if "長く" in text:
            out({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "考えて"}}})
            r = read()
            if r.get("type") == "control_request" and r["request"]["subtype"] == "interrupt":
                out({"type": "control_response", "response": {"subtype": "success", "request_id": r["request_id"], "response": {}}})
                record("user", "[Request interrupted by user]")
                out({"type": "result", "subtype": "error_during_execution", "is_error": False, "session_id": sid})
            elif r.get("type") == "user":   # 番の途中に差し込まれた文＝本物は今の番へ取り込む（番は分かれない・result は 1 つ）
                t2 = r["message"]["content"]
                record("user", t2)
                with open(os.path.join(os.environ["FAKE_PROJ"], "claude-user-" + sid + ".txt"), "a", encoding="utf-8") as f:
                    f.write(json.dumps(t2, ensure_ascii=False) + "\n")
                # replay の user の行を出す時は FAKE_CLAUDE_REPLAY_AT で切り替える。既定 ingest＝本物（2.1.351 実機）と同じ＝道具の結果（isReplay 無しの user）の
                #   直後の「取り込んだ時」・receive＝受けた時（本物では見ていない形・考え中が早く外れないことの試験用）
                if os.environ.get("FAKE_CLAUDE_REPLAY_AT", "ingest") != "receive":
                    out({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}, "session_id": sid})
                if "--replay-user-messages" in argv:
                    out({"type": "user", "message": {"role": "user", "content": t2}, "isReplay": True, "session_id": sid})
                answer("差し込みを受けた:" + t2)
            continue
        answer("クロードの答え")


def codex(argv):
    if os.environ.get("FAKE_CODEX_PROBE_HANG") and len(argv) == 2:   # 表を作るスレッドの試験（app-server だけ）
        time.sleep(120)
    thread = turn = None
    n = [100]

    def note(m, p):
        out({"jsonrpc": "2.0", "method": m, "params": p})

    def complete(text, status="completed"):
        if text:
            note("item/agentMessage/delta", {"threadId": thread, "turnId": turn, "itemId": "i1", "delta": text[:2]})
            time.sleep(0.3)
            note("item/completed", {"threadId": thread, "turnId": turn, "item": {"type": "agentMessage", "id": "i1", "text": text}})
        note("turn/completed", {"threadId": thread, "turn": {"id": turn, "status": status}})

    while True:
        o = read()
        m, rid = o.get("method"), o.get("id")
        if m == "initialize":
            out({"jsonrpc": "2.0", "id": rid, "result": {"userAgent": "fake", "account": FAKE_ACCOUNT}})
        elif m == "skills/list":   # 本物の形（data＝cwd ごとの {cwd, skills, errors}・skills の scope は user|repo|system|admin）
            with open(os.path.join(os.environ["FAKE_PROJ"], "codex-skills.txt"), "a", encoding="utf-8") as f:
                f.write(json.dumps(o["params"]) + "\n")
            sk = lambda n, sc, **kw: dict({"name": n, "description": "説明 %s。" % n, "path": "C:\\h\\.codex\\skills\\%s\\SKILL.md" % n,
                                          "scope": sc, "enabled": True}, **kw)
            out({"jsonrpc": "2.0", "id": rid, "result": {"data": [{"cwd": o["params"].get("cwds", ["."])[0] if o["params"].get("cwds") else ".",
                                                                    "skills": [sk("imagegen", "system"), sk("mine", "user"), sk("repo-one", "repo"),
                                                                               sk("off", "user", enabled=False), sk("badpath", "user", path="/x/other.md")],
                                                                    "errors": []}]}}
                if os.environ.get("FAKE_SLASH") else {"jsonrpc": "2.0", "id": rid, "result": {}})
        elif m == "model/list":   # 本物の形（id・model・displayName・supportedReasoningEfforts は {reasoningEffort, description}）
            time.sleep(float(os.environ.get("FAKE_PROBE_DELAY", "0")))
            with open(os.path.join(os.environ["FAKE_PROJ"], "codex-list.txt"), "a", encoding="utf-8") as f:
                f.write(json.dumps(o["params"]) + "\n")
            effs = lambda *xs: [{"reasoningEffort": x, "description": "d"} for x in xs]
            data = [{"id": "gpt-x", "model": "gpt-x", "displayName": "GPT-X\u202e", "supportedReasoningEfforts": effs("low", "medium", "high", "ultra"),
                     "defaultReasoningEffort": "medium", "isDefault": False},
                    {"id": "gpt-y", "model": "gpt-y", "displayName": "GPT-Y", "supportedReasoningEfforts": effs("low", "high"),
                     "defaultReasoningEffort": "low", "isDefault": True},
                    {"id": "Bad Id", "model": "Bad Id", "displayName": "不正", "supportedReasoningEfforts": []}]
            out({"jsonrpc": "2.0", "id": rid, "result": {"data": data}})
        elif m in ("thread/start", "thread/resume"):
            with open(os.path.join(os.environ["FAKE_PROJ"], "codex-start.txt"), "a", encoding="utf-8") as f:
                f.write(json.dumps(dict(o["params"], method=m), ensure_ascii=False) + "\n")
            if os.environ.get("FAKE_FAIL_THREAD") or m == "thread/resume" and os.environ.get("FAKE_FAIL_RESUME"):
                out({"jsonrpc": "2.0", "id": rid, "error": {"code": -32000, "message": os.environ.get("FAKE_FAIL_RESUME") or "no thread"}})
                continue
            thread = o["params"]["threadId"] if m == "thread/resume" else "th-" + str(int(time.time() * 1000) % 100000)
            # 本物 0.173.0 の thread/start・thread/resume の返事は approvalPolicy・approvalsReviewer・sandbox（{"type": "workspaceWrite"…}）を持つ
            #   ＝渡した物をそのまま返す（FAKE_CODEX_POLICY・FAKE_CODEX_SANDBOX で食い違いを作れる）
            sb = {"workspace-write": "workspaceWrite", "read-only": "readOnly", "danger-full-access": "dangerFullAccess"}.get(o["params"].get("sandbox"), "readOnly")
            sbx = {"type": os.environ.get("FAKE_CODEX_SANDBOX") or sb}
            if os.environ.get("FAKE_CODEX_NETWORK"):   # 砂場が網を許している返事
                sbx["networkAccess"] = True
            out({"jsonrpc": "2.0", "id": rid, "result": {"thread": {"id": thread}, "approvalsReviewer": os.environ.get("FAKE_CODEX_REVIEWER") or o["params"].get("approvalsReviewer") or "user",
                                                         "approvalPolicy": os.environ.get("FAKE_CODEX_POLICY") or o["params"].get("approvalPolicy"),
                                                         "sandbox": sbx}})
        elif m == "turn/start":
            n[0] += 1
            turn = "tu-%d" % n[0]
            text = o["params"]["input"][0]["text"]
            with open(os.path.join(os.environ["FAKE_PROJ"], "codex-turn.txt"), "a", encoding="utf-8") as f:   # 毎回の turn/start の頼み
                f.write(json.dumps({k: v for k, v in o["params"].items() if k != "input"}) + "\n")
            with open(os.path.join(os.environ["FAKE_PROJ"], "codex-input.txt"), "a", encoding="utf-8") as f:   # 入力の項目そのまま
                f.write(json.dumps(o["params"]["input"], ensure_ascii=False) + "\n")
            out({"jsonrpc": "2.0", "id": rid, "result": {"turn": {"id": turn, "status": "inProgress"}}})
            note("turn/started", {"threadId": thread, "turn": {"id": turn}})
            if "ログイン" in text:
                note("turn/completed", {"threadId": thread, "turn": {"id": turn, "status": "failed",
                                                                     "error": {"message": "401 Unauthorized"}}})
            elif text.startswith("実行:"):   # 禁止の一覧の試験＝その命令の許可を聞く
                out({"jsonrpc": "2.0", "id": 903, "method": "item/commandExecution/requestApproval",
                     "params": {"threadId": thread, "turnId": turn, "itemId": "c9", "startedAtMs": 0, "command": text[3:], "cwd": "C:/w"}})
                r = read()
                complete("結果:" + r["result"]["decision"])
            elif "編集" in text:   # ファイルを変える許可（変えるファイルは item/started で先に来る）
                note("item/started", {"threadId": thread, "turnId": turn, "item": {"type": "fileChange", "id": "f1", "status": "inProgress",
                                                                                   "changes": [{"path": "C:/w/a.txt", "kind": "update"}]}})
                out({"jsonrpc": "2.0", "id": 902, "method": "item/fileChange/requestApproval",
                     "params": {"threadId": thread, "turnId": turn, "itemId": "f1", "startedAtMs": 0, "reason": "直す"}})
                r = read()
                complete("編集は" + r["result"]["decision"])
            elif "道具" in text:
                out({"jsonrpc": "2.0", "id": 900, "method": "item/commandExecution/requestApproval",
                     "params": {"threadId": thread, "turnId": turn, "itemId": "c1", "startedAtMs": 0, "command": "ls -la",
                                "cwd": "C:/w"}})
                out({"jsonrpc": "2.0", "id": 901, "method": "item/tool/requestUserInput", "params": {}})
                got = {}
                while 900 not in got:
                    r = read()
                    if "method" not in r:
                        got[r.get("id")] = r
                d = got[900]["result"]["decision"]
                if d == "accept":
                    note("item/completed", {"threadId": thread, "turnId": turn, "item": {"type": "commandExecution", "id": "c1",
                                                                                         "command": "ls -la"}})
                complete("コマンドは" + d)
            elif "サイド" in text:   # 右のサイドバー（使用量の知らせと、走った命令の 2 件＝成功と失敗）
                note("thread/tokenUsage/updated", {"threadId": thread, "turnId": turn, "tokenUsage": {
                    "total": {"totalTokens": 99999, "inputTokens": 90000, "cachedInputTokens": 0, "outputTokens": 9999, "reasoningOutputTokens": 0},
                    "last": {"totalTokens": 12345, "inputTokens": 10000, "cachedInputTokens": 0, "outputTokens": 2345, "reasoningOutputTokens": 345},
                    "modelContextWindow": 258400}})
                note("item/completed", {"threadId": thread, "turnId": turn, "item": {"type": "commandExecution", "id": "s1", "command": "echo サイド",
                                                                                     "aggregatedOutput": "サイド\n", "exitCode": 0, "status": "completed"}})
                note("item/completed", {"threadId": thread, "turnId": turn, "item": {"type": "commandExecution", "id": "s2", "command": "false",
                                                                                     "aggregatedOutput": "\x1b[31m失敗\x1b[0m\r\n", "exitCode": 2, "status": "failed"}})
                complete("サイドの答え")
            elif "長く" in text:
                note("item/agentMessage/delta", {"threadId": thread, "turnId": turn, "itemId": "i1", "delta": "考えて"})
                r = read()
                if r.get("method") == "turn/interrupt":
                    out({"jsonrpc": "2.0", "id": r["id"], "result": {}})
                    complete("", "interrupted")
            else:
                complete("コーデックスの答え")
        elif rid is not None and m is not None:
            out({"jsonrpc": "2.0", "id": rid, "result": {}})


def agy(argv, name="agy"):
    """Antigravity の `agy acp`（ACP v1）の真似。環境の FAKE_AGY_* で振る舞いを変える:
    NOAUTH＝session/new がログインを求める・NORESUME＝sessionCapabilities.resume を言わない（session/load で履歴を流し直す）・NOLOAD＝続きを開く道を何も言わない（古い agy）・
    OPEN_WAIT＝会話を開く答えを遅らせる秒・MODEBARE＝型を入れる頼みの答えに今の型が無い・MODE_STICK＝型を入れてもその型のまま（どちらも借りた会話は送らない）・
    MODE＝始めの型（auto 等）・MODES＝選べる型（, 区切り）・FAIL_RESUME＝続きを開く頼みを断る字・OLDVER＝約束の版 2。
    FULL＝実機 agy 1.5.28 形（modes と configOptions の model・thought_level・mode・set_config_option が configOptions を返す・
    モデルを替えると強さの選べる値が変わる・知らない値は -32602）。FULL の時 MODE は始めの型（既定 default）。"""
    full = bool(os.environ.get("FAKE_AGY_FULL"))
    st = {"model": "gemini-4-neon", "thought": "high", "mode": os.environ.get("FAKE_AGY_MODE") or "default"}
    bases = [("gemini-4-neon", "Gemini 4 Neon", ["low", "medium", "high", "xhigh"]), ("gemini-4-carbon", "Gemini 4 Carbon", ["low", "medium", "high"]),
             ("gemini-4-hydrogen", "Gemini 4 Hydrogen", ["low", "medium", "high", "xhigh"]),
             ("gemini-pro-orchestrator-neon", "Orchestrator (Neon)", []), ("gemini-pro-orchestrator", "Orchestrator (Carbon)", []),
             ("claude-opus-5-5", "Claude Opus 5.5", ["low", "medium", "high"]), ("claude-sonnet-5-5", "Claude Sonnet 5.5", ["low", "medium", "high"])]
    mode_ids = [("default", "Default"), ("accept-edits", "Accept edits"), ("auto", "Auto"), ("plan", "Plan")]

    def efforts():
        return next(e for b, _, e in bases if b == st["model"])

    def config_options():
        out = [{"id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": st["model"],
                "options": [{"value": b, "name": n} for b, n, _ in bases]}]
        if efforts():
            out.append({"id": "thought_level", "name": "Thinking Level", "category": "thought_level", "type": "select", "currentValue": st["thought"],
                        "options": [{"value": e, "name": e} for e in efforts()]})
        out.append({"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": st["mode"],
                    "options": [{"value": i, "name": n} for i, n in mode_ids]})
        return out
    sid = None
    n = [500]
    log = os.path.join(os.environ["FAKE_PROJ"], name + "-calls.txt")
    models_only = name != "agy" and bool(os.environ.get("FAKE_ACP_MODELS"))   # モデルを models（session/set_model）で言う CLI
    if name != "agy":
        with open(os.path.join(os.environ["FAKE_PROJ"], name + "-argv.txt"), "a", encoding="utf-8") as f:
            f.write(json.dumps(argv, ensure_ascii=False) + "\n")

    def read():   # 受けた行を全部 agy-calls.txt へ（試験が順と中身を見る）
        o = globals()["read"]()
        with open(log, "a", encoding="utf-8") as f:
            f.write(json.dumps({"method": o.get("method"), "params": o.get("params"), "result": o.get("result")}, ensure_ascii=False) + "\n")
        return o

    def note(u):
        out({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})

    def chunk(text, mid="m1"):
        for part in (text[:2], text[2:]):
            if part:
                note({"sessionUpdate": "agent_message_chunk", "messageId": mid, "content": {"type": "text", "text": part}})
                time.sleep(0.3)

    def ask(tool, opts=None, sess=None):
        n[0] += 1
        out({"jsonrpc": "2.0", "id": n[0], "method": "session/request_permission",
             "params": {"sessionId": sess or sid, "toolCall": {"toolCallId": tool},
                        "options": opts or [{"optionId": "ao", "name": "Allow once", "kind": "allow_once"},
                                            {"optionId": "aa", "name": "Always allow", "kind": "allow_always"},
                                            {"optionId": "ro", "name": "Reject", "kind": "reject_once"}]}})
        while True:
            r = read()
            if r.get("id") == n[0] and "method" not in r:
                return r["result"]["outcome"], None
            if r.get("method") == "session/cancel":
                return None, r

    while True:
        o = read()
        m, rid = o.get("method"), o.get("id")
        if m == "initialize":
            sc = {"load": {}, "list": {}} if os.environ.get("FAKE_AGY_NORESUME") else {"resume": {}, "load": {}, "list": {}}
            if os.environ.get("FAKE_AGY_NOLOAD"):
                sc = {"list": {}}
            out({"jsonrpc": "2.0", "id": rid, "result": {"protocolVersion": 2 if os.environ.get("FAKE_AGY_OLDVER") else 1,
                                                         "agentCapabilities": {"loadSession": not os.environ.get("FAKE_AGY_NOLOAD"), "sessionCapabilities": sc},
                                                         "authMethods": [{"id": "oauth-personal", "name": "Log in with Google"}]}})
        elif m in ("session/new", "session/resume", "session/load"):
            time.sleep(float(os.environ.get("FAKE_AGY_OPEN_WAIT") or 0))   # 開くのが遅い agy（開く間に来た 2 通目の試験）
            if os.environ.get("FAKE_AGY_NOAUTH"):
                out({"jsonrpc": "2.0", "id": rid, "error": {"code": -32000, "message": "Authentication required"}})
                continue
            if m != "session/new" and os.environ.get("FAKE_AGY_FAIL_RESUME"):
                out({"jsonrpc": "2.0", "id": rid, "error": {"code": int(os.environ.get("FAKE_AGY_FAIL_CODE", "-32000")),
                                                            "message": os.environ["FAKE_AGY_FAIL_RESUME"]}})
                continue
            sid = o["params"]["sessionId"] if m != "session/new" else "ses-%d" % (int(time.time() * 1000) % 100000)
            if m == "session/load":   # 履歴を流し直す（サーバーは読み捨てる）・LOADPERM＝流し直しの途中に問い（サーバーは cancelled）
                note({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "前の文"}})
                note({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "流し直し"}})
                if os.environ.get("FAKE_AGY_LOADPERM"):
                    ask("l1")
            res = {} if m != "session/new" else {"sessionId": sid}
            if full:
                res["modes"] = {"currentModeId": st["mode"], "availableModes": [{"id": i, "name": n} for i, n in mode_ids]}
                res["configOptions"] = config_options()
                if models_only:
                    res["configOptions"] = [c for c in res["configOptions"] if c["category"] == "mode"]
                    res["models"] = {"currentModelId": st["model"], "availableModels": [{"modelId": b, "name": n} for b, n, _ in bases]}
            elif os.environ.get("FAKE_AGY_MODE"):
                res["modes"] = {"currentModeId": os.environ["FAKE_AGY_MODE"],
                                "availableModes": [{"id": x, "name": x} for x in os.environ.get("FAKE_AGY_MODES", "").split(",") if x]}
            if os.environ.get("FAKE_AGY_CFGMODE"):   # 型を configOptions（category mode）で出す agy
                res["configOptions"] = [{"id": "mode", "name": "Session Mode", "category": "mode", "type": "select", "currentValue": "turbo",
                                         "options": [{"value": "ask", "name": "Always Ask", "description": "Ask before proceeding"},
                                                     {"group": "g", "name": "G", "options": [
                                                         {"value": "turbo", "name": "Turbo", "description": "Runs without asking"}]}]}]
            out({"jsonrpc": "2.0", "id": rid, "result": res})
            if os.environ.get("FAKE_SLASH"):   # 会話を開いた答えの直後に来る（本物以前の版で 0.1 秒後）
                note({"sessionUpdate": "available_commands_update", "availableCommands": [   # 実物 agy 1.5.28 14 件の名前と説明の頭
                    {"name": n, "description": d} for n, d in (
                        ("goal", "Run until the specified goal is completely finished."),
                        ("compact", "Compact the conversation now (summarize history to free up the context window)."),
                        ("schedule", "Run an instruction on a recurring schedule or as a one-time timer."),
                        ("browser", "Invoke a browser agent for web tasks."), ("plan", "Plan carefully before executing a task."),
                        ("grill-me", "Interview me to align on a plan."),
                        ("teamwork", "Invoke a team of agents to autonomously tackle large projects."),
                        ("learn", "Reflect on recent successes or corrections to capture reusable skills or rules."),
                        ("boost", "Invoke the Boost multi-agent orchestrator for complex tasks."),
                        ("agy-customizations", "Comprehensive guide and reference for the Antigravity Customization System."),
                        ("antigravity-guide", "Provides a comprehensive guide, quick reference, and sitemap for Google Antigravity (AGY)."),
                        ("gmail", "Read, search, send, and manage Gmail messages, drafts, labels, and emoji reactions using a Go CLI."),
                        ("run-workflow", "How to write and run a dynamic workflow script with the run_workflow tool."),
                        ("swarm", "(Preview & Quota Heavy) Run a swarm: several agents working in parallel on one task."))]
                    + [{"name": "bad name", "description": "x"}]})
        elif m == "session/set_model" and models_only:   # ACP の session/set_model（答えは空）
            if o["params"].get("modelId") in [b for b, _, _ in bases]:
                st["model"] = o["params"]["modelId"]
                out({"jsonrpc": "2.0", "id": rid, "result": {}})
            else:
                out({"jsonrpc": "2.0", "id": rid, "error": {"code": -32602, "message": "Unknown model"}})
        elif full and m in ("session/set_mode", "session/set_config_option"):
            p = o["params"]
            cid, val = ("mode", p.get("modeId")) if m == "session/set_mode" else (p.get("configId"), p.get("value"))
            if cid == "model" and val in [b for b, _, _ in bases]:
                st["model"] = val
                if st["thought"] not in efforts():
                    st["thought"] = efforts()[1] if efforts() and val.startswith("claude") else "high"
                if os.environ.get("FAKE_AGY_MODEL_NOTE"):   # モデルを替える途中に、型が auto になった知らせ（会話を開く前＝サーバーは止める）
                    keep, st["mode"] = st["mode"], "auto"
                    note({"sessionUpdate": "config_option_update", "configOptions": config_options()})
                    st["mode"] = keep
                if os.environ.get("FAKE_AGY_MODEL_MODE"):   # モデルを替えると型が替わる（auto にされる・plan が default に戻る）
                    st["mode"] = os.environ["FAKE_AGY_MODEL_MODE"]
                if os.environ.get("FAKE_AGY_CFG_BARE"):   # 答えに configOptions が無い（読み返せない）
                    out({"jsonrpc": "2.0", "id": rid, "result": {}})
                    continue
                out({"jsonrpc": "2.0", "id": rid, "result": {"configOptions": config_options()}})
            elif cid == "thought_level" and val in efforts():
                st["thought"] = val
                out({"jsonrpc": "2.0", "id": rid, "result": {"configOptions": config_options()}})
            elif cid == "mode" and val in [i for i, _ in mode_ids]:
                st["mode"] = val
                out({"jsonrpc": "2.0", "id": rid, "result": {"configOptions": config_options()} if m != "session/set_mode" else {}})
            else:
                out({"jsonrpc": "2.0", "id": rid, "error": {"code": -32602, "message": "Unknown %s: %s" % (cid, val)}})
        elif m in ("session/set_mode", "session/set_config_option"):
            if os.environ.get("FAKE_AGY_MODEFAIL"):
                out({"jsonrpc": "2.0", "id": rid, "error": {"code": -32602, "message": "bad mode"}})
            elif m == "session/set_config_option" and o["params"].get("configId") == "mode" and not os.environ.get("FAKE_AGY_MODEBARE"):
                st["mode"] = os.environ.get("FAKE_AGY_MODE_STICK") or o["params"].get("value")   # 本物は今の型を返す
                out({"jsonrpc": "2.0", "id": rid, "result": {"configOptions": [c for c in config_options() if c["id"] == "mode"]}})
            else:
                out({"jsonrpc": "2.0", "id": rid, "result": {}})
        elif m == "session/prompt":
            text = o["params"]["prompt"][0]["text"]
            stop = "end_turn"
            if "落ちて" in text:
                chunk("途中")
                sys.exit(3)
            elif "ログイン" in text:
                out({"jsonrpc": "2.0", "id": rid, "error": {"code": -32000, "message": "Authentication required"}})
                continue
            elif text.startswith("いまの設定"):   # サーバーが入れた型・モデル・強さを答える（FULL）
                chunk("設定 モデル=%s 強さ=%s 型=%s" % (st["model"], st["thought"] if efforts() else "-", st["mode"]))
            elif text.startswith(("/boost ", "/swarm ")):   # オーケストラ（サーバーが最初の文の頭だけ通す）
                chunk("オーケストラ:" + text.split(" ")[0])
            elif text.startswith("実行:"):   # 禁止の一覧の試験＝その命令の許可を聞く（rejectOnly＝いつも許すの選び肢が無い形も）
                note({"sessionUpdate": "tool_call", "toolCallId": "x9", "title": "命令", "kind": "execute", "status": "pending",
                      "rawInput": {"command": text[3:]}})
                opts = [{"optionId": "aa", "name": "Always", "kind": "allow_always"}] if os.environ.get("FAKE_AGY_NOREJECT") else None
                oc, _ = ask("x9", opts)
                chunk("結果:" + oc.get("optionId", oc["outcome"]), "m9")
            elif "編集" in text:
                note({"sessionUpdate": "tool_call", "toolCallId": "e1", "title": "a.txt を直す", "kind": "edit", "status": "pending",
                      "locations": [{"path": "C:/w/a.txt", "line": 3}],
                      "content": [{"type": "diff", "path": "C:/w/a.txt", "oldText": "古い", "newText": "新しい"}]})
                oc, _ = ask("e1")
                chunk("編集は" + oc.get("optionId", oc["outcome"]))
            elif "道具" in text:
                chunk("見ます", "m0")
                note({"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "一覧を出す", "kind": "execute", "status": "pending",
                      "rawInput": {"command": "dir /b", "cwd": "C:/w"}})
                opts = [{"optionId": "aa", "name": "Always", "kind": "allow_always"}] if "いつも" in text else None
                oc, _ = ask("c1", opts)
                ok = oc.get("optionId") == "ao"
                if ok:
                    note({"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "in_progress"})
                    note({"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed"})
                else:
                    note({"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "failed"})
                chunk("命令は" + oc.get("optionId", oc["outcome"]), "m1")
            elif "長く" in text:
                chunk("考えて")
                note({"sessionUpdate": "tool_call", "toolCallId": "p1", "title": "待つ", "kind": "execute", "status": "pending",
                      "rawInput": {"command": "ping -n 60 127.0.0.1"}})
                oc, cancel = ask("p1")
                if cancel is None:   # 許可へ答えた後に取り消しが来るまで待つ
                    cancel = read()
                else:   # 取り消しの後に、待っている許可へ cancelled が来る（仕様の MUST）
                    read()
                ask("p2")   # 取り消しの後に来た問い（サーバーはスマホに出さず cancelled）
                stop = "cancelled" if cancel.get("method") == "session/cancel" else "end_turn"
            elif "別の" in text:   # ほかの会話の問い（サーバーは cancelled）
                oc, _ = ask("x1", None, "ses-other")
                chunk("別の問いは" + oc["outcome"])
            elif "取り消す問い" in text:   # agy が自分の問いを $/cancel_request で取り消す（サーバーは問いを外して cancelled を返す）
                n[0] += 1
                out({"jsonrpc": "2.0", "id": n[0], "method": "session/request_permission",
                     "params": {"sessionId": sid, "toolCall": {"toolCallId": "k1", "kind": "execute", "rawInput": {"command": "x"}},
                                "options": [{"optionId": "ao", "name": "Allow once", "kind": "allow_once"}]}})
                time.sleep(float(os.environ.get("FAKE_AGY_CANCEL_WAIT", "1.5")))
                out({"jsonrpc": "2.0", "method": "$/cancel_request", "params": {"requestId": n[0]}})
                while True:
                    r = read()
                    if r.get("id") == n[0] and "method" not in r:
                        break
                chunk("取り消しは" + r["result"]["outcome"]["outcome"])
            elif "後で言う" in text:   # 番の答えの後に言葉が来る（サーバーは読み捨てる）
                chunk("いま")
                out({"jsonrpc": "2.0", "id": rid, "result": {"stopReason": "end_turn"}})
                time.sleep(0.2)
                note({"sessionUpdate": "agent_message_chunk", "messageId": "late", "content": {"type": "text", "text": "遅れた言葉"}})
                continue
            elif "長い答え" in text:
                note({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "頭" + "x" * 17000}})
                note({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "尾"}})
            elif "型 auto の知らせ" in text:   # auto を選んだ会話へ agy が auto の知らせを出す（止めない）
                note({"sessionUpdate": "current_mode_update", "currentModeId": "auto"})
                chunk("型は auto のまま")
            elif "型 accept に替えて" in text:   # 選んだ型（auto）でない聞かずに走る型（accept-edits）へ替える（サーバーは止めて閉じる）
                chunk("替えます")
                note({"sessionUpdate": "current_mode_update", "currentModeId": "accept-edits"})
                while read().get("method") != "session/cancel":
                    pass
                stop = "cancelled"
            elif "型を替えて" in text:   # 番の途中で聞かずに走る型へ替える（サーバーは止めて閉じる）
                chunk("替えます")
                note({"sessionUpdate": "current_mode_update", "currentModeId": "auto"})
                while read().get("method") != "session/cancel":
                    pass
                stop = "cancelled"
            elif "ゆっくり" in text:   # 許可を聞かずに長めに考える番（考え中に送った文をサーバーが預かる試験）
                chunk("ゆっくり")
                time.sleep(2.5)
            elif "使用量" in text:   # ACP の usage_update（使った量・ウィンドウ）
                note({"sessionUpdate": "usage_update", "used": 12345, "size": 200000})
                chunk("使用量を言いました")
            elif "前" in text:   # 続きで前の文脈があるか
                chunk("番号" + sid)
            else:
                chunk("アンチグラビティの答え")
            out({"jsonrpc": "2.0", "id": rid, "result": {"stopReason": stop}})
        elif m == "session/cancel":
            pass
        elif rid is not None and m is not None:
            out({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": "no"}})


ACP_FAKES = ("gemini", "qwen", "cursor-agent", "opencode", "goose", "kimi")   # 同じ ACP の真似で答える名前


if __name__ == "__main__":
    if sys.argv[1] in ACP_FAKES:
        agy(sys.argv[1:], name=sys.argv[1])
    else:
        {"codex": codex, "agy": agy}.get(sys.argv[1], claude)(sys.argv[1:])
