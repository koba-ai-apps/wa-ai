# -*- coding: utf-8 -*-
"""試験だけ: Rust の結合試験（core/tests/integration.rs）が立てる「試験用のサーバー」。標準入力が閉じたら止まる。

    python peer.py <pc-remote の場所> <real|sidereal|cli|screen|notify|silent|forge|check|emit>

- real   本物のサーバー（pc_remote.Server）に偽の会話のカード 2 本・偽の記録・試験の証明書と鍵（pc-remote/testdata・秘密ではない）。
         鍵は x7pro＝bytes(range(32))・f7＝bytes(range(1,33))。管理者の本物のサーバーには触れない（127.0.0.1・番号 0＝空き番号）。
         カードの担当（打つ担当）は本物を使わない（Server の既定＝「カードの担当が無い」で error を返す）＝PC の画面へは何も打たない。
         前に出す担当（fronter）は偽（いつも ok）＝`front` の訳 `fronted <会話> ok` が返る。
- sidereal real ＋ サーバーの右のサイドバーの行（ctx・todo・term）を**本物のサーバーの `SideTail`・`_tell_side` に出させる**。会話のパネルの記録（試験の偽の Claude の jsonl）へ
         標準入力の頼みで Bash の tool_use・tool_result の対・TaskCreate／TaskUpdate・usage の入った assistant を足すと、`sessions 10`→`side 1`→`watch` を言った接続へサーバーが行を送る。
         サーバーが 古い版（`SideTail` が無い）なら、標準出力の 2 行目に NONE を出して何もしない（試験は飛ばす）。2 行目は本物なら SIDE。
- screen real ＋ 画面の撮り手だけ偽（実際の画面は撮らない）。caps に screen mons が出る。受けた `view` の行は標準出力へ `VIEW <番号> <範囲> <質> <幅>` で 1 行出す（見ている範囲があれば ` r x,y,w,h` が付く）。
         標準入力の `shot <幅> <高さ> <base64 の JPEG>` で映る画像を置き替える（置くまでは撮れない扱い＝画面のロック中と同じ）。
         環境変数 PC_CLIENT_PEER_OTHER=1 なら会話のカードの番号を別の物にする（2 台の PC を同じ画面につなぐ試験）。
         環境変数 PC_CLIENT_PEER_MONS_LATER=1 なら画面は 1 枚で始め、標準入力の `mons` で 2 枚目が現れる（画面の一覧が後から届く順の試験）。
         打つ入れ手は偽（本物の入力は出さない）で、呼ばれた事を `INJ <種類> <値…>` で 1 行ずつ出す（位置は画面の px・字は 16 進）。
         環境変数 PC_CLIENT_PEER_HOLD=<秒> なら、押したまま動かさない時に離すまでの時間を替える。
- cli    real ＋ CLI の会話（偽の CLI＝pc-remote/testdata/fake_cli.py を子として起こす・サーバーの LiveCliTest と同じ組み方）。caps に clilive 等が出る。
- say     real ＋ カードの担当（Claude のアプリのウィンドウへ打つ道）を**記録する物**にする（呼ばれたら標準出力へ `SAYER <字の UTF-8 の 16 進>` を 1 行出し・送れた事にする）＋「/」の一覧（スキル commit・review）。
         標準入力の `user A|B <文>` で会話の記録へ user の発言を足す（Claude のアプリが記録に書く物の代わり）。
- clisay  say ＋ cli。CLI の会話の csay はカードの担当を通らない（子の標準入力へ送る）＝`SAYER` が出ない事を見る。
- notify 本物のサーバー＋偽のエージェント（許可待ちが 1 つ）＋監視（NoteWatch）。
- silent TLS を握って nonce を出した後、何も返さない（5 秒何も来ない時の切れ方の試験）。
- forge  TLS を握って nonce を出し、最初の行へ「別の鍵の印」の ok を返す（偽のサーバー）。
- othercert  silent と同じだが、証明書が別の物（値の違い＝こちらは BadPin になる）。
- ngloop 正しい印の ok を返し、0.3 秒後に `ng form` を言って切る（つながるたびに accepted・切れるたびに closed）＝断って切るサーバーのつなぎ直しの間隔の試験。
- check  サーバーの命令の読み（check_args）だけを借りる。標準入力の1行（`命令 引数…`）ごとに `ok <読んだ結果の JSON>` か `ng` を返す（何も起こさない・何も書かない）。
- blob   サーバーの登録の塊（pcclient_add・新しい版のサーバー）を使い捨ての keys.json へ作って1行出す（無い版は NONE）。
- emit   サーバーが実際に使う行の作り（agents_line・cli_dirs_line・reply_line・rmeta_line・choices_body・opts_line）で作った行を `名前<TAB>本文` で出し、`END` で終える。

標準出力の1行目＝待ち番号（silent・forge はその後、つながるたびに accepted・切れるたびに closed）。check・emit は 0。標準入力の行（real・cli のみ）: `append A|B <文>`（続く文）・`finish A|B <文>`（終わりの文）で会話の記録に Claude の文を足す・`clear-perms`（notify）で許可待ちを消す。
sidereal の標準入力（どれも書き終えたら `done` を 1 行返す）: `usage A|B <入力> <作る> <読む> <出力> [model]`（usage の入った assistant）・`use A|B <道具> <番号> <命令>`（tool_use・命令は行の残り）・
`res A|B <番号> ok|err <結果>`（tool_result・`\\n` は改行・`\\e` は ESC）・`tcreate A|B <番号> <件名>`（TaskCreate の tool_use）・`tupdate A|B <番号> <taskId> <状態>`（TaskUpdate の tool_use）・
`raw <本文>`（サーバーが覚えている鍵・合言葉で署名だけ付け、本文をそのまま全部の接続へ送る＝**サーバーが作らない形の違う行**への耐えの試験・side 1 を言ったかは見ない）。`append`・`finish` も使える。
"""
import base64
import json
import os
import socket
import ssl
import subprocess
import sys
import tempfile
import threading
import time

