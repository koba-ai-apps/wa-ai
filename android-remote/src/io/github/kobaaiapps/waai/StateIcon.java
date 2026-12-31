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
import android.graphics.RectF;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Build;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.TextView;

import java.io.IOException;
import java.io.InputStream;
import java.util.HashMap;
import java.util.Map;

import io.github.kobaaiapps.waai.core.GroupCard;
import io.github.kobaaiapps.waai.core.StateMark;

/**
 * 会話の状態の印の描画（決めは core の {@link StateMark}・読み方は {@link AgentIcon} に倣う）。
 * 見た目「和紙」（明暗とも）は {@code assets/marks/<name>.png}（白い型＋透明）に {@link StateMark#washiColor} を塗って出す。
 * ほかの見た目（フラット暖色・レトロ）と、画像が無い・読めない時は絵文字の TextView。
 */
final class StateIcon {
    /** 読んだ画像（無かった鍵は null を覚える）。画面のスレッドだけで触る。 */
    private static final Map<String, Bitmap> CACHE = new HashMap<>();
    /** 印の見た目の大きさ（dp・字の行に合わせる 16〜20）。 */
    static final int ICON_DP = 18;
    /** 押せる所の幅（dp・40dp 以上を保ち、左の余白へ広げて見た目の幅は増やさない）。 */
    static final int ROW_TAP_W_DP = 40;
    /** 押せる所の高さ（dp・44dp 以上）。 */
    static final int ROW_TAP_H_DP = 44;

    private StateIcon() {
    }

    private static Bitmap load(Context c, String key) {
        if (CACHE.containsKey(key)) return CACHE.get(key);
        Bitmap b = null;
        try (InputStream in = c.getAssets().open("marks/" + key + ".png")) {
            b = BitmapFactory.decodeStream(in);
        } catch (IOException e) {
            // 画像を入れていない・読めない時は絵文字で出す
        }
        CACHE.put(key, b);
        return b;
    }

    private static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    /**
     * 一覧の行の左端の印（押せる所は 40×44dp・見た目は左 16dp の位置に 18dp の印＋右 6dp の余白＝見た目の幅を増やさず、全部の行で名前の左端をそろえる）。
     * 長押しは行と同じメニューを開く（longClick）。
     */
    static View rowView(Context c, Style.Pal p, StateMark mark, String desc, View.OnClickListener tap, View.OnLongClickListener longClick) {
        return wrap(c, p, mark, desc, tap, longClick, false);
    }

    /** 会話の頭（⋯ の左）の印（押せる所は 40×48dp・印は中央）。 */
    static View headerView(Context c, Style.Pal p, StateMark mark, String desc, View.OnClickListener tap) {
        return wrap(c, p, mark, desc, tap, null, true);
    }

    private static View wrap(Context c, Style.Pal p, StateMark mark, String desc, View.OnClickListener tap, View.OnLongClickListener longClick, boolean center) {
        StateMark m = mark == null ? StateMark.ASLEEP : mark;
        FrameLayout f = new FrameLayout(c);
        Bitmap bmp = StateMark.isWashi(p.roles) ? load(c, m.asset) : null;
        if (bmp != null) {
            ImageView iv = new ImageView(c);
            iv.setImageDrawable(new TintDrawable(bmp, dp(c, ICON_DP), m.washiColor));
            iv.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(dp(c, ICON_DP), dp(c, ICON_DP),
                    center ? Gravity.CENTER : Gravity.CENTER_VERTICAL | Gravity.END);
            if (!center) lp.rightMargin = dp(c, 6);
            f.addView(iv, lp);
        } else {
            TextView tv = new TextView(c);
            tv.setText(m.emoji);
            tv.setTextSize(TypedValue.COMPLEX_UNIT_DIP, 15);
            tv.setIncludeFontPadding(false);
            tv.setMaxLines(1);
            tv.setGravity(Gravity.CENTER);
            tv.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(dp(c, ICON_DP + 4), dp(c, ICON_DP + 4),
                    center ? Gravity.CENTER : Gravity.CENTER_VERTICAL | Gravity.END);
            if (!center) lp.rightMargin = dp(c, 4);   // 中心を和紙の画像（16..34dp・中心 25dp）と同じ位置にそろえる
            f.addView(tv, lp);
        }
        f.setContentDescription(desc);
        if (Build.VERSION.SDK_INT >= 26) f.setTooltipText(desc);
        if (tap != null) {
            f.setClickable(true);
            f.setOnClickListener(tap);
            StateListDrawable bg = new StateListDrawable();
            GradientDrawable pr = new GradientDrawable();
            pr.setColor(GroupCard.pressedFill(p.roles, p.pressed));
            pr.setCornerRadius(dp(c, p.roles.bevel ? 2 : 10));
            bg.addState(new int[]{android.R.attr.state_pressed}, pr);
            bg.addState(new int[]{}, new ColorDrawable(0x00000000));
            f.setBackground(bg);
        } else if (longClick == null) {
            f.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        }
        if (longClick != null) f.setOnLongClickListener(longClick);
        return f;
    }

    /** 白い型（PNG）を指定の色で塗って描く Drawable。 */
    private static final class TintDrawable extends Drawable {
        private final Bitmap bmp;
        private final int size;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);

        TintDrawable(Bitmap bmp, int size, int color) {
            this.bmp = bmp;
            this.size = size;
            paint.setColorFilter(new PorterDuffColorFilter(color, PorterDuff.Mode.SRC_IN));
            setBounds(0, 0, size, size);
        }

        @Override
        public void draw(Canvas c) {
            c.drawBitmap(bmp, null, new RectF(getBounds()), paint);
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
}
