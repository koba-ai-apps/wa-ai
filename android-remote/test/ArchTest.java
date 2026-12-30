import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

import io.github.kobaaiapps.waai.core.Arch;
import io.github.kobaaiapps.waai.core.Can;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ConvSections;
import io.github.kobaaiapps.waai.core.ConvTabs;
import io.github.kobaaiapps.waai.core.Link;
import io.github.kobaaiapps.waai.core.ListGroup;
import io.github.kobaaiapps.waai.core.Offline;
import io.github.kobaaiapps.waai.core.Out;
import io.github.kobaaiapps.waai.core.Pipe;
import io.github.kobaaiapps.waai.core.Proj;
import io.github.kobaaiapps.waai.core.Proto;

/**
 * 行の読み（archs・ar・arx）・版（飛び・古い・同じ版・取り直しの間）・隠す（一覧・タブ・返事待ちのカード・
 * オフラインの件数・ピンに勝つ・今開いている会話だけ出す）・「アーカイブ」の群（元のプロジェクトごと・新しい順・一覧に無い会話・件数）・命令の組み立てと送る口の門（古いサーバーへは送らない）・
 * 訳の語・stale の聞き直し（確かめた時の版を付ける・件数は隠れた会話も数える）・can の語・Link の受け渡し・画面のつなぎ（ソースの読み）。
 * 仕様の正は pc-remote/README.md の「会話のアーカイブ」。javac と java だけ。
 */
public class ArchTest {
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

    static final long NOON = java.time.ZonedDateTime.of(2026, 12, 20, 12, 0, 0, 0, java.time.ZoneId.of("Asia/Tokyo")).toInstant().toEpochMilli();
    static final long MIN = 60_000;

    static String sess(int i, String title, long last, String flags, String rid, String src) {
        return lid(i) + "," + b64(title) + "," + last + "," + (flags.isEmpty() ? "-" : flags) + "," + rid + "," + src;
    }

    static List<Conv.Item> items(String... rows) {
        List<Conv.Item> it = Conv.sessions("sessions " + String.join(" ", rows));
        ok(it != null && it.size() == rows.length, "一覧の行が読める");
        return it;
    }

    static Set<String> set(String... a) {
        return new HashSet<>(Arrays.asList(a));
    }

    static String lids(List<Conv.Item> l) {
        StringBuilder b = new StringBuilder();
        for (Conv.Item it : l) b.append(it.lid.substring(6, 14).replaceFirst("^0+", "")).append(' ');
        return b.toString().trim();
    }

    static Arch.Ev ev(String body) {
        Arch.Ev e = Arch.parse(body);
        ok(e != null, "読める: " + body);
        return e;
    }

    static String ar(int i, String proj, long at, String title) {
        return "ar " + lid(i) + " " + (proj == null ? "-" : b64(proj)) + " " + at + " " + (title == null ? "-" : b64(title));
    }

    public static void main(String[] a) throws Exception {
        String root = a.length > 0 ? a[0] : "..";   // test.sh がリポジトリの根（android-remote の親）を渡す
        lines();
        state();
        snapOrder();
        hiding();
        tabs();
        groups();
        commands();
        gate();
        answers();
        staleAsk();
        canWord();
        link();
        wiring(root);
        System.out.println("ArchTest OK (" + n + " checks)");
    }

    // ---- 行の読み

    static void lines() {
        ok(Arch.isLine("archs begin 3") && Arch.isLine("ar x") && Arch.isLine("arx x"), "頭だけで見分ける");
        ok(!Arch.isLine("pa x a1") && !Arch.isLine("arch 1") && !Arch.isLine("archive") && !Arch.isLine(null), "ほかの行ではない");
        Arch.Ev e = ev("archs begin 7");
        eq(Arch.Ev.BEGIN, e.kind, "begin");
        eq(7L, e.ver, "begin の版");
        e = ev("archs end 7");
        eq(Arch.Ev.END, e.kind, "end");
        e = ev(ar(1, "つむぎ", 1234567890123L, "朝の会話"));
        eq(Arch.Ev.AR, e.kind, "ar");
        eq(-1L, e.ver, "全部の中の行は版なし");
        eq(lid(1), e.lid, "lid");
        eq("つむぎ", e.proj, "元のプロジェクト名");
        eq("朝の会話", e.title, "会話の名前");
        eq(1234567890123L, e.at, "at");
        e = ev(ar(2, null, 5, null) + " 9");
        eq(9L, e.ver, "差の行の版");
        eq(null, e.proj, "元のプロジェクトが無ければ - ＝ null");
        eq(null, e.title, "会話の名前が無ければ - ＝ null");
        e = ev("arx " + lid(3) + " 12");
        eq(Arch.Ev.ARX, e.kind, "arx");
        eq(12L, e.ver, "arx の版");
        e = ev("arx " + lid(3));
        eq(-1L, e.ver, "arx の版なし");
        // 形の外・範囲外は読み飛ばす
        for (String bad : new String[]{"archs begin", "archs begin x", "archs mid 3", "archs begin 1 2", "archs begin 1234567890123456",
                "ar", "ar " + lid(1), "ar local_x - 5 -", "ar " + lid(1) + " !!! 5 -", "ar " + lid(1) + " - x -", "ar " + lid(1) + " - 5 !!!",
                "ar " + lid(1) + " - 5 - x", "ar " + lid(1) + " - 5 - 1 2", "ar " + lid(1) + " - -5 -", "arx", "arx local_x", "arx " + lid(1) + " x", "arx " + lid(1) + " 1 2",
                "foo bar"}) {
            eq(null, Arch.parse(bad), "形の外: " + bad);
        }
        eq(null, Arch.parse(null), "null");
        // 名前は掃除する（制御の字・長さ）・掃除で空になる物は無し
        e = ev("ar " + lid(1) + " " + b64("a\u0007b") + " 5 " + b64("\u0007"));
        eq("ab", e.proj, "制御の字は除く");
        eq(null, e.title, "掃除で空なら無し");
        StringBuilder longName = new StringBuilder();
        for (int i = 0; i < 60; i++) longName.append('あ');
        e = ev("ar " + lid(1) + " " + b64(longName.toString()) + " 5 " + b64(longName.toString()));
        eq(40, e.proj.codePointCount(0, e.proj.length()), "元のプロジェクト名は 40 字まで");
        eq(Arch.TITLE_MAX, e.title.codePointCount(0, e.title.length()), "会話の名前は 40 字まで");
    }

