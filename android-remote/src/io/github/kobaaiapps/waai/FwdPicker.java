package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.PopupWindow;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;

/**
 * 転送先の会話の一覧（画面の真ん中に出る小さなパネル）。
 * 行＝担当の色の点・題（太字・1 行）・担当の名前（補足）。選んだらそのまま送る（確認の画面は挟まない）。
 * 並びは呼ぶ側が決める（今の一覧の並び・core/Fwd.targets）。色・枠は TopMenu と同じ（スキン Style.Pal から）。
 */
final class FwdPicker {
    private FwdPicker() {
    }

    interface Host {
        Context ctx();

        Style.Pal pal();

        Typeface font();

        int dp(float v);

        /** 担当の色（一覧の担当の印と同じ）。 */
        int srcColor(String src);

        void touched();
    }

    interface Pick {
        void pick(Conv.Item it);
    }

    private static PopupWindow open;

    /** 出している一覧を閉じる（画面を回した・閉じた時）。 */
    static void dismiss() {
        PopupWindow p = open;
        open = null;
        if (p != null && p.isShowing()) p.dismiss();
    }

    /** 送り先の一覧を anchor のウィンドウの真ん中に出す（items が空・ウィンドウが無ければ null）。 */
    static PopupWindow show(final Host h, View anchor, List<Conv.Item> items, final Pick pick) {
        if (items == null || items.isEmpty() || anchor == null) return null;
        View root = anchor.getRootView();
        if (root == null || root.getWindowToken() == null) return null;
        final Context c = h.ctx();
        final Style.Pal p = h.pal();
        final PopupWindow[] self = new PopupWindow[1];
        LinearLayout box = new LinearLayout(c);
        box.setOrientation(LinearLayout.VERTICAL);
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            box.setPadding(h.dp(3), h.dp(4), h.dp(3), h.dp(4));
            box.setBackground(NewConvSkin.raisedBox(p.roles, d, p.roles.bgPanel, p.roles.borderStrong));
        } else {
            box.setPadding(0, h.dp(4), 0, h.dp(4));
            GradientDrawable bg = new GradientDrawable();
            bg.setColor(p.panel);
            bg.setCornerRadius(h.dp(12));
            bg.setStroke(h.dp(1), p.controlLine);
            box.setBackground(bg);
        }
        TextView title = new TextView(c);
        title.setText(Msg.t("fwdp.title"));
        title.setTextSize(Style.T_SMALL);
        title.setTextColor(p.muted);
        title.setTypeface(Style.bold(c));
        title.setPadding(h.dp(16), h.dp(10), h.dp(16), h.dp(6));
        box.addView(title, new LinearLayout.LayoutParams(-1, -2));
        LinearLayout col = new LinearLayout(c);
        col.setOrientation(LinearLayout.VERTICAL);
        boolean first = true;
        for (final Conv.Item it : items) {
            if (!first) {
                View line = new View(c);
                line.setBackgroundColor(p.line);
                LinearLayout.LayoutParams ll = new LinearLayout.LayoutParams(-1, Math.max(1, h.dp(1)));
                ll.leftMargin = h.dp(16);
                col.addView(line, ll);
            }
            first = false;
            col.addView(row(h, it, new View.OnClickListener() {
                public void onClick(View v) {
                    if (self[0] != null) self[0].dismiss();
                    pick.pick(it);
                }
            }), new LinearLayout.LayoutParams(-1, -2));
        }
        ScrollView sv = new MoreScroll(c, p.roles.bevel ? p.roles.bgPanel : p.panel, p.muted);
        sv.addView(col, new ViewGroup.LayoutParams(-1, -2));
        box.addView(sv, new LinearLayout.LayoutParams(-1, -2));
        int sw = c.getResources().getDisplayMetrics().widthPixels, sh = c.getResources().getDisplayMetrics().heightPixels;
        int w = Math.min(sw - h.dp(24), h.dp(360));
        int maxH = Math.round(sh * 0.7f);
        box.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(maxH, View.MeasureSpec.AT_MOST));
        int ht = Math.min(maxH, box.getMeasuredHeight());
        PopupWindow pw = new PopupWindow(box, w, ht, true);
        pw.setElevation(h.dp(8));
        pw.setOutsideTouchable(true);
        pw.setBackgroundDrawable(new ColorDrawable(0x00000000));
        self[0] = pw;
        dismiss();
        open = pw;
        h.touched();
        Style.keepBold(box);
        pw.showAtLocation(root, Gravity.CENTER, 0, 0);
        return pw;
    }

    private static View row(Host h, Conv.Item it, View.OnClickListener click) {
        Context c = h.ctx();
        Style.Pal p = h.pal();
        LinearLayout r = new LinearLayout(c);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.setGravity(Gravity.CENTER_VERTICAL);
        r.setMinimumHeight(h.dp(52));
        r.setPadding(h.dp(16), h.dp(8), h.dp(16), h.dp(8));
        StateListDrawable bg = new StateListDrawable();
        bg.addState(new int[]{android.R.attr.state_pressed}, new ColorDrawable(p.pressed));
        bg.addState(new int[]{}, new ColorDrawable(0x00000000));
        r.setBackground(bg);
        r.setClickable(true);
        r.setOnClickListener(click);
        io.github.kobaaiapps.style.Press.on(r);
        String name = it.title.isEmpty() ? Msg.t("conv.untitled") : it.displayTitle();
        r.setContentDescription(Msg.t("fwdp.to", "name", name));
        View dot = new View(c);
        GradientDrawable od = new GradientDrawable();
        od.setShape(GradientDrawable.OVAL);
        od.setColor(h.srcColor(it.sourceGroup()));
        dot.setBackground(od);
        LinearLayout.LayoutParams dl = new LinearLayout.LayoutParams(h.dp(10), h.dp(10));
        dl.rightMargin = h.dp(12);
        r.addView(dot, dl);
        LinearLayout tx = new LinearLayout(c);
        tx.setOrientation(LinearLayout.VERTICAL);
        TextView t = new TextView(c);
        t.setText(name);
        t.setTextSize(Style.T_BODY);
        t.setTextColor(p.fg);
        t.setTypeface(Style.bold(c));
        t.setMaxLines(1);
        t.setEllipsize(TextUtils.TruncateAt.END);
        tx.addView(t, new LinearLayout.LayoutParams(-1, -2));
        TextView s = new TextView(c);
        s.setText(Conv.srcName(it.sourceGroup()));
        s.setTextSize(Style.T_SMALL);
        s.setTextColor(p.muted);
        if (h.font() != null) s.setTypeface(h.font());
        s.setMaxLines(1);
        s.setEllipsize(TextUtils.TruncateAt.END);
        tx.addView(s, new LinearLayout.LayoutParams(-1, -2));
        r.addView(tx, new LinearLayout.LayoutParams(0, -2, 1));
        return r;
    }
}
