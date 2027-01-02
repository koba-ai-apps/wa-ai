package io.github.kobaaiapps.waai.core;

import java.util.List;

/**
 * 会話の状態の印 5 つ（Android に依らない純粋な決め・試験は StateMarkTest）。
 * <ul>
 * <li>全部の種類の AI の会話で同じ決め（上から先に当たった物）:
 *     返事待ち（{@link ConvSections#ASK}）→ 失敗 → 作業中（{@link ConvSections#WORK}）→
 *     止まっている（オフライン・{@link Presence#OFFLINE}）→ 待機中（オンライン・{@link Presence#ONLINE}）。</li>
 * <li>見た目「和紙」（明るい画面も暗い画面も・{@link #isWashi}）だけ筆で描いた専用の画像（{@code assets/marks/<asset>.png}・白の型に {@code washiColor} を塗る）・
 *     ほかの見た目（フラット暖色・レトロ）は絵文字（{@code emoji}）。</li>
 * </ul>
 */
public enum StateMark {
    WAITING("✋", "waiting", 0xFFDB4932, "state.mark_waiting"),
    FAILED("⚠️", "failed", 0xFFC47C18, "state.mark_failed"),
    WORKING("⏳", "working", 0xFF3379AB, "state.mark_working"),
    ASLEEP("💤", "asleep", 0xFF857E74, "state.mark_asleep"),
    READY("🟢", "ready", 0xFF5D8B65, "state.mark_ready");

    /** 和紙以外の見た目で出す絵文字。 */
    public final String emoji;
    /** 和紙の画像のファイル名（拡張子なし・assets/marks/&lt;asset&gt;.png）。 */
    public final String asset;
    /** 和紙の画像に塗る色（ARGB）。 */
    public final int washiColor;
    private final String labelKey;

    StateMark(String emoji, String asset, int washiColor, String labelKey) {
        this.emoji = emoji;
        this.asset = asset;
        this.washiColor = washiColor;
        this.labelKey = labelKey;
    }

    /**
     * 状態の印の決め（純粋な関数 1 つ・上から先に当たった物）。
     * {@code section} は {@link ConvSections#ASK}・{@link ConvSections#WORK}・{@link ConvSections#DONE}。
     */
    public static StateMark of(Conv.Item it, int section, boolean failed) {
        if (section == ConvSections.ASK) return WAITING;
        if (failed) return FAILED;
        if (section == ConvSections.WORK) return WORKING;
        return Presence.of(it) == Presence.ONLINE ? READY : ASLEEP;
    }

    /** 失敗の状態か（サーバーの預かりに送れなかった文がある・または CLI の書きかけが ⚠ で始まる）。 */
    public static boolean isFailed(List<SrvQ.Item> queued, String cliDraft) {
        if (queued != null) {
            for (SrvQ.Item q : queued) if (q != null && q.failed()) return true;
        }
        return cliDraft != null && cliDraft.startsWith("⚠");
    }

    /** 見た目「和紙」か（明るい画面も暗い画面も和紙＝{@link SkinTable#NOW}）。 */
    public static boolean isWashi(int skinId) {
        return SkinTable.norm(skinId) == SkinTable.NOW;
    }

    /** 見た目「和紙」か（{@link SkinTable.Roles#washi} は明るい画面だけ真なので、暗い和紙も真にする）。 */
    public static boolean isWashi(SkinTable.Roles r) {
        return r != null && !r.bevel && r.legacy;
    }

    /** 一覧に 2 台以上の PC の会話が混ざる時だけ、行に PC の短い名前を出す。 */
    public static boolean showPcName(int pcCount) {
        return pcCount >= 2;
    }

    /** 短い名前（「返事待ち」「失敗」「作業中」「止まっている」「待機中」）。 */
    public static String label(StateMark m) {
        return Msg.t((m == null ? ASLEEP : m).labelKey);
    }

    /** 待機中の説明に「すぐ送れます」を付けてよいか（オンラインで、閲覧専用・預かり待ち・can で送信不可ではない）。 */
    public static boolean canSendNow(Conv.Item it) {
        return it != null && Presence.online(it) && !it.waiting && it.sendOk();
    }

    /**
     * 押した時・乗せた時・長押し・読み上げの説明。
     * 止まっている時は今あるオフラインの説明（{@link Presence#explain}＝起こし直す／起こし直せない訳）・
     * 待機中は送れる時だけ「待機中（すぐ送れます）」（閲覧専用・送れない会話は「待機中」）・オンラインで Remote Control のつながりが分かれば併記。
     */
    public static String explain(StateMark m, Conv.Item it) {
        StateMark k = m == null ? ASLEEP : m;
        if (k == ASLEEP) return Presence.explain(it);
        String base = k == READY && canSendNow(it) ? Msg.t("state.mark_ready_note") : label(k);
        if (it == null) return base;
        String sep = Msg.t("usage.sep");
        if (!Presence.online(it)) return base + sep + Presence.explain(it);
        if (it.rc == Presence.RC_ON) return base + sep + Msg.t("state.mark_rc_on");
        if (it.rc == Presence.RC_OFF) return base + sep + Msg.t("state.mark_rc_off");
        return base;
    }

    /** 返事待ちの問いの頭を 1 行・60 字までに整える（空・null は null）。 */
    public static String clipHead(String s) {
        if (s == null) return null;
        String t = s.replaceAll("[\\r\\n\\t]+", " ").replaceAll(" {2,}", " ").trim();
        if (t.isEmpty()) return null;
        if (t.codePointCount(0, t.length()) > 60) t = t.substring(0, t.offsetByCodePoints(0, 60)) + "…";
        return t;
    }

    /**
     * 行の説明（読み上げ・長押しのパネルの補足）。「動いています」は入れない。
     * 状態の説明・返事待ちの問いの頭・返事あり・閲覧のみ・PC の名前・AI の名前を「・」でつなぐ。
     */
    public static String rowDetail(StateMark mark, Conv.Item it, String pcLabel, String askHead) {
        String sep = Msg.t("usage.sep");
        StringBuilder b = new StringBuilder();
        appendPart(b, sep, explain(mark, it));
        appendPart(b, sep, clipHead(askHead));
        if (it != null) {
            if (it.rid >= 0) appendPart(b, sep, Msg.t("cvs.row_reply"));
            if (it.ro) appendPart(b, sep, Msg.t("cvs.row_ro"));
        }
        appendPart(b, sep, pcLabel);
        if (it != null) appendPart(b, sep, Conv.srcName(it.sourceGroup()));
        return b.toString();
    }

    private static void appendPart(StringBuilder b, String sep, String part) {
        if (part == null || part.isEmpty()) return;
        if (b.length() > 0) b.append(sep);
        b.append(part);
    }
}
