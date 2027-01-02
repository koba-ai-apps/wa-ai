import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;
import java.util.TimeZone;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Jump;
import io.github.kobaaiapps.waai.core.ReadMarks;

/**
 * 会話の飛び先（core/Jump）の試験（javac と java だけ）。PC 版 pc-client/app/src/ui/jump.rs の試験と同じ字をそろえる。
 * 飛び先の作り（user の発言・返事の区切り線・混ぜた流れ）・前へ／次への選び方・端（先頭・末尾・まだ何も無い）・時刻の字。
 */
public class JumpTest {
    static int n;

    static void eq(Object want, Object got, String what) {
        n++;
        if (want == null ? got != null : !want.equals(got)) throw new AssertionError(what + ": want " + want + " got " + got);
    }

    static Conv.Block blk(long seq, char k, long ms, String t) {
        return Conv.block("cb 1 " + seq + " " + k + " " + ms + " " + Base64.getUrlEncoder().withoutPadding().encodeToString(t.getBytes(StandardCharsets.UTF_8)));
    }

    static final String SEP = "\n| 🟩 **直しました・試験も通りました** 🟩 |\n|:---:|\n\n本文です。";

    /** u・t・a（区切り線）・u・a（区切り無し）・u・t・a（区切り線）。 */
    static List<Conv.Block> flow() {
        List<Conv.Block> l = new ArrayList<>();
        l.add(blk(1, 'u', 1_000, "この画面を直して"));
        l.add(blk(2, 't', 2_000, "Read\tfoo.java"));
        l.add(blk(3, 'a', 3_000, "| 🟩 **直しました** 🟩 |\n|:---:|\n\n本文です"));
        l.add(blk(4, 'u', 4_000, "もう一つ\nお願い"));
        l.add(blk(5, 'a', 5_000, "確かめます。"));
        l.add(blk(6, 'u', 6_000, "あ"));
        l.add(blk(7, 't', 7_000, "Bash\tls"));
        l.add(blk(8, 'a', 8_000, "途中の説明" + SEP));
        return l;
    }

    public static void main(String[] a) {
        separator();
        targets();
        select();
        edges();
        time();
        unread();
        pill();
        System.out.println("JumpTest ok（" + n + "）");
    }

    static void separator() {
        String[] s = Jump.separator("| 🟩 **直しました** 🟩 |");
        eq("🟩", s[0], "絵文字");
        eq("直しました", s[1], "要約");
        eq("🟦", Jump.separator("| 🟦 **確認をお願いします** 🟦 |")[0], "ほかの色");
        eq("⬜", Jump.separator("  | ⬜ **どれでもない** ⬜ |  ")[0], "前後の空白");
        eq(null, Jump.separator("|:---:|"), "区切り線の 2 行目は違う");
        eq(null, Jump.separator("| **名前** | 値 |"), "ふつうの表（欄が 2 つ）");
        eq(null, Jump.separator("| **太字だけ** |"), "絵文字が無い");
        eq(null, Jump.separator("| 名前 **太字** 値 |"), "絵文字でなく文字がある");
        eq(null, Jump.separator("| 🟩 **** 🟩 |"), "要約が空");
        eq(null, Jump.separator("🟩 **直しました** 🟩"), "表の形でない");
        eq(null, Jump.separator(null), "null");
        eq("直しました・試験も通りました", Jump.firstSeparator("前置き\n" + SEP)[1], "途中の行にあっても読む");
        eq(null, Jump.firstSeparator("ふつうの返事です。\n| a | b |"), "無ければ null");
        eq("直しました", Jump.firstSeparator("| 🟩 **直しました** 🟩 |\n| 🟦 **二つ目** 🟦 |")[1], "最初の 1 つだけ");
    }