ROOT = os.path.abspath(sys.argv[1])
MODE = sys.argv[2]
PORT = int(os.environ.get("PC_CLIENT_PEER_PORT", "0"))   # 0＝空き番号（切れて起こし直す試験だけ、決めた番号を渡す・real と cli のサーバーに効く）
sys.path.insert(0, ROOT)
import pc_remote as pr  # noqa: E402
import test_pc_remote as T  # noqa: E402  （偽の SendInput・偽のエージェント・会話の記録の1行）

DATA = os.path.join(ROOT, "testdata")
CERT, KEYF = os.path.join(DATA, "test-cert.pem"), os.path.join(DATA, "test-key.pem")
KEY, OTHER = bytes(range(32)), bytes(range(1, 33))
A, B = T.CcdCardsTest.A, T.CcdCardsTest.B
CA, CB = T.CcdCardsTest.CA, T.CcdCardsTest.CB
if os.environ.get("PC_CLIENT_PEER_OTHER"):
    A, B = A[:-1] + "c", B[:-1] + "d"


_EMIT = threading.Lock()


def emit_line(line):
    """サーバーのスレッドが同時に書いても行が交じらないように 1 回で書く。"""
    with _EMIT:
        sys.stdout.write(line + "\n")
        sys.stdout.flush()


class Printed(list):
    """偽の入れ手が覚える並び: 足されるたびに `INJ …` の行を出す。"""

    def __init__(self, inj):
        super().__init__()
        self.inj = inj

    def append(self, item):
        super().append(item)
        kind, rest = item[0], list(item[1:])
        if kind == "abs":
            rest = list(pr.norm_back(rest[0], rest[1], self.inj.vdesk()))
        elif kind == "keys":
            rest = ["+".join("%02x" % v for v in rest[0])]
        elif kind in ("paste", "char"):
            rest = [rest[0].encode("utf-8").hex()]
        emit_line(" ".join(["INJ", kind] + [str(v) for v in rest]))


class ShownInj(T.FakeInj):
    def __init__(self):
        super().__init__()
        self.ev = Printed(self)


class FakeScreen:
    """撮り手の代わり（実際の画面は撮らない）。画像は `shot` の頼みで置かれた JPEG。"""

    def __init__(self):
        self.pic = None   # ((幅, 高さ), JPEG)
        self.n = 0
        self.count = 1 if os.environ.get("PC_CLIENT_PEER_MONS_LATER") else 2   # 見えている画面の数（`mons` の頼みで 2 にする）

    def put(self, w, h, data):
        self.pic = ((w, h), data)
        self.n += 1

    def shot(self, mode, w, **kw):
        if self.pic is None:
            raise OSError("no picture")
        (size, data), left = self.pic, 1920 if mode == "full:2" else 0
        return (left, 0) + size, size, self.n, data

    def encode(self, im, q):
        return im

    def region(self, mode):
        return (0, 0) + self.pic[0] if self.pic else (0, 0, 1, 1)

    def monitors(self):
        return [(1, (0, 0, 1920, 1080), True), (2, (1920, 0, 1280, 720), False)][:self.count]