    // ---- 版・全部と差

    static Arch.State full(long ver, String... arLines) {
        Arch.State st = new Arch.State();
        eq(Arch.Res.NONE, st.apply(ev("archs begin " + ver)), "begin");
        for (String l : arLines) eq(Arch.Res.NONE, st.apply(ev(l)), "全部の途中は黙る");
        eq(Arch.Res.CHANGED, st.apply(ev("archs end " + ver)), "end で入れ替わる");
        return st;
    }

    static void state() {
        Arch.State st = new Arch.State();
        ok(!st.ready(), "最初は全部を受けていない");
        eq(Arch.Res.NONE, st.apply(null), "null は何もしない");
        eq(Arch.Res.NONE, st.apply(ev("archs end 1")), "begin の無い end は読み飛ばす");
        eq(Arch.Res.NONE, st.apply(ev(ar(1, "A", 10, "x"))), "版のない ar は全部の途中でなければ読み飛ばす");
        // 全部（途中は見せない）
        st = new Arch.State();
        st.apply(ev("archs begin 4"));
        st.apply(ev(ar(1, "A", 10, "x")));
        eq(0, st.snap(true).size(), "end までは見せない");
        st.apply(ev("archs end 4"));
        eq(1, st.snap(true).size(), "end で見える");
        eq(4L, st.ver(), "版");
        ok(st.ready(), "全部を受けた");
        // 差: 同じ版・版 +1・古い・先へ飛ぶ
        int rev = st.rev();
        eq(Arch.Res.CHANGED, st.apply(ev(ar(2, "B", 20, "y") + " 4")), "同じ版は当てはめる");
        eq(Arch.Res.CHANGED, st.apply(ev(ar(3, null, 30, null) + " 5")), "版 +1 は当てはめる");
        eq(5L, st.ver(), "版が進む");
        eq(3, st.snap(true).size(), "3 本");
        ok(st.rev() > rev, "描き直しの印が上がる");
        eq(Arch.Res.NONE, st.apply(ev(ar(9, "Z", 90, "z") + " 3")), "古い版は読み飛ばす");
        eq(3, st.snap(true).size(), "古い行は入らない");
        eq(Arch.Res.CHANGED, st.apply(ev("arx " + lid(2) + " 5")), "arx は外す");
        eq(2, st.snap(true).size(), "2 本");
        eq(Arch.Res.NONE, st.apply(ev("arx " + lid(2) + " 5")), "もう無い物の arx は変わらない");
        eq(Arch.Res.NONE, st.apply(ev("arx " + lid(77) + " 6")), "無い会話の arx は変わらない（版は進む）");
        eq(6L, st.ver(), "変わらなくても版は進む（飛びと見ない）");
        // ar は置き換え
        eq(Arch.Res.CHANGED, st.apply(ev(ar(1, "A2", 11, "x2") + " 7")), "置き換え");
        eq("A2", st.snap(true).items.get(lid(1)).proj, "元のプロジェクトも置き換わる");
        eq("x2", st.snap(true).items.get(lid(1)).title, "名前も置き換わる");
        eq(2, st.snap(true).size(), "本数は増えない");
        // 先へ飛んだら取り直し（答えが来るまで版つきは読み飛ばす・END で今の全部に差し替わる）
        eq(Arch.Res.RESYNC, st.apply(ev(ar(5, "E", 50, "e") + " 20")), "版が飛んだら取り直す");
        eq(Arch.Res.NONE, st.apply(ev(ar(6, "F", 60, "f") + " 21")), "取り直しの答えを待つ間は読み飛ばす（もう一度頼まない）");
        eq(2, st.snap(true).size(), "飛んだ行は入らない");
        st.apply(ev("archs begin 22"));
        st.apply(ev(ar(8, "H", 80, "h")));
        st.apply(ev("archs end 22"));
        eq(1, st.snap(true).size(), "全部で差し替わる");
        eq(22L, st.ver(), "版");
        eq(Arch.Res.CHANGED, st.apply(ev(ar(9, "I", 90, "i") + " 23")), "取り直した後はまた差を読む");
        // 取り直しを頼めなかった（giveUpGet）→ 次の飛びでまた RESYNC
        eq(Arch.Res.RESYNC, st.apply(ev(ar(10, "J", 100, "j") + " 99")), "飛び");
        st.giveUpGet();
        eq(Arch.Res.RESYNC, st.apply(ev(ar(10, "J", 100, "j") + " 100")), "頼めなかったら次の行でまた取り直す");
        // 全部を受ける前の版つきの行は取り直す
        Arch.State fresh = new Arch.State();
        eq(Arch.Res.RESYNC, fresh.apply(ev("arx " + lid(1) + " 3")), "全部を受ける前の差は取り直す");
        // clear
        st.clear();
        ok(!st.ready(), "忘れる");
        eq(0, st.snap(true).size(), "空");
        // 上限（5000）
        Arch.State big = new Arch.State();
        big.apply(ev("archs begin 1"));
        for (int i = 1; i <= 5002; i++) big.apply(ev(ar(i, null, i, null)));
        big.apply(ev("archs end 1"));
        eq(Arch.MAX, big.size(), "全部の中の行も上限で止める");
        eq(Arch.Res.NONE, big.apply(ev(ar(9999, null, 5, null) + " 1")), "上限の外の新しい会話は入れない");
        eq(Arch.Res.CHANGED, big.apply(ev(ar(1, "X", 5, null) + " 1")), "あるものの置き換えはできる");
    }