    static void targets() {
        // 混ぜた流れ: 道具の塊・区切りの無い返事は飛び先にしない
        List<Jump.Target> ts = Jump.targets(flow());
        eq(5, ts.size(), "発言 3 + 区切り線 2");
        eq("[0, 2, 3, 5, 7]", ts.stream().map(t -> t.index).collect(java.util.stream.Collectors.toList()).toString(), "塊の番号");
        eq("usuus", ts.stream().map(t -> String.valueOf(t.kind)).collect(java.util.stream.Collectors.joining()), "種類の並び");
        eq("この画面を直して", ts.get(0).label, "発言の頭");
        eq("もう一つ お願い", ts.get(2).label, "改行は 1 つの空白に");
        eq("直しました", ts.get(1).label, "区切り線の要約");
        eq("🟩", ts.get(1).mark, "区切り線の絵文字");
        eq("🟩 直しました", ts.get(1).title(), "区切り線の一覧の字");
        eq("あ", ts.get(3).title(), "発言の一覧の字");
        eq(3L, ts.get(1).seq, "通しの番号");
        eq(8_000L, ts.get(4).ms, "時刻");
        eq("直しました・試験も通りました", ts.get(4).label, "途中の説明のあとの区切り線");
        // 発言の頭は 20 字まで（切ったら…）・コードポイントで数える（絵文字を割らない）
        List<Conv.Block> l = new ArrayList<>();
        l.add(blk(1, 'u', 1, "あいうえおかきくけこさしすせそたちつてと"));   // ちょうど 20
        l.add(blk(2, 'u', 2, "あいうえおかきくけこさしすせそたちつてとな"));   // 21
        l.add(blk(3, 'u', 3, "😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀"));   // 絵文字 21
        List<Jump.Target> lt = Jump.targets(l);
        eq("あいうえおかきくけこさしすせそたちつてと", lt.get(0).label, "20 字ちょうどは切らない");
        eq("あいうえおかきくけこさしすせそたちつてと…", lt.get(1).label, "21 字は 20 字で切る");
        eq(20, lt.get(2).label.codePointCount(0, lt.get(2).label.length() - 1), "絵文字も 20 個で切る");
        eq("…", lt.get(2).label.substring(lt.get(2).label.length() - 1), "切った印");
        // 区切り線だけの返事・発言だけの流れ
        List<Conv.Block> only = new ArrayList<>();
        only.add(blk(1, 'a', 1, "| 🟥 **止まりました** 🟥 |\n|:---:|"));
        eq("[s:止まりました]", "[" + Jump.targets(only).get(0).kind + ":" + Jump.targets(only).get(0).label + "]", "返事が区切り線だけでも飛び先");
        // 物の塊・知らせは飛び先にしない
        List<Conv.Block> other = new ArrayList<>();
        other.add(blk(1, 'n', 1, "⚠ 取り消しました"));
        eq(0, Jump.targets(other).size(), "知らせは飛び先でない");
    }

    /** 飛び先は 塊 0(u)・2(s)・3(u)・5(u)・7(s) の 5 つ（targets の 0〜4 番）。 */
    static void select() {
        List<Jump.Target> ts = Jump.targets(flow());
        // 前へ: 画面の一番上の塊より前の、いちばん近い飛び先
        eq(4, Jump.prev(ts, 8, false), "一番下（塊の外）から前へ＝最後の飛び先");
        eq(3, Jump.prev(ts, 7, false), "7 の頭に居る＝その前の 5");
        eq(2, Jump.prev(ts, 5, false), "5 の頭に居る＝3");
        eq(2, Jump.prev(ts, 4, false), "飛び先でない塊（4）に居る＝その前の 3");
        eq(1, Jump.prev(ts, 3, false), "3 の頭に居る＝2");
        // 途中まで読み進んでいる時は、その塊の頭へ戻る（飛び先の塊なら）
        eq(4, Jump.prev(ts, 7, true), "7 の途中＝7 の頭");
        eq(2, Jump.prev(ts, 4, true), "飛び先でない塊の途中＝その前の 3");
        eq(0, Jump.prev(ts, 1, true), "道具の塊の途中＝前の飛び先 0");
        // 次へ: 画面の一番上の塊より後の、いちばん近い飛び先
        eq(1, Jump.next(ts, 0), "0 から次へ＝2");
        eq(2, Jump.next(ts, 2), "2 から次へ＝3");
        eq(3, Jump.next(ts, 4), "飛び先でない塊（4）から次へ＝5");
        eq(4, Jump.next(ts, 5), "5 から次へ＝7");
        eq(1, Jump.next(ts, 1), "道具の塊（1）から次へ＝2");
        // 一覧から選ぶ（目次）: 何番目かをそのまま使う
        eq(7, ts.get(4).index, "最後の飛び先の塊");
        // 往復: 次へを続けると全部通って、前へを続けると全部戻る
        int cur = -1, visited = 0;
        for (int k = next(ts, cur); k >= 0; k = next(ts, ts.get(k).index)) visited++;
        eq(5, visited, "次へで全部通る");
        visited = 0;
        for (int k = Jump.prev(ts, 8, false); k >= 0; k = Jump.prev(ts, ts.get(k).index, false)) visited++;
        eq(5, visited, "前へで全部戻る");
    }

