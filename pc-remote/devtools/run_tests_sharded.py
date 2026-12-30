"""サーバーの全試験を組（class）ごとに N 本へ分けて並べて回し、落ちた物だけ最後に単独で回し直す。使い方: run_tests_sharded.py <pc-remote の道> <記録の置き場> [本数]
組を名指しで回すので load_tests で外した試験も走る（件数が discover より多い）。CPU が混んでいると 3 秒の時間切れで偽の落ちが出る＝最後の alone の結果で見る。
既知の落ち: test_pcr_term の test_lowered_token_runs_at_medium の 1 件。"""
import os, re, subprocess, sys, unittest
src, out, n = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 4
os.chdir(src); sys.path.insert(0, src); os.makedirs(out, exist_ok=True)
counts = {}
def walk(s):
    for t in s:
        if isinstance(t, unittest.TestSuite): walk(t)
        else:
            if type(t).__name__ == "_FailedTest": sys.exit("読めない試験: %s" % t)
            k = "%s.%s" % (type(t).__module__, type(t).__qualname__); counts[k] = counts.get(k, 0) + 1
walk(unittest.defaultTestLoader.discover(".", "test_*.py"))
total = sum(counts.values()); bins = [[0, []] for _ in range(n)]
for k, c in sorted(counts.items(), key=lambda x: -x[1]):
    b = min(bins, key=lambda b: b[0]); b[0] += c; b[1].append(k)
print("total", total, "shards", [b[0] for b in bins], flush=True)
ps = []
for i, b in enumerate(bins):
    f = open(os.path.join(out, "shard%d.log" % i), "w", encoding="utf-8")
    ps.append(subprocess.Popen([sys.executable, "-m", "unittest"] + b[1], stdout=f, stderr=subprocess.STDOUT))
for p in ps: p.wait()
ran, bad = 0, []
for i in range(n):
    t = open(os.path.join(out, "shard%d.log" % i), encoding="utf-8", errors="replace").read()
    m = re.findall(r"^Ran (\d+) tests? in ([\d.]+)s", t, re.M); ran += int(m[-1][0]) if m else 0
    bad += re.findall(r"^(?:ERROR|FAIL): \S+ \(([\w.]+)\)", t, re.M); print("shard", i, m, "exit", ps[i].returncode)
print("ran", ran, "of", total, "bad", len(bad))
for b in sorted(set(bad)):
    r = subprocess.run([sys.executable, "-m", "unittest", b], capture_output=True, text=True, encoding="utf-8", errors="replace")
    open(os.path.join(out, "alone-%s.log" % b), "w", encoding="utf-8").write(r.stdout + r.stderr)
    print("alone", "OK " if r.returncode == 0 else "BAD", b)
