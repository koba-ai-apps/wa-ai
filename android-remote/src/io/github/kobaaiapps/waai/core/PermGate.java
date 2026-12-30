package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.List;
import java.util.regex.Pattern;

/**
 * 許可のカードと全文のウィンドウで「中身が見えないまま許可を押せない」を守る決め（Android に依らない・px）。
 * 行の下端は Layout.getLineBottom の値＝日本語など代わりの書体で行が高くなっても合う。試験 AskTest。
 */
public final class PermGate {
    /** 本文の切り方: 見え方（AskLayout.BODY_*）・出す行数・本文の所の高さ。 */
    public static final class Plan {
        public final int state, shown, px;

        Plan(int state, int shown, int px) {
            this.state = state;
            this.shown = shown;
            this.px = px;
        }
    }

    /** ボタンの並びが「内容を確かめる」（許可を置かない）。 */
    private boolean open;
    private int openAt = -1;   // 足りないと決めた時のパネルの高さ

    public boolean open() {
        return open;
    }

    /** 別の問い・別の中身＝決め直す。 */
    public void reset() {
        open = false;
        openAt = -1;
    }

    /** avail px に丸ごと入る行の数。 */
    public static int fitLines(int[] bottoms, int avail) {
        int n = 0;
        while (n < bottoms.length && bottoms[n] <= avail) n++;
        return n;
    }

    /** room＝本文の所の上限・top と bottom＝本文の上下の余白・mark＝「ほか N 行」の印の高さ。 */
    public static Plan plan(int[] bottoms, int top, int bottom, int room, int mark) {
        int total = bottoms.length;
        int fit = fitLines(bottoms, room - top - bottom), withMark = fitLines(bottoms, room - top - bottom - mark);
        int state = AskLayout.permBody(total, fit, withMark);
        int shown = state == AskLayout.BODY_FULL ? total : Math.max(1, Math.min(withMark, total - 1));
        int px = state == AskLayout.BODY_FULL || total == 0 ? room : top + bottoms[shown - 1];
        return new Plan(state, shown, px);
    }

    /**
     * 置いた後の見えている高さ（seen・-1＝まだ分からない）と合わせて決める。出すはずの行がパネルに切られていれば足りない。
     * 一度足りないと決めたら、パネルの高さ（board）が同じ間は戻さない（ボタンの並びが行ったり来たりしない）。
     * 返りは見え方（AskLayout.BODY_*）。並びが替わったかは前後の {@link #open} で分かる。
     */
    public int decide(Plan plan, int[] bottoms, int top, int seen, int board) {
        int state = plan.state;
        if (seen >= 0 && plan.shown > 0 && bottoms.length > 0 && seen < top + bottoms[plan.shown - 1] - 1) state = AskLayout.BODY_OPEN;
        if (openAt >= 0 && openAt == board) state = AskLayout.BODY_OPEN;
        open = state == AskLayout.BODY_OPEN;
        openAt = open ? board : -1;
        return state;
    }

    // ---- 「ほか N 行」の印

    public interface Mark {
        boolean shown();

        String text();

        void text(String s);

        void shown(boolean on);
    }

    /** text＝null なら隠す。隠れた字は触らず、変わった物だけ入れる（入れるたびに組み直しが走り、判定が止まらなくなる）。 */
    public static void mark(Mark m, String text) {
        if (text != null && !text.equals(m.text())) m.text(text);
        if (m.shown() != (text != null)) m.shown(text != null);
    }

    // ---- 全文のウィンドウ

    public interface Btn {
        void enable(boolean on);

        void focus();
    }

    /** 全文のウィンドウで、本文が 3 行（短ければ全部）見えているか。seen＝覆いを除いた本文の見えている高さ。 */
    public static boolean fullSeen(int[] bottoms, int top, int seen) {
        return bottoms.length == 0 || seen >= top + bottoms[Math.min(AskLayout.PERM_MIN_LINES, bottoms.length) - 1];
    }

