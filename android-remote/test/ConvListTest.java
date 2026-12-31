import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ConvSections;

/**
 * 一覧の題の表示（displayTitle）と区分・並べ方（ConvSections）の試験（javac と java だけ）。
 * 題は実際のセッション名の形（「<色> <状態> <印> <作業>＠<略名>」・assets/host-marks.json と session-title-refresh の例）で。
 */
public class ConvListTest {
    static int n;
    static final String P = "local_0000000";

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

    /** 1行の一覧（sessions 4）。flags は s r a f o l の並び。 */
    static String sess(int i, String title, long last, String flags, String rid) {
        return lid(i) + "," + b64(title) + "," + last + "," + flags + "," + rid + ",claude";
    }

    public static void main(String[] a) {
        title();
        sections();
        System.out.println("ConvListTest ok（" + n + "）");
    }

    static void title() {
        eq("経理", Conv.displayTitle("🔴 ⏸️ 🧮 経理＠制"), "色・状態・ジャンルの印と＠制");
        eq("経理の監査チャネル", Conv.displayTitle("🔄 📌 経理の監査チャネル＠自"), "状態・常設の印と＠自");
        eq("目次を直した", Conv.displayTitle("✅ 目次を直した＠自"), "済みの印と＠自");
        eq("並列作業の分け方を相談", Conv.displayTitle("🔴 ❓ 並列作業の分け方を相談＠制"), "色と❓と＠制");
        eq("待機中", Conv.displayTitle("🔵 ⏸️ 🎛️ 待機中＠加"), "端末の係 🎛️");
        eq("端末を停止中", Conv.displayTitle("🔄 🎛️ 端末を停止中＠自"), "状態と係");
        eq("写真を見る", Conv.displayTitle("🟡 📷 写真を見る＠板"), "旧い色の 🟡 と 📷");
        eq("工場の見回り", Conv.displayTitle("🟣 🔄 🗼 工場の見回り＠鯖"), "🗼 と＠鯖");
        eq("備品の発注", Conv.displayTitle("🟤 🔚 備品の発注＠小"), "終わりの 🔚");
        eq("雲で調べ物", Conv.displayTitle("💭 ✅ 雲で調べ物＠雲"), "クラウドの 💭 と＠雲");
        eq("補助機の掃除", Conv.displayTitle("🟠 🔵 補助機の掃除＠補"), "🟠 と 🔵");
        eq("旧い題", Conv.displayTitle("🔄 旧い題＠開"), "旧い略名＠開");
        eq("作業名だけ", Conv.displayTitle("作業名だけ"), "何も付いていない題はそのまま");
        eq("英語 API と ＠ の途中", Conv.displayTitle("✅ 英語 API と ＠ の途中"), "途中の ＠ は外さない");
        eq("連絡＠abc", Conv.displayTitle("連絡＠abc"), "漢字1字でない＠は外さない");
        eq("連絡＠制度", Conv.displayTitle("連絡＠制度"), "＠のあとが2字以上なら外さない");
        eq("見積", Conv.displayTitle("⏸️ 見積　＠制 "), "全角空白と末尾の空白");
        eq("🔴 ✅", Conv.displayTitle("🔴 ✅"), "絵文字だけの題は元のまま");
        eq("", Conv.displayTitle(""), "空");
        eq("", Conv.displayTitle(null), "null は空");
        eq("旗", Conv.displayTitle("🏳️‍🌈 旗"), "つなぎの絵文字（ZWJ・異体字選択）も外す");
        // 判定は元の題（表示用に外しても asks() は変わらない）
        List<Conv.Item> l = Conv.sessions("sessions " + sess(1, "🔴 ❓ 相談＠制", 5, "-", "-") + " " + sess(2, "✅ 済み＠制", 4, "-", "-"));
        ok(l.get(0).asks(), "元の題は ❓ を含む＝判定が効く");
        ok(!l.get(0).displayTitle().contains("❓"), "表示の題に ❓ は無い");
        eq("相談", l.get(0).displayTitle(), "Item.displayTitle");
        ok(!l.get(1).asks(), "済みは asks でない");
        // 2行目の様子
        List<Conv.Item> sb = Conv.sessions("sessions " + sess(1, "a", 5, "sr", "7") + " " + sess(2, "b", 5, "-", "-") + " " + sess(3, "c", 5, "o", "-"));
        eq("動いています・💬 返事あり・★", Conv.rowSub(sb.get(0)), "様子: 動いている・返事・★");
        eq("", Conv.rowSub(sb.get(1)), "何も無ければ空");
        eq("閲覧のみ", Conv.rowSub(sb.get(2)), "閲覧のみ");
    }

