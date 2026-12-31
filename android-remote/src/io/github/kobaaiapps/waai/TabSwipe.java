package io.github.kobaaiapps.waai;

import android.content.Context;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;

import io.github.kobaaiapps.waai.core.ConvTabs;

/**
 * 会話の本文を左右にはらうと隣のタブへ。判定は core/ConvTabs.swipe（端の 24dp・長さ・縦が横の 1/3 以下・かけた時間）。
 * <b>触りを横取りしない</b>（見るだけ）＝縦のスクロール・字の選択・押しは今のまま。指を離した時に、押してから離すまでの動きだけで決める（決まった時は子へ ACTION_CANCEL を渡す）。
 * 横に送れるコードの枠・表（{@link #NO_SWIPE} の印を付けた物）・横に送れる部品・入力欄の上では効かせない。
 */
final class TabSwipe extends FrameLayout {
    /** 効かせない部品に付ける印（setTag）。 */
    static final Object NO_SWIPE = new Object();

    interface Host {
        /** 今、はらいを受けてよいか（会話の本文を出している・帯が出ている）。 */
        boolean active();

        /** はらいが決まった（+1＝次のタブ・-1＝前のタブ）。 */
        void swiped(int dir);
    }

    private final Host host;
    private float downX, downY;
    private long downAt;
    private boolean live, excluded;

    TabSwipe(Context c, Host host) {
        super(c);
        this.host = host;
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                live = host.active();
                if (live) {
                    downX = e.getX();
                    downY = e.getY();
                    downAt = e.getEventTime();
                    excluded = excludedAt(this, downX, downY);
                }
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
                live = false;   // 2 本指（拡大など）は取り合わない
                break;
            case MotionEvent.ACTION_CANCEL:
                live = false;
                break;
            case MotionEvent.ACTION_UP:
                if (live) {
                    live = false;
                    float d = getResources().getDisplayMetrics().density;
                    int dir = ConvTabs.swipe(e.getX() - downX, e.getY() - downY, e.getEventTime() - downAt, downX, getWidth(), d, excluded);
                    if (dir != 0) {
                        // 決まった時は子へ UP ではなく CANCEL を渡す（下のリンク・ボタン・行が同時に押されない）
                        MotionEvent cancel = MotionEvent.obtain(e);
                        cancel.setAction(MotionEvent.ACTION_CANCEL);
                        boolean r = super.dispatchTouchEvent(cancel);
                        cancel.recycle();
                        host.swiped(dir);
                        return r;
                    }
                }
                break;
            default:
                break;
        }
        return super.dispatchTouchEvent(e);
    }

    /** (x, y)（root の中の位置）にある一番奥の部品から上へ辿り、はらいを効かせない部品があるか。 */
    static boolean excludedAt(View root, float x, float y) {
        View v = root;
        float px = x, py = y;
        boolean bad = false;
        while (true) {
            if (isNoSwipe(v)) bad = true;
            if (!(v instanceof ViewGroup)) break;
            ViewGroup g = (ViewGroup) v;
            View hit = null;
            float hx = 0, hy = 0;
            for (int i = g.getChildCount() - 1; i >= 0; i--) {
                View ch = g.getChildAt(i);
                if (ch.getVisibility() != View.VISIBLE) continue;
                float cx = px + g.getScrollX() - ch.getLeft(), cy = py + g.getScrollY() - ch.getTop();
                if (cx >= 0 && cy >= 0 && cx < ch.getWidth() && cy < ch.getHeight()) {
                    hit = ch;
                    hx = cx;
                    hy = cy;
                    break;
                }
            }
            if (hit == null) break;
            v = hit;
            px = hx;
            py = hy;
        }
        return bad;
    }

    private static boolean isNoSwipe(View v) {
        Object t = v.getTag();
        return v instanceof HorizontalScrollView || v instanceof EditText || t == NO_SWIPE || t instanceof CopyMenu.CodeTag
                || v.canScrollHorizontally(1) || v.canScrollHorizontally(-1);
    }
}