    static int next(List<Jump.Target> ts, int cur) {
        return Jump.next(ts, cur);
    }

    static void edges() {
        List<Jump.Target> ts = Jump.targets(flow());
        // 先頭: 前へは無い・次へは有る
        eq(-1, Jump.prev(ts, 0, false), "先頭の塊の頭＝前へ無し");
        eq(0, Jump.prev(ts, 0, true), "先頭の塊の途中＝先頭の頭");
        eq(0, Jump.prev(ts, 1, false), "先頭の次の塊の頭＝先頭へ");
        // 末尾: 次へは無い
        eq(-1, Jump.next(ts, 7), "最後の飛び先に居る＝次へ無し");
        eq(-1, Jump.next(ts, 8), "最後より下＝次へ無し");
        // まだ何も読み込んでいない（空・null）
        eq(0, Jump.targets(new ArrayList<Conv.Block>()).size(), "空の流れ");
        eq(0, Jump.targets(null).size(), "流れ無し");
        List<Jump.Target> none = Jump.targets(new ArrayList<Conv.Block>());
        eq(-1, Jump.prev(none, 0, false), "空＝前へ無し");
        eq(-1, Jump.next(none, 0), "空＝次へ無し");
        eq(-1, Jump.prev(null, 0, false), "null＝前へ無し");
        eq(-1, Jump.next(null, 0), "null＝次へ無し");
        // 位置がまだ分からない（負）: 前へは無し・次へは最初の飛び先
        eq(-1, Jump.prev(ts, -1, false), "位置不明＝前へ無し");
        eq(0, Jump.next(ts, -1), "位置不明＝最初の飛び先");
        // 飛び先が 1 つだけ
        List<Conv.Block> one = new ArrayList<>();
        one.add(blk(1, 'u', 1, "はじめ"));
        one.add(blk(2, 'a', 2, "返事"));
        List<Jump.Target> t1 = Jump.targets(one);
        eq(1, t1.size(), "1 つ");
        eq(-1, Jump.prev(t1, 0, false), "1 つ・頭＝前へ無し");
        eq(0, Jump.prev(t1, 1, false), "1 つ・その返事に居る＝1 つ目へ");
        eq(-1, Jump.next(t1, 0), "1 つ・次へ無し");
    }

    /** 「次の未読へ」: 読んだ所の次の行・見せたら先へ進む・続けて押すと順に送れる・読んだ所が無い／全部読んだ時は無し。 */
    static void unread() {
        List<Conv.Block> f = flow();
        eq(null, Jump.nextUnread(f, null), "読んだ所を持たない（初回＝全部既読）");
        eq(null, Jump.nextUnread(f, new ReadMarks.Anchor(8_000, 'a')), "全部読んだ");
        eq(null, Jump.nextUnread(null, new ReadMarks.Anchor(1, 'u')), "流れ無し");
        eq(null, Jump.nextUnread(new ArrayList<Conv.Block>(), new ReadMarks.Anchor(1, 'u')), "空の流れ");
        Jump.Unread u = Jump.nextUnread(f, new ReadMarks.Anchor(1_000, 'u'));
        eq(1, u.row, "最初の未読の行");
        eq(1, u.block, "最初の未読の塊");
        eq(7, u.count, "未読の行の数");
        eq(new ReadMarks.Anchor(2_000, 't'), u.last, "その行の最後の塊の目印");
        // 道具の束（続いた道具）は 1 行: 行の最後の塊まで読んだ事にする
        List<Conv.Block> g = new ArrayList<>();
        g.add(blk(1, 'u', 1_000, "調べて"));
        g.add(blk(2, 't', 2_000, "Read\ta"));
        g.add(blk(3, 't', 3_000, "Grep\tb"));
        g.add(blk(4, 'a', 4_000, "読みました"));
        g.add(blk(5, 'u', 5_000, "次"));
        Jump.Unread t = Jump.nextUnread(g, new ReadMarks.Anchor(1_000, 'u'));
        eq(1, t.row, "道具の束は 1 行");
        eq(3, t.count, "束・返事・発言の 3 行");
        eq(new ReadMarks.Anchor(3_000, 't'), t.last, "束の最後の塊");
        // 束の途中まで読んでいても、その束の行へ
        eq(1, Jump.nextUnread(g, new ReadMarks.Anchor(2_000, 't')).row, "束の途中まで読んだ＝その束の行");
        // ウィンドウから捨てた目印（古い方）は、時刻が後の最初の塊
        eq(0, Jump.nextUnread(f, new ReadMarks.Anchor(500, 'u')).block, "窓に無い目印＝窓の最初の塊");
        // 続けて押す（見せた行の最後まで読んだ事にして次を取る）と、未読が 1 行ずつ順に出て、最後に無くなる
        ReadMarks.Anchor read = new ReadMarks.Anchor(1_000, 'u');
        StringBuilder rows = new StringBuilder();
        for (Jump.Unread x = Jump.nextUnread(f, read); x != null; x = Jump.nextUnread(f, read)) {
            rows.append(x.row).append(',');
            read = x.last;
        }
        eq("1,2,3,4,5,6,7,", rows.toString(), "順に送れる");
        // 時刻の無い塊が途中・道具の束の終わりに混ざっても、押すたびに必ず先へ進む
        List<Conv.Block> z = new ArrayList<>();
        z.add(blk(1, 'u', 1_000, "頼み"));
        z.add(blk(2, 'a', 0, "時刻なし 1"));
        z.add(blk(3, 'u', 0, "時刻なし 2"));
        z.add(blk(4, 'a', 4_000, "返事"));
        z.add(blk(5, 't', 3_000, "Read\ta"));
        z.add(blk(6, 't', 0, "Grep\tb"));
        z.add(blk(7, 'a', 3_500, "読みました"));
        z.add(blk(8, 'a', 0, "時刻なし 3"));
        read = new ReadMarks.Anchor(1_000, 'u');
        rows = new StringBuilder();
        for (int guard = 0; guard < 20; guard++) {
            Jump.Unread x = Jump.nextUnread(z, read);
            if (x == null) break;
            rows.append(x.row).append(',');
            if (x.last != null) read = x.last;   // ConvReader.readThrough と同じ（目印が無ければ進められない）
        }
        eq("3,4,5,", rows.toString(), "目印にできない塊で止まらない");
    }

