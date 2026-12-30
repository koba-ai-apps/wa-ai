package io.github.kobaaiapps.waai.core;

import java.util.List;

/**
 * 会話を開いた時にどこへ置くかの決め方。
 *  1. 読んでいない塊があれば、最初の未読へ（「ここから未読」の線をそこに出す）。
 *  2. 無ければ、離れた時に覚えた位置（移って戻ると同じ所）。
 *  3. 無ければ一番下。初回（読んだ記録が無い）は全部既読＝一番下。
 * つなぎ直しで流れが送り直された時（keepPlace）は、読んでいる最中の位置を先にする（読んでいる所から飛ばさない）。
 * 以前の cvSettle（見始めの塊が揃うまで流れを隠す）は「いつ置くか」＝揃った時に 1 回だけ置く。ここは「どこへ」。
 */
public final class OpenAnchor {
    public enum Where { BOTTOM, UNREAD, POSITION }

    public final Where where;
    /** UNREAD＝最初の未読の塊・POSITION＝一番上に見えていた塊の位置（BOTTOM は -1）。 */
    public final int block;
    /** POSITION: その塊の上端からのずれ（dp）。 */
    public final int offDp;
    /** 未読の行の数（0＝無し）。 */
    public final int unread;
    /** 未読がウィンドウの先頭から続く（それより前は読み込めない）。 */
    public final boolean beforeUnloaded;
    /** 最初の未読の塊の位置（無ければ -1）。「ここから未読」の線を付ける所（どこへ置く場合でも未読があれば付ける）。 */
    public final int firstUnread;

    private OpenAnchor(Where where, int block, int offDp, int unread, boolean before, int firstUnread) {
        this.where = where;
        this.block = block;
        this.offDp = offDp;
        this.unread = unread;
        this.beforeUnloaded = before;
        this.firstUnread = firstUnread;
    }

    public static OpenAnchor decide(List<Conv.Block> blocks, ReadMarks.Entry e, boolean keepPlace) {
        if (e == null || blocks == null || blocks.isEmpty()) return new OpenAnchor(Where.BOTTOM, -1, 0, 0, false, -1);
        int first = ReadMarks.firstUnread(blocks, e.read);
        int unread = first < 0 ? 0 : ReadMarks.unreadRows(blocks, e.read);
        boolean before = first >= 0 && ReadMarks.beforeUnloaded(blocks, e.read);
        int at = ReadMarks.firstIndex(blocks, e.pos);
        if (at >= 0 && (keepPlace || first < 0)) return new OpenAnchor(Where.POSITION, at, e.posOffDp, unread, before, first);
        if (first >= 0) return new OpenAnchor(Where.UNREAD, first, 0, unread, before, first);
        return new OpenAnchor(Where.BOTTOM, -1, 0, unread, false, first);
    }

    /**
     * アプリを開き直して同じ会話を出す時。一番下で離れた（覚えた位置が無い）なら一番下（未読があっても・「ここから未読」の線は付ける）・
     * 上を読んでいたならその場所。
     */
    public static OpenAnchor resume(List<Conv.Block> blocks, ReadMarks.Entry e) {
        OpenAnchor o = decide(blocks, e, true);
        if (e == null || e.pos != null || o.where == Where.BOTTOM) return o;
        return new OpenAnchor(Where.BOTTOM, -1, 0, o.unread, o.beforeUnloaded, o.firstUnread);
    }

    /** 塊の位置が入っている行の番（道具の束は 1 行）。範囲の外は -1。 */
    public static int rowOf(List<Conv.Row> rows, int blockIndex) {
        if (blockIndex < 0) return -1;
        int c = 0;
        for (int i = 0; i < rows.size(); i++) {
            c += rows.get(i).tools != null ? rows.get(i).tools.size() : 1;
            if (blockIndex < c) return i;
        }
        return -1;
    }

    /** 行の中のどれか 1 つの塊でも seq が合うか（「ここから未読」の線を付ける行の見分け）。 */
    public static boolean rowHas(Conv.Row r, long seq) {
        if (r.block != null) return r.block.seq == seq;
        for (Conv.Block b : r.tools) if (b.seq == seq) return true;
        return false;
    }
}
