package io.github.kobaaiapps.waai;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Shader;
import android.widget.ScrollView;

import io.github.kobaaiapps.waai.core.Msg;

/** メニュー・パネルの中の送り。下に続きがある間だけ、下の端に薄い影と「▼ 続き」を重ねる（どこまであるか分からない、を防ぐ）。 */
final class MoreScroll extends ScrollView {
    private final Paint shade = new Paint();
    private final Paint word = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final int fill;

    MoreScroll(Context c, int fill, int text) {
        super(c);
        this.fill = 0xFF000000 | fill;
        word.setColor(text);
        word.setTextAlign(Paint.Align.CENTER);
        word.setTextSize(Style.T_SMALL * c.getResources().getDisplayMetrics().scaledDensity);
        word.setFakeBoldText(true);
        setVerticalScrollBarEnabled(false);
    }

    /** 下に続きがある時に「▼ 続き」と影が覆う高さ（px）。 */
    int coverPx() {
        float d = getResources().getDisplayMetrics().density;
        Paint.FontMetrics fm = word.getFontMetrics();
        return Math.round(fm.descent - fm.ascent + 18 * d);
    }

    @Override
    public void onDrawForeground(Canvas canvas) {
        super.onDrawForeground(canvas);
        if (!canScrollVertically(1)) return;
        float d = getResources().getDisplayMetrics().density;
        Paint.FontMetrics fm = word.getFontMetrics();
        float band = fm.descent - fm.ascent + 4 * d, fade = 14 * d;
        float side = 6 * d;   // 枠の線には重ねない
        float bottom = getScrollY() + getHeight() - (getBackground() != null ? 2 * d : 0);   // 自分の枠の線は残す
        shade.setShader(new LinearGradient(0, bottom - band - fade, 0, bottom - band, fill & 0x00FFFFFF, fill, Shader.TileMode.CLAMP));
        canvas.drawRect(side, bottom - band - fade, getWidth() - side, bottom, shade);
        canvas.drawText(Msg.t("menu.more"), getWidth() / 2f, bottom - fm.descent - 2 * d, word);
    }

    @Override
    protected void onScrollChanged(int l, int t, int ol, int ot) {
        super.onScrollChanged(l, t, ol, ot);
        invalidate();
    }
}
