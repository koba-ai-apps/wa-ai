package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Proj;
import android.app.Dialog;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import io.github.kobaaiapps.waai.core.Arch;
import io.github.kobaaiapps.waai.core.ListGroup;

/**
 * 会話の一覧の「分け方・並べる順・星」を選ぶ小さな板（PC 版 pc-client の一覧の頭の絞りのボタン→小ウィンドウにそろえる）。
 * 一覧の頭の絞りのボタン（{@link #button}）から開く。色はスキンの役（Style.Pal）だけ＝字は背景に 4.5:1・レトロウィンドウは立体の枠。
 * サーバーが smeta を言わない間の「作業フォルダ別」「作った順」は薄く・押せない（「サーバーが新しくなると使えます」・選びそのものは残る）。
 * 選ぶとすぐ一覧が替わる（パネルは開いたまま・選び直せる）。閉じるは「閉じる」・外を押す・戻る。
 */
final class ListOpts {
    private ListOpts() {
    }

    /** パネルの見た目に要る物（色・字・大きさ）。プロジェクトのパネル（ProjMenu）も同じ部品を使う。 */
    interface Look {
        Context ctx();

        Style.Pal pal();

        Typeface font();

        int dp(float v);
    }

    /** パネルを出す画面の側（RemoteActivity）。 */
    interface Host extends Look {
        /** 今の選び（覚えている物そのまま＝使えない物も含む）。 */
        ListGroup.View view();

        /** サーバーが smeta を言うか。 */
        boolean canMeta();

        /** サーバーが手で分けるプロジェクト（caps に proj）を言うか。 */
        boolean canProj();

        /** 「新しいプロジェクト」を押した（名前を聞くパネルを出す）。 */
        void newProject();

        /** 選びを覚えて一覧を描き直す。 */
        void set(ListGroup.View v);

        /** オフライン（今動いていない会話）も一覧に出すか（既定は隠す）。 */
        boolean showOffline();

        /** オフラインの表示を切り替えて一覧を描き直す。 */
        void setShowOffline(boolean on);

        /** サーバーが会話のアーカイブ（caps に arch）を言うか（言わない古いサーバーでは「アーカイブを表示」を出さない）。 */
        boolean canArch();

        /** 一覧の最後に「アーカイブ」の群を出すか（既定は出さない）。 */
        boolean showArch();

        /** アーカイブの群の表示を切り替えて一覧を描き直す。 */
        void setShowArch(boolean on);
    }

    static String NEED_NOTE() {
        return Proj.OLD_SERVER();
    }

    /** 選びが既定（状態・最近動いた順・星 入）でないか。 */
    static boolean custom(ListGroup.View v) {
        return v.group != ListGroup.STATE || v.sort != ListGroup.RECENT || !v.starsFirst;
    }

    /**
     * 一覧の頭の「並べ方 ▾」（「＋ 新しい会話」より控えめな補助のボタン＝塗りなし・薄い枠・字は普通の太さ・字の後ろに ▾。
     * 高さは 44dp 以上を保つ。レトロウィンドウは立体の枠のまま）。
     */
    static View button(final Host h, View.OnClickListener click) {
        Context c = h.ctx();
        Style.Pal p = h.pal();
        TextView b = new TextView(c);
        boolean on = custom(h.view()) || h.showOffline() || h.canArch() && h.showArch();
        b.setText(Msg.t(on ? "lst.view_on" : "lst.view_btn"));
        b.setTextSize(Style.T_SMALL + 1);
        b.setTextColor(p.fg);
        if (h.font() != null) b.setTypeface(h.font());
        b.setGravity(Gravity.CENTER);
        b.setPadding(h.dp(14), h.dp(4), h.dp(14), h.dp(4));
        b.setMinHeight(h.dp(44));
        b.setMinimumHeight(h.dp(44));
        b.setBackground(outline(h));
        b.setSingleLine(true);
        ListGroup.View v = h.view();
        b.setContentDescription(Msg.t("lst.view_desc", "g", ListGroup.GROUP_LABELS[v.group], "s", ListGroup.SORT_LABELS[v.sort],
                "extra", (v.starsFirst ? Msg.t("usage.sep") + Msg.t("lst.d_star") : "") + (h.showOffline() ? Msg.t("usage.sep") + Msg.t("lst.d_off") : "")
                + (h.canArch() && h.showArch() ? Msg.t("usage.sep") + Msg.t("lst.d_arch") : "")));
        b.setOnClickListener(click);
        return b;
    }