def serve(srv):
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    print(srv.port, flush=True)


def raw_hooks(srv):
    """サーバーが返事に署名した時の鍵・合言葉を接続ごとに控え、本物のサーバーが作らない行（形の違う行）を署名つきで送れるようにする。返すのは本文を全部の接続へ送る関数。
    サーバーの動き（行を作る・送る相手を選ぶ）には手を入れない（それは本物の `SideTail`・`_tell_side` がする）。"""
    lock = threading.RLock()     # サーバーの返事と同じ接続へ同時に書かない（TLS の書き込みが交じる）
    last = threading.local()
    live = {}                    # 接続 → (鍵, 合言葉)
    orig_sign, orig_send = pr.sign_reply, srv._send

    def sign(key, nonce, body):
        last.kn = (key, nonce)
        return orig_sign(key, nonce, body)

    def send(c, s):
        with lock:
            if getattr(last, "kn", None):
                live[c] = last.kn
            return orig_send(c, s)

    pr.sign_reply, srv._send = sign, send

    def push(body):
        with lock:
            for c in [c for c in list(live) if c in srv.conns]:
                key, nonce = live[c]
                orig_send(c, "%s %s" % (body, orig_sign(key, nonce, body)))
    return push


def rec_text(s):
    return s.replace("\\n", "\n").replace("\\e", "\x1b")


def rec_line(line):
    """sidereal の標準入力の頼み（usage・use・res・tcreate・tupdate）→ 会話の記録へ足す 1 行（偽の Claude の記録の作りはサーバーの試験の side_asst・side_use・side_res）。"""
    w = line.rstrip("\n").split(" ", 6 if line.startswith("usage ") else 4)
    if w[0] == "usage" and len(w) >= 6:
        use = dict(zip(("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"), (int(x) for x in w[2:6])))
        return w[1], T.side_asst([{"type": "text", "text": "使用量"}], usage=use, **({"model": w[6]} if len(w) > 6 else {}))
    if w[0] == "use" and len(w) == 5:
        return w[1], T.side_use(w[3], w[2], {"command": rec_text(w[4])})
    if w[0] == "res" and len(w) in (4, 5):
        return w[1], T.side_res(w[2], rec_text(w[4] if len(w) == 5 else ""), err=w[3] == "err")
    if w[0] == "tcreate" and len(w) >= 4:
        return w[1], T.side_use(w[2], "TaskCreate", {"subject": rec_text(line.rstrip("\n").split(" ", 3)[3]), "description": "d"})
    if w[0] == "tupdate" and len(w) == 5:
        return w[1], T.side_use(w[2], "TaskUpdate", {"taskId": w[3], "status": w[4]})
    return None


