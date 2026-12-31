package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * 画面の並び（持ち主が選んだ案・PC 版と同じ）。並びはここだけで決める（試験 OrderTest）。
 * {@link #SEP} は区切り線＝前と後ろに中身がある所だけに入る。
 */
public final class Order {
    private Order() {
    }

    public static final String SEP = "|";

    /** 下の入力の段（左から）: モデルのカード・添付・「/」・音声・止める（作業中だけ）・送信。 */
    public static final String[] INPUT = {"model", "attach", "slash", "voice", "stop", "send"};
    /** 一覧の行の長押し（上から）。 */
    public static final String[] ROW = {"pin", "move", "rename", "keep", SEP, "archive", SEP, "close"};
    /** 題の「⋯」の【この会話】（上から）。prev・next は畳んだ時だけ。 */
    public static final String[] CHAT = {"urgent", "prev", "next", "toc", "side", SEP, "front", "terminal", "handoff", SEP, "rename", "keep"};
    /** PC 預かりの行のボタン（左から）。now＝今すぐ（再開）。 */
    public static final String[] QUEUED = {"edit", "close", "now", "cancel"};
    /** 一覧の行の印（左から）。 */
    public static final String[] MARKS = {"state", "logo", "name", "star", "pin", "restart", "unread", "pc", "time"};
    /** プロジェクトの見出しの右（左から）: 並べ替え「≡」・開く・「⋯」。 */
    public static final String[] HEADER = {"sort", "open", "more"};

    /** order の順に、items にある物だけを並べる。区切りは sep（前後に物が無い所・続く区切りは入れない）。 */
    public static <T> List<T> arrange(String[] order, Map<String, T> items, T sep) {
        List<T> out = new ArrayList<>();
        boolean cut = false;
        for (String k : order) {
            if (SEP.equals(k)) {
                cut = !out.isEmpty();
                continue;
            }
            T v = items.get(k);
            if (v == null) continue;
            if (cut && sep != null) out.add(sep);
            cut = false;
            out.add(v);
        }
        return out;
    }
}
