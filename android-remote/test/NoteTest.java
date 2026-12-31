import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Note;
import io.github.kobaaiapps.waai.core.NoteOpen;
import io.github.kobaaiapps.waai.core.NoteState;

/** 通知の読み（Note）と、出す・消す・まとめる・鳴らす決まり（NoteState）の試験（javac と java だけ）。 */
public class NoteTest {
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

    static Note.Msg nt(String id, String kind, String title) {
        return Note.parse("nt " + id + " " + kind + " local_" + id + " " + b64(title) + " 1700000000000");
    }

    /** 会話の番号を指定する（同じ会話の別の問い＝束ねの試験用）。 */
    static Note.Msg ntl(String id, String kind, String lid, String title, long since) {
        return Note.parse("nt " + id + " " + kind + " " + lid + " " + b64(title) + " " + since);
    }

    public static void main(String[] a) throws Exception {
        parse();
        flow();
        sound();
        summary();
        persist();
        text();
        open();
        openSteps();
        viewRules();
        power();
        System.out.println("NoteTest: " + n + " ok");
    }

    static void parse() {
        Note.Msg m = nt("p1a2", "perm", "Claude CLI 直す仕事");
        ok(m != null && m.type == 't', "nt を読む");
        eq("p1a2", m.item.id, "id");
        eq("perm", m.item.kind, "種類");
        eq("local_p1a2", m.item.lid, "会話の lid");
        eq("Claude CLI 直す仕事", m.item.title, "題");
        eq(1700000000000L, m.item.since, "出始め");
        eq("", Note.parse("nt l-claude login - " + b64("Claude") + " 5").item.lid, "lid が - なら空");
        eq("", Note.parse("nt a1 ask - . 5").item.title, "題が空（.）");
        eq('x', Note.parse("nx p1a2").type, "nx");
        eq("p1a2", Note.parse("nx p1a2").id, "nx の id");
        eq('e', Note.parse("ne").type, "ne");
        // 形の悪い行は捨てる
        for (String bad : new String[]{"nt", "nt p1 perm", "nt P1 perm - . 5", "nt p1 other - . 5", "nt p1 perm - . x", "nt p1 perm - ! 5",
                "nt p1 perm - . 5 6", "nx", "nx A B", "ne x", "nt " + "a".repeat(41) + " perm - . 5", "nt p1 perm ../x . 5/", ""}) {
            eq(null, Note.parse(bad), "形が違う: " + bad);
        }
        eq(null, Note.parse(null), "null");
        // 題の制御文字・長さ
        Note.Msg t = nt("p2", "ask", "二行\n目\t" + "あ".repeat(100));
        ok(t.item.title.indexOf('\n') < 0 && t.item.title.indexOf('\t') < 0, "制御文字は空白に");
        ok(t.item.title.length() <= Note.TITLE_MAX, "長い題は切る");
    }

    static void flow() {
        NoteState s = new NoteState();
        s.connected("pc1");
        List<NoteState.Act> r = s.apply("pc1", nt("p1", "perm", "会話A"), 100_000);
        eq('P', r.get(0).type, "新しい気づきは出す");
        ok(r.get(0).sound, "最初は鳴る");
        eq("pc1/local_p1#pa", r.get(0).key, "鍵は PC＋lid＋種類の組（束ね）");
        eq('S', r.get(r.size() - 1).type, "最後はまとめの指示");
        eq(null, r.get(r.size() - 1).text, "1 件ならまとめは消す");
        // 同じ id をもう一度（再接続・スナップショット）＝出さない
        eq(0, s.apply("pc1", nt("p1", "perm", "会話A"), 200_000).size(), "同じ事は 2 度出さない");
        s.connected("pc1");   // つなぎ直し
        eq(0, s.apply("pc1", nt("p1", "perm", "会話A"), 300_000).size(), "つなぎ直しても鳴らし直さない");
        eq(0, s.apply("pc1", Note.parse("ne"), 300_001).size(), "スナップショットの全部が既に出している物なら何もしない");
        eq(1, s.size(), "1 件出している");
        // 題だけ変わった＝静かに書き換え
        r = s.apply("pc1", nt("p1", "perm", "会話A（改名）"), 400_000);
        eq('P', r.get(0).type, "書き換え");
        ok(!r.get(0).sound, "書き換えは鳴らない");
        // 消えた
        r = s.apply("pc1", Note.parse("nx p1"), 500_000);
        eq('C', r.get(0).type, "nx で消す");
        eq(0, s.size(), "表からも外れる");
        eq(0, s.apply("pc1", Note.parse("nx p1"), 500_001).size(), "もう無い物の nx は何もしない");
        // 消えた後に同じ id が出れば新しい事として出す（login が直って、また切れた）
        r = s.apply("pc1", nt("p1", "perm", "会話A"), 600_000);
        eq('P', r.get(0).type, "消えた後の同じ id は新しい事");
        // 切れている間に済んだ物は、つなぎ直しのスナップショットの終わりで消える
        s.apply("pc1", nt("a1", "ask", "会話B"), 700_000);
        s.connected("pc1");
        s.apply("pc1", nt("a1", "ask", "会話B"), 800_000);   // p1 はもう来ない
        r = s.apply("pc1", Note.parse("ne"), 800_001);
        eq(1, count(r, 'C'), "来なかった p1 の通知を消す");
        eq("pc1/local_p1#pa", firstOf(r, 'C').key, "消すのは p1");
        eq(1, s.size(), "a1 だけ残る");
        // PC ごとに分かれる・PC を外すと全部消える
        s.connected("pc2");
        s.apply("pc2", nt("a1", "ask", "別の PC の会話"), 900_000);
        eq(2, s.size(), "同じ id でも PC が違えば別");
        r = s.drop("pc2");
        eq(1, count(r, 'C'), "pc2 の通知だけ消す");
        eq(1, s.size(), "pc1 は残る");
        r = s.drop(null);
        eq(1, count(r, 'C'), "全部消す");
        eq(0, s.size(), "空");
        eq(0, s.apply("pc1", null, 1).size(), "読めなかった行（null）は何もしない");
    }

