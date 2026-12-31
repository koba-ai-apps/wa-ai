package io.github.kobaaiapps.waai;

import android.content.Context;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ScrollView;

import java.util.ArrayList;
import java.util.List;

import io.github.kobaaiapps.waai.core.ProjOrder;

/**
 * 見出しの「≡」を押して持ち上げ、上下に動かして離すと、群の順が替わる。
 * 見出し全体の長押しにはしない（スクロール・開閉と取り違えない）＝「≡」の上でだけ動く。持ち上げている間は親のスクロールを奪わず、
 * 画面の上下の端へ近づくと自動でスクロールする。ほかの群は動かす群の高さぶんずれて、落ちる場所を見せる。
 * 決め（落ちる位置・ずれ）は core/ProjOrder（試験あり）。落とした結果の並び（全部の id）は {@link Done} へ。
 */
final class ProjSortDrag implements View.OnTouchListener {
    interface Done {
        /** 落とした結果の全部の順（同じ並びなら呼ばない）。 */
        void drop(List<String> ids);
    }

    private final Context c;
    private final ScrollView scroll;
    private final List<View> cards;
    private final List<String> ids;
    private final int idx;
    private final Done done;
    private float downY, dy;
    private int scroll0, from, to;
    private int[] tops, heights;
    private int span;
    private boolean on;
    private final Runnable auto = new Runnable() {
        public void run() {
            if (!on) return;
            int[] loc = new int[2];
            scroll.getLocationOnScreen(loc);
            float y = lastRaw - loc[1];
            int edge = dp(72), step = dp(10);
            int before = scroll.getScrollY();
            if (y < edge) scroll.scrollBy(0, -step);
            else if (y > scroll.getHeight() - edge) scroll.scrollBy(0, step);
            if (scroll.getScrollY() != before) layout();
            scroll.postDelayed(this, 16);
        }
    };
    private float lastRaw;

    /** cards・ids＝今の画面の順に並んだプロジェクトの群のカードと番号（このカードは idx 番目）。 */
    ProjSortDrag(Context c, ScrollView scroll, List<View> cards, List<String> ids, int idx, Done done) {
        this.c = c;
        this.scroll = scroll;
        this.cards = cards;
        this.ids = ids;
        this.idx = idx;
        this.done = done;
    }

    private int dp(float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    private static void noIntercept(View v, boolean on) {
        for (android.view.ViewParent p = v.getParent(); p != null; p = p.getParent()) p.requestDisallowInterceptTouchEvent(on);
    }

    public boolean onTouch(View v, MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                if (cards.size() < 2 || idx < 0 || idx >= cards.size()) return false;
                on = true;
                from = to = idx;
                downY = e.getRawY();
                lastRaw = downY;
                scroll0 = scroll.getScrollY();
                tops = new int[cards.size()];
                heights = new int[cards.size()];
                for (int i = 0; i < cards.size(); i++) {
                    View k = cards.get(i);
                    tops[i] = k.getTop() - margin(k, true);
                    heights[i] = k.getHeight() + margin(k, true) + margin(k, false);
                }
                span = heights[idx];
                noIntercept(v, true);
                v.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
                View me = cards.get(idx);
                me.setElevation(dp(12));
                me.setAlpha(0.92f);
                scroll.post(auto);
                return true;
            case MotionEvent.ACTION_MOVE:
                if (!on) return false;
                lastRaw = e.getRawY();
                layout();
                return true;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                if (!on) return false;
                on = false;
                scroll.removeCallbacks(auto);
                noIntercept(v, false);
                boolean up = e.getActionMasked() == MotionEvent.ACTION_UP;
                lastRaw = e.getRawY();
                layout();
                int dest = to;
                for (View k : cards) {
                    k.setTranslationY(0f);
                    k.setElevation(0f);
                    k.setAlpha(1f);
                }
                if (up && dest != from) {
                    List<String> now = new ArrayList<>(ids);
                    done.drop(ProjOrder.move(now, from, dest));
                }
                return true;
            default:
                return on;
        }
    }

    private static int margin(View k, boolean top) {
        ViewGroup.LayoutParams lp = k.getLayoutParams();
        if (!(lp instanceof ViewGroup.MarginLayoutParams)) return 0;
        return top ? ((ViewGroup.MarginLayoutParams) lp).topMargin : ((ViewGroup.MarginLayoutParams) lp).bottomMargin;
    }

    /** 指の位置（とスクロールの動き）から、動かす群の見た目の位置と、ほかの群のずれを決める。 */
    private void layout() {
        dy = (lastRaw - downY) + (scroll.getScrollY() - scroll0);
        // 先頭より上・最後より下へは出さない
        float minDy = tops[0] - tops[from], maxDy = tops[tops.length - 1] + heights[heights.length - 1] - tops[from] - heights[from];
        dy = Math.max(minDy, Math.min(maxDy, dy));
        to = ProjOrder.target(tops, heights, from, dy);
        for (int i = 0; i < cards.size(); i++) {
            View k = cards.get(i);
            k.setTranslationY(i == from ? dy : ProjOrder.shift(i, from, to, span));
        }
    }
}