    /** パネルを開く。呼ぶ側が持って、画面を離れる時に閉じる（WindowLeaked を出さない）。 */
    static Dialog show(final Host h) {
        final Context c = h.ctx();
        final Dialog d = new Dialog(c);
        d.requestWindowFeature(Window.FEATURE_NO_TITLE);
        Window w = d.getWindow();
        if (w != null) {
            w.setBackgroundDrawable(new ColorDrawable(0x00000000));
            w.setLayout(WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.WRAP_CONTENT);
        }
        final ScrollView sv = new MoreScroll(c, h.pal().panel, h.pal().muted);
        sv.setBackground(card(h, h.pal().panel, h.pal().line));
        final LinearLayout box = new LinearLayout(c);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(h.dp(6), h.dp(6), h.dp(6), h.dp(10));
        sv.addView(box, new android.widget.FrameLayout.LayoutParams(-1, -2));
        android.widget.FrameLayout wrap = new android.widget.FrameLayout(c);
        wrap.setPadding(h.dp(16), h.dp(16), h.dp(16), h.dp(16));
        wrap.addView(sv, new android.widget.FrameLayout.LayoutParams(-1, -2));
        d.setContentView(wrap);
        d.setCanceledOnTouchOutside(true);
        fill(h, d, box);
        d.show();
        Style.keepBold(d);
        return d;
    }