    static int count(List<NoteState.Act> l, char t) {
        int c = 0;
        for (NoteState.Act x : l) if (x.type == t) c++;
        return c;
    }

    static NoteState.Act firstOf(List<NoteState.Act> l, char t) {
        for (NoteState.Act x : l) if (x.type == t) return x;
        return null;
    }

    static void sound() {
        NoteState s = new NoteState();
        s.connected("pc1");
        ok(s.apply("pc1", nt("p1", "perm", "A"), 1_000_000).get(0).sound, "1 つ目は鳴る");
        ok(!s.apply("pc1", nt("p2", "perm", "B"), 1_000_000 + 10_000).get(0).sound, "60 秒の内の 2 つ目は鳴らない");
        ok(!s.apply("pc1", nt("p3", "ask", "C"), 1_000_000 + NoteState.SOUND_GAP_MS - 1).get(0).sound, "60 秒の手前");
        ok(s.apply("pc1", nt("p4", "stop", "D"), 1_000_000 + NoteState.SOUND_GAP_MS).get(0).sound, "60 秒たてばまた鳴る");
        // 別の PC でも間引く（スマホ 1 台あたり）
        s.connected("pc2");
        ok(!s.apply("pc2", nt("x1", "perm", "E"), 1_000_000 + NoteState.SOUND_GAP_MS + 5_000).get(0).sound, "PC をまたいでも 60 秒は 1 回");
    }

    static void summary() {
        NoteState s = new NoteState();
        s.connected("pc1");
        List<NoteState.Act> r = s.apply("pc1", nt("p1", "perm", "A"), 1);
        eq(null, firstOf(r, 'S').text, "1 件ではまとめない");
        r = s.apply("pc1", nt("a1", "ask", "B"), 2);
        eq("許可待ち 1・返事待ち 1", firstOf(r, 'S').text, "2 件でまとめ");
        r = s.apply("pc1", nt("a2", "ask", "C"), 3);
        eq("許可待ち 1・返事待ち 2", firstOf(r, 'S').text, "3 件のまとめ");
        r = s.apply("pc1", nt("l-codex", "login", "Codex"), 4);
        eq("許可待ち 1・返事待ち 2・ログイン切れ 1", firstOf(r, 'S').text, "ログイン切れも数える");
        s.apply("pc1", Note.parse("nx a1"), 5);
        r = s.apply("pc1", Note.parse("nx a2"), 6);
        eq("許可待ち 1・ログイン切れ 1", firstOf(r, 'S').text, "減ればまとめも減る");
        r = s.apply("pc1", Note.parse("nx l-codex"), 7);
        eq(null, firstOf(r, 'S').text, "1 件に戻ればまとめを消す");
    }

    static void persist() {
        NoteState s = new NoteState();
        s.connected("pc1");
        s.apply("pc1", nt("p1", "perm", "会話A"), 1);
        s.apply("pc1", Note.parse("nt a1 ask - " + b64("決める\t会話") + " 7"), 2);
        String saved = s.export();
        NoteState t = new NoteState();
        t.load(saved);
        eq(2, t.size(), "覚えを戻す");
        ok(t.has("pc1", "p1") && t.has("pc1", "a1"), "札×id");
        t.connected("pc1");
        eq(0, t.apply("pc1", nt("p1", "perm", "会話A"), 100).size(), "サービスが戻っても同じ物を鳴らし直さない");
        t.load("壊れた\n行だけ\n");
        eq(0, t.size(), "壊れた覚えは捨てる");
        t.load(null);
        eq(0, t.size(), "null");
    }

    static void text() {
        Note.Item perm = nt("p1", "perm", "直す仕事").item;
        eq("許可待ち", Note.head("perm"), "見出し");
        eq("返事待ち", Note.head("ask"), "見出し");
        eq("会話が止まりました", Note.head("stop"), "見出し");
        eq("ログイン切れ", Note.head("login"), "見出し");
        eq("「直す仕事」がツールの許可を待っています", Note.body(perm), "許可待ちの文");
        eq("Codex のログインが切れています（PC でログインし直してください）", Note.body(nt("l", "login", "Codex").item), "ログイン切れの文");
        eq("がツールの許可を待っています", Note.body(nt("p9", "perm", "").item), "題が無い時も崩れない");
    }

