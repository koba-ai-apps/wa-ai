package io.github.kobaaiapps.waai.core;

/**
 * 会話の頭の 1 行が狭い時に何を畳むかの決め（画面に依らない・試験あり・長さは全部 px）。
 * <ol>
 * <li>足したボタン（↑ ↓）: 全部並べて題が minFold 残らなければ「⋯」の中へ（出し入れで揺れないよう、出ていない物も数える）。</li>
 * <li>それでも題が need（約 3 文字）に足りなければ順に:「‹ 一覧」を「‹」に縮める → 状態の印を畳む → AI のアイコンを畳む。</li>
 * </ol>
 * コンテキストの輪・「⋯」・「×」は畳まない。
 */
public final class HeaderFit {
    private HeaderFit() {
    }

    public static final class Plan {
        public final boolean foldActions, compactBack, hideState, hideMark;
        /** 題に残る幅。 */
        public final int title;

        Plan(boolean foldActions, boolean compactBack, boolean hideState, boolean hideMark, int title) {
            this.foldActions = foldActions;
            this.compactBack = compactBack;
            this.hideState = hideState;
            this.hideMark = hideMark;
            this.title = title;
        }
    }

    /**
     * room＝左右の余白を除いた幅。backFull・backSmall＝「‹ 一覧」と「‹」の幅（戻るが無ければ 0）。mark・state＝今出す AI のアイコンと状態の印の幅（無ければ 0）。
     * fixed＝輪・「⋯」・「×」の今の幅。allActions＝足したボタン全部の幅・shownActions＝出したい物の幅。foldReserve＝畳むかを決める時に取っておく幅
     * （出ていない状態の印・アイコン・「⋯」の分も含めた決まった値）。
     */
    public static Plan of(int room, int backFull, int backSmall, int mark, int state, int fixed, int allActions, int shownActions,
                          int foldReserve, int minFold, int need) {
        boolean fold = allActions > 0 && room - backFull - foldReserve - allActions < minFold;
        int title = room - backFull - mark - state - fixed - (fold ? 0 : shownActions);
        boolean small = false, noState = false, noMark = false;
        if (title < need && backFull > backSmall) {
            small = true;
            title += backFull - backSmall;
        }
        if (title < need && state > 0) {
            noState = true;
            title += state;
        }
        if (title < need && mark > 0) {
            noMark = true;
            title += mark;
        }
        return new Plan(fold, small, noState, noMark, title);
    }
}