    private static void fill(final Host h, final Dialog d, final LinearLayout box) {
        final Context c = h.ctx();
        Style.Pal p = h.pal();
        final ListGroup.View cur = h.view();
        final boolean can = h.canMeta();
        box.removeAllViews();
        box.addView(heading(h, Msg.t("list.group_by")));
        for (int i = 0; i < ListGroup.GROUP_KEYS.length; i++) {
            final int gi = i;
            boolean off = ListGroup.groupNeedsMeta(i) && !can || ListGroup.groupNeedsProj(i) && !h.canProj();
            box.addView(option(h, ListGroup.GROUP_LABELS[i], gi == cur.group, off, new View.OnClickListener() {
                public void onClick(View v) {
                    h.set(new ListGroup.View(gi, cur.sort, cur.starsFirst));
                    fill(h, d, box);
                }
            }));
        }
        if (cur.group == ListGroup.MANUAL && h.canProj()) {   // プロジェクト別の時だけ、分け方の下に「新しいプロジェクト」
            box.addView(line(h, "＋", Msg.t("proj.dlg_new"), false, null, false, new View.OnClickListener() {
                public void onClick(View v) {
                    h.newProject();
                }
            }, Msg.t("lst.new_proj_desc")));
        }
        box.addView(heading(h, Msg.t("lst.sort_head")));
        for (int i = 0; i < ListGroup.SORT_KEYS.length; i++) {
            final int si = i;
            boolean off = ListGroup.sortNeedsMeta(i) && !can;
            box.addView(option(h, ListGroup.SORT_LABELS[i], si == cur.sort, off, new View.OnClickListener() {
                public void onClick(View v) {
                    h.set(new ListGroup.View(cur.group, si, cur.starsFirst));
                    fill(h, d, box);
                }
            }));
        }
        box.addView(heading(h, Msg.t("lst.star_head")));
        box.addView(toggle(h, Msg.t("list.stars_first"), cur.starsFirst, new View.OnClickListener() {
            public void onClick(View v) {
                h.set(new ListGroup.View(cur.group, cur.sort, !cur.starsFirst));
                fill(h, d, box);
            }
        }));
        box.addView(heading(h, Msg.t("lst.offline_head")));   // 今動いていない会話を隠す（既定）／出す
        final boolean offOn = h.showOffline();
        box.addView(line(h, offOn ? "☑" : "☐", Msg.t("list.show_offline"), offOn, Msg.t("lst.offline_note"), false,
                new View.OnClickListener() {
                    public void onClick(View v) {
                        h.setShowOffline(!offOn);
                        fill(h, d, box);
                    }
                }, Msg.t("list.show_offline") + Msg.t(offOn ? "lst.on" : "lst.off")));
        if (h.canArch()) {   // アーカイブした会話の群を一覧の最後に出す（古いサーバーは出さない）
            box.addView(heading(h, Arch.GROUP_NAME()));
            final boolean arOn = h.showArch();
            box.addView(line(h, arOn ? "☑" : "☐", Arch.SHOW(), arOn, Arch.SHOW_NOTE(), false,
                    new View.OnClickListener() {
                        public void onClick(View v) {
                            h.setShowArch(!arOn);
                            fill(h, d, box);
                        }
                    }, Arch.SHOW() + Msg.t(arOn ? "lst.on" : "lst.off")));
        }
        TextView close = new TextView(c);
        close.setText(Msg.t("set.close"));
        close.setTextSize(Style.T_BODY);
        close.setTextColor(p.fg);
        close.setTypeface(Style.bold(c));
        close.setGravity(Gravity.CENTER);
        close.setMinHeight(h.dp(48));
        close.setBackground(tonal(h, p.pad));
        close.setContentDescription(Msg.t("lst.view_close"));
        close.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                d.dismiss();
            }
        });
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = h.dp(12);
        lp.leftMargin = h.dp(10);
        lp.rightMargin = h.dp(10);
        box.addView(close, lp);
    }

    static View heading(Look h, String s) {
        TextView t = new TextView(h.ctx());
        t.setText(s);
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(h.pal().muted);
        t.setTypeface(Style.bold(h.ctx()));
        t.setPadding(h.dp(12), h.dp(12), h.dp(12), h.dp(2));
        return t;
    }

    /** 1 つの選び（左に ●／○・右に字・使えなければ薄く下に訳・押せない）。 */
    static View option(Look h, String label, boolean picked, boolean off, View.OnClickListener click) {
        return line(h, picked ? "●" : "○", label, picked, off ? NEED_NOTE() : null, off, click,
                label + (picked ? Msg.t("lst.picked") : "") + (off ? Msg.t("lst.period") + NEED_NOTE() : ""));
    }

    /** 入／切の選び（左に ☑／☐）。 */
    static View toggle(Look h, String label, boolean on, View.OnClickListener click) {
        return line(h, on ? "☑" : "☐", label, on, null, false, click, label + Msg.t(on ? "lst.on" : "lst.off"));
    }

    static View line(Look h, String mark, String label, boolean picked, String note, boolean off, View.OnClickListener click, String desc) {
        Context c = h.ctx();
        Style.Pal p = h.pal();
        LinearLayout r = new LinearLayout(c);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.setGravity(Gravity.CENTER_VERTICAL);
        r.setMinimumHeight(h.dp(48));
        r.setPadding(h.dp(12), h.dp(4), h.dp(12), h.dp(4));
        TextView m = new TextView(c);
        m.setText(mark);
        m.setTextSize(Style.T_BODY);
        m.setTextColor(picked ? p.accentText : p.muted);
        m.setGravity(Gravity.CENTER);
        m.setMinWidth(h.dp(28));
        m.setAlpha(off ? 0.45f : 1f);
        r.addView(m, new LinearLayout.LayoutParams(-2, -2));
        LinearLayout col = new LinearLayout(c);
        col.setOrientation(LinearLayout.VERTICAL);
        TextView t = new TextView(c);
        t.setText(label);
        t.setTextSize(Style.T_BODY);
        t.setTextColor(p.fg);
        t.setTypeface(picked ? Style.bold(c) : (h.font() != null ? h.font() : Typeface.DEFAULT));
        t.setAlpha(off ? 0.45f : 1f);
        col.addView(t, new LinearLayout.LayoutParams(-2, -2));
        if (note != null) {
            TextView n = new TextView(c);
            n.setText(note);
            n.setTextSize(Style.T_SMALL - 1);
            n.setTextColor(p.muted);
            col.addView(n, new LinearLayout.LayoutParams(-2, -2));
        }
        LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(0, -2, 1);
        cl.leftMargin = h.dp(6);
        r.addView(col, cl);
        r.setContentDescription(desc);
        if (off) {
            r.setEnabled(false);
        } else {
            r.setClickable(true);
            r.setOnClickListener(click);
            StateListDrawable bg = new StateListDrawable();
            bg.addState(new int[]{android.R.attr.state_pressed}, new ColorDrawable(p.pressed));
            bg.addState(new int[]{}, new ColorDrawable(0x00000000));
            r.setBackground(bg);
        }
        return r;
    }

    static Drawable card(Look h, int fill, int stroke) {
        Style.Pal p = h.pal();
        if (p.roles.bevel) return NewConvSkin.raisedBox(p.roles, h.ctx().getResources().getDisplayMetrics().density, fill, stroke);
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(h.dp(p.radius));   // 角はスキンの役割から
        g.setStroke(h.dp(Style.STROKE), stroke);
        return g;
    }

    /** 補助のボタンの地（塗りなし・薄い枠・押している間は pressed・レトロウィンドウは立体）。 */
    static Drawable outline(Look h) {
        Style.Pal p = h.pal();
        if (p.roles.bevel) return tonal(h, p.bg);
        GradientDrawable n = new GradientDrawable();
        n.setColor(0x00000000);
        n.setCornerRadius(h.dp(20));
        n.setStroke(h.dp(1), p.controlLine);
        GradientDrawable pr = new GradientDrawable();
        pr.setColor(p.pressed);
        pr.setCornerRadius(h.dp(20));
        pr.setStroke(h.dp(1), p.controlLine);
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_pressed}, pr);
        s.addState(new int[]{}, n);
        return s;
    }

    /** 面の色だけの丸いボタンの地（押している間は pressed・レトロウィンドウは立体）。 */
    static Drawable tonal(Look h, int fill) {
        Style.Pal p = h.pal();
        if (p.roles.bevel) {
            return NewConvSkin.retroPressable(p.roles, h.ctx().getResources().getDisplayMetrics().density, fill, p.pressed, p.roles.borderSub);
        }
        GradientDrawable n = new GradientDrawable();
        n.setColor(fill);
        n.setCornerRadius(h.dp(20));
        GradientDrawable pr = new GradientDrawable();
        pr.setColor(p.pressed);
        pr.setCornerRadius(h.dp(20));
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_pressed}, pr);
        s.addState(new int[]{}, n);
        return s;
    }
}