    /** 通知の行き先の形・PendingIntent の取り違えの無さ・見ている会話は出さない・出している通知の確かめ。 */
    static void open() {
        ok(NoteOpen.valid("main", "local_abc"), "1台目と lid");
        ok(NoteOpen.valid("pc-bravo", ""), "lid の無い通知（一覧を出す）");
        ok(!NoteOpen.valid(null, "x") && !NoteOpen.valid("main", null) && !NoteOpen.valid("", "x"), "空・null は受けない");
        ok(!NoteOpen.valid("main", "../x") && !NoteOpen.valid("a b", "x") && !NoteOpen.valid("main", "a".repeat(81)), "形の違う物は受けない");
        java.util.Set<Integer> codes = new java.util.HashSet<>();
        java.util.Set<String> ids = new java.util.HashSet<>();
        for (String pc : new String[]{"main", "bravo", "charlie"}) {
            for (int i = 0; i < 300; i++) {
                int c = NoteOpen.requestCode(pc, "local_" + i);
                ok(c >= 0x10000, "requestCode は既存の 1〜4 と重ならない: " + c);
                codes.add(c);
                ids.add(NoteOpen.ident(pc, "local_" + i));
            }
        }
        eq(900, ids.size(), "identifier は会話ごとに別");
        ok(codes.size() >= 899, "requestCode も会話ごとにほぼ別（identifier で必ず分ける）");
        eq(NoteOpen.requestCode("main", "local_1"), NoteOpen.requestCode("main", "local_1"), "同じ会話は同じ（出し直しで行き先を書き換えるだけ）");
        ok(!NoteOpen.ident("main", "local_1").equals(NoteOpen.ident("bravo", "local_1")), "PC が違えば別");
        // 見ている会話は出さない
        ok(NoteOpen.suppress(true, "main", "local_a", "main", "local_a"), "前で同じ PC・同じ会話＝出さない");
        ok(!NoteOpen.suppress(false, "main", "local_a", "main", "local_a"), "裏なら出す");
        ok(!NoteOpen.suppress(true, "main", "local_a", "main", "local_b"), "別の会話は出す");
        ok(!NoteOpen.suppress(true, "bravo", "local_a", "main", "local_a"), "別の PC の同じ番号は出す");
        ok(!NoteOpen.suppress(true, "main", null, "main", "local_a"), "一覧を見ている時は出す");
        ok(!NoteOpen.suppress(true, "main", "", "main", ""), "lid の無い通知（ログイン切れ）は黙らせない");
        // 出している通知の確かめ（ほかのアプリが作った行き先を受けない）
        NoteState t = new NoteState();
        t.apply("main", nt("p1", "perm", "会話A"), 0);
        t.apply("main", Note.parse("nt l-codex login - " + b64("Codex") + " 5"), 0);
        ok(t.hasConv("main", "local_p1"), "出している会話");
        ok(t.hasConv("main", ""), "lid の無い通知");
        ok(!t.hasConv("bravo", "local_p1") && !t.hasConv("main", "local_x"), "出していない物");
        t.apply("main", Note.parse("nx p1"), 0);
        ok(!t.hasConv("main", "local_p1"), "消えた物");
    }

