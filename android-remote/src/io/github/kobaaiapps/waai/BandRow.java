package io.github.kobaaiapps.waai;

import android.content.Context;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

import io.github.kobaaiapps.waai.core.RowFit;

/** 一覧のプロジェクトの見出しの帯。右のボタンの幅を先に取り、名前は残りで「…」に縮める（決めは core/RowFit.head）。 */
final class BandRow extends LinearLayout {
    TextView name, open;
    View badge, dot;
    String openWord;
    private static final String OPEN_ICON = "↗";

    BandRow(Context c) {
        super(c);
        setOrientation(HORIZONTAL);
    }

    @Override
    protected void onMeasure(int ws, int hs) {
        if (name != null && MeasureSpec.getMode(ws) != MeasureSpec.UNSPECIFIED) fit(MeasureSpec.getSize(ws));
        super.onMeasure(ws, hs);
    }

    private void fit(int width) {
        int avail = width - getPaddingLeft() - getPaddingRight(), fixed = 0;
        for (int i = 0; i < getChildCount(); i++) {
            View v = getChildAt(i);
            LayoutParams lp = (LayoutParams) v.getLayoutParams();
            if (lp.weight > 0) continue;   // 空きを埋める物
            int margins = lp.leftMargin + lp.rightMargin;
            if (v == name || v == badge || v == dot || v == open) fixed += margins;
            else fixed += margins + wide(v);
        }
        CharSequence s = name.getText();
        int all = text(name, s.toString());
        int[] ow = {0, 0};
        if (open != null) {
            int pad = open.getPaddingLeft() + open.getPaddingRight();
            ow[0] = Math.max(open.getMinWidth(), text(open, openWord) + pad);
            ow[1] = Math.max(open.getMinWidth(), text(open, OPEN_ICON) + pad);
        }
        RowFit.Head h = RowFit.head(avail, all, text(name, head(s, 3)), text(name, head(s, 6)), fixed, ow[0], ow[1],
                badge == null ? 0 : wide(badge), dot == null ? 0 : wide(dot));
        name.setMaxWidth(h.nameMax);
        if (badge != null) badge.setVisibility(h.noBadge ? GONE : VISIBLE);
        if (dot != null) dot.setVisibility(h.noDot ? GONE : VISIBLE);
        if (open != null) {
            String want = h.openIcon ? OPEN_ICON : openWord;
            if (!want.contentEquals(open.getText())) open.setText(want);
        }
    }

    private static String head(CharSequence s, int n) {
        String t = s.toString();
        if (t.codePointCount(0, t.length()) <= n) return t;
        return t.substring(0, t.offsetByCodePoints(0, n)) + "…";
    }

    private static int text(TextView v, String s) {
        return (int) Math.ceil(v.getPaint().measureText(s));
    }

    private static int wide(View v) {
        LayoutParams lp = (LayoutParams) v.getLayoutParams();
        if (lp.width >= 0) return lp.width;
        v.measure(MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED), MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED));
        return v.getMeasuredWidth();
    }
}