def real(with_cli=False, side=False, rec_say=False, notes=False, screen=False):
    if side and not (hasattr(pr, "SideTail") and hasattr(T, "side_asst")):
        print(0, flush=True)
        print("NONE", flush=True)   # このサーバーは 古い版（右のサイドバーの行を持たない）＝試験は飛ばす
        sys.stdin.read()
        return
    d = tempfile.TemporaryDirectory()
    cards = os.path.join(d.name, "cards", "acct", "org")
    proj = os.path.join(d.name, "projects", "p")
    os.makedirs(cards)
    os.makedirs(proj)
    for lid, cli, title in ((A, CA, "会話A"), (B, CB, "会話B ❓")):
        with open(os.path.join(cards, lid + ".json"), "w", encoding="utf-8") as f:
            f.write('{"sessionId": "%s", "cliSessionId": "%s", "title": "%s", "lastActivityAt": 5}' % (lid, cli, title))
    paths = {"A": os.path.join(proj, CA + ".jsonl"), "B": os.path.join(proj, CB + ".jsonl")}

    def write(p, s, mode="a"):
        with open(p, mode, encoding="utf-8") as f:
            f.write(s)

    write(paths["A"], T.conv_line("user", "Aの発言"), "w")
    write(paths["B"], T.conv_line("user", "Bの発言"), "w")
    extra = {}
    if rec_say:
        # カードの担当（Claude のアプリのウィンドウへ打つ道）を記録する物にする: 呼ばれた＝PC の画面でウィンドウを前に出して打った（`SAYER <16 進>` を 1 行出して送れた事にする）。
        # CLI の会話（子の標準入力へ送る）はここを通らない＝前に出ない。「/」の一覧（サーバー）は使い捨ての置き場に作ったスキル 2 つ。
        skills = os.path.join(d.name, "skills")
        for name, desc in (("commit", "変更をコミットする。コミットしたい時に使う"), ("review", "コードを査読する。「査読」「レビュー」の依頼で使う")):
            os.makedirs(os.path.join(skills, name))
            with open(os.path.join(skills, name, "SKILL.md"), "w", encoding="utf-8") as f:
                f.write("---\nname: %s\ndescription: %s\n---\n本文\n" % (name, desc))

        def sayer(target, text, check, send, **kw):
            print("SAYER " + text.encode("utf-8").hex(), flush=True)
            return "ok", []
        extra = {"sayer": sayer, "slash": pr.SlashList(home_dir=skills)}
    if screen and os.environ.get("PC_CLIENT_PEER_HOLD"):
        pr.HOLD = float(os.environ["PC_CLIENT_PEER_HOLD"])
    srv = pr.Server(pr.Pad(ShownInj() if screen else T.FakeInj()), port=PORT, keys=lambda: {"x7pro": KEY, "f7": OTHER}, idle=2.0, ctx=pr.server_ctx(CERT, KEYF),
                    cards=pr.CcdCards(dirs=lambda: [os.path.dirname(os.path.dirname(cards))], every=0),
                    conv_root=os.path.dirname(proj), fronter=lambda target: ("ok", []), ident=("pc-alpha", "開発"), **extra)
    scr = None
    if screen:
        scr = srv.screen = FakeScreen()
        view = srv._view

        def told(feed, route, args):
            roi = args[9] if len(args) > 9 else None   # pckeys の見ている範囲（あれば後ろに ` r x,y,w,h`）
            emit_line("VIEW %d %s %d %d" % tuple(args[:4]) + (" r %d,%d,%d,%d" % roi if roi else ""))
            return view(feed, route, args)
        srv._view = told
    ag = None
    if with_cli:   # サーバーの LiveCliTest.setUp と同じ組み方: CLI は偽（fake_cli.py を子として起こす）・CLI の在り処も偽の道
        work = os.path.join(d.name, "作業")
        os.makedirs(work)
        fake = os.path.join(DATA, "fake_cli.py")

        def popen(argv, cwd=None, env=None):
            env = dict(env or os.environ)
            env["FAKE_PROJ"] = proj
            return subprocess.Popen([sys.executable, fake, os.path.basename(argv[0])] + list(argv[1:]), stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=cwd, env=env)
        pr.LIVE_REAP_S = 3600   # 片付けは試験が終わるまで走らせない
        pr.self_elevated = lambda: False   # 管理者の権限で試験を回す台では「自動」が表から外れる＝台の権限に左右されない形にする
        ag = pr.Agents(root=os.path.join(d.name, "agents"), which=lambda k: "C:/bin/" + k if k in ("claude", "codex", "agy") else None,
                       runner=lambda *a, **k: None, http=lambda *a, **k: (_ for _ in ()).throw(OSError("x")),
                       conv_root=os.path.dirname(proj), popen=popen)
        srv.agents = ag
        srv.cards = pr.ConvCards(srv.cards, ag)
        srv._cli_dirs = lambda: [("作業", work)]
    if notes:   # saynotify: 監視の接続へ通知を 1 つ送る（notify の型と同じ偽の許可待ち）
        watched = T.FakeAgents()
        watched.threads["T1"] = {"kind": "ccli", "title": "直す仕事"}
        live = T.FakeLive(moved=time.monotonic())
        live.perms["p1"] = {"key": 1, "text": "Bash\tls", "at": time.monotonic() - 60, "raw": None}
        watched.live["T1"] = live

        class NoteSide:   # 通知の表だけが偽のエージェントを見る（画面の接続の側は今までどおり）
            agents = watched

            def __getattr__(self, name):
                return getattr(srv, name)
        srv.notes = pr.NoteWatch(NoteSide())
    push = raw_hooks(srv) if side else None
    serve(srv)
    if side:
        print("SIDE", flush=True)
    for line in sys.stdin:
        w = line.rstrip("\n").split(" ", 2)
        if w[0] in ("append", "finish") and len(w) == 3 and w[1] in paths:   # finish＝終わりの印（end_turn）つき＝考え中が終わる
            write(paths[w[1]], T.conv_line(text=w[2], stop=None if w[0] == "append" else "end_turn"))
        elif scr is not None and w[0] == "shot":
            sw, sh, data = line.rstrip("\n").split(" ")[1:]
            scr.put(int(sw), int(sh), base64.b64decode(data))
        elif scr is not None and w[0] == "mons":
            scr.count = 2
        elif w[0] == "user" and len(w) == 3 and w[1] in paths:   # user の発言の記録（Claude のアプリが記録に書く物）
            write(paths[w[1]], T.conv_line("user", w[2]))
        elif push is not None and w[0] == "raw" and len(w) > 1:
            push(line.rstrip("\n").split(" ", 1)[1])
        elif push is not None and rec_line(line) is not None:
            which, text = rec_line(line)
            if which in paths:
                write(paths[which], text)
                print("done", flush=True)
    if ag is not None:
        ag.live_close_all()
    srv.close()
    d.cleanup()


