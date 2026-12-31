package io.github.kobaaiapps.waai;

import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.graphics.drawable.StateListDrawable;

import io.github.kobaaiapps.waai.core.SkinTable;

/**
 * 新しい会話画面の見た目。色と形は役割の表（core/SkinTable）から＝アプリ全体のスキン（4 つ × ダーク／ライト）と同じ値。
 * Android 標準の GradientDrawable / LayerDrawable のみで構成する（追加ライブラリ無し）。
 */
final class NewConvSkin {
    final int id;
    final boolean dark;
    final boolean bevel;
    final boolean titleBar;
    final int radiusDp;

    final int bgBase, bgPanel, bgCard, bgElev, bgInput, bgTitle, bgTitleEnd, titleFg;
    final int borderSub, borderStrong, bevelHi, bevelLo;
    final int fg, muted, faint, accent, accentText, accentFg, accentSoft, pressed;

    private NewConvSkin(int id, SkinTable.Roles r) {
        this.id = id;
        this.dark = r.dark;
        this.bevel = r.bevel;
        this.titleBar = r.titleBar;
        this.radiusDp = r.radiusDp;
        this.bgBase = r.bgBase;
        this.bgPanel = r.bgPanel;
        this.bgCard = r.bgCard;
        this.bgElev = r.bgElev;
        this.bgInput = r.bgInput;
        this.bgTitle = r.bgTitle;
        this.bgTitleEnd = r.bgTitleEnd;
        this.titleFg = r.titleFg;
        this.borderSub = r.borderSub;
        this.borderStrong = r.borderStrong;
        this.bevelHi = r.bevelHi;
        this.bevelLo = r.bevelLo;
        this.fg = r.fg;
        this.muted = r.muted;
        this.faint = r.faint;
        this.accent = r.accent;
        this.accentText = r.accentText;
        this.accentFg = r.accentFg;
        this.accentSoft = r.accentSoft;
        this.pressed = r.pressed;
    }

    /** 色・形は役割の表（SkinTable）から。アプリ全体のスキンと同じ値を使う（表は1つ）。 */
    static NewConvSkin of(int skinId, SkinTable.Roles roles) {
        return new NewConvSkin(SkinTable.norm(skinId), roles);
    }

    private static int px(float density, int dp) {
        return Math.max(1, Math.round(dp * density));
    }

    private Drawable box(float d, int fill, int tlCol, int brCol, int strokeCol) {
        return buildBox(bevel, radiusDp, d, fill, tlCol, brCol, strokeCol);
    }

    private static Drawable buildBox(boolean bevel, int radiusDp, float d, int fill, int tlCol, int brCol, int strokeCol) {
        float r = radiusDp * d;
        if (!bevel) {
            GradientDrawable g = new GradientDrawable();
            g.setColor(fill);
            g.setCornerRadius(r);
            g.setStroke(px(d, 1), strokeCol);
            return g;
        }
        int w = px(d, 2);
        GradientDrawable lo = new GradientDrawable();
        lo.setColor(brCol);
        lo.setCornerRadius(r);

        GradientDrawable hi = new GradientDrawable();
        hi.setColor(tlCol);
        hi.setCornerRadius(r);

        GradientDrawable body = new GradientDrawable();
        body.setColor(fill);
        body.setCornerRadius(Math.max(1f, r - 1f));
        body.setStroke(px(d, 1), strokeCol);

        LayerDrawable ld = new LayerDrawable(new Drawable[]{lo, hi, body});
        ld.setLayerInset(1, 0, 0, w, w);
        ld.setLayerInset(2, w, w, w, w);
        return ld;
    }

    /** 各画面で共有する立体ベベル箱（浮き）。 */
    static Drawable raisedBox(SkinTable.Roles r, float d, int fill, int stroke) {
        return buildBox(r.bevel, r.radiusDp, d, fill, r.bevelHi, r.bevelLo, stroke);
    }

    /** 各画面で共有する立体ベベル箱（窪み）。 */
    static Drawable sunkenBox(SkinTable.Roles r, float d, int fill, int stroke) {
        return buildBox(r.bevel, r.radiusDp, d, fill, r.bevelLo, r.bevelHi, stroke);
    }