    static void snapOrder() {
        Arch.State st = full(2, ar(1, "A", 10, "古い"), ar(2, "B", 30, "新しい"), ar(3, null, 20, null), ar(4, "A", 20, null));
        Arch.Snap s = st.snap(true);
        eq("[" + lid(2) + ", " + lid(3) + ", " + lid(4) + ", " + lid(1) + "]", new ArrayList<>(s.items.keySet()).toString(), "新しくアーカイブした順（同じ時刻は番号順）");
        ok(s.has(lid(1)) && !s.has(lid(9)) && !s.has(null), "has");
        eq(4, s.lids().size(), "隠す番号");
        Arch.Snap off = st.snap(false);
        eq(0, off.lids().size(), "受け口が arch を言わなければ何も隠さない");
        eq(0, off.size(), "言わなければ 0 件");
        ok(!off.has(lid(1)), "言わなければ has は偽");
        Arch.Snap again = st.snap(true);
        ok(st.snap(true) == again, "変わらなければ同じ写し");
        ok(!Arch.Snap.NONE_YET.can, "まだ何も無い");
    }

    // ---- 隠す

    static void hiding() {
        // 1=動いている(r) 2=オフライン 3=ピン留めのオフライン 4=返事待ち(rid 5)・動いている
        List<Conv.Item> it = items(sess(1, "a", NOON, "r", "-", "claude"), sess(2, "b", NOON - 5, "", "-", "codex"),
                sess(3, "c", NOON - 6, "", "-", "claude"), sess(4, "d", NOON - 7, "r", "5", "claude"));
        eq("1 2 3 4", lids(Offline.filter(it, true, null, null).shown), "（元の動き）オフラインを表示なら全部");
        // アーカイブした会話は、オフラインを表示していても隠す
        Offline.Result r = Offline.filter(it, true, null, null, set(lid(1), lid(3)));
        eq("2 4", lids(r.shown), "オフラインを表示でもアーカイブは隠す");
        eq(0, r.hidden, "隠した数にアーカイブは入れない");
        // ピンに勝つ（ピンは残る＝戻すと出る）
        r = Offline.filter(it, false, set(lid(3)), null, set(lid(3)));
        eq("1 4", lids(r.shown), "ピン留めしてもアーカイブが勝つ");
        eq(1, r.hidden, "オフラインの 2 だけ数える");
        r = Offline.filter(it, false, set(lid(3)), null, null);
        eq("1 3 4", lids(r.shown), "アーカイブしていなければピンで出る（ピンは残っている）");
        r = Offline.filter(it, false, set(lid(3)), null, new HashSet<String>());
        eq("1 3 4", lids(r.shown), "空の集まりは何も隠さない");
        // オフラインの件数: アーカイブしたオフラインは数えない
        r = Offline.filter(it, false, null, null, set(lid(2)));
        eq("1 4", lids(r.shown), "アーカイブしたオフライン");
        eq(1, r.hidden, "オフラインの件数から外れる（3 だけ）");
        // 今開いている会話は、開いている間だけ出す
        r = Offline.filter(it, false, null, lid(1), set(lid(1)));
        eq("1 4", lids(r.shown), "開いている会話は出す");
        r = Offline.filter(it, false, null, null, set(lid(1)));
        eq("4", lids(r.shown), "離れたら隠れる（一覧では開いている会話が無い）");
        eq("", Offline.openLid(true, lid(1)) == null ? "" : "x", "一覧の間は開いている会話なし");
        // 返事待ち（カードの番号）
        eq("[]", Offline.hiddenRids(it, true, null, null).toString(), "（元の動き）表示なら無し");
        eq("[5]", Offline.hiddenRids(it, true, null, null, set(lid(4))).toString(), "アーカイブした会話の札は外す（オフラインを表示でも）");
        eq("[]", Offline.hiddenRids(it, false, null, lid(4), set(lid(4))).toString(), "開いている会話の札は外さない");
        eq("[5]", Offline.hiddenRids(it, false, set(lid(4)), null, set(lid(4))).toString(), "ピン留めでもアーカイブが勝つ");
        eq("[]", Offline.hiddenRids(it, false, null, null, set(lid(1))).toString(), "札の無い会話は数えない");
        // 要対応の数・返事待ちは外れる（ConvTabs と同じ決め）
        eq("1 2 3 4", lids(Offline.filter(it, true, null, null, null).shown), "null は何も隠さない");
    }