def check():
    """サーバーの命令の読み（check_args）だけを借りる＝何も起こさない・何も書かない。"""
    print(0, flush=True)

    def conv(o):
        return o.hex() if isinstance(o, bytes) else str(o)

    for line in sys.stdin:
        p = line.rstrip("\n").split(" ")
        if p[0] == "caps":   # 命令ではない: 借りているサーバーが読める命令を caps の言葉で言う（版の文字でなく、サーバー自身の読みで決める）
            words = ["conv", "convsay", "clilive"]
            for word, probe in (("cliopts", ("cli", ["opts", "ccli"])), ("clinew2", ("cli", ["new2", "ccli", "Qzovdw", "-", "-", "ask", "eA"]))):
                try:
                    pr.check_args(probe[0], probe[1])
                    words.append(word)
                except pr.Bad:
                    pass
            print("ok " + " ".join(words), flush=True)
            continue
        try:
            print("ok " + json.dumps(pr.check_args(p[0], p[1:]), ensure_ascii=False, default=conv), flush=True)
        except pr.Bad as e:
            print("ng %s" % e, flush=True)


def blob():
    """サーバーの登録の塊（pcclient_add・新しい版のサーバー）を、使い捨ての keys.json へ作って出す（本物の keys.json には触れない）。無い版は NONE。"""
    print(0, flush=True)
    if not hasattr(pr, "pcclient_add"):
        print("NONE", flush=True)
        return
    with tempfile.TemporaryDirectory() as d:
        print(pr.pcclient_add("pc-alpha", host="pc-alpha", pin="ab" * 32, kpath=os.path.join(d, "keys.json"), pc_addr="10.0.41.22",
                              ts_addr="100.64.0.102"), flush=True)


def emit():
    """サーバーが実際に使う行の作り方で作った行（Rust の読みの突き合わせ用）。"""
    print(0, flush=True)
    now = int(time.time() * 1000)
    reply = {"id": 9, "kind": "ask", "at": now, "mark": "\U0001F7E6", "title": "会話 ❓", "summary": "要約", "question": "どれにする？",
             "body": "本文\n2行目", "options": ["案1", "案2", "案3"], "notes": ["注1", "", "注3"]}
    out = [
        ("agents", pr.agents_line({"claude": 2, "gemini": True, "codex": 3, "local": False})),
        ("cli_dirs", pr.cli_dirs_line({"ccli": True, "xcli": 2, "gcli": 3}, [("作業", "C:/work/作業"), ("b", "C:/b")], agy=True, login=True, auth=True)),
        ("cli_dirs_none", pr.cli_dirs_line({}, [])),
        ("reply", pr.reply_line(reply)),
        ("reply_plain", pr.reply_line(dict(reply, kind="reply", mark="", options=[]))),
        ("rmeta", pr.rmeta_line(reply, A)),
        ("rmeta_missing", pr.rmeta_line(reply, "-")),
        ("choices", pr.choices_body({"id": 5, "kind": "ask", "at": now, "title": "会話", "question": "どれ？", "options": ["はい", "いいえ"]}, now)),
        ("choices_none", pr.choices_body(None, now)),
    ]
    if hasattr(pr, "opts_line"):   # 新しい版のサーバー
        table = {"models": [{"id": "opus", "name": "Opus 5.5", "efforts": ["low", "high"], "def_effort": "high"},
                            {"id": "haiku", "name": "Haiku", "efforts": [], "def_effort": None}], "def_model": "opus", "perms": ["ask", "plan"]}
        out.append(("opts", pr.opts_line("ccli", table)))
    if hasattr(pr, "cli_kinds_line"):   # （caps cliacp）から: サーバーの表の種類の全部・表の種類も入る cli dirs
        out.append(("cli_kinds", pr.cli_kinds_line()))
        out.append(("cli_dirs_acp", pr.cli_dirs_line({k: True for k in pr.LIVE_KINDS}, [("作業", "C:/w")], agy=True, acp=True)))
    for name, body in out:
        print("%s\t%s" % (name, body), flush=True)
    print("END", flush=True)


