import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.DraftFile;
import io.github.kobaaiapps.waai.core.FollowIntent;
import io.github.kobaaiapps.waai.core.OpenAnchor;
import io.github.kobaaiapps.waai.core.ReadMarks;

/**
 * 読み位置（ReadMarks）・読み手の意思の追従（FollowIntent）・開く位置の決め方（OpenAnchor）・書きかけの保存（DraftFile）の試験（javac と java だけ）。
 * 追従は「事象の列」で（触る・動かす・離す・プログラムの補正・キーボードの間・回転）。
 */
public class ReadTest {
    static int n;
    static final String PC = "pc1", A = "local_00000001-0000-4000-8000-000000000001", B = "local_00000002-0000-4000-8000-000000000002";

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static void eq(Object want, Object got) {
        eq(want, got, "");
    }

    static void ok(boolean b) {
        ok(b, "");
    }

    static void ok(boolean b, String what) {
        eq(true, b, what);
    }

    static String b64(String s) {
        return s.isEmpty() ? "." : Base64.getUrlEncoder().withoutPadding().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    static long seq;

    /** 塊（番は接続ごとに 1 から・時刻 ms はサーバーが付ける）。 */
    static Conv.Block blk(char kind, long ms, String t) {
        return Conv.block("cb 1 " + (++seq) + " " + kind + " " + ms + " " + b64(t));
    }

    /** 時刻 base, base+1000, … の発言と文が交互の塊を count 本。 */
    static List<Conv.Block> chat(int count, long base) {
        List<Conv.Block> l = new ArrayList<>();
        seq = 0;
        for (int i = 0; i < count; i++) l.add(blk(i % 2 == 0 ? 'u' : 'a', base + i * 1000L, "m" + i));
        return l;
    }

    public static void main(String[] a) throws Exception {
        marks();
        unread();
        open();
        follow();
        files();
        drafts();
        System.out.println("ReadTest ok（" + n + "）");
    }

    // ---- ReadMarks: 読んだ所・一覧の点
    static void marks() {
        ReadMarks m = new ReadMarks();
        eq(null, m.get(PC, A), "最初は何も無い");
        eq(false, m.unreadDot(PC, A, 5000), "一覧を見る前は点を出さない（初回は全部既読）");
        m.baseline(10_000);
        eq(10_000L, m.initLast());
        m.baseline(99_000);
        eq(10_000L, m.initLast());   // 初回の基準は動かさない（再起動で全部既読に戻らない）
        eq(false, m.unreadDot(PC, A, 10_000), "基準以前に動いた会話は既読");
        eq(true, m.unreadDot(PC, A, 10_001), "基準より後に動いた＝読んでいない会話は点");
        ReadMarks.Anchor r1 = new ReadMarks.Anchor(1000, 'a');
        eq(true, m.advance(PC, A, r1, 12_000));
        eq(false, m.unreadDot(PC, A, 12_000), "読んだ所まで見た会話は点なし");
        eq(true, m.unreadDot(PC, A, 12_001), "その後に動いたら点");
        eq(false, m.unreadDot(PC, B, 10_000), "別の会話は別");
        eq(true, m.unreadDot("pc2", A, 12_000), "別の PC の同じ番号は別（読んだ所が無い＝基準より後は点）");
        // 読んだ所は戻らない（上へ読み戻しても未読に戻さない）
        eq(false, m.advance(PC, A, new ReadMarks.Anchor(500, 'u'), 0), "古い所へは戻さない");
        eq(1000L, m.get(PC, A).read.ms);
        eq(12_000L, m.get(PC, A).seenLast);
        ok(m.advance(PC, A, new ReadMarks.Anchor(2000, 'a'), 9_000), "先へは進む");
        eq(12_000L, m.get(PC, A).seenLast);   // seenLast も戻らない
        eq(null, ReadMarks.Anchor.of(blk('a', 0, "x")), "時刻の無い塊は目印にしない");
        eq(new ReadMarks.Anchor(7, 't'), ReadMarks.Anchor.of(blk('t', 7, "Bash\tx")));
        // 位置
        ok(m.setPos(PC, A, new ReadMarks.Anchor(1500, 'u'), 20));
        eq(20, m.get(PC, A).posOffDp);
        eq(false, m.setPos(PC, A, new ReadMarks.Anchor(1500, 'u'), 20), "同じ値は変更なし");
        ok(m.setPos(PC, A, null, 0), "一番下を追っていた＝位置を消す");
        eq(null, m.get(PC, A).pos);
        // 上限 200 会話（古く触った方から捨てる）
        ReadMarks big = new ReadMarks();
        for (int i = 0; i < ReadMarks.MAX + 5; i++) big.advance(PC, String.format("local_%08x-0000-4000-8000-%012x", i, i), r1, 1);
        eq(ReadMarks.MAX, big.size());
        eq(null, big.get(PC, String.format("local_%08x-0000-4000-8000-%012x", 0, 0)), "古い会話は捨てる");
        ok(big.get(PC, String.format("local_%08x-0000-4000-8000-%012x", ReadMarks.MAX + 4, ReadMarks.MAX + 4)) != null, "新しい会話は残る");
    }

    // ---- 未読の見つけ方（アンカーは時刻 ms＋種類）
    static void unread() {
        // 時刻が前後する流れ・時刻の無い塊（Antigravity 等）でも、最後まで見れば未読は 0 になる
        List<Conv.Block> odd = new java.util.ArrayList<>(java.util.Arrays.asList(blk('u', 5000, "a"), blk('a', 9000, "b"), blk('u', 7000, "c"), blk('a', 8000, "d")));
        ReadMarks om = new ReadMarks();
        om.advance(PC, A, new ReadMarks.Anchor(9000, 'a'), 9000, odd);
        eq(2, ReadMarks.unreadRows(odd, om.get(PC, A).read), "並びで後ろの 2 行が未読");
        eq(false, om.advance(PC, A, new ReadMarks.Anchor(5000, 'u'), 0, odd), "前の行へは戻らない");
        ok(om.advance(PC, A, new ReadMarks.Anchor(8000, 'a'), 8000, odd), "時刻が前でも、並びで後ろなら進む");
        eq(0, ReadMarks.unreadRows(odd, om.get(PC, A).read), "見れば消える");
        odd.add(blk('a', 0, "時刻なし"));
        eq(0, ReadMarks.unreadRows(odd, om.get(PC, A).read), "時刻の無い塊だけなら未読と数えない");
        odd.add(blk('a', 9500, "e"));
        eq(5, ReadMarks.firstUnread(odd, om.get(PC, A).read), "後ろに時刻のある塊が来れば、その塊から数える（時刻の無い塊から始めると、見ても先へ進まない）");
        eq(1, ReadMarks.unreadRows(odd, om.get(PC, A).read));
        List<Conv.Block> bs = chat(10, 100_000);   // ms 100000…109000・u a u a …
        eq(-1, ReadMarks.firstUnread(bs, null), "目印が無い＝全部既読（初回）");
        eq(-1, ReadMarks.firstUnread(bs, new ReadMarks.Anchor(109_000, 'a')), "最後まで読んだ");
        eq(7, ReadMarks.firstUnread(bs, new ReadMarks.Anchor(106_000, 'u')), "6 番目まで読んだ＝7 番目から未読");
        eq(3, ReadMarks.unreadRows(bs, new ReadMarks.Anchor(106_000, 'u')), "未読は 3 行（7・8・9 番目）");
        eq(0, ReadMarks.unreadRows(bs, new ReadMarks.Anchor(109_000, 'a')));
        eq(0, ReadMarks.unreadRows(bs, null));
        // 目印がウィンドウから外れた（古い塊が捨てられた・別の接続）＝それより後の最初の塊から
        eq(4, ReadMarks.firstUnread(bs, new ReadMarks.Anchor(103_500, 'a')), "目印の塊が無い＝時刻が後の最初の塊");
        // 読んだ所がウィンドウより新しい（ありえない時刻）＝未読なし
        eq(-1, ReadMarks.firstUnread(bs, new ReadMarks.Anchor(999_999, 'a')));
        // 同じ時刻・同じ種類が続く（1 回の返事の道具）＝最後の一致の次から
        List<Conv.Block> ts = new ArrayList<>();
        seq = 0;
        ts.add(blk('u', 1000, "q"));
        ts.add(blk('t', 2000, "Read\tx"));
        ts.add(blk('t', 2000, "Grep\ty"));
        ts.add(blk('a', 3000, "ans"));
        eq(3, ReadMarks.firstUnread(ts, new ReadMarks.Anchor(2000, 't')), "同じ時刻の道具は束ごと読んだ扱い");
        eq(1, ReadMarks.unreadRows(ts, new ReadMarks.Anchor(2000, 't')));
        eq(2, ReadMarks.unreadRows(ts, new ReadMarks.Anchor(1000, 'u')), "道具の束は 1 行・文は 1 行＝未読 2 行");
    }

    // ---- 開く位置: 未読が先・無ければ覚えた位置・無ければ一番下
    static void open() {
        List<Conv.Block> bs = chat(10, 100_000);
        eq(OpenAnchor.Where.BOTTOM, OpenAnchor.decide(bs, null, false).where, "初回は一番下（全部既読）");
        ReadMarks m = new ReadMarks();
        m.advance(PC, A, new ReadMarks.Anchor(109_000, 'a'), 1);
        eq(OpenAnchor.Where.BOTTOM, OpenAnchor.decide(bs, m.get(PC, A), false).where, "未読も覚えた位置も無い＝一番下");
        m.setPos(PC, A, new ReadMarks.Anchor(103_000, 'a'), 30);
        OpenAnchor o = OpenAnchor.decide(bs, m.get(PC, A), false);
        eq(OpenAnchor.Where.POSITION, o.where, "覚えた位置へ（移って戻ると同じ所）");
        eq(3, o.block);
        eq(30, o.offDp);
        // 未読があれば未読が先
        ReadMarks m2 = new ReadMarks();
        m2.advance(PC, A, new ReadMarks.Anchor(105_000, 'a'), 1);
        m2.setPos(PC, A, new ReadMarks.Anchor(101_000, 'a'), 10);
        OpenAnchor u = OpenAnchor.decide(bs, m2.get(PC, A), false);
        eq(OpenAnchor.Where.UNREAD, u.where, "未読が先");
        eq(6, u.block);
        eq(4, u.unread);
        eq(false, u.beforeUnloaded);
        // つなぎ直し（keepPlace）は今読んでいる所を先に
        OpenAnchor k = OpenAnchor.decide(bs, m2.get(PC, A), true);
        eq(OpenAnchor.Where.POSITION, k.where, "つなぎ直しでは読んでいた位置を先にする");
        eq(1, k.block);
        // 位置の塊がウィンドウに無ければ一番下
        ReadMarks m3 = new ReadMarks();
        m3.advance(PC, A, new ReadMarks.Anchor(109_000, 'a'), 1);
        m3.setPos(PC, A, new ReadMarks.Anchor(1, 'a'), 0);
        eq(OpenAnchor.Where.BOTTOM, OpenAnchor.decide(bs, m3.get(PC, A), false).where, "位置の塊が窓に無い＝一番下");
        // ウィンドウの最大（80）を超えて読んでいない＝これより前は読み込めない
        List<Conv.Block> w = chat(ReadMarks.LOAD_MAX, 1_000_000);
        ReadMarks m4 = new ReadMarks();
        m4.advance(PC, A, new ReadMarks.Anchor(500, 'a'), 1);   // ウィンドウの先頭より古い所までしか読んでいない
        OpenAnchor b = OpenAnchor.decide(w, m4.get(PC, A), false);
        eq(OpenAnchor.Where.UNREAD, b.where);
        eq(0, b.block);
        eq(true, b.beforeUnloaded, "窓の先頭から未読＝それより前は読み込めない");
        List<Conv.Block> few = chat(20, 1_000_000);
        eq(false, OpenAnchor.decide(few, m4.get(PC, A), false).beforeUnloaded, "窓が一杯でなければ会話の始めまで見えている");
        // 行への写し（道具の束は 1 行）
        List<Conv.Block> ts = new ArrayList<>();
        seq = 0;
        ts.add(blk('u', 1000, "q"));
        ts.add(blk('t', 2000, "Read\tx"));
        ts.add(blk('t', 2000, "Grep\ty"));
        ts.add(blk('a', 3000, "ans"));
        List<Conv.Row> rows = Conv.rows(ts);
        eq(3, rows.size());
        eq(0, OpenAnchor.rowOf(rows, 0));
        eq(1, OpenAnchor.rowOf(rows, 1));
        eq(1, OpenAnchor.rowOf(rows, 2), "束の 2 つ目の塊も同じ行");
        eq(2, OpenAnchor.rowOf(rows, 3));
        eq(-1, OpenAnchor.rowOf(rows, 4));
        eq(-1, OpenAnchor.rowOf(rows, -1));
    }

    // ---- 追従: 事象の列
    static final int RESUME = 100, SLOP = 8;   // 48dp 相当の px・切る最小の動き

    static FollowIntent fresh() {
        return new FollowIntent(RESUME, SLOP);
    }

    static void follow() {
        FollowIntent f = fresh();
        ok(f.following(), "開いた時は追う");
        // プログラムの補正（触っていない）では切れない
        f.scrolled(1000, -50, 400);
        ok(f.following(), "触っていない補正（高さの変わり・行の入れ替え）では切れない");
        // 指で上へ（読み戻す）
        f.down(2000);
        f.scrolled(2010, -5, 120);
        ok(f.following(), "動きが小さい間は切れない");
        f.scrolled(2020, -30, 150);
        ok(!f.following(), "指で読み戻して一番下から離れたら切れる");
        // 離しても慣性の間は意思のまま・切れたまま
        f.up(2100);
        f.scrolled(2150, -40, 190);
        ok(!f.following());
        // 一番下へ指で戻す＝再開（100px 以内）
        f.down(3000);
        f.scrolled(3010, 80, 120);
        ok(!f.following(), "まだ遠い");
        f.scrolled(3020, 40, 100);
        ok(f.following(), "一番下から 48dp 以内に戻ると再開（ちょうども含む）");
        f.up(3030);
        // 48dp の中の小さな上向きは切れない
        f.down(4000);
        f.scrolled(4010, -90, 90);
        ok(f.following(), "一番下から 48dp 以内の動きでは切れない");
        f.scrolled(4020, -20, 101);
        ok(!f.following(), "48dp を超えて上へ離れたら切れる");
        f.up(4030);
        // 指を離した後の補正（慣性が終わってから）では再開も切れもしない
        f.scrolled(5000, 300, 0);
        ok(!f.following(), "触っていない補正で一番下へ着いても再開しない（再開は指か「↓ 新着」だけ）");
        // 「↓ 新着」を押す
        f.jump();
        ok(f.following(), "↓ 新着 を押したら追う");
        // 一番下で指を載せたまま新着が来る＝動きなし・切れない
        f.down(6000);
        f.scrolled(6001, 0, 400);   // 中身が伸びて下の端から離れたが動いていない
        ok(f.following(), "中身が伸びただけでは切れない");
        f.up(6100);
        // ゆっくりの指も積み重ねて切れる
        FollowIntent s = fresh();
        s.down(1);
        for (int i = 0; i < 6; i++) s.scrolled(2 + i, -2, 200 + i * 2);
        ok(!s.following(), "1 回 2px のゆっくりした動きも積み重ねで切れる");
        // 向きを変えたら積み直し
        FollowIntent t = fresh();
        t.down(1);
        t.scrolled(2, -6, 300);
        t.scrolled(3, 10, 290);
        t.scrolled(4, -6, 296);
        ok(t.following(), "戻したら積み直す（合わせて 12px でも切れない）");
        // 慣性の後の補正は意思ではない
        FollowIntent g = fresh();
        g.down(1);
        g.scrolled(2, -30, 300);
        g.up(3);
        ok(!g.following());
        g.jump();
        g.scrolled(3 + FollowIntent.FLING_GAP_MS + 500, -50, 400);   // 慣性が終わった後の補正
        ok(g.following(), "離して慣性も終わった後のプログラムの補正では切れない");
        // キーボード・回転・字の大きさ（判定を止める間）
        FollowIntent p = fresh();
        p.pauseUntil(10_000);
        p.down(1000);
        p.scrolled(1010, -200, 500);
        ok(p.following(), "キーボードの開閉の間は判定を止める（触れていても切れない）");
        p.up(1020);
        p.down(10_100);
        p.scrolled(10_110, -50, 500);
        ok(!p.following(), "止めた間が過ぎれば切れる");
        // 回転・字の大きさの変更＝画面を作り直す＝新しい物は追う（reset）
        FollowIntent r = fresh();
        r.reset(false);
        ok(!r.following(), "開いた位置が一番下でなければ追わない");
        r.reset(true);
        ok(r.following());
        // 取り消し（CANCEL）も離したのと同じ
        FollowIntent c = fresh();
        c.down(1);
        c.cancel(2);
        c.scrolled(2 + FollowIntent.FLING_GAP_MS + 1000, -80, 400);
        ok(c.following(), "取り消しの後の補正では切れない");
    }

    // ---- ファイル: 読んだ所の往復・書きかけ
    static File tmpDir() throws Exception {
        File d = Files.createTempDirectory("readtest").toFile();
        d.deleteOnExit();
        return d;
    }

    static void files() throws Exception {
        File d = tmpDir();
        File f = new File(d, "readmarks.txt");
        ReadMarks m = new ReadMarks();
        m.baseline(10_000);
        m.advance("pc/日本語 1", A, new ReadMarks.Anchor(1234, 'a'), 5000);
        m.setPos("pc/日本語 1", A, new ReadMarks.Anchor(1000, 'u'), 17);
        m.advance(PC, B, new ReadMarks.Anchor(9, 't'), 7);
        ok(m.dirty());
        ok(m.save(f), "保存できる");
        ok(!m.dirty());
        ok(!new File(d, "readmarks.txt.tmp").exists(), "一時のファイルは残さない（tmp→rename）");
        ReadMarks l = ReadMarks.load(f);
        eq(10_000L, l.initLast());
        eq(2, l.size());
        eq(new ReadMarks.Anchor(1234, 'a'), l.get("pc/日本語 1", A).read);
        eq(5000L, l.get("pc/日本語 1", A).seenLast);
        eq(new ReadMarks.Anchor(1000, 'u'), l.get("pc/日本語 1", A).pos);
        eq(17, l.get("pc/日本語 1", A).posOffDp);
        eq(null, l.get(PC, B).pos);
        ok(!l.dirty(), "読んだだけでは書き直さない");
        // 2 回保存しても同じ（再実行で増えない）
        l.save(f);
        eq(2, ReadMarks.load(f).size());
        // 壊れた行・知らない版・無いファイル
        Files.write(f.toPath(), ("tact-readmarks 1\ninit\t5\ne\t!!\tx\t1\tz\t1\t0\t-\t0\ne\t" + b64(PC) + "\t" + A + "\t10\ta\t20\t-\t-\t0\nzzz\n").getBytes(StandardCharsets.UTF_8));
        ReadMarks bad = ReadMarks.load(f);
        eq(1, bad.size());
        eq(5L, bad.initLast());
        eq(10L, bad.get(PC, A).read.ms);
        Files.write(f.toPath(), "別の物\n".getBytes(StandardCharsets.UTF_8));
        eq(0, ReadMarks.load(f).size());
        eq(0, ReadMarks.load(new File(d, "none.txt")).size());
        eq(-1L, ReadMarks.load(new File(d, "none.txt")).initLast());
    }

    static void drafts() throws Exception {
        File d = tmpDir();
        File f = new File(d, "drafts.txt");
        eq(0, DraftFile.load(f).length, "ファイルが無い");
        Conv.Drafts a = new Conv.Drafts();
        a.put("pc/1", A, "A の書きかけ\n2 行目 🙂 \t字");
        a.put("pc/1", B, "B");
        a.put("pc2", A, "別の PC");
        a.put("pc1", "new:claude", "新しい会話の最初の文");
        ok(DraftFile.save(f, a.save()), "保存できる");
        ok(!new File(d, "drafts.txt.tmp").exists(), "tmp→rename");
        Conv.Drafts b = new Conv.Drafts();
        b.restore(DraftFile.load(f));
        eq("A の書きかけ\n2 行目 🙂 \t字", b.get("pc/1", A), "改行・絵文字・タブも往復する（最近のアプリから消して戻しても残る）");
        eq("B", b.get("pc/1", B));
        eq("別の PC", b.get("pc2", A), "PC ごと");
        eq("新しい会話の最初の文", b.get("pc1", "new:claude"), "新しい会話の書きかけも");
        // 送ったら消す＝保存し直すと消える
        a.put("pc/1", A, "");
        DraftFile.save(f, a.save());
        Conv.Drafts c = new Conv.Drafts();
        c.restore(DraftFile.load(f));
        eq("", c.get("pc/1", A), "送った書きかけは戻らない");
        eq("B", c.get("pc/1", B));
        // 上限（16 件・6 台）は Drafts のまま
        Conv.Drafts big = new Conv.Drafts();
        for (int p = 0; p < Conv.Drafts.MAX_PCS + 2; p++)
            for (int i = 0; i < Conv.Drafts.MAX_DRAFTS + 3; i++) big.put("p" + p, String.format("local_%08x-0000-4000-8000-%012x", i, i), "x" + p + "_" + i);
        DraftFile.save(f, big.save());
        Conv.Drafts r = new Conv.Drafts();
        r.restore(DraftFile.load(f));
        eq(Conv.Drafts.MAX_DRAFTS, r.count("p7"), "1 台 16 件");
        eq(0, r.count("p0"), "7 台目から古い台は捨てる（6 台）");
        eq(Conv.Drafts.MAX_DRAFTS, r.count("p2"));
        // 壊れたファイルは空・今ある書きかけは上書きしない
        Files.write(f.toPath(), "壊れた\n中身\n".getBytes(StandardCharsets.UTF_8));
        eq(0, DraftFile.load(f).length, "壊れたファイル");
        Files.write(f.toPath(), ("tact-drafts 1\n" + b64("pc/1") + "\t" + A + "\t" + b64("ファイルの字") + "\n" + "!!\t" + A + "\t" + b64("x") + "\n" + "a\n").getBytes(StandardCharsets.UTF_8));
        String[] t = DraftFile.load(f);
        eq(3, t.length, "壊れた行だけ読み飛ばす");
        Conv.Drafts live = new Conv.Drafts();
        live.put("pc/1", A, "今打っている字");
        live.restore(t);
        eq("今打っている字", live.get("pc/1", A), "今ある書きかけは上書きしない");
    }
}
