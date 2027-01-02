import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HashSet;
import java.util.List;

import io.github.kobaaiapps.waai.core.Can;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ConvSections;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.ListGroup;
import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Offline;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.Proj;
import io.github.kobaaiapps.waai.core.ProjOrder;
import io.github.kobaaiapps.waai.core.Proto;

/**
 * 行の読み（pj・pjx・pa・projs・projd）・版の飛び／古い版／版なし pa・
 * 命令の組み立て（proj new|ren|up|down|del|move|moveto）と送る口の門・訳の語・同じ名前（same）の入れ直し・ListGroup の Manual（プロジェクト別）・
 * 64 本を越える一覧・can の語 proj・Link の受け渡し。仕様の正は pc-remote/README.md の「手で分けるプロジェクト」。javac と java だけ。
 */
public class ProjTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return s.isEmpty() ? "." : Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static String lid(int i) {
        return String.format("local_%08x-0000-4000-8000-%012x", i, i);
    }

    static final long NOON = java.time.ZonedDateTime.of(2026, 12, 19, 12, 0, 0, 0, java.time.ZoneId.of("Asia/Tokyo")).toInstant().toEpochMilli();
    static final long MIN = 60_000;

    static Proj.Ev ev(String body) {
        Proj.Ev e = Proj.parse(body);
        ok(e != null, "読める: " + body);
        return e;
    }

    public static void main(String[] a) throws Exception {
        lines();
        names();
        commands();
        gate();
        state();
        cmds();
        manual();
        bigList();
        canWord();
        order();
        pin();
        link();
        System.out.println("ProjTest ok（" + n + "）");
    }

    // ---- 行の読み

    static void lines() {
        Proj.Ev e = ev("projs begin 7");
        eq(Proj.Ev.BEGIN, e.kind, "begin");
        eq(7L, e.ver, "begin の版");
        eq(Proj.Ev.END, ev("projs end 7").kind, "end");
        e = ev("pj a1b2c3d4 0 " + b64("Wa-Ai"));
        eq(Proj.Ev.PJ, e.kind, "pj");
        eq("a1b2c3d4", e.id, "pj の番号");
        eq("Wa-Ai", e.name, "pj の名前");
        eq(0, e.order, "pj の順");
        eq(-1L, e.ver, "版なしの pj");
        e = ev("pj a1b2c3d4 -3 " + b64("つむぎ") + " 12");
        eq("つむぎ", e.name, "日本語の名前");
        eq(-3, e.order, "負の順も読む");
        eq(12L, e.ver, "版つきの pj");
        e = ev("pjx a1b2c3d4 13");
        eq(Proj.Ev.PJX, e.kind, "pjx");
        eq(13L, e.ver, "pjx の版");
        eq(-1L, ev("pjx a1b2c3d4").ver, "版なしの pjx");
        e = ev("pa " + lid(1) + " a1b2c3d4");
        eq(Proj.Ev.PA, e.kind, "pa");
        eq("a1b2c3d4", e.id, "pa の先");
        eq(lid(1), e.lid, "pa の会話");
        eq(-1L, e.ver, "版なしの pa");
        e = ev("pa " + lid(1) + " - 9");
        eq(null, e.id, "- は未分類");
        eq(9L, e.ver, "版つきの pa");
        e = ev("projd 5 ok a1b2c3d4");
        eq(Proj.Ev.DONE, e.kind, "projd");
        eq(5, e.n, "projd の番号");
        eq("ok", e.word, "projd の語");
        eq("a1b2c3d4", e.id, "projd の番号（作った・入れた先）");
        eq(null, ev("projd 6 gone").id, "id の無い projd");
        // 形の外・範囲外
        String[] bad = {"projs", "projs begin", "projs begin x", "projs middle 3", "projs begin 1 2", "pj a1 0", "pj a1 x " + b64("n"), "pj a1 0 !!!",
                "pj a1 0 " + b64("n") + " x", "pj a1 0 " + b64("n") + " 1 2", "pj - 0 " + b64("n"), "pj a b 0 " + b64("n"), "pjx", "pjx a1 x",
                "pjx a1 1 2", "pa local_bad a1", "pa " + lid(1), "pa " + lid(1) + " a1 x", "pa " + lid(1) + " a/1", "projd x ok", "projd 1", "projd 1 OK",
                "projd 1 ok a/b", "projd 1 ok a1 extra", "projd 1234567890 ok", "nothing 1 2", ""};
        for (String b : bad) eq(null, Proj.parse(b), "形の外は読まない: " + b);
        eq(null, Proj.parse(null), "null");
        // 名前に制御の字・書式の字が来ても落とさず掃除して出す（サーバーが確かめた名前＝字の判断の違いで項目を消さない）
        eq("ab", ev("pj a1 0 " + b64("a\u0007b")).name, "制御の字は除いて出す");
        eq("（名前なし）", ev("pj a1 0 " + b64("\u200b")).name, "掃除で空になれば代わりの字");
        eq("（名前なし）", ev("pj a1 0 .").name, "空の名前の印");
        ok(Proj.isLine("pj a b c"), "pj は行");
        ok(Proj.isLine("projs get"), "projs は行");
        ok(!Proj.isLine("peers 1"), "ほかの行は違う");
        ok(!Proj.isLine("pause 1"), "pa の前置きの違い");
        ok(!Proj.isLine("pad 1"), "pa の前置きの違い 2");
    }

    // ---- 名前

    static void names() {
        eq("Wa-Ai", Proj.cleanName("  Wa-Ai  "), "前後の空白は落とす");
        eq("ab", Proj.cleanName("a\u0000b"), "制御の字は除く");
        eq("ab", Proj.cleanName("a\u200bb"), "幅の無い字（書式）は除く");
        eq("a b", Proj.cleanName("a b"), "中の空白は残す");
        eq(Proj.NAME_EMPTY(), Proj.nameError(""), "空");
        eq(Proj.NAME_EMPTY(), Proj.nameError(Proj.cleanName("   ")), "空白だけ");
        eq(null, Proj.nameError("x".repeat(40)), "40 字は通る");
        eq(Proj.NAME_LONG(), Proj.nameError("x".repeat(41)), "41 字は長い");
        eq(null, Proj.nameError("😀".repeat(40)), "コードポイントで数える（絵文字 40 個は通る）");
        eq(Proj.NAME_LONG(), Proj.nameError("😀".repeat(41)), "絵文字 41 個は長い");
        eq(41, Proj.cleanName("x".repeat(41)).length(), "掃除は切らない（長さの訳を出すため）");
    }

    // ---- 命令の組み立て

    static void commands() {
        String l1 = lid(1);
        eq("proj 1 new " + b64("Wa-Ai"), Proj.newLine(1, " Wa-Ai ", null), "new");
        eq("proj 2 new " + b64("つむぎ") + " " + l1, Proj.newLine(2, "つむぎ", l1), "new（作って入れる）");
        eq("proj 3 ren a1b2 " + b64("新"), Proj.renLine(3, "a1b2", "新"), "ren");
        eq("proj 4 up a1b2", Proj.idLine(4, "up", "a1b2"), "up");
        eq("proj 5 down a1b2", Proj.idLine(5, "down", "a1b2"), "down");
        eq("proj 6 del a1b2", Proj.idLine(6, "del", "a1b2"), "del");
        eq("proj 7 move " + l1 + " a1b2", Proj.moveLine(7, l1, "a1b2"), "move");
        eq("proj 8 move " + l1 + " -", Proj.moveLine(8, l1, null), "move（未分類へ）");
        eq("proj 9 moveto " + l1 + " " + b64("Wa-Ai"), Proj.movetoLine(9, l1, "Wa-Ai"), "moveto");
        // 形の外は組み立てない（サーバーは形の外を接続ごと断る）
        eq(null, Proj.newLine(0, "x", null), "番号 0");
        eq(null, Proj.newLine(1, "", null), "空の名前");
        eq(null, Proj.newLine(1, "x".repeat(41), null), "長い名前");
        eq(null, Proj.newLine(1, "x", "local_bad"), "形の違う会話");
        eq(null, Proj.renLine(1, "a b", "x"), "空白入りの番号");
        eq(null, Proj.renLine(1, "a1", ""), "ren の空の名前");
        eq(null, Proj.idLine(1, "sideways", "a1"), "知らない動詞");
        eq(null, Proj.idLine(1, "up", "a/1"), "番号の字");
        eq(null, Proj.moveLine(1, "x", "a1"), "move の会話");
        eq(null, Proj.moveLine(1, l1, "a b"), "move の先");
        eq(null, Proj.movetoLine(1, l1, " "), "moveto の空の名前");
        // 組み立てた物は門を通る形
        for (String line : new String[]{Proj.newLine(1, "x", null), Proj.newLine(2, "x", l1), Proj.renLine(3, "a1", "x"), Proj.idLine(4, "up", "a1"),
                Proj.idLine(5, "down", "a1"), Proj.idLine(6, "del", "a1"), Proj.moveLine(7, l1, "a1"), Proj.moveLine(8, l1, null), Proj.movetoLine(9, l1, "x"),
                Proj.CMD_ON, Proj.CMD_GET}) {
            ok(Proj.isCommand(line), "門を通る形: " + line);
        }
        for (String line : new String[]{"proj", "proj 1 new", "proj 1 new a b c", "proj x new " + b64("x"), "proj 1 ren a1", "proj 1 up", "proj 1 up a1 a2", "proj 1 move a1 b2",
                "proj 1 moveto " + l1, "proj 1 jump a1", "proj 0", "projs", "projs gets", "proj 1 ren a/1 " + b64("x"), "proj 1 new " + b64("x") + " local_x"}) {
            ok(!Proj.isCommand(line), "門を通らない形: " + line);
        }
        eq(null, Proj.wordText("ok"), "ok は黙る");
        eq(null, Proj.wordText(null), "null は黙る");
        for (String w : new String[]{"same", "limit", "gone", "bad", "other"}) ok(Proj.wordText(w) != null && !Proj.wordText(w).isEmpty(), "語の訳: " + w);
        ok(Proj.wordText("same").contains("同じ名前"), "same の訳");
        ok(Proj.wordText("limit").contains("100"), "limit の訳");
    }

    // ---- 送る口（caps に proj のサーバーだけ・形の外は送らない）

    static class Tcp implements Out.Tcp {
        final List<String> sent = new ArrayList<>();
        boolean proj, projo, projPin;

        public boolean projo() {
            return projo;
        }

        public boolean projPin() {
            return projPin;
        }

        public boolean up() {
            return true;
        }

        public boolean send(String cmd) {
            sent.add(cmd);
            return true;
        }

        public void move(int dx, int dy) {
        }

        public boolean choices() {
            return true;
        }

        public boolean conv() {
            return true;
        }

        public boolean proj() {
            return proj;
        }
    }

    static void gate() {
        final Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new Out.Bt() {
            public boolean up() {
                return false;
            }

            public boolean report(int id, byte[] data) {
                return false;
            }

            public void drop() {
            }
        }, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        ok(!o.canProj(), "caps に proj が無ければ偽");
        eq(Out.Res.DOWN, o.conv(Proj.CMD_ON), "proj の無い受け口へ proj 1 は送らない（送ると接続が切れる）");
        eq(Out.Res.DOWN, o.conv(Proj.newLine(1, "x", null)), "proj の無い受け口へ命令は送らない");
        ok(wifi.sent.isEmpty(), "送りの列にも入らない");
        wifi.proj = true;
        ok(o.canProj(), "caps に proj があれば真");
        eq(Out.Res.OK, o.conv(Proj.CMD_ON), "proj を言う受け口へは proj 1");
        eq(Out.Res.OK, o.conv(Proj.CMD_GET), "projs get");
        eq(Out.Res.OK, o.conv(Proj.moveLine(2, lid(1), "a1")), "move");
        eq(Out.Res.OK, o.conv(Proj.newLine(3, "x", lid(1))), "new（入れる）");
        eq("[proj 1, projs get, proj 2 move " + lid(1) + " a1, proj 3 new " + b64("x") + " " + lid(1) + "]", wifi.sent.toString(), "行がそのまま届く");
        int before = wifi.sent.size();
        eq(Out.Res.DOWN, o.conv("proj 0"), "proj 0 は電話から言わない");
        eq(Out.Res.DOWN, o.conv("proj 1 new"), "形の外は proj を言う受け口にも送らない（受け口は形の外を接続ごと断る）");
        eq(Out.Res.DOWN, o.conv("proj 1 up a b"), "形の外 2");
        eq(Out.Res.DOWN, o.conv("projs put"), "知らない projs");
        eq(before, wifi.sent.size(), "送っていない");
    }

    // ---- 持ち物（版・差・全部）

    static void feed(Proj.State st, String... bodies) {
        for (String b : bodies) st.apply(ev(b));
    }

    static String names(Proj.Snap s) {
        List<String> out = new ArrayList<>();
        for (Proj.Project p : s.projects) out.add(p.id + ":" + p.name);
        return out.toString();
    }

    static void state() {
        Proj.State st = new Proj.State();
        ok(!st.ready(), "最初は全部を受けていない");
        Proj.Snap s0 = st.snap(true);
        ok(!s0.ready && s0.projects.isEmpty(), "空");
        // 全部（begin〜end）は end で一度に差し替える（途中は見せない）
        feed(st, "projs begin 5", "pj p2 2 " + b64("つむぎ"), "pj p1 1 " + b64("Wa-Ai"));
        eq(0, st.size(), "end まで見せない");
        eq(0, st.rev(), "途中では描き直さない");
        eq(Proj.Res.NONE, st.apply(ev("pa " + lid(1) + " p1")), "全部の途中の pa");
        eq(Proj.Res.CHANGED, st.apply(ev("projs end 5")), "end で変わる");
        ok(st.ready(), "受けた");
        eq(5L, st.ver(), "版");
        Proj.Snap s = st.snap(true);
        eq("[p1:Wa-Ai, p2:つむぎ]", names(s), "順で並ぶ");
        eq("p1", s.projectOf(lid(1)), "割り当て");
        eq(null, s.projectOf(lid(2)), "入っていない会話");
        // 版: +1 は当てはめ・同じ版も当てはめ（同じ命令の行は同じ版）
        eq(Proj.Res.CHANGED, st.apply(ev("pj p3 3 " + b64("カメラ") + " 6")), "版 +1 の pj");
        eq(Proj.Res.CHANGED, st.apply(ev("pa " + lid(2) + " p3 6")), "同じ版の pa");
        eq(6L, st.ver(), "版が進む");
        eq("p3", st.snap(true).projectOf(lid(2)), "当てはまった");
        eq(Proj.Res.NONE, st.apply(ev("pa " + lid(2) + " p3 6")), "同じ値は変わらない");
        // 古い版は読み飛ばす
        int rev = st.rev();
        eq(Proj.Res.NONE, st.apply(ev("pj p9 9 " + b64("古い") + " 5")), "古い版");
        eq(Proj.Res.NONE, st.apply(ev("pa " + lid(1) + " - 4")), "もっと古い版");
        eq(rev, st.rev(), "古い版では替わらない");
        eq("p1", st.snap(true).projectOf(lid(1)), "古い pa は効かない");
        // 版が飛んだら取り直す（答えが来るまで版つきの行は読み飛ばす・取り直しは 1 回だけ）
        eq(Proj.Res.RESYNC, st.apply(ev("pj p4 4 " + b64("飛んだ") + " 9")), "版が飛んだ（6 → 9）");
        eq(Proj.Res.NONE, st.apply(ev("pj p5 5 " + b64("続き") + " 10")), "取り直しを待つ間は読み飛ばす（頼み直さない）");
        eq(null, st.snap(true).project("p4"), "飛んだ先は当てはめない");
        // 言えなかった時は、次の版つきの行でまた取り直す
        st.giveUpGet();
        eq(Proj.Res.RESYNC, st.apply(ev("pj p5 5 " + b64("続き") + " 10")), "言い直せる");
        // 取り直しの答え
        feed(st, "projs begin 10", "pj p1 1 " + b64("Wa-Ai"), "pj p4 4 " + b64("飛んだ"), "pa " + lid(5) + " p4", "projs end 10");
        eq("[p1:Wa-Ai, p4:飛んだ]", names(st.snap(true)), "全部で置き換わる（消えた物は無い）");
        eq(null, st.snap(true).projectOf(lid(1)), "答えに無い割り当ては無い");
        eq("p4", st.snap(true).projectOf(lid(5)), "答えの割り当て");
        eq(10L, st.ver(), "版は答えの版");
        // 取り直しの後はまた +1 から
        eq(Proj.Res.CHANGED, st.apply(ev("pj p1 1 " + b64("Wa-Ai 改") + " 11")), "改名（版つき）");
        eq("Wa-Ai 改", st.snap(true).project("p1").name, "名前が替わる");
        // pjx: 消えたプロジェクトの割り当ても外れる
        feed(st, "pa " + lid(6) + " p1 12");
        eq("p1", st.snap(true).projectOf(lid(6)), "p1 に入れた");
        eq(Proj.Res.CHANGED, st.apply(ev("pjx p1 13")), "pjx");
        eq(null, st.snap(true).project("p1"), "消えた");
        eq(null, st.snap(true).projectOf(lid(6)), "中の会話は未分類");
        eq(Proj.Res.NONE, st.apply(ev("pjx p1 13")), "同じ pjx は変わらない");
        // 版なしの pa（一覧に新しく出た会話・外れた会話の今の値）は状態をそのまま当てはめる
        long ver = st.ver();
        eq(Proj.Res.CHANGED, st.apply(ev("pa " + lid(7) + " p4")), "版なし pa（入れる）");
        eq("p4", st.snap(true).projectOf(lid(7)), "当てはまった");
        eq(Proj.Res.CHANGED, st.apply(ev("pa " + lid(7) + " -")), "版なし pa（未分類）");
        eq(null, st.snap(true).projectOf(lid(7)), "外れた");
        eq(ver, st.ver(), "版なしの pa は版を動かさない");
        // 先に消えたプロジェクトへの割り当ては、プロジェクトが来るまで未分類に見える
        st.apply(ev("pa " + lid(8) + " p77"));
        eq(null, st.snap(true).projectOf(lid(8)), "無いプロジェクトへの割り当ては未分類");
        feed(st, "pj p77 7 " + b64("後から") + " 14", "pa " + lid(8) + " p77 14");
        eq("p77", st.snap(true).projectOf(lid(8)), "プロジェクトが来れば出る");
        // 版つきの行が、全部を受ける前に来た＝取り直す
        Proj.State fresh = new Proj.State();
        eq(Proj.Res.RESYNC, fresh.apply(ev("pj p1 1 " + b64("x") + " 3")), "全部の前の版つきの行");
        // clear
        st.clear();
        ok(!st.ready() && st.size() == 0 && st.assigned() == 0, "つなぎ直しで空");
        // retain: 一覧に無い会話の割り当てを捨てる（前の見直しから後に来た物は一度だけ残す）
        Proj.State r = new Proj.State();
        feed(r, "projs begin 1", "pj p1 1 " + b64("A"), "pa " + lid(1) + " p1", "pa " + lid(2) + " p1", "projs end 1");
        List<Conv.Item> listed = Conv.sessions("sessions " + lid(1) + "," + b64("t") + ",5,-,-,claude");
        r.retain(listed);
        eq(2, r.assigned(), "来たばかりの割り当ては一度残す（pa が sessions より先に来ても失わない）");
        r.retain(listed);
        eq(1, r.assigned(), "次の見直しで一覧に無い物は捨てる");
        eq("p1", r.snap(true).projectOf(lid(1)), "一覧にある物は残る");
        // 上限
        Proj.State big = new Proj.State();
        big.apply(ev("projs begin 1"));
        for (int i = 0; i < 120; i++) big.apply(ev("pj q" + i + " " + i + " " + b64("p" + i)));
        big.apply(ev("projs end 1"));
        eq(Proj.PROJECTS_MAX, big.size(), "プロジェクトは 100 個まで");
    }

    // ---- 命令の控えと訳

    static void cmds() {
        Proj.Cmds c = new Proj.Cmds();
        String l1 = lid(1);
        eq("proj 1 new " + b64("A"), c.create("A", null), "番号は 1 から");
        eq("proj 2 ren p1 " + b64("B"), c.rename("p1", "B"), "次の番号");
        eq(null, c.create("", null), "形の外は控えない");
        eq(2, c.size(), "控えは 2 つ");
        Proj.Answer ok1 = c.answer(ev("projd 1 ok p9"));
        ok(ok1 != null && ok1.text == null && ok1.follow == null, "ok は黙る");
        eq("new", ok1.cmd.verb, "どの命令か");
        eq(null, c.answer(ev("projd 1 ok")), "同じ番号の 2 度目は無い");
        eq(null, c.answer(ev("projd 77 ok")), "頼んでいない番号は無い");
        Proj.Answer same = c.answer(ev("projd 2 same"));
        eq(Proj.wordText("same"), same.text, "same の訳（ren）");
        eq(null, same.follow, "ren の same は入れ直さない");
        // 新しいプロジェクトへ移動して、同じ名前がもう有る＝その番号へ移す
        String line = c.create("Wa-Ai", l1);
        ok(line != null && line.endsWith(" " + l1), "作って入れる");
        int nn = Integer.parseInt(line.split(" ")[1]);
        Proj.Answer ag = c.answer(ev("projd " + nn + " same pAA"));
        eq(null, ag.text, "入れ直す時は訳を出さない");
        ok(ag.follow != null && ag.follow.startsWith("proj ") && ag.follow.endsWith(" move " + l1 + " pAA"), "その番号へ move を送り直す: " + ag.follow);
        Proj.Answer after = c.answer(ev("projd " + (nn + 1) + " ok"));
        ok(after != null && after.cmd.verb.equals("move"), "入れ直しの訳も控えてある");
        // lid の無い new の same は訳
        String plain = c.create("X", null);
        Proj.Answer ps = c.answer(ev("projd " + plain.split(" ")[1] + " same pZ"));
        eq(Proj.wordText("same"), ps.text, "ただの new の same は訳");
        eq(null, ps.follow, "入れ直さない");
        for (String w : new String[]{"limit", "gone", "bad"}) {
            String x = c.byId("del", "p1");
            Proj.Answer w1 = c.answer(ev("projd " + x.split(" ")[1] + " " + w));
            eq(Proj.wordText(w, "del"), w1.text, "語の訳 " + w);
        }
        // bad: 名前を送った命令だけ名前の訳・ほかは「サーバーが対応していません」（bad はサーバーが proj を使えない時にも返る）
        for (String x : new String[]{c.create("N", null), c.rename("p1", "N"), c.moveTo(l1, "N")}) {
            Proj.Answer nb = c.answer(ev("projd " + x.split(" ")[1] + " bad"));
            eq(Proj.wordText("bad"), nb.text, "名前を送った命令の bad は名前の訳: " + x);
            ok(nb.text.contains("名前"), "名前の訳");
        }
        for (String x : new String[]{c.byId("up", "p1"), c.byId("down", "p1"), c.byId("del", "p1"), c.move(l1, "p1")}) {
            Proj.Answer ob = c.answer(ev("projd " + x.split(" ")[1] + " bad"));
            eq(Proj.BAD_SERVER(), ob.text, "名前を送っていない命令の bad は名前のせいにしない: " + x);
        }
        eq(Proj.wordText("same"), Proj.wordText("same", "del"), "bad 以外は同じ");
        eq(null, Proj.wordText("ok", "new"), "ok は黙る");
        // 来ない訳で溜まらない
        Proj.Cmds d = new Proj.Cmds();
        for (int i = 0; i < 100; i++) d.move(l1, "p1");
        eq(32, d.size(), "控えは 32 まで");
        ok(d.answer(ev("projd 1 ok")) == null, "古い物は捨てた");
        ok(d.answer(ev("projd 100 ok")) != null, "新しい物は残る");
        d.clear();
        eq(0, d.size(), "clear");
        eq("proj 101 move " + l1 + " -", d.move(l1, null), "番号は続く（clear しても戻らない）");
    }

    // ---- 一覧の分け方 Manual

    static String sess(int i, String title, long last, String flags, String src) {
        return lid(i) + "," + b64(title) + "," + last + "," + (flags.isEmpty() ? "-" : flags) + ",-," + src;
    }

    static List<Conv.Item> items(String... rows) {
        List<Conv.Item> it = Conv.sessions("sessions " + String.join(" ", rows), true);
        ok(it != null && it.size() == rows.length, "一覧の行が読める");
        return it;
    }

    static List<ListGroup.Group> build(List<Conv.Item> it, ListGroup.View v, Proj.Snap pj) {
        List<ConvSections.Entry> es = new ConvSections().arrange(it, new HashSet<Long>(), NOON, false);
        return ListGroup.build(es, v, true, new java.util.HashMap<String, ListGroup.Meta>(), NOON, pj);
    }

    static String gnames(List<ListGroup.Group> gs) {
        List<String> out = new ArrayList<>();
        for (ListGroup.Group g : gs) out.add(g.name + "(" + g.rows.size() + ")");
        return out.toString();
    }

    static String titles(ListGroup.Group g) {
        List<String> out = new ArrayList<>();
        for (ListGroup.Row r : g.rows) out.add(r.item.title);
        return out.toString();
    }

    static Proj.Snap snap(boolean can, String... lines) {
        Proj.State st = new Proj.State();
        feed(st, "projs begin 3");
        feed(st, lines);
        feed(st, "projs end 3");
        return st.snap(can);
    }

    static void manual() {
        eq(4, ListGroup.MANUAL, "分け方の番号");
        eq("manual", ListGroup.GROUP_KEYS[ListGroup.MANUAL], "鍵");
        eq("プロジェクト別", ListGroup.GROUP_LABELS[ListGroup.MANUAL], "名前");
        eq(5, ListGroup.GROUP_KEYS.length, "分け方は 5 つ");
        eq("project", ListGroup.GROUP_KEYS[ListGroup.PROJECT], "作業フォルダ別の鍵は今のまま");
        eq(ListGroup.MANUAL, ListGroup.View.of("manual", "recent", true).group, "鍵から選びを戻す");
        eq(ListGroup.PROJECT, ListGroup.View.of("project", "recent", true).group, "古い保存の project は作業フォルダ別のまま");
        ok(ListGroup.groupNeedsProj(ListGroup.MANUAL), "プロジェクト別は proj が要る");
        ok(!ListGroup.groupNeedsProj(ListGroup.PROJECT), "作業フォルダ別は要らない");
        ok(!ListGroup.groupNeedsMeta(ListGroup.MANUAL), "smeta は要らない");

        List<Conv.Item> it = items(
                sess(1, "a", NOON - 50 * MIN, "", "claude"),
                sess(2, "b", NOON - 60 * MIN, "", "codex"),
                sess(3, "c❓", NOON - 90 * MIN, "", "gemini"),
                sess(4, "d", NOON - 5 * MIN, "", "claude"),
                sess(5, "e", NOON - MIN, "s", "claude"),
                sess(6, "f", NOON - 2 * MIN, "", "claude"));
        Proj.Snap sn = snap(true, "pj p2 2 " + b64("つむぎ"), "pj p1 1 " + b64("Wa-Ai"), "pj p3 3 " + b64("空"),
                "pa " + lid(1) + " p1", "pa " + lid(2) + " p2", "pa " + lid(3) + " p1", "pa " + lid(5) + " p1", "pa " + lid(6) + " p77");
        ListGroup.View mv = new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, true);
        List<ListGroup.Group> g = build(it, mv, sn);
        // 星付き e（要対応でない）は ★ 星 にだけ・p77 は無いプロジェクト＝未分類（f と d）・空のプロジェクトも見出しを出す・未分類はいつも最後
        eq("[★ 星(1), Wa-Ai(2), つむぎ(1), 空(0), 未分類(2)]", gnames(g), "プロジェクト別の群");
        eq("star", g.get(0).key, "星は今のまま");
        eq("[a, c❓]", titles(g.get(1)), "プロジェクトの中は最近動いた順（要対応の会話も入れた所に出る）");
        eq("mp:p1", g.get(1).key, "群の鍵は mp:<id>");
        eq("p1", g.get(1).projId, "群のプロジェクト");
        ok(g.get(1).hasProject() && g.get(1).isManual(), "プロジェクトの群");
        eq("mp:p3", g.get(3).key, "空の群の鍵");
        eq("[]", titles(g.get(3)), "空の群");
        eq("mp:-", g.get(4).key, "未分類の鍵");
        eq(null, g.get(4).projId, "未分類にはプロジェクトが無い（⋯ を出さない）");
        ok(g.get(4).isManual() && !g.get(4).hasProject(), "未分類は manual の群・⋯ 無し");
        eq("[f, d]", titles(g.get(4)), "未分類の中も最近動いた順");
        ok(g.get(1).foldable() && g.get(3).foldable() && g.get(4).foldable(), "プロジェクトも未分類も畳める");
        // 星を切ると e は入っているプロジェクトに出る
        List<ListGroup.Group> g2 = build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), sn);
        eq("[Wa-Ai(3), つむぎ(1), 空(0), 未分類(2)]", gnames(g2), "星を切ると入れた所に出る");
        // 並びはサーバーの順（要対応の群を先にする並べ替えは使わない）
        Proj.Snap rev = snap(true, "pj p1 9 " + b64("Wa-Ai"), "pj p2 1 " + b64("つむぎ"), "pa " + lid(3) + " p1");
        eq("[つむぎ(0), Wa-Ai(1), 未分類(5)]", gnames(build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), rev)), "受け口の順で並ぶ（c❓ の Wa-Ai が先にならない）");
        // 並べる順は群の中で効く
        List<ListGroup.Group> byName = build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.NAME, false), sn);
        eq("[a, c❓, e]", titles(byName.get(0)), "名前順（c❓ は並べ方に従う）");
        // 未分類が空なら出さない
        Proj.Snap all = snap(true, "pj p1 1 " + b64("全部"), "pa " + lid(1) + " p1", "pa " + lid(2) + " p1", "pa " + lid(3) + " p1", "pa " + lid(4) + " p1", "pa " + lid(5) + " p1", "pa " + lid(6) + " p1");
        eq("[全部(6)]", gnames(build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), all)), "全部入れれば未分類は出ない");
        // プロジェクトが 1 つも無い＝未分類だけ
        eq("[未分類(6)]", gnames(build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), snap(true))), "プロジェクトが無ければ未分類だけ");
        // 古いサーバー（proj を言わない）・snapshot なしは状態で見せる（選びは残す）
        eq("[要対応(1), 済み(5)]", gnames(build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), snap(false, "pj p1 1 " + b64("x")))),
                "proj を言わない受け口は状態で見せる");
        eq("[要対応(1), 済み(5)]", gnames(build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), null)), "写しなしも状態で見せる");
        ListGroup.View sel = new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, true);
        eq(ListGroup.STATE, sel.effective(true, false).group, "proj が無ければ状態");
        eq(ListGroup.MANUAL, sel.effective(true, true).group, "proj があれば選びのまま");
        eq(ListGroup.MANUAL, sel.group, "選びそのものは捨てない");
        ok(sel.effective(true, true).usesProj(), "プロジェクト別は割り当てを使う");
        ok(!sel.effective(true, false).usesProj(), "使えない時は使わない（pa が届いても描き直さない）");
        ok(!new ListGroup.View(ListGroup.AI, ListGroup.RECENT, true).usesProj(), "ほかの分け方は使わない");
        eq(ListGroup.MANUAL, sel.effective(true).group, "1 引数の effective は今まで通り（proj の判断はしない）");
        // 描き直しの印: 名前が替われば替わる・割り当てが替われば替わる
        String sig1 = ListGroup.signature(g2);
        Proj.Snap renamed = snap(true, "pj p2 2 " + b64("つむぎ"), "pj p1 1 " + b64("Wa-Ai 改"), "pj p3 3 " + b64("空"),
                "pa " + lid(1) + " p1", "pa " + lid(2) + " p2", "pa " + lid(3) + " p1", "pa " + lid(5) + " p1", "pa " + lid(6) + " p77");
        ok(!sig1.equals(ListGroup.signature(build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), renamed))), "改名で印が替わる");
        // 作業フォルダ別・既定の分け方は今のまま（proj を渡しても）
        eq(ListGroup.build(new ConvSections().arrange(it, new HashSet<Long>(), NOON, false), new ListGroup.View(ListGroup.STATE, ListGroup.RECENT, true), true,
                new java.util.HashMap<String, ListGroup.Meta>(), NOON).size(),
                ListGroup.build(new ConvSections().arrange(it, new HashSet<Long>(), NOON, false), new ListGroup.View(ListGroup.STATE, ListGroup.RECENT, true), true,
                        new java.util.HashMap<String, ListGroup.Meta>(), NOON, sn).size(), "状態の分け方は proj に影響されない");
        // どの AI の会話も入れた所に出る（種類ごとの分岐が無い）
        Proj.Snap kinds = snap(true, "pj p1 1 " + b64("全 AI"), "pa " + lid(1) + " p1", "pa " + lid(2) + " p1", "pa " + lid(3) + " p1");
        List<ListGroup.Group> kg = build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), kinds);
        String srcs = "";
        for (ListGroup.Row r : kg.get(0).rows) srcs += r.item.src + ",";
        ok(srcs.contains("claude") && srcs.contains("codex") && srcs.contains("gemini"), "Claude・Codex・Antigravity どれも同じに入る: " + srcs);
    }

    // ---- 64 本を越える一覧

    static void bigList() {
        eq(64, Conv.MAX_LIST_V4, "言わない接続の上限は今のまま（受け口の SESSIONS_MAX）");
        eq(300, Conv.MAX_LIST_PROJ, "proj の接続の上限は 300（PC 版と同じ・受け口が送る SESSIONS_MAX + PROJ_EXTRA_MAX = 264 に余裕）");
        StringBuilder b = new StringBuilder("sessions");
        for (int i = 0; i < Conv.MAX_LIST_PROJ; i++) b.append(' ').append(sess(i + 1, "t" + i, 1000 + i, "", i % 2 == 0 ? "claude" : "codex"));
        ok(Conv.sessions(b.toString(), true) != null, "proj の接続は 300 本まで読める");
        eq(300, Conv.sessions(b.toString(), true).size(), "300 本");
        eq(null, Conv.sessions(b.toString(), false), "proj を言わない接続の 300 本は一覧ごと捨てる（今まで通り）");
        eq(null, Conv.sessions(b.toString()), "1 引数は今まで通り");
        b.append(' ').append(sess(999, "over", 1, "", "claude"));
        eq(null, Conv.sessions(b.toString(), true), "301 本は捨てる");
        StringBuilder c = new StringBuilder("sessions");
        for (int i = 0; i < 64; i++) c.append(' ').append(sess(i + 1, "t" + i, 1000 + i, "", "claude"));
        eq(64, Conv.sessions(c.toString(), false).size(), "言わない接続は 64 本まで");
        // サーバーが送る 264 本（64 + 入れた 200）の一覧が全部群に出る
        StringBuilder b264 = new StringBuilder("sessions");
        for (int i = 0; i < 264; i++) b264.append(' ').append(sess(i + 1, "t" + i, 1000 + i, "", i % 2 == 0 ? "claude" : "codex"));
        List<Conv.Item> it = Conv.sessions(b264.toString(), true);
        Proj.State st = new Proj.State();
        st.apply(ev("projs begin 1"));
        st.apply(ev("pj p1 1 " + b64("大")));
        for (int i = 0; i < 200; i++) st.apply(ev("pa " + lid(i + 1) + " p1"));
        st.apply(ev("projs end 1"));
        List<ListGroup.Group> g = build(it, new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false), st.snap(true));
        eq("[大(200), 未分類(64)]", gnames(g), "264 本が群に分かれて全部出る");
        // retain は 264 本の一覧を全部残す
        st.retain(it);
        eq(200, st.assigned(), "一覧にある割り当ては残る");
    }

    // ---- can の語

    static void canWord() {
        Can.forget();
        Can.Row r = Can.parse("can " + lid(1) + " send,proj,sug");
        ok(r != null && r.has(Can.PROJ), "can の語 proj");
        ok(r.has(Can.SEND) && r.has(Can.SUG), "ほかの語も読む");
        eq("proj", Can.PROJ, "語");
        ok(!Can.parse("can " + lid(1) + " send").has(Can.PROJ), "言わなければ無い");
        // サーバーが proj を言う接続の一覧は 300 本まで＝can も覚える
        eq(Conv.MAX_LIST_PROJ, Can.MAX_LIDS, "can の覚えは proj の一覧の上限");
        for (int i = 0; i < Can.MAX_LIDS; i++) ok(Can.learnLine("can " + lid(i + 1) + " send,proj"), "覚える " + i);
        ok(!Can.learnLine("can " + lid(9999) + " send,proj"), "上限を越える新しい札は覚えない");
        Can.forget();
        // カードの判断（Conv.Item.can）: can が無いカードは印のまま・can があって proj が無いカードは不可
        List<Conv.Item> it = Conv.sessions("sessions " + sess(1, "x", 5, "", "claude") + " " + sess(2, "y", 5, "", "codex") + " " + sess(3, "z", 5, "o", "gemini"), true);
        ok(it.get(0).can(Can.PROJ), "can の行が来ていない札は今のまま（受け口の caps が決める）");
        Can.learnLine("can " + lid(1) + " send,proj");
        Can.learnLine("can " + lid(2) + " send");
        Can.learnLine("can " + lid(3) + " proj");
        ok(it.get(0).can(Can.PROJ), "proj のある札");
        ok(!it.get(1).can(Can.PROJ), "can があって proj の無い札（古い受け口）は不可＝灰色");
        ok(it.get(2).can(Can.PROJ), "閲覧のみの札（印 o）でも入れられる（種類・送れるかに依らない）");
        Can.forget();
    }

    // ---- Link: 行を受け手へ（caps に proj の接続だけ）

    // ---- 群の手での並べ替え（caps projo・proj <n> order <版> <id,…>）

    static void order() {
        eq("proj 5 order 12 a1,b2,c3", Proj.orderLine(5, 12, java.util.Arrays.asList("a1", "b2", "c3")), "order の行");
        eq("proj 1 order 0 a1", Proj.orderLine(1, 0, java.util.Arrays.asList("a1")), "1 つでも組む");
        eq(null, Proj.orderLine(0, 1, java.util.Arrays.asList("a1")), "番号 0");
        eq(null, Proj.orderLine(1, -1, java.util.Arrays.asList("a1")), "版が負");
        eq(null, Proj.orderLine(1, 1, new ArrayList<String>()), "空は送らない");
        eq(null, Proj.orderLine(1, 1, null), "null");
        eq(null, Proj.orderLine(1, 1, java.util.Arrays.asList("a1", "a1")), "重なりは送らない");
        eq(null, Proj.orderLine(1, 1, java.util.Arrays.asList("a1", "-")), "未分類の印は入れない");
        eq(null, Proj.orderLine(1, 1, java.util.Arrays.asList("a b")), "番号の字");
        List<String> many = new ArrayList<>();
        for (int i = 0; i <= Proj.PROJECTS_MAX; i++) many.add("p" + i);
        eq(null, Proj.orderLine(1, 1, many), "上限（100）を越えたら送らない");
        for (String line : new String[]{"proj 1 order 3 a1,b2", "proj 2 order 0 a1"}) ok(Proj.isOrderCommand(line), "門を通る形: " + line);
        for (String line : new String[]{"proj 1 order 3", "proj 1 order x a1", "proj 1 order 3 a1,a1", "proj 1 order 3 a1,,b2", "proj 1 order 3 a1,-", "proj x order 3 a1",
                "proj 1 order 3 a1 b2", "proj 1 order 1234567890123 a1", null, "proj 1 up a1"}) ok(!Proj.isOrderCommand(line), "門を通らない形: " + line);
        ok(!Proj.isCommand("proj 1 order 3 a1,b2"), "order は今の proj の門では通さない（projo の受け口だけ）");
        // 送る口: proj だけ・projo も要る
        final Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new Out.Bt() {
            public boolean up() {
                return false;
            }

            public boolean report(int id, byte[] data) {
                return false;
            }

            public void drop() {
            }
        }, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        String line = Proj.orderLine(1, 7, java.util.Arrays.asList("b2", "a1"));
        wifi.proj = true;
        ok(!o.canProjo(), "proj だけでは並べ替えは出せない");
        eq(Out.Res.DOWN, o.conv(line), "projo を言わない受け口へ order は送らない（知らない命令で切られる）");
        ok(wifi.sent.isEmpty(), "送りの列にも入らない");
        wifi.projo = true;
        ok(o.canProjo(), "caps に projo があれば真");
        eq(Out.Res.OK, o.conv(line), "projo を言う受け口へは送る");
        eq("[" + line + "]", wifi.sent.toString(), "行がそのまま届く");
        wifi.proj = false;
        ok(!o.canProjo(), "proj が無ければ projo も無い");
        eq(Out.Res.DOWN, o.conv(line), "proj が無ければ送らない");
        // 命令の控えと訳: ok は黙る・stale と bad は読み直し（projs get）＋短い知らせ・頼んでいない番号は無視
        Proj.Cmds cmds = new Proj.Cmds();
        String l1 = cmds.order(9, java.util.Arrays.asList("a1", "b2"));
        eq("proj 1 order 9 a1,b2", l1, "控えを付けて組む");
        Proj.Answer ok1 = cmds.answer(ev("projd 1 ok"));
        ok(ok1 != null && ok1.text == null && ok1.follow == null, "ok は黙って読み直さない");
        String l2 = cmds.order(9, java.util.Arrays.asList("b2", "a1"));
        Proj.Answer st = cmds.answer(ev("projd 2 stale 12"));
        ok(st != null && Proj.CMD_GET.equals(st.follow) && st.text != null && st.text.contains("読み直し"), "stale は読み直し＋知らせ");
        String l3 = cmds.order(9, java.util.Arrays.asList("b2", "a1"));
        Proj.Answer bad = cmds.answer(ev("projd 3 bad set"));
        ok(bad != null && Proj.CMD_GET.equals(bad.follow) && bad.text != null && !bad.text.equals(st.text), "bad も読み直し＋別の知らせ");
        eq(null, cmds.answer(ev("projd 99 ok")), "頼んでいない番号");
        ok(l2 != null && l3 != null, "組めた");
        eq(null, Proj.wordText("ok", "order"), "ok の訳は無い");
        ok(Proj.ORDER_OLD().contains("更新"), "projo を言わない受け口の訳");
        // 落とした直後の仮の見せ方（Snap.reordered）: ids の順・知らない id は捨てる・足りない物は後ろへ元の順で
        Proj.State rs = new Proj.State();
        feed(rs, "projs begin 3", "pj a1 0 " + b64("A"), "pj b2 1 " + b64("B"), "pj c3 2 " + b64("C"), "pa " + lid(1) + " b2", "projs end 3");
        Proj.Snap sn0 = rs.snap(true);
        eq("[a1:A, b2:B, c3:C]", names(sn0), "元の順");
        eq("[c3:C, a1:A, b2:B]", names(sn0.reordered(java.util.Arrays.asList("c3", "a1", "b2"))), "落とした順");
        eq("[c3:C, a1:A, b2:B]", names(sn0.reordered(java.util.Arrays.asList("c3", "zz", "c3"))), "知らない id・重なりは捨て、足りない物は後ろへ");
        eq("b2", sn0.reordered(java.util.Arrays.asList("c3", "a1", "b2")).projectOf(lid(1)), "割り当ては変わらない");
        eq(3L, sn0.reordered(java.util.Arrays.asList("c3")).ver, "版は今のまま");
        eq("[a1:A, b2:B, c3:C]", names(sn0.reordered(null)), "null は元のまま");
        // 動かす位置の決め（画面に依らない）
        int[] tops = {0, 100, 250, 300};
        int[] hs = {100, 150, 50, 80};
        eq(0, ProjOrder.target(tops, hs, 0, 0), "動かさなければそのまま");
        eq(0, ProjOrder.target(tops, hs, 0, 20), "少しだけでは変わらない");
        eq(1, ProjOrder.target(tops, hs, 0, 130), "中心が次の群の中心（175）を越えたら次");
        eq(3, ProjOrder.target(tops, hs, 0, 400), "下へ大きく動かせば最後の群の位置");
        eq(2, ProjOrder.target(tops, hs, 3, -100), "上へ越えれば前");
        eq(0, ProjOrder.target(tops, hs, 3, -1000), "上へ大きく動かせば先頭");
        eq(2, ProjOrder.target(tops, hs, 2, 0), "中ほど");
        int[] et = {0, 100, 200}, eh = {100, 100, 100};   // 同じ高さ（会話 0 件・畳んだ群）＝動きは端で止まる
        eq(0, ProjOrder.target(et, eh, 2, -200), "一番上まで引けば先頭");
        eq(2, ProjOrder.target(et, eh, 0, 200), "一番下まで引けば最後");
        eq("[b, a, c]", ProjOrder.move(java.util.Arrays.asList("a", "b", "c"), 0, 1).toString(), "下へ 1 つ");
        eq("[c, a, b]", ProjOrder.move(java.util.Arrays.asList("a", "b", "c"), 2, 0).toString(), "上へ 2 つ");
        eq("[a, b, c]", ProjOrder.move(java.util.Arrays.asList("a", "b", "c"), 1, 1).toString(), "同じ位置は変わらない");
        eq("[a, b, c]", ProjOrder.move(java.util.Arrays.asList("a", "b", "c"), 5, 0).toString(), "範囲外は変えない");
        eq(-120f, ProjOrder.shift(1, 0, 2, 120), "下へ動かすと間の群は上へずれる");
        eq(120f, ProjOrder.shift(1, 2, 0, 120), "上へ動かすと間の群は下へずれる");
        eq(0f, ProjOrder.shift(3, 0, 2, 120), "範囲の外は動かない");
    }

    // ---- ピン留め＝番号 pin の 1 つのプロジェクト

    static void pin() {
        String l1 = lid(1), l2 = lid(2), l3 = lid(3);
        // 命令の組み立てと門の形
        eq("proj 3 pin " + l1, Proj.pinLine(3, l1, true), "pin の行");
        eq("proj 4 unpin " + l1, Proj.pinLine(4, l1, false), "unpin の行");
        eq(null, Proj.pinLine(0, l1, true), "番号 0 は組まない");
        eq(null, Proj.pinLine(1, "local_bad", true), "形の違う会話は組まない");
        for (String line : new String[]{"proj 1 pin " + l1, "proj 2 unpin " + l2}) ok(Proj.isPinCommand(line), "pin の門を通る形: " + line);
        for (String line : new String[]{"proj 1 pin x", "proj 1 unpin", "proj 1 pin " + l1 + " extra", "proj 0 pin " + l1, "proj x pin " + l1,
                "proj 1 move " + l1 + " pin", null}) ok(!Proj.isPinCommand(line), "pin の門を通らない形: " + line);
        ok(!Proj.isCommand(Proj.pinLine(1, l1, true)), "pin は proj の門では通さない（projpin の受け口だけ）");
        ok(!Proj.isCommand(Proj.pinLine(1, l1, false)), "unpin も projpin の受け口だけ");

        // 送る口（caps に proj と projpin の両方が必要）
        final Tcp wifi = new Tcp();
        Out o = new Out(new Tcp(), wifi, new Out.Bt() {
            public boolean up() {
                return false;
            }

            public boolean report(int id, byte[] data) {
                return false;
            }

            public void drop() {
            }
        }, new Out.Runner() {
            public void run(Runnable r) {
                r.run();
            }
        }, new Out.Clock() {
            public long now() {
                return 0;
            }
        });
        o.setRoute(Out.Route.WIFI);
        String pLine = Proj.pinLine(1, l1, true), uLine = Proj.pinLine(2, l1, false);
        wifi.proj = true;
        ok(!o.canProjPin(), "proj だけでは projpin は使えない");
        eq(Out.Res.DOWN, o.conv(pLine), "projpin を言わない受け口へ pin は送らない");
        eq(Out.Res.DOWN, o.conv(uLine), "projpin を言わない受け口へ unpin は送らない");
        ok(wifi.sent.isEmpty(), "送りの列にも入らない");
        wifi.projPin = true;
        ok(o.canProjPin(), "caps に proj と projpin があれば真");
        eq(Out.Res.OK, o.conv(pLine), "pin を送る");
        eq(Out.Res.OK, o.conv(uLine), "unpin を送る");
        eq("[" + pLine + ", " + uLine + "]", wifi.sent.toString(), "行がそのまま届く");
        wifi.proj = false;
        ok(!o.canProjPin(), "proj が無ければ projpin も無い");
        eq(Out.Res.DOWN, o.conv(pLine), "proj が無ければ送らない");

        // 命令の控えと訳（ok は黙る・gone/limit/bad は訳）
        Proj.Cmds c = new Proj.Cmds();
        eq("proj 1 pin " + l1, c.pin(l1, true), "pin を控えて組む");
        eq("proj 2 unpin " + l1, c.pin(l1, false), "unpin を控えて組む");
        Proj.Answer ok1 = c.answer(ev("projd 1 ok pin"));
        ok(ok1 != null && ok1.text == null && "pin".equals(ok1.cmd.verb), "pin の ok は黙る");
        Proj.Answer bad2 = c.answer(ev("projd 2 bad"));
        ok(bad2 != null && Proj.BAD_SERVER().equals(bad2.text), "unpin の bad はサーバー非対応の訳（名前のせいにしない）");
        String p3 = c.pin(l2, true);
        Proj.Answer gone3 = c.answer(ev("projd " + p3.split(" ")[1] + " gone"));
        eq(Proj.wordText("gone"), gone3.text, "gone の訳");

        // 番号 pin の行が通り、いつも先頭に並び、移す先から除かれる
        Proj.Ev ePj = ev("pj pin 99 " + b64("ピン留め"));
        eq("pin", ePj.id, "pj で番号 pin が通る");
        Proj.Ev ePa = ev("pa " + l1 + " pin");
        eq("pin", ePa.id, "pa で番号 pin が通る");
        Proj.Ev ePjx = ev("pjx pin 8");
        eq("pin", ePjx.id, "pjx で番号 pin が通る");

        Proj.State st = new Proj.State();
        feed(st, "projs begin 5", "pj a1 -2 " + b64("仕事"), "pj b2 0 " + b64("個人"), "pj pin 99 " + b64("ピン留め"),
                "pa " + l1 + " pin", "pa " + l2 + " a1", "projs end 5");
        Proj.Snap sn = st.snap(true);
        eq("[pin:ピン留め, a1:仕事, b2:個人]", names(sn), "order が大きくても番号 pin はいつも一番上");
        eq("[a1, b2]", idsOf(sn.moveTargets()), "移す先には番号 pin を出さない");
        eq("[pin:ピン留め, b2:個人, a1:仕事]", names(sn.reordered(java.util.Arrays.asList("b2", "a1"))), "仮の並べ替えでも番号 pin はいつも一番上");
        eq("[pin:ピン留め, b2:個人, a1:仕事]", names(sn.reordered(java.util.Arrays.asList("b2", "a1", "pin"))), "pin を後ろへ渡しても一番上");
        ok(sn.isPinned(l1) && !sn.isPinned(l2), "サーバー側のピン判定");
        eq(new HashSet<>(java.util.Arrays.asList(l1)), sn.pinnedLids(), "サーバー側のピン集合");

        // 表示名: 日本語「ピン留め」・英語「Pinned」（proj.pinned_group）
        List<Conv.Item> it = items(sess(1, "一", NOON, "", "claude"), sess(2, "二", NOON - 1000, "r", "codex"));
        ListGroup.View manual = new ListGroup.View(ListGroup.MANUAL, ListGroup.RECENT, false);
        try {
            Msg.force(false);
            eq("ピン留め", Proj.displayName(sn.project("pin")), "日本語のピン留め群の名前");
            eq("[ピン留め(1), 仕事(1), 個人(0)]", gnames(build(it, manual, sn)), "日本語のプロジェクト別（pin が先頭）");
            Msg.force(true);
            eq("Pinned", Proj.displayName(sn.project("pin")), "英語のピン留め群の名前は Pin ではなく Pinned");
            eq("仕事", Proj.displayName(sn.project("a1")), "普通のプロジェクト名はそのまま");
            eq("[Pinned(1), 仕事(1), 個人(0)]", gnames(build(it, manual, sn)), "英語のプロジェクト別（Pinned が先頭）");
        } finally {
            Msg.force(false);
        }

        // ピン判定の 1 か所（projpin あり＝サーバー側・無し＝端末ごとの listPins）
        Offline.Pins local = Offline.Pins.EMPTY.toggle(l3, NOON);
        eq(new HashSet<>(java.util.Arrays.asList(l1)), Proj.pinnedLids(true, sn, local), "projpin ありはサーバー側だけ見る（端末の覚えは使わない）");
        ok(Proj.isPinned(true, sn, local, l1) && !Proj.isPinned(true, sn, local, l3), "projpin ありの単体判定");
        eq(new HashSet<>(java.util.Arrays.asList(l3)), Proj.pinnedLids(false, sn, local), "projpin 無しは端末の覚えを使う");
        ok(!Proj.isPinned(false, sn, local, l1) && Proj.isPinned(false, sn, local, l3), "projpin 無しの単体判定");

        // pjx pin で空になったピン留めの群が消える
        eq(Proj.Res.CHANGED, st.apply(ev("pjx pin 6")), "pjx pin で消える");
        Proj.Snap after = st.snap(true);
        eq(null, after.project("pin"), "pin が無い");
        ok(!after.isPinned(l1) && after.pinnedLids().isEmpty(), "pin の割り当ても消える");
    }

    static String idsOf(List<Proj.Project> ps) {
        List<String> out = new ArrayList<>();
        for (Proj.Project p : ps) out.add(p.id);
        return out.toString();
    }

    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 11);
        final String nonce = "0f0e0d0c0b0a09080706050403020100";
        final java.util.concurrent.LinkedBlockingQueue<String> fromPhone = new java.util.concurrent.LinkedBlockingQueue<>();
        final Pipe[] cur = {null};
        final StringBuilder part = new StringBuilder();
        final Pipe.Sink sink = new Pipe.Sink() {
            public boolean send(byte[] b) {
                synchronized (part) {
                    part.append(new String(b, StandardCharsets.UTF_8));
                    int i;
                    while ((i = part.indexOf("\n")) >= 0) {
                        fromPhone.add(part.substring(0, i));
                        part.delete(0, i + 1);
                    }
                }
                return true;
            }
        };
        final List<String> got = new ArrayList<>();
        final List<Integer> listLens = new ArrayList<>();
        Link link = new Link(new Link.Dialer() {
            public java.net.Socket raw() {
                cur[0] = new Pipe(sink);
                return cur[0];
            }

            public java.net.SocketAddress where() {
                return java.net.InetSocketAddress.createUnresolved("ble-side", 0);
            }

            public java.net.Socket secure(java.net.Socket s) {
                return s;
            }
        }, new Link.Creds() {
            public String dev() {
                return "x7pro";
            }

            public byte[] key() {
                return key;
            }
        }, new Link.Listener() {
            public void state(Link.State s) {
            }

            public void released() {
            }

            public void proj(Proj.Ev e) {
                synchronized (got) {
                    got.add(e.kind + "/" + e.ver + "/" + e.id + "/" + e.lid + "/" + e.name + "/" + e.word);
                }
            }

            public void convList(List<Conv.Item> items) {
                synchronized (got) {
                    listLens.add(items.size());
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        String pj1 = "pj a1 1 " + b64("Wa-Ai");
        StringBuilder w = new StringBuilder();
        // caps に proj が無い接続では使わない（一覧は 64 本まで）
        StringBuilder big = new StringBuilder("sessions");
        for (int i = 0; i < 100; i++) big.append(' ').append(sess(i + 1, "t", 1000 + i, "", "claude"));
        for (String body : new String[]{"ok 1", "caps wheelf conv", pj1, big.toString()}) w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        Thread.sleep(200);
        ok(!link.projOk() && !link.projoOk() && !link.projPinOk(), "caps に無ければ偽");
        synchronized (got) {
            eq("[]", got.toString(), "proj を言わない接続の行は使わない");
            eq("[]", listLens.toString(), "proj を言わない接続の 100 本の一覧は今まで通り捨てる");
        }
        w.setLength(0);
        for (String body : new String[]{"caps wheelf conv proj projo", "projs begin 4", pj1 + " ", "pj a1 1 " + b64("Wa-Ai"), "pa " + lid(1) + " a1", "projs end 4",
                "pj a2 2 " + b64("つむぎ") + " 5", "pjx a2 6", "pa " + lid(2) + " - 6", "projd 3 same a1", "pj bad", "pa local_x a1", big.toString()}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 8 && !listLens.isEmpty()) break;
            }
            Thread.sleep(10);
        }
        Thread.sleep(200);
        ok(link.projOk() && link.projoOk() && !link.projPinOk(), "caps の proj・projo（projpin はまだ偽）");
        // caps に projpin が来れば真になり、pin の行もそのまま届く
        w.setLength(0);
        for (String body : new String[]{"caps wheelf conv proj projo projpin", "pj pin 0 " + b64("ピン留め") + " 7", "pa " + lid(3) + " pin 7", "pjx pin 8"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 11 && link.projPinOk()) break;
            }
            Thread.sleep(10);
        }
        Thread.sleep(200);
        ok(link.projPinOk(), "caps の projpin");
        synchronized (got) {
            eq("[0/4/null/null/null/null, 2/-1/a1/null/Wa-Ai/null, 4/-1/a1/" + lid(1) + "/null/null, 1/4/null/null/null/null, 2/5/a2/null/つむぎ/null, "
                    + "3/6/a2/null/null/null, 4/6/null/" + lid(2) + "/null/null, 5/-1/a1/null/null/same, "
                    + "2/7/pin/null/ピン留め/null, 4/7/pin/" + lid(3) + "/null/null, 3/8/pin/null/null/null]", got.toString(), "行は受け手へ（形の違う行は読み飛ばす・pin も通る）");
            eq("[100]", listLens.toString(), "proj の接続は 64 本を越える一覧も読む");
        }
        // 署名の合わない行は接続ごと切る（受け手へは渡さない）
        cur[0].feed(("pa " + lid(5) + " a1 " + "0".repeat(64) + "\n").getBytes(StandardCharsets.UTF_8));
        Thread.sleep(300);
        synchronized (got) {
            eq(11, got.size(), "署名の合わない行は渡さない");
        }
        link.stop();
    }
}