    /** 右下の 1 つのボタン: 未読がある間は「未読 N ↓」・未読が無くて一番下でなければ「↓ 一番下へ」・どちらでもなければ出さない。 */
    static void pill() {
        eq(Jump.Pill.UNREAD, Jump.pill(1, true), "未読があれば一番下にいても「未読 N ↓」");
        eq(Jump.Pill.UNREAD, Jump.pill(5, false), "未読があって離れていても「未読 N ↓」（一番下へは出さない＝1 つ）");
        eq(Jump.Pill.BOTTOM, Jump.pill(0, false), "未読が無くて一番下でなければ「↓ 一番下へ」");
        eq(Jump.Pill.NONE, Jump.pill(0, true), "未読も無く一番下なら出さない");
        eq(Jump.Pill.NONE, Jump.pill(-1, true), "未読の数が負（分からない）は無い物として扱う");
        eq(Jump.Pill.BOTTOM, Jump.pill(-1, false), "負でも一番下でなければ一番下へ");
        // 未読を順に送り切ると「一番下へ」に替わり（一番下でない間）、一番下に着けば消える
        Jump.Pill last = null;
        StringBuilder seq = new StringBuilder();
        for (int u = 3; u >= 0; u--) {
            Jump.Pill k = Jump.pill(u, false);
            if (k != last) seq.append(k).append(',');
            last = k;
        }
        seq.append(Jump.pill(0, true));
        eq("UNREAD,BOTTOM,NONE", seq.toString(), "未読 3 → 0 と一番下への道");
    }

    static void time() {
        TimeZone jst = TimeZone.getTimeZone("Asia/Tokyo");
        java.util.Calendar c = java.util.Calendar.getInstance(jst);
        c.clear();
        c.set(2026, java.util.Calendar.DECEMBER, 14, 9, 5, 0);
        long today = c.getTimeInMillis();
        c.set(2026, java.util.Calendar.DECEMBER, 14, 23, 30, 0);
        long now = c.getTimeInMillis();
        c.set(2026, java.util.Calendar.DECEMBER, 13, 18, 7, 0);
        long yesterday = c.getTimeInMillis();
        eq("09:05", Jump.timeText(today, now, jst), "今日は時刻だけ");
        eq("12/13 18:07", Jump.timeText(yesterday, now, jst), "前の日は月日つき");
        eq("", Jump.timeText(0, now, jst), "時刻が無い");
    }
}