    /** 押した後の進み方（つなぎ替え・待つ・開く・頼み直す・一覧・あきらめる・やめる）。 */
    static void openSteps() {
        NoteOpen.Pending p = new NoteOpen.Pending("bravo", "local_a", 1000);
        eq(NoteOpen.Step.SWITCH, p.next(1000, "main", true, false, true, true, false, false), "別の PC＝つなぎ替える");
        eq(NoteOpen.Step.WAIT, p.next(2000, "bravo", true, false, false, false, false, false), "つないでいる間は待つ");
        eq(NoteOpen.Step.WAIT, p.next(3000, "bravo", true, false, true, false, false, false), "一覧を待つ");
        eq(NoteOpen.Step.OPEN, p.next(4000, "bravo", true, false, true, true, true, false), "一覧にあれば開く");
        eq(NoteOpen.Step.CANCEL, p.next(5000, "charlie", true, false, true, true, true, false), "つなぎ替えた後に別の PC へ替わった＝やめる");

        NoteOpen.Pending q = new NoteOpen.Pending("main", "local_new", 0);
        eq(NoteOpen.Step.ASK_AGAIN, q.next(100, "main", true, false, true, true, false, false), "一覧に無い＝頼み直す");
        eq(NoteOpen.Step.WAIT, q.next(100 + NoteOpen.AGAIN_MS - 1, "main", true, false, true, true, false, false), "頼み直した後は待つ");
        eq(NoteOpen.Step.OPEN, q.next(200 + NoteOpen.AGAIN_MS - 1, "main", true, false, true, true, true, false), "来たら開く");
        NoteOpen.Pending r = new NoteOpen.Pending("main", "local_new", 0);
        r.next(100, "main", true, false, true, true, false, false);
        eq(NoteOpen.Step.LIST, r.next(100 + NoteOpen.AGAIN_MS, "main", true, false, true, true, false, false), "来ないまま＝一覧を出す");

        eq(NoteOpen.Step.LIST, new NoteOpen.Pending("main", "", 0).next(10, "main", true, false, true, true, false, false), "lid の無い通知＝その PC の一覧");
        eq(NoteOpen.Step.GIVE_UP, new NoteOpen.Pending("gone", "local_a", 0).next(0, "main", false, false, true, true, false, false), "登録に無い PC");
        eq(NoteOpen.Step.BUSY, new NoteOpen.Pending("bravo", "local_a", 0).next(0, "main", true, true, true, true, false, false), "答え待ちの間はつなぎ替えない");
        // Bluetooth と出ても、起動の最初のチャットと同じく 15 秒は待ち、出せないのが 10 秒続いた時だけあきらめる
        eq(15_000L, NoteOpen.CANT_WAIT_MS, "15 秒の待ち（Front.WAIT_MS）");
        eq(10_000L, NoteOpen.CANT_HOLD_MS, "10 秒続く（Front.RouteMemo.BT_HOLD_MS）");
        NoteOpen.Pending bt = new NoteOpen.Pending("main", "local_a", 0);
        eq(NoteOpen.Step.WAIT, bt.next(0, "main", true, false, false, false, false, true), "Bluetooth と出てもすぐはあきらめない");
        eq(NoteOpen.Step.WAIT, bt.next(3_000, "main", true, false, false, false, false, true), "3 秒ではあきらめない");
        eq(NoteOpen.Step.WAIT, bt.next(NoteOpen.CANT_WAIT_MS - 1, "main", true, false, false, false, false, true), "15 秒の手前");
        eq(NoteOpen.Step.GIVE_UP, bt.next(NoteOpen.CANT_WAIT_MS, "main", true, false, false, false, false, true), "15 秒待って出せない＝あきらめる");
        NoteOpen.Pending flap = new NoteOpen.Pending("main", "local_a", 0);
        flap.next(0, "main", true, false, false, false, false, true);
        flap.next(8_000, "main", true, false, false, false, false, false);   // 網の道へ替わった（揺れ）
        eq(NoteOpen.Step.WAIT, flap.next(NoteOpen.CANT_WAIT_MS, "main", true, false, false, false, false, true), "出せないのが 10 秒続くまでは待つ");
        eq(NoteOpen.Step.GIVE_UP, flap.next(NoteOpen.WAIT_MS, "main", true, false, false, false, false, true), "続けば（待ちの 20 秒でも）あきらめる");
        eq(NoteOpen.Step.GIVE_UP, new NoteOpen.Pending("main", "local_a", 0).next(NoteOpen.WAIT_MS, "main", true, false, false, false, false, false), "待ちすぎ");
        eq("", new NoteOpen.Pending("main", null, 0).lid, "lid の null は空");
        // 全体の持ち時間（どの歩でも）
        NoteOpen.Pending late = new NoteOpen.Pending("bravo", "local_a", 0);
        ok(!late.expired(NoteOpen.MAX_MS - 1) && late.expired(NoteOpen.MAX_MS), "持ち時間");
        eq(NoteOpen.Step.GIVE_UP, late.next(NoteOpen.MAX_MS, "main", true, false, true, true, true, false), "持ち時間を過ぎたらつなぎ替えない");
        NoteOpen.Pending late2 = new NoteOpen.Pending("main", "local_a", 0);
        eq(NoteOpen.Step.GIVE_UP, late2.next(NoteOpen.MAX_MS, "main", true, false, true, true, true, false), "持ち時間を過ぎたら開かない");
    }

