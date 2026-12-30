package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.InsetDrawable;
import android.graphics.drawable.StateListDrawable;
import android.graphics.Color;
import android.text.SpannableString;
import android.text.Spanned;
import android.text.TextUtils;
import android.text.TextPaint;
import android.text.style.ForegroundColorSpan;
import android.text.style.RelativeSizeSpan;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

import io.github.kobaaiapps.waai.core.Sug;

/**
 * 入力欄の上の「候補」の帯。
 * 横に並べた丸いチップ（最大 {@link Sug#MAX_ITEMS}・はみ出せば横にスクロール）。押すと欄へ字を入れる（送らない・直して今の送信で送る）。
 * 帯の高さは作る時に 1 回だけ決める（押せる 48dp 以上・字の大きさに合わせる）＝出し入れしても、チップの数・字の長さで高さは変わらない・入力欄は動かない
 * （入力欄より上にあり、下の物の位置を変えない）。出す・隠すは呼ぶ側が決める（欄が空の時だけ・{@link Sug#shown}）。
 * 色・枠はスキン Style.Pal から。台本の選び肢（pick）＝塗り・AI の候補（ai）＝枠だけ＋字の頭に小さく「AI」で見分ける。
 * 読み上げは台本が「候補: ○○」・AI が「AI の候補: ○○」。
 * 候補が無く、サーバーが「出ない訳」を言っている時は、同じ帯の場所（同じ高さ）に、薄い小さな 1 行「(i) この会話では AI の候補は出ません」を出す。
 * 押すと同じ場所で「…出ません：○○」（訳・2 行まで）に替わり、もう一度押すと戻る（高さは変えない）。開いた状態は会話ごと（開いた時の文を覚える＝訳が替われば畳んだ形へ戻る・PC 版と同じ）。幅は帯の幅いっぱい（画面幅を決め打ちしない）。
 */
final class SugStrip {
    interface Host {
        /** チップを押した（欄へ入れる字）。 */
        void pick(String text);

        void touched();
    }

    /** 押せる高さの下限（dp）・チップの 1 つの幅の上限（dp）。 */
    static final int MIN_DP = 48, MAX_CHIP_DP = 260;

    final HorizontalScrollView view;
    private final LinearLayout row;
    private final Context c;
    private final Style.Pal p;
    private final Typeface font;
    private final Host host;
    private final float d;
    private final int heightPx;
    private List<String> drawn = new ArrayList<>();
    private boolean drawnAi;
    /** 候補が出ない訳（サーバーの語から作った詳しい文・無ければ空）と、今それを開いて見せているか。 */
    private String why = "";
    private String whyLid = "";
    /** 開いて見せている会話 → 開いた時の文（会話ごと・文が替われば畳んだ形へ戻る）。 */
    private final java.util.Map<String, String> whyOpened = new java.util.LinkedHashMap<>();
    private TextView whyView;

    /** AI の候補の字の頭に付ける小さい印（画面に出す字）。 */
    static final String AI_MARK = "AI";
    /** 候補が出ない訳の 1 行の頭の印（押すと詳しい説明が開く）。 */
    static final String WHY_MARK = "(i)";

    SugStrip(Context c, Style.Pal p, Typeface font, Host host) {
        this.c = c;
        this.p = p;
        this.font = font;
        this.host = host;
        this.d = c.getResources().getDisplayMetrics().density;
        // 帯の高さ＝字 1 行の高さ＋上下の余白（チップの見た目は上下 6dp 内側）。押せる所は 48dp 以上
        TextView probe = chip("あ", false);
        TextPaint tp = new TextPaint();
        tp.setTextSize(probe.getTextSize());
        if (font != null) tp.setTypeface(font);
        float line = tp.getFontMetrics().descent - tp.getFontMetrics().ascent;
        heightPx = Math.max(px(MIN_DP), Math.round(line) + px(12 + 6));
        view = new HorizontalScrollView(c);
        view.setHorizontalScrollBarEnabled(false);
        view.setFillViewport(true);   // 訳の 1 行を帯の幅いっぱいにする（候補のチップは左詰めのまま）
        view.setOverScrollMode(View.OVER_SCROLL_NEVER);
        view.setContentDescription(Msg.t("sug.strip_desc"));
        row = new LinearLayout(c);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        view.addView(row, new HorizontalScrollView.LayoutParams(-2, heightPx));
        view.setVisibility(View.GONE);
    }

    /** 帯の高さ（px・変わらない）。 */
    int heightPx() {
        return heightPx;
    }

    private int px(float dp) {
        return Math.round(dp * d);
    }