    /**
     * 全文のウィンドウのボタン: 守りの間（armed でない）はどれも押せない・許可は本文が見えている時だけ。覚える許可（keeps＝この会話の間・いつも）は、
     * 覚える内容（rules）も見えている時だけ。フォーカス（deny・要らない時は null）は有効にした後に当てる＝無効のうちに当てると効かない。
     */
    public static void full(List<? extends Btn> allows, List<? extends Btn> keeps, List<? extends Btn> denies, boolean armed,
                            boolean seen, boolean rules, Btn deny) {
        for (Btn b : allows) b.enable(armed && seen);
        for (Btn b : keeps) b.enable(armed && seen && rules);
        for (Btn b : denies) b.enable(armed);
        if (armed && deny != null) deny.focus();
    }

    // ---- 押せるか・見えているか（画面はここの返りだけで決める）

    /** 全文のウィンドウを開いてから許可・拒否が押せるまで（ms）。 */
    public static final int FULL_ARM_MS = 800;

    public static boolean fullArmed(long opened, long now) {
        return now - opened >= FULL_ARM_MS;
    }

    /** カードのボタンが押せるか: 守りの明けた後で忙しくない時。許可は本文が見えている（全部か「ほか N 行」付き）時だけ。 */
    public static boolean enabled(boolean armed, boolean busy, boolean allow, int body) {
        return armed && !busy && (!allow || body == AskLayout.BODY_FULL || body == AskLayout.BODY_MORE);
    }

    /** その行に置くボタン: 足りない（open）時は許可を置かない。 */
    public static List<String> place(List<String> row, boolean open) {
        if (!open) return row;
        List<String> out = new ArrayList<>();
        for (String c : row) if (!AskLayout.allows(c)) out.add(c);
        return out;
    }

    /** カードの本文の所の見えている高さ（-1＝まだ置いていない）。覚える内容が切れていれば 0（足りない）。 */
    public static int seen(int height, int visible, boolean rulesCut) {
        if (rulesCut) return 0;
        return height > 0 ? visible : -1;
    }

    /** 全文のウィンドウの本文の見えている高さ: 下に続きがある時は「▼ 続き」が覆う分を引く。 */
    public static int fullVisible(int visible, int content, int view, int cover) {
        return content > view ? visible - cover : visible;
    }

    /** 全文のウィンドウで覚える内容を読めたか: 切れていなくて、下まで送ってある（無ければ読めた扱い）。 */
    public static boolean known(boolean rules, boolean whole, boolean below) {
        return !rules || whole && !below;
    }

    // ---- サーバーが切った中身

    /** サーバーが長い中身を切った時の印「（以下 N 字省略…」（どこにあっても拾う）。 */
    private static final Pattern CUT = Pattern.compile("\uff08\u4ee5\u4e0b\\s*[0-9,]+\\s*\u5b57\u7701\u7565");

    public static boolean cut(String detail) {
        return detail != null && CUT.matcher(detail).find();
    }

    // ---- 覚える内容

    /** サーバーが中身の一番後ろに足す見出し（pc_remote の HOOKPERM_SHOW_HEAD）。 */
    private static final String RULES = "\n\u2015\u2015 \u300c\u3053\u306e\u4f1a\u8a71\u306e\u9593\u306f\u8a31\u53ef\u300d\u3067\u899a\u3048\u308b\u5185\u5bb9 \u2015\u2015\n";

    /**
     * 「この会話の間は許可」を出す問いで、ボタンのすぐ上に足す「覚える内容」の写し（見出し付き・出さない問いや無い時は null）。
     * 本文からは外さない＝本文はいつも全部（中身に見出しと同じ字があっても、後ろが隠れない）。
     */
    public static String rulesCopy(String detail, List<? extends List<String>> rows) {
        boolean session = false;
        for (List<String> row : rows) session |= row.contains("allow_session");
        if (!session || detail == null) return null;
        int i = detail.lastIndexOf(RULES);
        return i < 0 ? null : detail.substring(i + 1);
    }

    /** 覚える許可（この会話の間・いつも）＝覚える内容が見えている時だけ押せる。 */
    public static boolean keeps(String choice) {
        return "allow_session".equals(choice) || "allow_always".equals(choice);
    }
}