    // ---- タブ

    static void tabs() {
        Proj.State ps = new Proj.State();
        for (String l : new String[]{"projs begin 1", "pj a1 1 " + b64("つむぎ"), "pa " + lid(1) + " a1", "pa " + lid(2) + " a1", "pa " + lid(3) + " a1", "projs end 1"}) ps.apply(Proj.parse(l));
        Proj.Snap sn = ps.snap(true);
        List<Conv.Item> it = items(sess(1, "a", NOON - 1, "r", "-", "claude"), sess(2, "b", NOON - 2, "r", "-", "claude"), sess(3, "c", NOON - 3, "r", "-", "codex"));
        Map<String, List<ListGroup.Row>> m = ConvTabs.projects(it, null, new HashSet<Long>(), false, null, null, new ConvSections(), ListGroup.RECENT, false, null, NOON, sn, null);
        eq(3, m.get("a1").size(), "（元の動き）3 本");
        m = ConvTabs.projects(it, null, new HashSet<Long>(), false, null, null, new ConvSections(), ListGroup.RECENT, false, null, NOON, sn, set(lid(2)));
        eq(2, m.get("a1").size(), "アーカイブした会話はタブから外れる");
        m = ConvTabs.projects(it, null, new HashSet<Long>(), false, null, lid(2), new ConvSections(), ListGroup.RECENT, false, null, NOON, sn, set(lid(2)));
        eq(3, m.get("a1").size(), "今開いている会話は出す（離れたら隠れる）");
        // 古い呼び方（アーカイブの引数なし）は今まで通り
        m = ConvTabs.projects(it, null, new HashSet<Long>(), false, null, null, new ConvSections(), ListGroup.RECENT, false, null, NOON, sn);
        eq(3, m.get("a1").size(), "古い呼び方は隠さない");
        // countOf: 一覧で隠れた会話も数える・版を持つ
        eq(3, sn.countOf("a1"), "プロジェクトの会話の数");
        eq(0, sn.countOf("zz"), "無いプロジェクトは 0");
        eq(0, sn.countOf(null), "null は 0");
        eq(1L, sn.ver, "写しは版を持つ");
        eq(-1L, Proj.Snap.NONE_YET.ver, "まだ受けていなければ -1");
    }

    // ---- 「アーカイブ」の群

    static void groups() {
        Arch.State st = full(3, ar(1, "つむぎ", 100, "一覧に無い"), ar(2, "TSUMUGI", 300, null), ar(3, null, 200, "無し"), ar(4, "別", 400, null), ar(5, "つむぎ", 50, null), ar(6, " tsumugi ", 150, null));
        List<Conv.Item> it = items(sess(2, "一覧の名前", NOON, "", "-", "codex"), sess(4, "別の会話", NOON - 9, "r", "-", "claude"), sess(9, "アーカイブでない", NOON, "r", "-", "claude"));
        List<Arch.Sub> g = Arch.groups(st.snap(true), it);
        eq(4, g.size(), "元のプロジェクトごと（大文字小文字・前後の空白は区別しない＝TSUMUGI と tsumugi は 1 つ）");
        // つむぎ（1・5）／TSUMUGI（2・6）／未分類（3）／別（4）
        eq("別", g.get(0).label(), "新しくアーカイブした小見出しが先（400）");
        eq("TSUMUGI", g.get(1).label(), "次（300・見出しの字は新しい方）");
        eq(2, g.get(1).lines.size(), "大文字小文字違いは 1 つの小見出し");
        eq(lid(6), g.get(1).lines.get(1).lid, "その中も新しい順");
        eq(Proj.NONE_NAME(), g.get(2).label(), "元のプロジェクトが無い会話は未分類（200）");
        eq(null, g.get(2).name, "未分類は名前 null＝まとめて戻すは「-」");
        eq("つむぎ", g.get(3).label(), "最後（100）");
        eq(2, g.get(3).lines.size(), "つむぎは 2 本");
        eq(lid(1), g.get(3).lines.get(0).lid, "小見出しの中も新しい順");
        eq(lid(5), g.get(3).lines.get(1).lid, "古い方が後");
        eq(6, Arch.count(g), "件数");
        // 一覧にある会話はその会話・無い会話はサーバーの名前
        Arch.Line l2 = g.get(1).lines.get(0);
        ok(l2.openable() && l2.item != null, "一覧に出ている会話は開ける");
        eq("一覧の名前", l2.title, "一覧の行の名前を使う");
        Arch.Line l1 = g.get(3).lines.get(0);
        ok(!l1.openable() && l1.item == null, "一覧に無い会話は開けない（灰色）");
        eq("一覧に無い", l1.title, "受け口の名前で出す");
        eq("（名前なし）", g.get(3).lines.get(1).title, "名前が無ければ（名前なし）");
        eq(100L, l1.at, "at");
        // 「オフラインを隠す」を効かせない（4 はオフラインではないが 2 はオフライン＝出る）
        ok(!g.get(1).lines.isEmpty(), "オフラインの会話も群には出る");
        // 隠した会話は群に出し、一覧のほかの会話は出さない
        for (Arch.Sub sb : g) for (Arch.Line ln : sb.lines) ok(!ln.lid.equals(lid(9)), "アーカイブでない会話は群に出ない");
        eq(0, Arch.groups(st.snap(false), it).size(), "受け口が arch を言わなければ群は無い");
        eq(0, Arch.groups(null, it).size(), "null");
        eq(0, Arch.groups(new Arch.State().snap(true), it).size(), "アーカイブが無ければ群は無い");
        eq(6, Arch.count(Arch.groups(st.snap(true), null)), "一覧が無くても（全部が受け口の名前の行）");
    }