    /** 各画面で共有する押せる立体ベベルボタン（押下時は窪み）。 */
    static Drawable retroPressable(SkinTable.Roles r, float d, int fill, int pressedFill, int stroke) {
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_pressed}, sunkenBox(r, d, pressedFill, r.accent));
        s.addState(new int[]{}, raisedBox(r, d, fill, stroke));
        return s;
    }

    /**
     * 押せる面（ボタン・キー・帯のボタン）の共通の作り＝全部のボタンがここ1か所を通る。
     * roles.bevel なら立体の縁（押した間は窪み・角は roles.radiusDp）、でなければ平らな丸み（flatRadiusDp・枠 strokeDp）。
     * 押した間は pressedFill・pressedStroke。
     */
    static Drawable face(SkinTable.Roles r, float d, int fill, int stroke, int pressedFill, int pressedStroke, float flatRadiusDp, float strokeDp) {
        StateListDrawable s = new StateListDrawable();
        if (r.bevel) {
            s.addState(new int[]{android.R.attr.state_pressed}, sunkenBox(r, d, pressedFill, pressedStroke));
            s.addState(new int[]{}, raisedBox(r, d, fill, stroke));
            return s;
        }
        s.addState(new int[]{android.R.attr.state_pressed}, flatBox(d, pressedFill, pressedStroke, flatRadiusDp, strokeDp));
        s.addState(new int[]{}, flatBox(d, fill, stroke, flatRadiusDp, strokeDp));
        return s;
    }

    /** 平らな面（角丸・枠。枠の太さ 0 なら枠なし）。 */
    static Drawable flatBox(float d, int fill, int stroke, float radiusDp, float strokeDp) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(radiusDp * d);
        if (strokeDp > 0f) g.setStroke(Math.max(1, Math.round(strokeDp * d)), stroke);
        return g;
    }

    /** 角の丸み（dp）。立体の縁は roles.radiusDp（小さい角）・平らな面は大きな面＝roles.radiusDp・キーや小さな部品＝keyDp。 */
    static float corner(SkinTable.Roles r, float keyDp) {
        return r.bevel ? r.radiusDp : keyDp;
    }

    /** 標準カード箱（bgCard＋borderSub）。 */
    static Drawable retroCard(SkinTable.Roles r, float d) {
        return raisedBox(r, d, r.bgCard, r.borderSub);
    }

    /** 会話一覧用のカード（選択時は青系凹み・左端に AI 識別色の縦帯）。 */
    static Drawable retroListCard(SkinTable.Roles r, float d, boolean selected, int stripeColor) {
        StateListDrawable s = new StateListDrawable();
        Drawable pressBg = withLeftStripe(sunkenBox(r, d, r.pressed, r.accent), r, d, stripeColor);
        Drawable normBg = withLeftStripe(
                selected ? sunkenBox(r, d, r.accentSoft, r.accent) : raisedBox(r, d, r.bgCard, r.borderSub),
                r, d, stripeColor);
        s.addState(new int[]{android.R.attr.state_pressed}, pressBg);
        s.addState(new int[]{}, normBg);
        return s;
    }

    private static Drawable withLeftStripe(Drawable base, SkinTable.Roles r, float d, int stripeColor) {
        if (stripeColor == 0) return base;
        GradientDrawable bar = new GradientDrawable();
        bar.setColor(stripeColor);
        bar.setCornerRadius(px(d, 1));
        LayerDrawable ld = new LayerDrawable(new Drawable[]{base, bar});
        int pad = px(d, 3);
        int w = px(d, 4);
        ld.setLayerInset(1, pad, pad, 0, pad);
        ld.setLayerGravity(1, android.view.Gravity.START | android.view.Gravity.FILL_VERTICAL);
        ld.setLayerWidth(1, w);
        return ld;
    }

    /** 各画面で共有するクラシック OS 横グラデーションのタイトルバー（下に 1dp の影線つき）。 */
    static Drawable titleBar(SkinTable.Roles r, float d, boolean roundAllCorners) {
        return titleBar(r, d, roundAllCorners, r.bgTitle, r.bgTitleEnd);
    }

    /** タイトルバーの両端色を指定して横グラデーションを作る（会話のエージェント別色用）。 */
    static Drawable titleBar(SkinTable.Roles r, float d, boolean roundAllCorners, int startColor, int endColor) {
        GradientDrawable g = startColor != endColor
                ? new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, new int[]{startColor, endColor})
                : new GradientDrawable();
        if (startColor == endColor) g.setColor(startColor);
        if (roundAllCorners) g.setCornerRadius(r.radiusDp * d);
        else g.setCornerRadius(0f);
        GradientDrawable line = new GradientDrawable();
        line.setColor(r.bevelLo);
        LayerDrawable ld = new LayerDrawable(new Drawable[]{line, g});
        ld.setLayerInset(1, 0, 0, 0, px(d, 1));
        return ld;
    }

    Drawable cardDrawable(float d) {
        return box(d, bgCard, bevelHi, bevelLo, borderSub);
    }

    Drawable sunkenDrawable(float d) {
        return box(d, bgInput, bevelLo, bevelHi, bevel ? bevelLo : borderSub);
    }

    Drawable chipDrawable(float d, boolean selected) {
        StateListDrawable s = new StateListDrawable();
        Drawable pressBg = box(d, pressed, bevelLo, bevelHi, accent);
        Drawable normBg = selected
                ? box(d, accentSoft, bevelLo, bevelHi, accent)
                : box(d, bgElev, bevelHi, bevelLo, borderSub);
        s.addState(new int[]{android.R.attr.state_pressed}, pressBg);
        s.addState(new int[]{}, normBg);
        return s;
    }

    Drawable buttonDrawable(float d, boolean primary) {
        StateListDrawable s = new StateListDrawable();
        int fill = primary ? accent : bgElev;
        int stroke = primary ? accent : borderSub;
        s.addState(new int[]{android.R.attr.state_pressed}, box(d, pressed, bevelLo, bevelHi, accent));
        s.addState(new int[]{}, box(d, fill, bevelHi, bevelLo, stroke));
        return s;
    }

    Drawable titleBarDrawable(float d) {
        GradientDrawable g = bgTitle != bgTitleEnd
                ? new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, new int[]{bgTitle, bgTitleEnd})
                : new GradientDrawable();
        if (bgTitle == bgTitleEnd) g.setColor(bgTitle);
        g.setCornerRadius(radiusDp * d);
        return g;
    }
}