    static long T0 = 1_000_000L;

    static List<Conv.Item> items(String... rows) {
        if (rows.length == 0) return Conv.sessions("sessions -");
        StringBuilder b = new StringBuilder("sessions");
        for (String r : rows) b.append(' ').append(r);
        return Conv.sessions(b.toString());
    }

    static String order(List<ConvSections.Entry> es) {
        StringBuilder b = new StringBuilder();
        for (ConvSections.Entry e : es) {
            if (e.isHeader()) b.append('[').append(ConvSections.NAMES[e.section]).append(e.count).append(']');
            else b.append(Integer.toHexString(Integer.parseInt(e.item.lid.substring(6, 14), 16)));
        }
        return b.toString();
    }

    static void sections() {
        Set<Long> need = new HashSet<>();
        // 1 ❓（要対応）・2 返事のカードつき（要対応）・3 動いている（作業中）・4 済み・5 済み（新しい）
        List<Conv.Item> l = items(sess(1, "❓ 質問", 100, "-", "-"), sess(2, "相談", 90, "r", "7"), sess(3, "作業", 80, "r", "-"),
                sess(4, "古い", 10, "-", "-"), sess(5, "新しい済み", 50, "-", "-"));
        need.add(7L);
        eq(ConvSections.ASK, ConvSections.natural(l.get(0), need), "❓ は要対応");
        eq(ConvSections.ASK, ConvSections.natural(l.get(1), need), "返事の要る札は要対応");
        eq(ConvSections.WORK, ConvSections.natural(l.get(2), need), "recent は作業中");
        eq(ConvSections.DONE, ConvSections.natural(l.get(3), need), "それ以外は済み");
        ConvSections k = new ConvSections();
        eq("[要対応2]12[作業中1]3[済み2]54", order(k.arrange(l, need, T0, false)), "区分（要対応→作業中→済み）・区分の中は新しい順");
        List<ConvSections.Entry> es = k.arrange(l, need, T0, false);
        eq(2, es.get(0).count, "見出しの数");
        ok(es.get(0).isHeader() && !es.get(1).isHeader(), "見出しと行");
        // 返事のカードが無ければ 2 は作業中へ（要対応を出る変わりは保たない）
        Set<Long> none = new HashSet<>();
        eq("[要対応1]1[作業中2]23[済み2]54", order(k.arrange(l, none, T0 + 1000, false)), "要対応から出るのは保たない");
        // 空の区分は見出しも出さない
        eq("[済み2]54", order(new ConvSections().arrange(items(sess(4, "古い", 10, "-", "-"), sess(5, "新しい済み", 50, "-", "-")), none, T0, false)), "空の区分は見出しなし");

        // 作業中 ⇄ 済み は数十秒保つ（recent は 60 秒の推測＝動いたり止まったりで上下にちらつかない）
        ConvSections h = new ConvSections();
        List<Conv.Item> on = items(sess(3, "作業", 80, "r", "-"), sess(4, "古い", 10, "-", "-"));
        List<Conv.Item> off = items(sess(3, "作業", 80, "-", "-"), sess(4, "古い", 10, "-", "-"));
        eq("[作業中1]3[済み1]4", order(h.arrange(on, none, T0, false)), "始め");
        eq("[作業中1]3[済み1]4", order(h.arrange(off, none, T0 + 1000, false)), "recent が外れてもすぐは動かさない");
        eq("[作業中1]3[済み1]4", order(h.arrange(off, none, T0 + ConvSections.HOLD_MS - 1, false)), "保つ長さの手前");
        eq("[済み2]34", order(h.arrange(off, none, T0 + 1000 + ConvSections.HOLD_MS, false)), "保って、そのままなら済みへ");
        // 保っている間にまた動いたら変わりは取り消し（ちらつかない）
        ConvSections h2 = new ConvSections();
        h2.arrange(on, none, T0, false);
        h2.arrange(off, none, T0 + 1000, false);
        h2.arrange(on, none, T0 + 20_000, false);
        eq("[作業中1]3[済み1]4", order(h2.arrange(off, none, T0 + 50_000, false)), "戻ったら数え直し");
        eq("[作業中1]3[済み1]4", order(h2.arrange(off, none, T0 + 50_000 + ConvSections.HOLD_MS - 1, false)), "数え直しの間はまだ保つ");
        // 済み → 作業中も保つ（行が上へ跳ばない）・ただし要対応へは速い
        ConvSections h3 = new ConvSections();
        eq("[済み2]34", order(h3.arrange(items(sess(3, "作業", 80, "-", "-"), sess(4, "古い", 10, "-", "-")), none, T0, false)), "済みから始める");
        eq("[済み2]34", order(h3.arrange(on, none, T0 + 1000, false)), "動き始めてもすぐは上げない");
        eq("[要対応1]4[済み1]3", order(h3.arrange(items(sess(3, "作業", 80, "-", "-"), sess(4, "❓ 古い", 10, "-", "-")), none, T0 + 2000, false)), "要対応へは待たせない");

        // 触っている間は並べ替えない（並びを保つ・消えた会話は外す・新しい会話は末尾）
        ConvSections t = new ConvSections();
        List<Conv.Item> base = items(sess(1, "❓ 質問", 100, "-", "-"), sess(3, "作業", 80, "r", "-"), sess(4, "古い", 10, "-", "-"));
        eq("[要対応1]1[作業中1]3[済み1]4", order(t.arrange(base, none, T0, false)), "触る前");
        // 3 が要対応になり、4 の last が新しくなる（本当は並びが変わる）
        List<Conv.Item> moved = items(sess(1, "❓ 質問", 100, "-", "-"), sess(3, "❓ 作業", 80, "r", "-"), sess(4, "古い", 500, "-", "-"));
        eq("[要対応1]1[作業中1]3[済み1]4", order(t.arrange(moved, none, T0 + 1000, true)), "触っている間は並べ替えない");
        eq("[要対応1]1[作業中1]3[済み1]4", order(t.arrange(moved, none, T0 + 2000, true)), "触っている間は何度でも同じ");
        // 触っている間に会話が消える・増える
        List<Conv.Item> gone = items(sess(1, "❓ 質問", 100, "-", "-"), sess(4, "古い", 500, "-", "-"), sess(9, "新入り", 700, "-", "-"));
        eq("[要対応1]1[済み2]49", order(t.arrange(gone, none, T0 + 3000, true)), "消えた会話は外す・新しい会話は末尾の済みへ");
        // 離したら並べ直す
        eq("[要対応1]1[済み2]94", order(t.arrange(gone, none, T0 + 4000, false)), "離したら新しい順へ");
        eq("[要対応2]13[済み1]4", order(t.arrange(moved, none, T0 + 5000, false)), "離したら本当の区分へ");
        // 全部消えて触っている間は空・並びの印
        eq("", order(new ConvSections().arrange(items(), none, T0, true)), "空");
        ok(ConvSections.signature(es).contains("#0:2"), "印に見出しの数");
        ok(!ConvSections.signature(es).equals(ConvSections.signature(k.arrange(l, none, T0 + 9, false))), "並びが変われば印が変わる");
    }
}