    // ---- 命令の組み立てと送る口の門

    static void commands() {
        eq("proj 3 arch " + lid(1), Proj.archLine(3, "arch", lid(1)), "arch");
        eq("proj 3 unarch " + lid(1), Proj.archLine(3, "unarch", lid(1)), "unarch");
        eq(null, Proj.archLine(0, "arch", lid(1)), "番号 0");
        eq(null, Proj.archLine(3, "arch", "x"), "形の外の会話");
        eq(null, Proj.archLine(3, "del", lid(1)), "別の動詞");
        eq("proj 4 unarchp " + b64("つむぎ"), Proj.unarchpLine(4, "つむぎ"), "unarchp");
        eq("proj 4 unarchp -", Proj.unarchpLine(4, null), "元のプロジェクトが無い会話");
        eq(null, Proj.unarchpLine(4, "   "), "空の名前は送らない");
        eq(null, Proj.unarchpLine(0, "a"), "番号 0");
        eq("proj 5 delall a1 12", Proj.delallLine(5, "a1", 12), "delall");
        eq(null, Proj.delallLine(5, "a1", -1), "版が無い");
        eq(null, Proj.delallLine(5, "a b", 1), "形の外のプロジェクト");
        eq(null, Proj.delallLine(5, null, 1), "プロジェクトが無い");
        eq(null, Proj.delallLine(0, "a1", 1), "番号 0");
        ok(Proj.isArchCommand("proj 1 arch " + lid(1)) && Proj.isArchCommand("proj 1 unarch " + lid(1)) && Proj.isArchCommand("proj 1 unarchp -")
                && Proj.isArchCommand("proj 1 unarchp " + b64("x")) && Proj.isArchCommand("proj 1 delall a1 3"), "アーカイブの命令");
        for (String bad : new String[]{"proj 1 arch", "proj 1 arch x", "proj 1 arch " + lid(1) + " x", "proj 1 unarchp", "proj 1 unarchp a b", "proj 1 delall a1", "proj 1 delall a1 x",
                "proj 1 delall a1 1234567890123", "proj 1 delall a b 3", "proj x arch " + lid(1), "proj 1 del a1", "proj 1", "arch 1", null}) {
            ok(!Proj.isArchCommand(bad), "命令ではない: " + bad);
        }
        ok(!Proj.isCommand("proj 1 arch " + lid(1)), "proj の命令の門には通さない（arch の門だけが通す）");
        ok(!Proj.isCommand("proj 1 delall a1 3"), "delall も同じ");
        Proj.Cmds c = new Proj.Cmds();
        eq("proj 1 arch " + lid(1), c.archive(lid(1)), "控えつきの arch");
        eq("proj 2 unarch " + lid(1), c.unarchive(lid(1)), "unarch");
        eq("proj 3 unarchp -", c.unarchiveProject(null), "unarchp -");
        eq("proj 4 unarchp " + b64("つむぎ"), c.unarchiveProject("つむぎ"), "unarchp");
        eq("proj 5 delall a1 7", c.deleteAll("a1", 7), "delall");
        eq(null, c.deleteAll("a1", -1), "版が無ければ送らない（控えにも入れない）");
        eq(5, c.size(), "控えは送った 5 本だけ");
    }

    static class Tcp implements Out.Tcp {
        final List<String> sent = new ArrayList<>();
        boolean arch, proj;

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

