package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * （要件の正は
 * {@code } 版 2）: 会話のプロジェクトのタブの中身（Android に依らない・試験あり）。
 * <ul>
 * <li>タブに並べるのは、開いている会話と<b>同じプロジェクト</b>の会話。<b>一覧のそのプロジェクトの群と同じ規則</b>（絞り込み・オフラインを隠す・ピン留め・
 *     並べる順）で作る。今開いている会話はいつも出す（オフラインでも）。未分類の会話・プロジェクトを使えないサーバー（古いサーバー）では帯を出さない。</li>
 * <li>帯は出すタブが {@link #MIN_TABS}（2）本以上の時だけ。1 本なら出さない。</li>
 * <li>星付きの会話も、入っているプロジェクトのタブには並ぶ（一覧では「★ 星」の群にだけ出るが、タブは「どのプロジェクトの会話か」で決める）。</li>
 * <li>一覧の見出しの「開く」＝そのプロジェクトで一番新しく動いた会話（{@link #newest}・ピン留めでも並びの先頭でもない）。0 本なら灰色。</li>
 * <li>横スワイプで隣のタブ（{@link #swipe}・画面の左右の端と、横に送れる枠・表の上では効かせない・先頭と末尾で止まる）。</li>
 * <li>切り替える全部の道（タブ・スワイプ・「開く」）で、確かめは出さない（書きかけの文は会話ごとに残る＝そのまま切り替える・添付も担当が持っていて切り替えで失われない）。</li>
 * <li>種類（Claude・Codex・Antigravity・ACP・裏・CLI・Orca）ごとの分岐は無い。</li>
 * </ul>
 */
public final class ConvTabs {
    private ConvTabs() {
    }

    /** 帯を出すタブの数の下限。 */
    public static final int MIN_TABS = 2;
    /** スワイプ: 左右の端（dp）・はらった長さの下限（dp）・かける時間の上限（ms＝長押しの選択と取り合わない）。縦の動きが横の 1/3 以下の時だけ。 */
    public static final int EDGE_DP = 24, SWIPE_DP = 72, SWIPE_MS = 450;

    // ---- 言葉（一般の用語）

    public static String OPEN() {
        return Msg.t("tabs.open");
    }
    public static String OPEN_NONE() {
        return Msg.t("tabs.open_none");
    }
    /** タブの題（一覧の行と同じ整形）。 */
    public static String label(Conv.Item it) {
        return it.title.isEmpty() ? Msg.t("conv.untitled") : it.displayTitle();
    }

    // ---- 中身

    /**
     * プロジェクトごとの、タブ（と「開く」）に出す会話（プロジェクトの番号 → 行・一覧と同じ並び・手で決めた順のプロジェクト）。
     * items はサーバーの一覧・picked は AI の絞り込み・need は返事の要るカードの番号・pinned はピン留め・openLid は今開いている会話の番号（一覧を出している間は null）・
     * sections はタブ用の区分の持ち物（一覧の物とは別に持つ）・sort は一覧の並べる順（{@link ListGroup#RECENT} など）。
     * サーバーが proj を言わなければ（snap が null か can が偽）空。
     */
    public static Map<String, List<ListGroup.Row>> projects(List<Conv.Item> items, Set<String> picked, Set<Long> need, boolean showOffline,
                                                            Set<String> pinned, String openLid, ConvSections sections, int sort, boolean canMeta,
                                                            Map<String, ListGroup.Meta> metas, long now, Proj.Snap snap) {
        return projects(items, picked, need, showOffline, pinned, openLid, sections, sort, canMeta, metas, now, snap, null);
    }

    /** archived＝アーカイブした会話の番号（一覧と同じ＝隠す・今開いている会話だけ出す）。 */
    public static Map<String, List<ListGroup.Row>> projects(List<Conv.Item> items, Set<String> picked, Set<Long> need, boolean showOffline,
                                                            Set<String> pinned, String openLid, ConvSections sections, int sort, boolean canMeta,
                                                            Map<String, ListGroup.Meta> metas, long now, Proj.Snap snap, Set<String> archived) {
        Map<String, List<ListGroup.Row>> out = new LinkedHashMap<>();
        if (snap == null || !snap.can || items == null || sections == null) return out;
        List<Conv.Item> shown = Conv.pick(items, picked, need);
        if (openLid != null && !has(shown, openLid)) {   // 絞り込みで外れた会話でも、今開いている会話はいつも出す
            Conv.Item o = find(items, openLid);
            if (o != null) {
                shown = new ArrayList<>(shown);
                shown.add(o);
            }
        }
        Offline.Result off = Offline.filter(shown, showOffline, pinned, openLid, archived);
        List<ConvSections.Entry> entries = sections.arrange(off.shown, need, now, false);
        // 星の群へ分けない（星付きも入っているプロジェクトのタブに並ぶ）
        List<ListGroup.Group> gs = ListGroup.build(entries, new ListGroup.View(ListGroup.MANUAL, sort, false), canMeta,
                metas == null ? new java.util.HashMap<String, ListGroup.Meta>() : metas, now, snap);
        for (ListGroup.Group g : gs) if (g.projId != null) out.put(g.projId, g.rows);
        return out;
    }

    private static boolean has(List<Conv.Item> l, String lid) {
        return find(l, lid) != null;
    }

    private static Conv.Item find(List<Conv.Item> l, String lid) {
        for (Conv.Item it : l) if (it.lid.equals(lid)) return it;
        return null;
    }

    /** 一番新しく動いた会話の番号（同じなら並びの先の方・無ければ null）。 */
    public static String newest(List<ListGroup.Row> rows) {
        ListGroup.Row best = null;
        if (rows != null) for (ListGroup.Row r : rows) if (best == null || r.item.last > best.item.last) best = r;
        return best == null ? null : best.item.lid;
    }

    /** 開いている会話の帯。show が偽なら出さない。 */
    public static final class Strip {
        public static final Strip NONE = new Strip(null, null, new ArrayList<ListGroup.Row>(), -1);
        public final String projId, projName;
        public final List<ListGroup.Row> rows;
        /** 開いている会話の位置（無ければ -1）。 */
        public final int cur;

        Strip(String projId, String projName, List<ListGroup.Row> rows, int cur) {
            this.projId = projId;
            this.projName = projName;
            this.rows = rows;
            this.cur = cur;
        }

        /** 帯を出すか（開いている会話がこの中にあり、2 本以上）。 */
        public boolean show() {
            return cur >= 0 && rows.size() >= MIN_TABS;
        }

        /** 隣の会話（dir＝-1 前・+1 次）。先頭の前・末尾の次・帯が出ない時は null（回らない）。 */
        public ListGroup.Row neighbor(int dir) {
            if (!show() || dir == 0) return null;
            int i = cur + (dir < 0 ? -1 : 1);
            return i < 0 || i >= rows.size() ? null : rows.get(i);
        }

        /** 並び（番号の列）と今の位置の印＝変わったら今のタブを見える所へ送り直す。 */
        public String structSig() {
            StringBuilder b = new StringBuilder(String.valueOf(projId)).append('@').append(cur);
            for (ListGroup.Row r : rows) b.append('|').append(r.item.lid);
            return b.toString();
        }
    }

    /** 開いている会話（lid）のプロジェクトの帯（byProject は {@link #projects} の戻り）。未分類・古いサーバー・見つからない時は {@link Strip#NONE}。 */
    public static Strip strip(Map<String, List<ListGroup.Row>> byProject, Proj.Snap snap, String lid) {
        if (byProject == null || snap == null || !snap.can || lid == null) return Strip.NONE;
        String id = snap.projectOf(lid);
        if (id == null) return Strip.NONE;
        List<ListGroup.Row> rows = byProject.get(id);
        if (rows == null) return Strip.NONE;
        int cur = -1;
        for (int i = 0; i < rows.size(); i++) {
            if (rows.get(i).item.lid.equals(lid)) {
                cur = i;
                break;
            }
        }
        Proj.Project pj = snap.project(id);
        return new Strip(id, Proj.displayName(pj), rows, cur);
    }

    // ---- スワイプ

    /**
     * 本文を指ではらった結果。+1＝次のタブ（左へはらった）・-1＝前のタブ（右へはらった）・0＝何もしない。
     * dx・dy は押してから離すまでに動いた長さ（px）・ms はかかった時間・downX は押した所の横の位置（パネルの左端から）・width はパネルの幅・density は dp の倍率。
     * excluded は押した所が横に送れる枠・表の上か。画面の左右の端（{@link #EDGE_DP}）は戻る操作と取り合うので効かせない。
     */
    public static int swipe(float dx, float dy, long ms, float downX, float width, float density, boolean excluded) {
        if (excluded || width <= 0 || density <= 0) return 0;
        float edge = EDGE_DP * density;
        if (downX < edge || downX > width - edge) return 0;
        if (ms > SWIPE_MS) return 0;
        float ax = Math.abs(dx), ay = Math.abs(dy);
        if (ax < SWIPE_DP * density || ay * 3 > ax) return 0;
        return dx < 0 ? 1 : -1;
    }
}
