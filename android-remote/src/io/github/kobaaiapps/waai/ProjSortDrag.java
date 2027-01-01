package io.github.kobaaiapps.waai;

import android.content.Context;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.widget.ScrollView;

import java.util.ArrayList;
import java.util.List;

import io.github.kobaaiapps.waai.core.ProjOrder;

/**
 * プロジェクトの群を手で並べ替え（caps projo）: 見出しを長押しして持ち上げ、上下に動かして離すと、群の順が替わる。
 * 「≡」をやめて見出しの長押しにした（「≡」は触れた瞬間に持ち上がり、スクロールの指が当たると動いてしまった）。長押しの前に指が動けば
 * スクロール・離せば開閉で、どちらも今までどおり。「開く」「⋯」の上では始まらない（押しを先に取る）。持ち上げた後は離しても開閉しない。
 * 画面の上下の端へ近づくと自動でスクロールする。ほかの群は動かす群の高さぶんずれて、落ちる場所を見せる。
 * 決め（落ちる位置・ずれ）は core/ProjOrder（試験あり）。落とした結果の並び（全部の id）は {@link Done} へ。
 */
final class ProjSortDrag implements View.OnTouchListener {
    interface Done {
        /** 落とした結果の全部の順（同じ並びなら呼ばない）。 */
        void drop(List<String> ids);

        /** 指が見出しに触れている間（一覧を描き直すと、長押しの途中の見出しが消える）。 */
        void touching(boolean on);
    }

    private final Context c;
    private final ScrollView scroll;
    private final List<View> cards;
    private final List<String> ids;
    private final int idx;
    private final Done done;
    private float downX, downY, dy;
    private View held;   // 長押しを待っている・持ち上げた見出し
    private final Runnable lift = new Runnable() {
        public void run() {
            lift();
        }
    };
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
                on = false;
                held = null;
                if (cards.size() < 2 || idx < 0 || idx >= cards.size()) return false;
                held = v;
                downX = e.getRawX();
                downY = lastRaw = e.getRawY();
                done.touching(true);
                v.postDelayed(lift, ViewConfiguration.getLongPressTimeout());
                return !v.isClickable();   // 押せる見出しは、開閉の押しもそのまま受ける
            case MotionEvent.ACTION_MOVE:
                lastRaw = e.getRawY();
                if (on) {
                    layout();
                    return true;
                }
                if (held != null && ProjOrder.slipped(e.getRawX() - downX, lastRaw - downY, ViewConfiguration.get(c).getScaledTouchSlop())) stopWaiting();
                return false;
            case MotionEvent.ACTION_POINTER_DOWN:
                if (!on) stopWaiting();
                return on;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                boolean was = on;
                lastRaw = e.getRawY();
                if (was) finish(v, e.getActionMasked() == MotionEvent.ACTION_UP);
                stopWaiting();
                done.touching(false);
                return was;
            default:
                return on;
        }
    }

    /** 長押しを待つのをやめる。 */
    private void stopWaiting() {
        if (held != null) held.removeCallbacks(lift);
        held = null;
    }

    /** 長押しになった＝持ち上げる。見出しの押し（開閉）は取り消す。 */
    private void lift() {
        View v = held;
        if (v == null || on || !v.isAttachedToWindow()) return;
        MotionEvent off = MotionEvent.obtain(0, 0, MotionEvent.ACTION_CANCEL, 0, 0, 0);
        v.onTouchEvent(off);
        off.recycle();
        on = true;
        from = to = idx;
        downY = lastRaw;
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
    }

    private void finish(View v, boolean up) {
        on = false;
        scroll.removeCallbacks(auto);
        noIntercept(v, false);
        layout();
        int dest = to;
        for (View k : cards) {
            k.setTranslationY(0f);
            k.setElevation(0f);
            k.setAlpha(1f);
        }
        if (up && dest != from) done.drop(ProjOrder.move(new ArrayList<>(ids), from, dest));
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