        public boolean arch() {
            return arch;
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
        wifi.proj = true;   // 古いサーバー: proj は言うが arch は言わない
        ok(!o.canArch(), "caps に arch が無ければ偽");
        eq(Out.Res.DOWN, o.conv(Arch.CMD_ON), "arch の無い受け口へ arch 1 は送らない（送ると接続が切れる）");
        eq(Out.Res.DOWN, o.conv(Proj.archLine(1, "arch", lid(1))), "arch の無い受け口へ命令は送らない");
        eq(Out.Res.DOWN, o.conv(Proj.delallLine(2, "a1", 3)), "delall も");
        eq(Out.Res.DOWN, o.conv(Proj.unarchpLine(3, null)), "unarchp も");
        ok(wifi.sent.isEmpty(), "送りの列にも入らない");
        wifi.arch = true;
        ok(o.canArch(), "caps に arch があれば真");
        eq(Out.Res.OK, o.conv(Arch.CMD_ON), "arch 1");
        eq(Out.Res.OK, o.conv(Proj.archLine(1, "arch", lid(1))), "arch");
        eq(Out.Res.OK, o.conv(Proj.archLine(2, "unarch", lid(1))), "unarch");
        eq(Out.Res.OK, o.conv(Proj.unarchpLine(3, "つむぎ")), "unarchp");
        eq(Out.Res.OK, o.conv(Proj.delallLine(4, "a1", 5)), "delall");
        eq("[arch 1, proj 1 arch " + lid(1) + ", proj 2 unarch " + lid(1) + ", proj 3 unarchp " + b64("つむぎ") + ", proj 4 delall a1 5]", wifi.sent.toString(), "行がそのまま届く");
        int before = wifi.sent.size();
        eq(Out.Res.DOWN, o.conv("arch 0"), "arch 0 は電話から言わない");
        eq(Out.Res.DOWN, o.conv("arch 2"), "形の外");
        eq(Out.Res.DOWN, o.conv("proj 1 delall a1"), "版の無い delall は送らない（受け口は形の外を接続ごと断る）");
        eq(Out.Res.DOWN, o.conv("proj 1 arch x"), "形の外の会話");
        eq(Out.Res.DOWN, o.conv("proj 1 unarchp"), "名前の無い unarchp");
        eq(before, wifi.sent.size(), "送っていない");
        // arch だけのサーバー（proj を言わない）でもアーカイブの命令は送れ、proj の命令は送らない
        wifi.proj = false;
        eq(Out.Res.OK, o.conv(Proj.archLine(9, "arch", lid(2))), "proj を言わなくても arch は送れる");
        eq(Out.Res.DOWN, o.conv(Proj.newLine(9, "x", null)), "proj の命令は proj の受け口だけ");
    }

    // ---- 訳

    static void answers() {
        eq("アーカイブしました", Arch.wordText("ok", "arch"), "arch の成功は短く知らせる（一覧から消える＝行き先が見えないため）");
        eq("アーカイブから戻しました", Arch.wordText("ok", "unarch"), "unarch");
        eq("まとめて戻しました", Arch.wordText("ok", "unarchp"), "unarchp");
        ok(Arch.wordText("ok", "delall").contains("アーカイブ"), "delall");
        ok(Arch.wordText("gone", "arch").contains("会話"), "gone（会話）");
        ok(Arch.wordText("gone", "delall").contains("プロジェクト"), "gone（プロジェクト）");
        ok(Arch.wordText("limit", "arch").contains("5000"), "limit は上限を言う");
        ok(Arch.wordText("stale", "delall").contains("変わりました"), "stale");
        for (String w : new String[]{"bad", "other", null}) ok(Arch.wordText(w, "arch") != null && !Arch.wordText(w, "arch").isEmpty(), "語の訳: " + w);
        eq(Arch.wordText("limit", "arch"), Proj.wordText("limit", "arch"), "Proj の訳の口から引ける（アーカイブの動詞）");
        ok(Proj.wordText("limit", "new").contains("100"), "（元の動き）プロジェクトの limit は 100");
        eq(null, Proj.wordText("ok"), "（元の動き）成功は黙る");
        ok(Arch.isVerb("arch") && Arch.isVerb("unarch") && Arch.isVerb("unarchp") && Arch.isVerb("delall") && !Arch.isVerb("del") && !Arch.isVerb(null), "動詞");
        // サーバーの訳が控えの命令と結びつく
        Proj.Cmds c = new Proj.Cmds();
        c.archive(lid(1));
        Proj.Answer ans = c.answer(Proj.parse("projd 1 ok"));
        ok(ans != null, "控えと結ぶ");
        eq("arch", ans.cmd.verb, "動詞");
        eq("アーカイブしました", ans.text, "成功の言葉");
        c.deleteAll("a1", 3);
        ans = c.answer(Proj.parse("projd 2 limit"));
        ok(ans.text.contains("5000"), "limit");
        eq(null, c.answer(Proj.parse("projd 2 limit")), "同じ番号はもう無い");
        eq(null, c.answer(Proj.parse("projd 9 ok")), "頼んでいない番号");
    }

    // ---- stale: 確かめた時の版を付ける・件数を数え直して聞き直す

