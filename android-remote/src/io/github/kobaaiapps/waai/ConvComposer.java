package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.view.ViewGroup;
import android.widget.Button;

/**
 * 会話の入力欄の見た目の部品（RemoteActivity.buildConv が使う）。
 * 入力欄を、欄・📎 🎤 /・送信がばらばらの枠付きの部品だった形から、
 * 角丸の箱 1 つ（上に入力・下の 1 行に 📎 🎤 /・右下に丸い送信 48dp）へ（PC 版の段 D と同じ寄せ方）。
 */
final class ConvComposer {
    private ConvComposer() {
    }

    static final int SEND_DP = 48;
    static final int TOOL_DP = 44;

    /** 音声・止める・送信の間（押し間違えないように空ける・とても狭い画面は少し詰める）。 */
    static int gapDp(Context c) {
        return c.getResources().getConfiguration().screenWidthDp >= 360 ? 12 : 8;
    }

    private static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    /** 入力欄の箱（レトロウィンドウ時は立体の凹み箱＋bgInput、平らなスキンは roles.radiusDp の角丸）。 */
    static Drawable box(Context c, Style.Pal p, boolean focused) {
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            return NewConvSkin.sunkenBox(p.roles, d, p.roles.bgInput, focused ? p.accent : p.roles.borderStrong);
        }
        GradientDrawable g = new GradientDrawable();
        g.setColor(p.panel);
        g.setCornerRadius(dp(c, p.radius));   // 角はスキンの役割から（和紙は本流のまま 20）
        g.setStroke(dp(c, focused ? 2 : 1), focused ? p.accent : p.controlLine);
        return g;
    }

    /** 箱の中の道具のボタン（レトロウィンドウ時は四角い立体ボタン・平らなスキンは押している間だけ円形の地の色）。 */
    static void tool(Context c, Style.Pal p, Button b) {
        b.setElevation(0);
        b.setTextColor(p.fg);
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            b.setBackground(NewConvSkin.retroPressable(p.roles, d, p.roles.bgElev, p.pressed, p.roles.borderStrong));
            return;
        }
        StateListDrawable s = new StateListDrawable();
        GradientDrawable pr = new GradientDrawable();
        pr.setShape(GradientDrawable.OVAL);
        pr.setColor(p.pressed);
        s.addState(new int[]{android.R.attr.state_pressed}, pr);
        s.addState(new int[]{}, new ColorDrawable(0x00000000));
        b.setBackground(s);
    }

    /** 送信ボタン（レトロウィンドウ時は四角い立体主ボタン、それ以外は丸い朱ボタン）。 */
    static void send(Context c, Style.Pal p, Button b) {
        b.setElevation(0);
        b.setTextColor(p.onAccent);
        int dark = darken(p.accent, 0.78f);
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            b.setBackground(NewConvSkin.retroPressable(p.roles, d, p.accent, dark, p.accent));
            return;
        }
        float r = dp(c, SEND_DP) / 2f;
        StateListDrawable s = new StateListDrawable();
        GradientDrawable pr = new GradientDrawable();
        pr.setColor(dark);
        pr.setCornerRadius(r);
        s.addState(new int[]{android.R.attr.state_pressed}, pr);
        GradientDrawable n = new GradientDrawable();
        n.setColor(p.accent);
        n.setCornerRadius(r);
        s.addState(new int[]{}, n);
        b.setBackground(s);
    }

    /**
     * 答えている最中の丸＝「止める（■）」。朱ではなく控えめな面（操作部品の輪郭つき）＝送信の朱と見分けがつき、押し間違えにくい。
     * 送信と別のボタン（送信の左・作業中だけ出す）。作る時に 1 回だけ呼ぶ。
     */
    static void stop(Context c, Style.Pal p, Button b) {
        b.setElevation(0);
        b.setTextColor(p.fg);
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            b.setBackground(NewConvSkin.retroPressable(p.roles, d, p.roles.bgElev, p.pressed, p.roles.borderStrong));
        } else {
            float r = dp(c, SEND_DP) / 2f;
            StateListDrawable s = new StateListDrawable();
            GradientDrawable pr = new GradientDrawable();
            pr.setColor(p.pressed);
            pr.setCornerRadius(r);
            pr.setStroke(dp(c, 2), p.controlLine);
            s.addState(new int[]{android.R.attr.state_pressed}, pr);
            GradientDrawable n = new GradientDrawable();
            n.setColor(p.pad);
            n.setCornerRadius(r);
            n.setStroke(dp(c, 2), p.controlLine);
            s.addState(new int[]{}, n);
            b.setBackground(s);
        }
        b.setText("■");
        b.setContentDescription(Msg.t("input.stop"));
        b.setPadding(0, 0, 0, 0);
        ViewGroup.LayoutParams lp = b.getLayoutParams();
        if (lp != null) {
            lp.width = dp(c, SEND_DP);
            b.setLayoutParams(lp);
        }
    }

    /**
     * 送信の字: いつも丸に「↑」（読み上げは label＝送信・後で送る・始める 等）。
     * 字つきの横長に替えない＝幅はいつも SEND_DP（入力欄の幅が動かない）。
     * 止めるは別のボタン（{@link #stop}）。
     */
    static void sendLabel(Context c, Button b, String label) {
        if (!"↑".contentEquals(b.getText())) b.setText("↑");
        b.setContentDescription(label);
        b.setPadding(0, 0, 0, 0);
        ViewGroup.LayoutParams lp = b.getLayoutParams();
        if (lp != null && lp.width != dp(c, SEND_DP)) {
            lp.width = dp(c, SEND_DP);
            b.setLayoutParams(lp);
        }
    }

    private static int darken(int color, float f) {
        int a = color >>> 24;
        int r = Math.max(0, Math.min(255, Math.round(((color >> 16) & 255) * f)));
        int g = Math.max(0, Math.min(255, Math.round(((color >> 8) & 255) * f)));
        int bl = Math.max(0, Math.min(255, Math.round((color & 255) * f)));
        return (a << 24) | (r << 16) | (g << 8) | bl;
    }
}
