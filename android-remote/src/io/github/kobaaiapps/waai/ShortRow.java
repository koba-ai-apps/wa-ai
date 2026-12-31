package io.github.kobaaiapps.waai;

import android.content.Context;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

import io.github.kobaaiapps.waai.core.RowFit;

/** 横の 1 行。中のボタンに字の候補（長い → 短い → 画像だけ）を {@link #choices} で渡すと、行の幅に全部が収まる候補を選ぶ（押せる幅 48dp は残る）。 */
final class ShortRow extends LinearLayout {
    private final java.util.List<TextView> views = new java.util.ArrayList<>();
    private final java.util.List<String[]> texts = new java.util.ArrayList<>();

    ShortRow(Context c) {
        super(c);
        setOrientation(HORIZONTAL);
    }

    void choices(TextView v, String... longToShort) {
        v.setMinWidth(Math.round(48 * getResources().getDisplayMetrics().density));
        v.setMinimumWidth(v.getMinWidth());
        int at = views.indexOf(v);
        if (at >= 0) {
            texts.set(at, longToShort);
            requestLayout();
            return;
        }
        views.add(v);
        texts.add(longToShort);
    }

    /** 候補の無い子の分（題のように空きを使う字は、3 文字と「…」の分は残す）。 */
    private int others() {
        int sum = 0;
        for (int i = 0; i < getChildCount(); i++) {
            View ch = getChildAt(i);
            if (ch.getVisibility() == GONE) continue;
            LayoutParams lp = (LayoutParams) ch.getLayoutParams();
            sum += lp.leftMargin + lp.rightMargin;
            if (views.contains(ch)) continue;
            if (lp.weight == 0) {
                ch.measure(MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED), MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED));
                sum += lp.width >= 0 ? lp.width : ch.getMeasuredWidth();
            } else if (ch instanceof TextView && ((TextView) ch).length() > 0) {
                TextView t = (TextView) ch;
                String s = t.getText().toString();
                String head = s.codePointCount(0, s.length()) <= 3 ? s : s.substring(0, s.offsetByCodePoints(0, 3)) + "…";
                sum += (int) Math.ceil(t.getPaint().measureText(head)) + t.getPaddingLeft() + t.getPaddingRight();
            }
        }
        return sum;
    }

    @Override
    protected void onMeasure(int ws, int hs) {
        if (!views.isEmpty() && MeasureSpec.getMode(ws) != MeasureSpec.UNSPECIFIED) {
            int avail = MeasureSpec.getSize(ws) - getPaddingLeft() - getPaddingRight() - others();
            int[][] w = new int[views.size()][];
            for (int i = 0; i < w.length; i++) {
                TextView v = views.get(i);
                w[i] = new int[v.getVisibility() == GONE ? 1 : texts.get(i).length];
                for (int k = 0; v.getVisibility() != GONE && k < w[i].length; k++) {
                    int text = (int) Math.ceil(v.getPaint().measureText(texts.get(i)[k])) + v.getPaddingLeft() + v.getPaddingRight();
                    w[i][k] = Math.max(v.getMinWidth(), text);
                }
            }
            int[] at = RowFit.pick(avail, w);
            for (int i = 0; i < at.length; i++) {
                String s = texts.get(i)[at[i]];
                if (!s.contentEquals(views.get(i).getText())) views.get(i).setText(s);
            }
        }
        super.onMeasure(ws, hs);
    }
}