    /** チップ 1 つ（台本＝塗り・AI＝枠＋小さく「AI」）。高さは帯と同じ・見た目は上下 6dp 内側（InsetDrawable）。 */
    private TextView chip(final String text, boolean ai) {
        TextView t = new TextView(c);
        t.setText(ai ? aiLabel(text) : text);
        t.setTextSize(Style.T_SMALL + 1);
        if (font != null) t.setTypeface(font);
        t.setTextColor(p.fg);
        t.setSingleLine(true);
        t.setEllipsize(TextUtils.TruncateAt.END);
        t.setGravity(Gravity.CENTER);
        t.setMaxWidth(px(MAX_CHIP_DP));
        t.setBackground(new InsetDrawable(ai ? backgroundAi() : background(), 0, px(6), 0, px(6)));
        t.setPadding(px(16), 0, px(16), 0);   // 背景を付けた後に決める（setBackground は背景の余白で View の padding を上書きする＝先に決めると字が枠に付く）
        t.setClickable(true);
        t.setContentDescription(Sug.speak(text, ai));
        t.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.touched();
                host.pick(text);
            }
        });
        return t;
    }

    /** 「AI」を小さく・薄く頭に付けた字。押した時に欄へ入るのは元の字（画面の字ではない）。 */
    private CharSequence aiLabel(String text) {
        SpannableString sp = new SpannableString(AI_MARK + " " + text);
        sp.setSpan(new RelativeSizeSpan(0.7f), 0, AI_MARK.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        sp.setSpan(new ForegroundColorSpan(p.muted), 0, AI_MARK.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        return sp;
    }

    /** 枠だけ（AI の候補）。地は透かし・枠は accent・押している間は pressed。レトロウィンドウも平らな枠（台本の立体の箱と見分ける）。 */
    private Drawable backgroundAi() {
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_pressed}, outline(p.pressed));
        s.addState(new int[]{}, outline(Color.TRANSPARENT));
        return s;
    }

    private GradientDrawable outline(int fill) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(px(p.roles.bevel ? 2 : 24));
        g.setStroke(Math.max(1, px(1)), p.accent);
        return g;
    }

    /** 塗り（台本の候補）。通常は角丸の丸薬（地は pad・枠は controlLine）・レトロウィンドウは立体の押せる箱。押している間は pressed。 */
    private Drawable background() {
        if (p.roles.bevel) return NewConvSkin.retroPressable(p.roles, d, p.roles.bgElev, p.pressed, p.roles.borderStrong);
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_pressed}, pill(p.pressed));
        s.addState(new int[]{}, pill(p.pad));
        return s;
    }

    private GradientDrawable pill(int fill) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(px(24));
        g.setStroke(Math.max(1, px(1)), p.controlLine);
        return g;
    }

    /** 候補を入れ替える（同じ中身・同じ元なら作り直さない）。空なら何も並べない。ai＝AI の候補（枠＋小さく「AI」）。帯を出すかは {@link #show}。 */
    void set(List<String> items, boolean ai) {
        List<String> now = items == null ? new ArrayList<String>() : items;
        if (now.equals(drawn) && ai == drawnAi) return;
        drawn = new ArrayList<>(now);
        drawnAi = ai;
        draw();
    }

    /** 候補が出ない訳の詳しい文（{@link Sug#whyFull}・無ければ null か空）。候補があれば出さない（候補が先）。同じ文なら作り直さない（開いたまま）。 */
    void setWhy(String lid, String full) {
        String t = full == null ? "" : full;
        String l = lid == null ? "" : lid;
        if (t.equals(why) && l.equals(whyLid)) return;
        why = t;
        whyLid = l;
        draw();
    }

    private boolean whyIsOpen() {
        return !why.isEmpty() && why.equals(whyOpened.get(whyLid));
    }

    /** 帯の中身を今の候補（あれば）か訳の 1 行（候補が無く訳がある時）で並べ直す。 */
    private void draw() {
        row.removeAllViews();
        whyView = null;
        if (!drawn.isEmpty()) {
            for (String s : drawn) {
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-2, heightPx);
                lp.rightMargin = px(8);
                row.addView(chip(s, drawnAi), lp);
            }
        } else if (!why.isEmpty()) {
            whyView = whyLine();
            row.addView(whyView, new LinearLayout.LayoutParams(0, heightPx, 1f));   // 帯の幅いっぱい（setFillViewport と重み）
        }
        view.scrollTo(0, 0);
    }

    /** 薄く小さい 1 行（押す所は帯の高さ 48dp 以上）。畳んだ形は頭の文だけ・開くと訳まで（2 行まで・高さは変わらない）。 */
    private TextView whyLine() {
        TextView t = new TextView(c);
        t.setTextSize(Style.T_SMALL - 1);   // 2 行まで開いても帯の高さ（48dp 以上）に収まる小ささ
        if (font != null) t.setTypeface(font);
        t.setTextColor(p.muted);
        t.setGravity(Gravity.CENTER_VERTICAL);
        t.setEllipsize(TextUtils.TruncateAt.END);
        t.setPadding(px(8), 0, px(8), 0);
        t.setClickable(true);
        t.setContentDescription(why);
        whyText(t);
        t.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.touched();
                if (whyIsOpen()) {
                    whyOpened.remove(whyLid);
                } else {
                    whyOpened.remove(whyLid);
                    whyOpened.put(whyLid, why);
                    while (whyOpened.size() > 16) whyOpened.remove(whyOpened.keySet().iterator().next());
                }
                whyText((TextView) v);
            }
        });
        return t;
    }

    private void whyText(TextView t) {
        boolean open = whyIsOpen();
        t.setMaxLines(open ? 2 : 1);
        t.setText(open ? why : WHY_MARK + " " + Sug.WHY_HEAD());
    }

    /** 出す・隠す（隠す時は場所も取らない＝GONE）。 */
    void show(boolean on) {
        int v = on ? View.VISIBLE : View.GONE;
        if (view.getVisibility() != v) {
            view.setVisibility(v);
            if (on) view.scrollTo(0, 0);
        }
    }

    boolean showing() {
        return view.getVisibility() == View.VISIBLE;
    }

    /** 今並べている候補の数（試験・点検用）。 */
    int count() {
        return drawn.size();
    }

    /** 今、候補の代わりに訳の 1 行を並べているか（試験・点検用）。 */
    boolean showingWhy() {
        return whyView != null;
    }

    /** 帯を親へ足す時の並び（左右 12dp・上 4dp＝許可のカード・付けたファイルのカードと同じ）。 */
    ViewGroup.LayoutParams layout() {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, heightPx);
        lp.topMargin = px(4);
        lp.leftMargin = px(12);
        lp.rightMargin = px(12);
        return lp;
    }
}
