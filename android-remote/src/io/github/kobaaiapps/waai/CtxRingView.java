package io.github.kobaaiapps.waai;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.view.View;

import io.github.kobaaiapps.waai.core.CtxBar;
import io.github.kobaaiapps.waai.core.CtxRing;

/** 会話の頭の小さな輪（コンテキストの使用量・出し方は core/CtxRing）。押せる広さは呼ぶ側が 48dp にする。 */
final class CtxRingView extends View {
    /** 輪の直径と線の太さ（dp）・真ん中の字（dp・端末の字の大きさに 1.3 倍まで従い、輪に入らなければ縮める）。 */
    private static final float SIZE_DP = 32, STROKE_DP = 3, TEXT_DP = 11, TEXT_MAX_SCALE = 1.3f;

    private final Style.Pal p;
    private final Paint ring = new Paint(Paint.ANTI_ALIAS_FLAG), text = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final RectF box = new RectF();
    private CtxRing.Look look;

    CtxRingView(Context c, Style.Pal p, Typeface font) {
        super(c);
        this.p = p;
        ring.setStyle(Paint.Style.STROKE);
        text.setTextAlign(Paint.Align.CENTER);
        text.setTypeface(font != null ? Typeface.create(font, Typeface.BOLD) : Typeface.DEFAULT_BOLD);
    }

    /** 中身が替わった時だけ描き直す。 */
    void set(CtxRing.Look l) {
        if (l.same(look)) return;
        look = l;
        setContentDescription(l.desc);
        invalidate();
    }

    CtxRing.Look look() {
        return look;
    }

    @Override
    protected void onDraw(Canvas c) {
        if (look == null) return;
        float d = getResources().getDisplayMetrics().density;
        float stroke = STROKE_DP * d, r = (SIZE_DP * d - stroke) / 2f, cx = getWidth() / 2f, cy = getHeight() / 2f;
        box.set(cx - r, cy - r, cx + r, cy + r);
        ring.setStrokeWidth(stroke);
        ring.setColor(p.line);
        c.drawOval(box, ring);
        if (look.mode == CtxRing.RING && look.fill > 0) {
            ring.setColor(CtxBar.color(p.roles, look.step));
            c.drawArc(box, -90f, (float) (look.fill * 3.6), false, ring);
        }
        float scale = Math.min(TEXT_MAX_SCALE, getResources().getConfiguration().fontScale);
        text.setTextSize(TEXT_DP * d * scale);
        float room = 2 * r - stroke - 2 * d, w = text.measureText(look.center);
        if (w > room) text.setTextSize(text.getTextSize() * room / w);
        text.setColor(look.mode == CtxRing.EMPTY ? p.muted : p.fg);
        Paint.FontMetrics fm = text.getFontMetrics();
        c.drawText(look.center, cx, cy - (fm.ascent + fm.descent) / 2f, text);
    }
}