def notify():
    srv = pr.Server(pr.Pad(T.FakeInj()), port=0, keys=lambda: {"x7pro": pr.Entry(KEY, "127.0.0.3", "S")}, idle=2.0,
                    ctx=pr.server_ctx(CERT, KEYF))
    ag = T.FakeAgents()
    ag.threads["T1"] = {"kind": "ccli", "title": "直す仕事"}
    live = T.FakeLive(moved=time.monotonic())
    live.perms["p1"] = {"key": 1, "text": "Bash\tls", "at": time.monotonic() - 60, "raw": None}
    ag.live["T1"] = live
    srv.agents = ag
    srv.notes = pr.NoteWatch(srv)
    serve(srv)
    for line in sys.stdin:
        if line.strip() == "clear-perms":
            live.perms.clear()
    srv.close()


def raw_tls(forge, other_cert=False, ng_after=None):
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    if other_cert:   # 値の違う証明書（別のサーバーの物）＝こちらの値の固定で BadPin になる
        ctx.load_cert_chain(os.path.join(DATA, "other-cert.pem"), os.path.join(DATA, "other-key.pem"))
    else:
        ctx.load_cert_chain(CERT, KEYF)
    ls = socket.socket()
    ls.bind(("127.0.0.1", 0))
    ls.listen(4)
    print(ls.getsockname()[1], flush=True)
    nonce = "00112233445566778899aabbccddeeff"

    def one(c):
        try:
            c = ctx.wrap_socket(c, server_side=True)
            print("accepted", flush=True)
            c.sendall(("nonce %s\n" % nonce).encode())
            buf = b""
            while b"\n" not in buf:
                d = c.recv(4096)
                if not d:
                    return
                buf += d
            if forge:
                seq = buf.split(b" ")[1].decode()
                body = "ok " + seq
                c.sendall(("%s %s\n" % (body, pr.sign_reply(OTHER, nonce, body))).encode())
            if ng_after is not None:   # 正しい印の ok で Up にしてから、少し経って「断る」行を言って切る（断って切るサーバー）
                seq = buf.split(b" ")[1].decode()
                body = "ok " + seq
                c.sendall(("%s %s\n" % (body, pr.sign_reply(KEY, nonce, body))).encode())
                time.sleep(ng_after)
                c.sendall(b"ng form\n")
                c.close()
                print("closed", flush=True)
                return
            while c.recv(4096):   # 黙って読み続ける（切るのは相手）
                pass
        except (OSError, ssl.SSLError):
            pass
        print("closed", flush=True)

    threading.Thread(target=lambda: [threading.Thread(target=one, args=(ls.accept()[0],), daemon=True).start() for _ in iter(int, 1)],
                     daemon=True).start()
    sys.stdin.read()


if __name__ == "__main__":
    {"real": real, "screen": lambda: real(screen=True), "sidereal": lambda: real(side=True), "cli": lambda: real(with_cli=True), "say": lambda: real(rec_say=True),
     "saynotify": lambda: real(rec_say=True, notes=True),
     "clisay": lambda: real(with_cli=True, rec_say=True), "notify": notify, "silent": lambda: raw_tls(False), "forge": lambda: raw_tls(True),
     "othercert": lambda: raw_tls(False, other_cert=True), "ngloop": lambda: raw_tls(False, ng_after=0.3),
     "check": check, "emit": emit, "blob": blob}[MODE]()
