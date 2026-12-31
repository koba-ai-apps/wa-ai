"""（caps sug）の試験の偽の CLI: AI の候補を聞く使い捨ての `claude -p`・`codex exec`（と `codex features list`）の真似。
（Antigravity・ACP の種類は testdata/fake_cli.py の ACP の真似を使う）

使い方（test_pc_remote_sug3.py が起こす）: python fake_sug3.py <claude|codex> <サーバーが渡した引数…>
起こされた引数と標準入力を FAKE_PROJ/sug3-<名前>.jsonl に 1 行ずつ足す（試験が旗・頼みの置き場所を見る）。
環境: FAKE_SUG3_OUT＝標準出力へ書く答え（既定 は「続けて進めて」）・FAKE_SUG3_CODE＝終わりの番号・FAKE_SUG3_SLEEP＝答える前に待つ秒・
FAKE_SUG3_BIG＝標準出力へ書く字の数（上限を越える出力の試験）・FAKE_SUG3_GRANDCHILD＝この道へ孫の番号を書いて、孫（長く眠る）を残したまま終わる・
FAKE_SUG3_FEATURES＝`features list` が出す機能の名前（, 区切り）。頼みは標準入力。
"""
import json
import os
import sys
import time


def main():
    name, argv = sys.argv[1], sys.argv[2:]
    stdin = ""
    if argv[:2] != ["features", "list"]:
        stdin = sys.stdin.buffer.read().decode("utf-8", "replace")
    with open(os.path.join(os.environ["FAKE_PROJ"], "sug3-%s.jsonl" % name), "a", encoding="utf-8") as f:
        f.write(json.dumps({"argv": argv, "stdin": stdin, "cwd": os.getcwd()}, ensure_ascii=False) + "\n")
    if argv[:2] == ["features", "list"]:
        for n in os.environ.get("FAKE_SUG3_FEATURES", "apps,plugins,hooks,shell_tool,unified_exec,view_image,multi_agent,web_search_cached").split(","):
            sys.stdout.write("%-40s stable             true\n" % n)
        sys.exit(0)
    if os.environ.get("FAKE_SUG3_GRANDCHILD"):
        import subprocess
        g = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        with open(os.environ["FAKE_SUG3_GRANDCHILD"], "w", encoding="utf-8") as f:
            f.write(str(g.pid))
    time.sleep(float(os.environ.get("FAKE_SUG3_SLEEP", "0")))
    big = int(os.environ.get("FAKE_SUG3_BIG", "0"))
    out = "x" * big if big else os.environ.get("FAKE_SUG3_OUT", "続けて進めて")
    sys.stdout.buffer.write((out + "\n").encode("utf-8"))
    sys.stdout.flush()
    sys.exit(int(os.environ.get("FAKE_SUG3_CODE", "0")))


if __name__ == "__main__":
    main()