    /** 出さない・音なしの決めは NoteState.apply・会話を開いたら消す・隠した物は数えない・覚えに残す。 */
    static void viewRules() {
        NoteState s = new NoteState();
        s.connected("main");
        s.view(true, "main", "local_p1");
        List<NoteState.Act> r = s.apply("main", nt("p1", "perm", "開いている会話"), 1_000_000);
        eq('H', r.get(0).type, "開いている会話の物は出さない（表に入れるだけ）");
        ok(firstOf(r, 'P') == null, "出さない");
        ok(!s.hasConv("main", "local_p1"), "隠した物は出していない扱い（押せない）");
        s.view(true, "bravo", null);
        ok(s.apply("main", Note.parse("nt l-codex login - " + b64("Codex") + " 5"), 1_000_000 + 1).get(0).sound,
                "隠した物は音の数えを進めない（次の物は鳴る）");
        ok(!s.apply("main", nt("p1", "perm", "開いている会話・題が変わった"), 1_000_000 + 2).isEmpty()
                && firstOf(s.apply("main", nt("p1", "perm", "また変わった"), 1_000_000 + 3), 'P') == null, "隠した物は題が変わっても出さない");
        eq("main/p1\tmain/l-codex", keys(s), "表には入っている");
        // m2: まとめの数に入れない
        List<NoteState.Act> sm = s.apply("main", Note.parse("nt a1 ask - " + b64("B") + " 7"), 1_000_000 + 4);
        eq("返事待ち 1・ログイン切れ 1", firstOf(sm, 'S').text, "隠した物はまとめの数に入れない");
        // 同じ PC を見ている間の許可待ち・返事待ちは音なし（画面が鳴らす）・ほかの種類・別の PC は鳴る
        NoteState q = new NoteState();
        q.view(true, "main", null);
        List<NoteState.Act> a = q.apply("main", nt("p9", "perm", "X"), 5_000_000);
        ok(a.get(0).type == 'P' && !a.get(0).sound, "同じ PC を見ている間の許可待ちは音なし");
        ok(!q.apply("bravo", nt("p9", "ask", "Y"), 5_000_000 + 1).get(0).sound, "2026-12-21: 前の間は別の PC の物も音なし");
        ok(q.apply("bravo", Note.parse("nt l-x login - " + b64("Z") + " 5"), 5_000_000 + 2).get(0).sound, "ログイン切れは前の間も鳴る（音なしの分は音の数えを進めない）");
        ok(!NoteOpen.quiet(false, "main", "main", Note.PERM) && NoteOpen.quiet(true, "main", "main", Note.STOP)
                && NoteOpen.quiet(true, "main", "main", Note.ASK) && !NoteOpen.quiet(true, "main", "main", Note.LOGIN)
                && !NoteOpen.quiet(true, "main", "main", Note.QFAIL), "音なしは前の間の許可待ち・返事待ち・止まっただけ（ログイン切れ・送れなかったは鳴る）");
        ok(NoteOpen.quiet(true, "main", "bravo", Note.PERM) && NoteOpen.quiet(true, null, "bravo", Note.ASK), "2026-12-21: 別の PC・別の会話でも前の間は音なし");
        // m6: 会話を開いたら出ているその会話の通知を消す（表には残す＝鳴らし直さない）
        NoteState h = new NoteState();
        h.apply("main", ntl("p1", "perm", "local_abc", "A", 1), 1);
        h.apply("main", ntl("a1", "ask", "local_abc", "B", 2), 2);
        h.apply("main", Note.parse("nt s1 stop local_abc " + b64("C") + " 3"), 3);
        h.apply("main", Note.parse("nt l-codex login - " + b64("Codex") + " 5"), 4);
        List<NoteState.Act> c = h.hide("main", "local_abc");
        eq(2, count(c, 'C'), "その会話の 2 つの通知（許可と返事の束ね・止まった）を消す");
        eq(null, firstOf(c, 'S').text, "まとめは 1 件に戻る＝消す");
        ok(!h.hasConv("main", "local_abc") && h.hasConv("main", ""), "消した物は押せない・lid の無い物は残す");
        eq(0, h.hide("main", "local_abc").size(), "二度は消さない");
        eq(0, h.hide("main", "").size() + h.hide("main", null).size(), "lid の無い物は消さない");
        eq(0, h.apply("main", ntl("p1", "perm", "local_abc", "A", 1), 100).size(), "消した物は鳴らし直さない");
        // 隠した印は覚えに残る（サービスが落ちて戻っても押せない・数えない）
        NoteState t = new NoteState();
        t.load(h.export());
        eq(4, t.size(), "覚えを戻す");
        ok(!t.hasConv("main", "local_abc") && t.hasConv("main", ""), "隠した印も戻す");
        NoteState old = new NoteState();
        old.load("main\tp1\tperm\tlocal_abc\t5\t題\n");
        ok(old.hasConv("main", "local_abc"), "前の版の覚え（6 つの欄）も読む");
        bundling();
    }

