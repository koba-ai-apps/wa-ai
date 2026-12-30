package io.github.kobaaiapps.waai;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.PorterDuff;
import android.graphics.PorterDuffColorFilter;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.drawable.Drawable;
import android.view.Gravity;
import android.view.View;
import android.widget.FrameLayout;
import android.widget.ImageView;

import java.io.IOException;
import java.io.InputStream;
import java.util.HashMap;
import java.util.Map;

import io.github.kobaaiapps.waai.core.AgentMark;

/**
 * AI の種類のアイコン（決めは core の {@link AgentMark}）。ロゴは組む時に入れた版だけ（assets/logos/・元は PC 版と同じ
 * PNG）: &lt;鍵&gt;.png＝色の付いた画像・&lt;鍵&gt;.ink.png＝白で描いた単色の所（本文の色で塗る）・両方あれば重ねる。
 * どちらも無い・読めない時は色の丸に頭文字。
 */
final class AgentIcon extends Drawable {
    /** 読んだ画像（無かった鍵は null を覚える）。画面のスレッドだけで触る。 */
    private static final Map<String, Bitmap> CACHE = new HashMap<>();
    /** レトロの色の題の帯の上に敷く白い地と、その上の字の色。 */
    private static final int PLATE = 0xFFFFFFFF, PLATE_INK = 0xFF202020;

    private final String key;
    private final int size, ink;
    private final boolean plate;
    private final Bitmap color, mono;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);

    /** size＝一辺（px）・ink＝本文の色（単色のロゴ・色の無い丸）・plate＝色の帯の上（ロゴの無い頭文字の丸だけ白い地を敷く・ロゴは透過のまま）。 */
    AgentIcon(Context c, String key, int size, int ink, boolean plate) {
        this.key = key;
        this.size = size;
        this.color = load(c, key);
        this.mono = load(c, key + ".ink");
        // 単色のロゴは帯の字の色（ink）で塗る・パネルを敷く頭文字の丸だけパネルの上の字の色
        this.ink = plate && color == null && mono == null ? PLATE_INK : ink;
        this.plate = plate;
        setBounds(0, 0, size, size);
    }

    private static Bitmap load(Context c, String name) {
        if (CACHE.containsKey(name)) return CACHE.get(name);
        Bitmap b = null;
        try (InputStream in = c.getAssets().open("logos/" + name + ".png")) {
            b = BitmapFactory.decodeStream(in);
        } catch (IOException e) {
            // ロゴを入れていない版＝丸に頭文字
        }
        CACHE.put(name, b);
        return b;
    }

    /**
     * 押すと名前が出るアイコン 1 つ（読み上げは名前）。widthDp＝押せる所の幅・iconDp＝画像の大きさ。tap が null なら押せない。
     */
    static View view(Context c, String key, int widthDp, int iconDp, int ink, boolean plate, String name, View.OnClickListener tap) {
        float d = c.getResources().getDisplayMetrics().density;
        ImageView i = new ImageView(c);
        i.setImageDrawable(new AgentIcon(c, key, Math.round(iconDp * d), ink, plate));
        i.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        FrameLayout f = new FrameLayout(c);
        f.addView(i, new FrameLayout.LayoutParams(-2, -2, Gravity.CENTER));
        f.setMinimumWidth(Math.round(widthDp * d));
        f.setContentDescription(name);
        if (tap != null) {
            f.setClickable(true);
            f.setOnClickListener(tap);
        }
        return f;
    }

    @Override
    public void draw(Canvas c) {
        Rect r = getBounds();
        RectF box = new RectF(r);
        // ロゴの画像は透過のまま描く＝色の帯の上でも白いパネルは敷かない。
        //   色の帯（AI ごとの色）の上では、ロゴを帯の字の色（白）の形で描く（Gemini の青い画像が青い帯に沈まない・帯の字と揃う）。
        //   パネルは色の丸に頭文字（ロゴの無い版）の時だけ（丸の色が帯に沈まないように）。
        if (plate && color == null && mono == null) {
            paint.setColorFilter(null);
            paint.setColor(PLATE);
            c.drawRoundRect(box, r.width() * 0.25f, r.width() * 0.25f, paint);
            box.inset(r.width() * 0.08f, r.height() * 0.08f);
        }
        if (color != null || mono != null) {
            paint.setColor(0xFF000000);
            paint.setColorFilter(plate ? new PorterDuffColorFilter(ink, PorterDuff.Mode.SRC_IN) : null);
            if (color != null) c.drawBitmap(color, null, box, paint);
            if (mono != null) {
                paint.setColorFilter(new PorterDuffColorFilter(ink, PorterDuff.Mode.SRC_IN));
                c.drawBitmap(mono, null, box, paint);
            }
            return;
        }
        int fill = AgentMark.color(key);
        paint.setColorFilter(null);
        paint.setColor(fill != 0 ? fill : ink);
        c.drawOval(box, paint);
        String s = AgentMark.initials(key);
        // 色の無い丸（本文の色）の字は、丸の明るさの反対
        int light = (((ink >> 16) & 255) * 3 + ((ink >> 8) & 255) * 6 + (ink & 255)) / 10;
        paint.setColor(fill != 0 || light < 128 ? 0xFFFFFFFF : 0xFF000000);
        paint.setFakeBoldText(true);
        paint.setTextAlign(Paint.Align.CENTER);
        paint.setTextSize(box.height() * (s.length() > 1 ? 0.52f : 0.66f));
        Paint.FontMetrics m = paint.getFontMetrics();
        c.drawText(s, box.centerX(), box.centerY() - (m.ascent + m.descent) / 2f, paint);
        paint.setFakeBoldText(false);
    }

    @Override
    public int getIntrinsicWidth() {
        return size;
    }

    @Override
    public int getIntrinsicHeight() {
        return size;
    }

    @Override
    public void setAlpha(int alpha) {
        paint.setAlpha(alpha);
    }

    @Override
    public void setColorFilter(ColorFilter f) {
        // 色は作る時に決める
    }

    @Override
    public int getOpacity() {
        return PixelFormat.TRANSLUCENT;
    }
}