    static void staleAsk() {
        Proj.State ps = new Proj.State();
        for (String l : new String[]{"projs begin 5", "pj a1 1 " + b64("つむぎ"), "pa " + lid(1) + " a1", "pa " + lid(2) + " a1", "projs end 5"}) ps.apply(Proj.parse(l));
        Proj.Snap first = ps.snap(true);
        eq(2, first.countOf("a1"), "確かめた時の件数");
        eq(5L, first.ver, "確かめた時の版");
        eq("プロジェクト『つむぎ』を削除し、会話 2 件をアーカイブします。会話はアーカイブから元のプロジェクトへ戻せます", Arch.delAllMessage("つむぎ", 2), "確かめの文（件数つき）");
        Proj.Cmds c = new Proj.Cmds();
        String line = c.deleteAll("a1", first.ver);
        eq("proj 1 delall a1 5", line, "確かめた時の版を付けて送る");
        // 確かめた後に別の端末が会話を足した＝版が進む（画面が開いている間に snap が変わっても、送る版は確かめた時のまま）
        ps.apply(Proj.parse("pa " + lid(3) + " a1 6"));
        Proj.Snap now = ps.snap(true);
        eq(3, now.countOf("a1"), "今は 3 件");
        eq(6L, now.ver, "今の版");
        eq("proj 2 delall a1 5", c.deleteAll("a1", first.ver), "古い版のまま送れば、受け口が stale で断る");
        Proj.Answer ans = c.answer(Proj.parse("projd 2 stale"));
        eq("delall", ans.cmd.verb, "stale は delall の訳");
        eq("stale", ans.word, "語");
        eq("a1", ans.cmd.id, "画面が出し直すプロジェクト");
        eq(null, ans.follow, "続けて送る行は無い");
        // 聞き直し: 件数を数え直し、今の版を付ける
        eq("プロジェクト『つむぎ』を削除し、会話 3 件をアーカイブします。会話はアーカイブから元のプロジェクトへ戻せます", Arch.delAllMessage("つむぎ", now.countOf(ans.cmd.id)), "数え直した件数");
        eq("proj 3 delall a1 6", c.deleteAll("a1", now.ver), "今の版で送り直す");
        ok(Proj.isArchCommand("proj 3 delall a1 6"), "門を通る形");
        // 版を持たない（全部を受けていない）時は送らない
        eq(null, c.deleteAll("a1", Proj.Snap.NONE_YET.ver), "全部を受けていなければ送らない");
        ok(Arch.NOT_READY().length() > 0, "訳がある");
        // 隠れている会話（一覧に出ていない・オフライン）も数える＝割り当ての全部
        ps.apply(Proj.parse("pj a2 2 " + b64("空") + " 7"));
        eq(0, ps.snap(true).countOf("a2"), "会話が 0 本のプロジェクトは 0（画面は「会話をアーカイブ」を出さない）");
    }

    // ---- can の語

    static void canWord() {
        Can.forget();
        List<Conv.Item> it = items(sess(1, "a", NOON, "r", "-", "claude"), sess(2, "b", NOON, "r", "-", "codex"), sess(3, "c", NOON, "o", "-", "claude"));
        Can.learnLine("can " + lid(1) + " send,arch");
        Can.learnLine("can " + lid(2) + " send");
        Can.learnLine("can " + lid(3) + " arch,proj");
        ok(it.get(0).can(Can.ARCH), "arch のある札");
        ok(!it.get(1).can(Can.ARCH), "can があって arch の無い札は不可＝灰色");
        ok(it.get(2).can(Can.ARCH), "閲覧のみの札（印 o）でも（種類・送れるかに依らない）");
        Can.forget();
        ok(it.get(1).can(Can.ARCH), "can が無い札は今のまま（印だけで決める）");
        eq("arch", Can.ARCH, "語");
    }

    // ---- Link: 行を受け手へ（caps に arch の接続だけ）

    static void link() throws Exception {
        final byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) (i + 13);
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
        final List<String> projGot = new ArrayList<>();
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

            public void arch(Arch.Ev e) {
                synchronized (got) {
                    got.add(e.kind + "/" + e.ver + "/" + e.lid + "/" + e.proj + "/" + e.title + "/" + e.at);
                }
            }

