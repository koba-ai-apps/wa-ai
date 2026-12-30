package io.github.kobaaiapps.waai;

import android.content.Context;
import android.view.MotionEvent;
import android.view.View;
import android.widget.FrameLayout;

/**
 * 画面共有の「Ctrl」の列を載せる全面の層。出している間、列の外を触った 1 回は PC へ送らずに列を閉じる。
 * 「Ctrl」ボタンの上の触りは通す（もう一度押して閉じる・指を置いたまま別の指で字を押す）。
 */
final class CtrlStrip extends FrameLayout {
    interface Host {
        /** 画面の座標が「Ctrl」ボタンの上か。 */
        boolean onCtrlButton(float rawX, float rawY);

        /** 列の外を触った。 */
        void outside();
    }

    private final Host host;
    private View box;
    private boolean eating;   // 外を触った指が離れるまで

    CtrlStrip(Context c, Host host) {
        super(c);
        this.host = host;
        setVisibility(GONE);
        setMotionEventSplittingEnabled(true);
    }

    /** 列を出す（box は幅と高さと場所を持つ LayoutParams で）。 */
    void show(View b, LayoutParams lp) {
        if (box != null) removeView(box);
        box = b;
        addView(b, lp);
        setVisibility(VISIBLE);
    }

    void hide() {
        if (box != null) box.setVisibility(GONE);
        if (!eating) setVisibility(GONE);
    }

    private boolean onBox(MotionEvent e) {
        return box != null && box.getVisibility() == VISIBLE && e.getX() >= box.getLeft() && e.getX() < box.getRight()
                && e.getY() >= box.getTop() && e.getY() < box.getBottom();
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent e) {
        int am = e.getActionMasked();
        if (eating) {
            if (am == MotionEvent.ACTION_UP || am == MotionEvent.ACTION_CANCEL) {
                eating = false;
                if (box == null || box.getVisibility() != VISIBLE) setVisibility(GONE);
            }
            return true;
        }
        if (am == MotionEvent.ACTION_DOWN && !onBox(e)) {
            if (box == null || box.getVisibility() != VISIBLE || host.onCtrlButton(e.getRawX(), e.getRawY())) return false;
            eating = true;
            host.outside();
            return true;
        }
        super.dispatchTouchEvent(e);
        return true;   // 列の隙間も下へ通さない
    }
}