    /** 同じ会話の許可待ち・返事待ちは 1 つの通知に束ねる・払った通知は同じ問いで出し直さない・音と帯は束ねごとに 1 回・返事のパネルの覚え・カードの鍵。 */
    static void bundling() {
        // ① 束ね: 同じ会話の問いが替わっても（id が違っても）同じ通知（鍵）へ静かに書き換える
        NoteState s = new NoteState();
        s.connected("main");
        List<NoteState.Act> r = s.apply("main", ntl("p1", "perm", "local_a", "最初の問い", 100), 1_000_000);
        eq("main/local_a#pa", r.get(0).key, "鍵は PC＋lid＋組");
        ok(r.get(0).sound, "最初は鳴る");
        r = s.apply("main", ntl("a1", "ask", "local_a", "次の問い", 200), 1_000_000 + 5 * NoteState.SOUND_GAP_MS);
        eq('P', r.get(0).type, "束ねの更新は同じ通知へ");
        eq("main/local_a#pa", r.get(0).key, "許可待ちと返事待ちは同じ鍵");
        ok(!r.get(0).sound, "同じ束ねの 2 つ目は時間がたっていても鳴らない（束ねごとに 1 回）");
        eq("a1", r.get(0).item.id, "出し物は新しい方");
        eq(null, firstOf(r, 'S').text, "束ねは 1 件と数える（まとめを出さない）");
        r = s.apply("main", ntl("p2", "perm", "local_a", "また次の問い", 300), 1_000_000 + 10 * NoteState.SOUND_GAP_MS);
        ok(!r.get(0).sound, "何度来ても同じ会話は鳴らない");
        // 別の会話は別の通知（音は 60 秒に 1 回）
        r = s.apply("main", ntl("p9", "perm", "local_b", "別の会話", 400), 1_000_000 + 20 * NoteState.SOUND_GAP_MS);
        eq("main/local_b#pa", r.get(0).key, "別の会話は別の鍵");
        ok(r.get(0).sound, "別の会話は鳴る");
        eq("許可待ち 2", firstOf(r, 'S').text, "2 つの会話はまとめる");
        // 1 つ消えても束ねの他の物が残れば通知は残る（書き換え）・全部消えたら消す
        r = s.apply("main", Note.parse("nx p2"), 1_000_000 + 21 * NoteState.SOUND_GAP_MS);
        eq('P', r.get(0).type, "他の物が残る間は書き換え");
        eq("a1", r.get(0).item.id, "残った物を出す（新しい方）");
        s.apply("main", Note.parse("nx a1"), 1_000_000 + 22 * NoteState.SOUND_GAP_MS);
        r = s.apply("main", Note.parse("nx p1"), 1_000_000 + 22 * NoteState.SOUND_GAP_MS);
        eq('C', r.get(0).type, "束ねの最後の 1 つが消えたら通知を消す");
        eq("main/local_a#pa", r.get(0).key, "消すのは束ねの鍵");
        // stop・qfail は別の組
        NoteState g = new NoteState();
        eq("main/local_a#stop", g.apply("main", Note.parse("nt s1 stop local_a " + b64("止") + " 5"), 1).get(0).key, "止まったは別の組");
        eq("main/local_a#pa", g.apply("main", ntl("p1", "perm", "local_a", "x", 6), 2).get(0).key, "同じ会話でも許可待ちとは別の通知");
        // ② 払った通知: 同じ id では出し直さない（題が変わっても・つなぎ直しても）・新しい問いは出す
        NoteState d = new NoteState();
        d.connected("main");
        d.apply("main", ntl("p1", "perm", "local_a", "問い", 100), 1_000_000);
        r = d.dismiss("main", "main/local_a#pa");
        eq(1, r.size(), "払うとまとめだけ書き直す");
        ok(!d.hasConv("main", "local_a"), "払った通知は出していない扱い");
        eq('H', d.apply("main", ntl("p1", "perm", "local_a", "題が変わった", 100), 1_000_000 + 100_000).get(0).type, "題が変わっても出し直さない");
        d.connected("main");
        eq(0, d.apply("main", ntl("p1", "perm", "local_a", "題が変わった", 100), 1_000_000 + 200_000).size(), "つなぎ直しても出し直さない");
        r = d.apply("main", ntl("p2", "perm", "local_a", "新しい問い", 500), 1_000_000 + 300_000);
        eq('P', r.get(0).type, "新しい問い（別の id）は出す");
        ok(!r.get(0).sound, "同じ会話は払われても鳴らし直さない（束ねごとに 1 回）");
        ok(d.hasConv("main", "local_a"), "新しい問いは出ている");
        // 払った印も覚えに残る（サービスが落ちて戻っても出し直さない）
        NoteState d2 = new NoteState();
        d2.connected("main");
        d2.apply("main", ntl("p1", "perm", "local_z", "問い", 100), 1);
        d2.dismiss("main", "main/local_z#pa");
        NoteState d3 = new NoteState();
        d3.load(d2.export());
        d3.connected("main");
        eq('H', d3.apply("main", ntl("p1", "perm", "local_z", "題が変わった", 100), 2).get(0).type, "戻っても払った印を覚えている");
        eq(0, d3.dismiss("main", "main/nothing#pa").size(), "知らない鍵を払っても何もしない");
        eq(0, d3.dismiss(null, "x").size() + d3.dismiss("main", null).size(), "null は何もしない");
        // ③ 音と帯: 画面が前の間は別の会話・別の PC の許可待ち・返事待ち・止まったも静かに積む
        NoteState f = new NoteState();
        f.view(true, "main", "local_open");
        ok(!f.apply("main", ntl("p1", "perm", "local_other", "別の会話", 1), 10_000_000).get(0).sound, "前の間は別の会話の許可待ちも音なし");
        ok(!f.apply("bravo", ntl("a1", "ask", "local_x", "別の PC", 2), 10_000_000 + 1).get(0).sound, "前の間は別の PC の返事待ちも音なし");
        ok(!f.apply("main", Note.parse("nt s1 stop local_y " + b64("止") + " 3"), 10_000_000 + 2).get(0).sound, "前の間は止まったも音なし");
        eq('P', f.apply("main", ntl("p7", "perm", "local_w", "出す", 4), 10_000_000 + 3).get(0).type, "出しはする（通知の一覧へ静かに積む）");
        f.view(false, "main", null);
        ok(f.apply("main", ntl("p8", "perm", "local_v", "裏なら鳴る", 5), 10_000_000 + 5 * NoteState.SOUND_GAP_MS).get(0).sound, "画面が裏なら今まで通り鳴る");
        // ④ 返事のパネルの覚え（PC＋カードの番号・落ちても出し直さない）
        io.github.kobaaiapps.waai.core.ReplyMemo m = new io.github.kobaaiapps.waai.core.ReplyMemo();
        eq(-1L, m.seen("main"), "始めは何も見ていない");
        ok(m.setSeen("main", 7, 1000), "見た番号を進める");
        ok(!m.setSeen("main", 5, 900), "戻さない");
        eq(7L, m.seen("main"), "見た番号");
        eq(-1L, m.seen("bravo"), "PC ごと（別の PC の番号は混ざらない）");
        ok(m.close("main", 7, 1000) && !m.close("main", 7, 1000), "閉じる（同じ札を二度閉じても変わらない）");
        ok(m.closed("main", 7, 1000) && !m.closed("main", 8, 1000) && !m.closed("bravo", 7, 1000), "閉じた札だけ・PC ごと");
        io.github.kobaaiapps.waai.core.ReplyMemo m2 = new io.github.kobaaiapps.waai.core.ReplyMemo();
        m2.load(m.export());
        eq(7L, m2.seen("main"), "保存して戻しても見た番号が残る");
        ok(m2.closed("main", 7, 1000), "保存して戻しても閉じた札が残る");
        ok(m2.reopen("main") && !m2.closed("main", 7, 1000) && !m2.reopen("main"), "「💬」で開き直す");
        m2.load("壊れた\n行\tだけ\tx\ty\n");
        eq(-1L, m2.seen("壊れた"), "壊れた覚えは捨てる");
        m2.load(null);
        // サーバーが作り直されて番号が数え直された＝覚えを捨てる（同じ番号の別のカードを閉じた扱いにしない）
        io.github.kobaaiapps.waai.core.ReplyMemo v = new io.github.kobaaiapps.waai.core.ReplyMemo();
        v.setSeen("main", 50, 9_000);
        v.close("main", 50, 9_000);
        java.util.Map<Long, Long> cur = new java.util.HashMap<>();
        cur.put(50L, 9_000L);
        ok(!v.verify("main", cur), "同じ札が今もある＝食い違いなし");
        cur.put(50L, 20_000L);
        ok(v.verify("main", cur), "同じ番号で出した時刻が違う＝数え直された＝捨てる");
        eq(-1L, v.seen("main"), "捨てた");
        v.setSeen("main", 50, 9_000);
        cur.clear();
        cur.put(1L, 100L);
        cur.put(2L, 200L);
        ok(v.verify("main", cur), "今ある札の番号が全部小さく時刻も古い＝数え直された");
        v.setSeen("main", 3, 100);
        cur.clear();
        cur.put(4L, 500L);
        ok(!v.verify("main", cur), "普通に進んだだけなら捨てない");
        ok(!v.verify("main", new java.util.HashMap<Long, Long>()), "札が無い間は何も言わない");
        io.github.kobaaiapps.waai.core.ReplyMemo big = new io.github.kobaaiapps.waai.core.ReplyMemo();
        for (int i = 0; i < 200; i++) big.close("main", i, i + 1);
        ok(!big.closed("main", 0, 1) && big.closed("main", 199, 200), "閉じた札は新しい 64 件まで");
        for (int i = 0; i < 40; i++) big.setSeen("pc" + i, 1, 1);
        eq(-1L, big.seen("pc0"), "PC は 20 台まで（古い物から捨てる）");
        eq(1L, big.seen("pc39"), "新しい PC は残る");
        // ⑤ カードの鍵: 問い文・選択肢だけで決まる（出した時刻・題で揺れない）・見た目の中身は別
        java.util.List<String> o = java.util.Arrays.asList("はい", "いいえ");
        eq(io.github.kobaaiapps.waai.core.AskKey.ask("local_a", "進めますか", o), io.github.kobaaiapps.waai.core.AskKey.ask("local_a", " 進めますか ", java.util.Arrays.asList("はい", "いいえ")), "同じ問い");
        ok(!io.github.kobaaiapps.waai.core.AskKey.ask("local_a", "進めますか", o).equals(io.github.kobaaiapps.waai.core.AskKey.ask("local_b", "進めますか", o)), "会話が違えば別");
        ok(!io.github.kobaaiapps.waai.core.AskKey.ask("local_a", "進めますか", o).equals(io.github.kobaaiapps.waai.core.AskKey.ask("local_a", "進めますか", java.util.Arrays.asList("はい"))), "選択肢が違えば別");
        ok(!io.github.kobaaiapps.waai.core.AskKey.ask("local_a", "進めますか", o).equals(io.github.kobaaiapps.waai.core.AskKey.ask("local_a", "止めますか", o)), "問い文が違えば別");
        eq(io.github.kobaaiapps.waai.core.AskKey.perm("local_a", "12", "Bash", "ls"), io.github.kobaaiapps.waai.core.AskKey.perm("local_a", "12", "Bash", "ls"), "許可の同じ問い");
        ok(!io.github.kobaaiapps.waai.core.AskKey.perm("local_a", "12", "Bash", "ls").equals(io.github.kobaaiapps.waai.core.AskKey.perm("local_a", "13", "Bash", "ls")), "問いの番が違えば別");
        ok(!io.github.kobaaiapps.waai.core.AskKey.perm("local_a", "12", "Bash", "ls").equals(io.github.kobaaiapps.waai.core.AskKey.perm("local_a", "12", "Bash", "rm a")), "番が同じでも中身が違えば別");
        ok(!io.github.kobaaiapps.waai.core.AskKey.perm("local_a", "12", "Bash", "ls").equals(io.github.kobaaiapps.waai.core.AskKey.perm("local_a", "12", "Write", "ls")), "番が同じでも道具が違えば別");
        ok(!io.github.kobaaiapps.waai.core.AskKey.askContent(java.util.Arrays.asList("", ""), false).equals(io.github.kobaaiapps.waai.core.AskKey.askContent(java.util.Arrays.asList("注釈", ""), false)), "注釈が付けば中身は別");
        ok(!io.github.kobaaiapps.waai.core.AskKey.permContent("[[y, n]]", false).equals(io.github.kobaaiapps.waai.core.AskKey.permContent("[[y, n]]", true)), "一言の有無で中身は別");
    }