            public void proj(Proj.Ev e) {
                synchronized (got) {
                    projGot.add(e.kind + "/" + e.n + "/" + e.word);
                }
            }
        });
        link.start();
        eq("hello", fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS), "hello");
        cur[0].feed(("nonce " + nonce + "\n").getBytes(StandardCharsets.UTF_8));
        ok(fromPhone.poll(3, java.util.concurrent.TimeUnit.SECONDS) != null, "ping");
        String ar1 = ar(1, "つむぎ", 111, "朝");
        StringBuilder w = new StringBuilder();
        // caps に arch が無い接続では使わない（projd も proj を言わなければ使わない）
        for (String body : new String[]{"ok 1", "caps wheelf conv", "archs begin 1", ar1, "archs end 1", "projd 4 ok"}) w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        long end = System.currentTimeMillis() + 3000;
        while (!link.capsSeen() && System.currentTimeMillis() < end) Thread.sleep(10);
        Thread.sleep(200);
        ok(!link.archOk(), "caps に無ければ偽");
        synchronized (got) {
            eq("[]", got.toString(), "arch を言わない接続の行は使わない");
            eq("[]", projGot.toString(), "arch も proj も言わない接続の projd は使わない");
        }
        w.setLength(0);
        for (String body : new String[]{"caps wheelf conv arch", "archs begin 4", ar1, ar(2, null, 5, null), "archs end 4", ar(3, "B", 9, "c") + " 5", "arx " + lid(3) + " 6",
                "projd 7 stale", "ar bad", "arx local_x 1", "archs begin x"}) {
            w.append(body).append(' ').append(Proto.sign(key, "S\n" + nonce, body)).append('\n');
        }
        cur[0].feed(w.toString().getBytes(StandardCharsets.UTF_8));
        end = System.currentTimeMillis() + 3000;
        while (System.currentTimeMillis() < end) {
            synchronized (got) {
                if (got.size() >= 6 && !projGot.isEmpty()) break;
            }
            Thread.sleep(10);
        }
        Thread.sleep(200);
        ok(link.archOk(), "caps の arch");
        ok(!link.projOk(), "proj は言っていない");
        synchronized (got) {
            eq("[0/4/null/null/null/0, 2/-1/" + lid(1) + "/つむぎ/朝/111, 2/-1/" + lid(2) + "/null/null/5, 1/4/null/null/null/0, 2/5/" + lid(3) + "/B/c/9, 3/6/" + lid(3) + "/null/null/0]",
                    got.toString(), "行は受け手へ（形の違う行は読み飛ばす）");
            eq("[5/7/stale]", projGot.toString(), "arch だけの受け口でも projd（アーカイブの命令の訳）は届く");
        }
        // 署名の合わない行は接続ごと切る（受け手へは渡さない）
        cur[0].feed(("arx " + lid(5) + " " + "0".repeat(64) + "\n").getBytes(StandardCharsets.UTF_8));
        Thread.sleep(300);
        synchronized (got) {
            eq(6, got.size(), "署名の合わない行は渡さない");
        }
        link.stop();
    }

    // ---- 画面のつなぎ（ソースの読み）

    static String read(String root, String rel) throws Exception {
        return new String(java.nio.file.Files.readAllBytes(new java.io.File(root, rel).toPath()), StandardCharsets.UTF_8);
    }

    static void wiring(String root) throws Exception {
        String act = read(root, "android-remote/src/io/github/kobaaiapps/waai/RemoteActivity.java");
        // 隠す: 一覧・要対応の数・返事待ち・タブ・オフラインの件数が同じ決め（アーカイブの集まりを渡す）
        ok(act.contains("Offline.filter(items, listShowOffline(), pinnedLids(), offOpenLid(), archSnap().lids())"), "offFilter はアーカイブを隠す");
        ok(act.contains("Offline.hiddenRids(svc.convItems(), listShowOffline(), pinnedLids(), offOpenLid(), archSnap().lids())"), "返事待ちの丸はアーカイブを外す");
        ok(act.contains("svc.projSnap(), archSnap().lids())"), "タブもアーカイブを外す");
        ok(act.contains("showOffline, pinned, Offline.openLid(true, svc.convWant()), archSnap.lids())"), "一覧もアーカイブを隠す");
        ok(act.contains("archSnap.can && listShowArch()"), "「アーカイブを表示」が入で受け口が arch を言う時だけ群を出す");
        ok(act.contains("addArchiveGroup(archSubs, archOpen"), "群は一覧の最後（オフラインの行の前）に足す");
        ok(act.contains("ui.getBoolean(listKey(\"listArchOpen\"), false)"), "群は畳んで始める");
        ok(act.contains("ui.getBoolean(\"listShowArch\", false)"), "「アーカイブを表示」は既定で切・保存する");
        ok(act.contains("svc.archOk() && it.can(io.github.kobaaiapps.waai.core.Can.ARCH)"), "長押しは受け口が arch を言う時だけ（古い受け口は出さない）");
        ok(act.contains("svc.archUnarchiveProject(sub.name)"), "小見出しの「まとめて戻す」は元のプロジェクト名で");
        ok(act.contains("ProjMenu.delAllDialog(projHost(), projId, true)"), "stale は件数を出し直して聞き直す");
        ok(act.contains("Arch.CLOSED_CONV()"), "一覧に無い会話は押しても開かない");
        String menu = read(root, "android-remote/src/io/github/kobaaiapps/waai/ProjMenu.java");
        ok(menu.contains("Arch.DEL_ONLY()") && menu.contains("Arch.DEL_ALL()"), "「プロジェクトだけ削除」と「プロジェクトを削除して会話をアーカイブ」");
        ok(menu.contains("arch && sn.countOf(pj.id) > 0"), "会話が 0 本のプロジェクトでは「会話をアーカイブ」を出さない");
        ok(menu.contains("final String delLabel = arch ? Arch.DEL_ONLY() : Msg.t(\"tool.v_delete\")"), "古い受け口では今まで通りの「削除」");
        ok(menu.contains("h.deleteAll(id, ver)") && menu.contains("final long ver = sn.ver;"), "確かめた時の版を付けて送る");
        ok(menu.contains("if (h.canArch())"), "古い受け口ではアーカイブの項目を出さない");
        String lo = read(root, "android-remote/src/io/github/kobaaiapps/waai/ListOpts.java");
        ok(lo.contains("if (h.canArch())") && lo.contains("Arch.SHOW()"), "分け方の板の「アーカイブを表示」は古い受け口では出さない");
        String svc = read(root, "android-remote/src/io/github/kobaaiapps/waai/RemoteService.java");
        ok(svc.contains("uiCb.archStale(a.cmd.id)"), "stale は画面へ（聞き直す）");
        ok(svc.contains("archState.clear();"), "つなぎ直し・別の PC では忘れる");
        // 種類の分岐は無い
        ok(!menu.contains("sourceGroup") && !menu.contains("\"codex\"") && !menu.contains("\"claude\""), "種類（Claude・Codex・…）で分けない");
    }
}
