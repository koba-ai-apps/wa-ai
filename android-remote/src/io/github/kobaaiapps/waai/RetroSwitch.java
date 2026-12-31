package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.view.MotionEvent;
import android.view.View;

import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.style.Press;
import io.github.kobaaiapps.style.SettingsKit;

/**
 * スキンに応じたトグルスイッチ（50×28dp）。
 * レトロウィンドウなど立体枠（bevel）のスキンでは丸ピルではなく角（2dp 角丸）の窪み溝＋四角立体つまみで描き、
 * フラット・今の見た目では従来の丸ピルで描く。
 */
final class RetroSwitch extends View {
    private boolean checked;
    private int onColor;
    private final SkinTable.Roles roles;
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint bevel = new Paint();
    private final RectF rect = new RectF();
    private final RectF knob = new RectF();
    private SettingsKit.ToggleListener listener;

    RetroSwitch(Context c, int onColor, SkinTable.Roles roles) {
        super(c);
        this.onColor = onColor;
        this.roles = roles;
        stroke.setStyle(Paint.Style.STROKE);
        bevel.setStyle(Paint.Style.STROKE);
        setClickable(true);
        setFocusable(true);
        setHapticFeedbackEnabled(true);
        setOnTouchListener(new OnTouchListener() {
            public boolean onTouch(View v, MotionEvent e) {
                Press.fx(v, e, true);
                return false;
            }
        });
        setOnClickListener(new OnClickListener() {
            public void onClick(View v) {
                toggle();
            }
        });
    }

    void setOnColor(int color) {
        this.onColor = color;
        invalidate();
    }

    boolean isChecked() {
        return checked;
    }

    void setChecked(boolean on) {
        this.checked = on;
        setContentDescription(on ? Msg.t("common.on") : Msg.t("common.off"));
        invalidate();
    }

    void setToggleListener(SettingsKit.ToggleListener l) {
        this.listener = l;
    }

    void toggle() {
        setChecked(!checked);
        if (listener != null) listener.onToggle(checked);
    }

    private float dp(float v) {
        return v * getResources().getDisplayMetrics().density;
    }

    @Override
    protected void onMeasure(int ws, int hs) {
        setMeasuredDimension(Math.round(dp(SettingsKit.SWITCH_W_DP)), Math.round(dp(SettingsKit.SWITCH_H_DP)));
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float w = getWidth(), h = getHeight();
        float sw = Math.max(1.5f, dp(1.5f));
        float half = sw / 2f;
        rect.set(half, half, w - half, h - half);
        if (!roles.bevel) {
            drawPill(canvas, w, h, sw);
            return;
        }
        float rad = dp(2f);
        float krad = dp(1.5f);
        float px1 = Math.max(1f, dp(1f));

        fill.setColor(checked ? onColor : roles.bgInput);
        canvas.drawRoundRect(rect, rad, rad, fill);
        stroke.setStrokeWidth(sw);
        stroke.setColor(roles.controlLine);
        canvas.drawRoundRect(rect, rad, rad, stroke);

        // 溝の内側 1dp 凹み線（上・左＝暗、下・右＝明）
        float inL = rect.left + sw, inT = rect.top + sw, inR = rect.right - sw, inB = rect.bottom - sw;
        if (inR > inL && inB > inT) {
            bevel.setStrokeWidth(px1);
            bevel.setColor(roles.bevelLo);
            canvas.drawLine(inL, inT, inR, inT, bevel);
            canvas.drawLine(inL, inT, inL, inB, bevel);
            bevel.setColor(roles.bevelHi);
            canvas.drawLine(inL, inB, inR, inB, bevel);
            canvas.drawLine(inR, inT, inR, inB, bevel);
        }

        // 四角いつまみ（ON＝右・accentFg、OFF＝左・bgElev）
        float ks = h - dp(6f);
        float kt = dp(3f);
        float kl = checked ? (w - dp(3f) - ks) : dp(3f);
        knob.set(kl, kt, kl + ks, kt + ks);
        fill.setColor(checked ? roles.accentFg : roles.bgElev);
        canvas.drawRoundRect(knob, krad, krad, fill);
        stroke.setStrokeWidth(sw);
        stroke.setColor(roles.borderStrong);
        canvas.drawRoundRect(knob, krad, krad, stroke);

        float kL = knob.left + sw, kT = knob.top + sw, kR = knob.right - sw, kB = knob.bottom - sw;
        if (kR > kL && kB > kT) {
            bevel.setStrokeWidth(px1);
            bevel.setColor(roles.bevelHi);
            canvas.drawLine(kL, kT, kR, kT, bevel);
            canvas.drawLine(kL, kT, kL, kB, bevel);
            bevel.setColor(roles.bevelLo);
            canvas.drawLine(kL, kB, kR, kB, bevel);
            canvas.drawLine(kR, kT, kR, kB, bevel);
        }
    }

    private void drawPill(Canvas canvas, float w, float h, float sw) {
        float rad = rect.height() / 2f;
        if (checked) {
            fill.setColor(onColor);
            canvas.drawRoundRect(rect, rad, rad, fill);
            float kr = (h - dp(6f)) / 2f;
            float cx = w - dp(3f) - kr;
            fill.setColor(roles.accentFg);
            canvas.drawCircle(cx, h / 2f, kr, fill);
        } else {
            fill.setColor(roles.pad);
            canvas.drawRoundRect(rect, rad, rad, fill);
            stroke.setStrokeWidth(sw);
            stroke.setColor(roles.controlLine);
            canvas.drawRoundRect(rect, rad, rad, stroke);
            float kr = (h - dp(8f)) / 2f;
            float cx = dp(4f) + kr;
            fill.setColor(roles.bgCard);
            canvas.drawCircle(cx, h / 2f, kr, fill);
            canvas.drawCircle(cx, h / 2f, kr, stroke);
        }
    }
}