    /** つなぎ直しの延ばし・延ばした待ちの切り上げ・画面オフの間隔・数え・スリープしないの外し。 */
    static void power() throws Exception {
        eq(15_000L, io.github.kobaaiapps.waai.core.Link.backoff(15_000, 0, 5), "上限 0＝延ばさない（画面の接続は今まで通り）");
        eq(15_000L, io.github.kobaaiapps.waai.core.Link.backoff(15_000, 600_000, 1), "1 回目は base");
        eq(30_000L, io.github.kobaaiapps.waai.core.Link.backoff(15_000, 600_000, 2), "2 回目は倍");
        eq(480_000L, io.github.kobaaiapps.waai.core.Link.backoff(15_000, 600_000, 6), "6 回目は 8 分");
        eq(600_000L, io.github.kobaaiapps.waai.core.Link.backoff(15_000, 600_000, 7), "上限で止まる");
        eq(600_000L, io.github.kobaaiapps.waai.core.Link.backoff(15_000, 600_000, 500), "何回続いても上限（桁あふれしない）");
        // 延ばした待ちは poke で切り上げる（閉じた口へつなぐ＝すぐ断られる・待ちは 1 分）
        final java.net.ServerSocket ss = new java.net.ServerSocket(0, 1, java.net.InetAddress.getLoopbackAddress());
        final int port = ss.getLocalPort();
        ss.close();
        io.github.kobaaiapps.waai.core.Link l = new io.github.kobaaiapps.waai.core.Link("127.0.0.1", port, new io.github.kobaaiapps.waai.core.Link.Creds() {
            public String dev() {
                return "t";
            }

            public byte[] key() {
                return new byte[32];
            }
        }, new io.github.kobaaiapps.waai.core.Link.Listener() {
            public void state(io.github.kobaaiapps.waai.core.Link.State s) {
            }

            public void released() {
            }
        });
        l.retryMs = 60_000;
        l.retryMaxMs = 600_000;
        l.start();
        long end = System.currentTimeMillis() + 5000;
        while (l.misses() < 1 && System.currentTimeMillis() < end) Thread.sleep(20);
        eq(1, l.misses(), "1 回目のつなぎ損ね");
        Thread.sleep(300);
        eq(1, l.misses(), "待っている間は叩かない");
        l.poke();
        end = System.currentTimeMillis() + 5000;
        while (l.misses() < 2 && System.currentTimeMillis() < end) Thread.sleep(20);
        eq(2, l.misses(), "poke で待ちを切り上げてすぐ叩き直す");
        l.stop();
        eq(0, l.pings(), "つながらない間は ping を送らない");
        // 監視の画面オフ・数えの 1 行
        io.github.kobaaiapps.waai.core.NoteWatch w = new io.github.kobaaiapps.waai.core.NoteWatch(null, new NoteState(), null);
        ok(!w.asleep(), "始めは画面オン");
        w.asleep(true);
        ok(w.asleep(), "画面オフ");
        ok(w.sleepPingMs > w.pingMs && w.sleepReadTimeoutMs > w.sleepPingMs && w.sleepReadTimeoutMs < 30 * 60 * 1000,
                "オフの ping は長く・読みの待ちは ping より長く・受け口の切り（30 分）より短い");
        eq("PC 0 台・接続中 0・つなぎ 0 回・つなぎ損ね 0 回・ping 0 回", io.github.kobaaiapps.waai.core.NoteWatch.stats(w.counts(), null), "数えの 1 行");
        eq("PC 2 台・接続中 1・つなぎ 3 回・つなぎ損ね 4 回・ping 5 回",
                io.github.kobaaiapps.waai.core.NoteWatch.stats(new long[]{2, 1, 13, 14, 15}, new long[]{2, 2, 10, 10, 10}), "前の境からの差");
        // スリープしないは最後に触ってから 10 分で外す（PC の画像を省電力なしで見ている間は保つ）
        io.github.kobaaiapps.waai.core.Dim d = new io.github.kobaaiapps.waai.core.Dim();
        d.wake(1000);
        long idle = io.github.kobaaiapps.waai.core.Dim.KEEP_IDLE_MS;
        ok(d.keepAwake(1000 + idle - 1, idle, false), "10 分まで保つ");
        ok(!d.keepAwake(1000 + idle, idle, false), "10 分で外す");
        ok(d.keepAwake(1000 + idle * 3, idle, true), "見ている間は保つ");
        d.down(1000 + idle * 3);
        ok(d.keepAwake(1000 + idle * 3 + 1, idle, false), "触ったら付け直す");
    }

    static String keys(NoteState s) {
        StringBuilder b = new StringBuilder();
        for (String ln : s.export().split("\n")) {
            String[] p = ln.split("\t");
            if (b.length() > 0) b.append('\t');
            b.append(p[0]).append('/').append(p[1]);
        }
        return b.toString();
    }
}
