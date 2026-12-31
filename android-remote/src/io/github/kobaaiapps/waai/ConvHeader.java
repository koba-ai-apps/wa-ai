package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.List;

import io.github.kobaaiapps.waai.core.SkinTable;

/**
 * 会話の画面の頭（高さ 48dp の 1 行）。段 C の前半。
 * 手本は PC 版の title.rs（題を主にして、周りの操作は小さく）。前は「‹ 一覧」「題」「モデルのカード」「要返事の丸」「PC で前に出す」「×」が
 * 並び、狭い縦画面では 2 段になっていた＝<b>‹ 一覧・題・⋯・×</b> の 1 行にまとめ、残りは ⋯ の中（どの行も 48dp 以上）へ。
 * 押せる所は 48dp 以上。字は fontScale が大きくても切れないよう高さは minHeight で持つ。色は Style.Pal（スキンの役割）から。
 */
final class ConvHeader {
    /** 頭の高さ（dp）。押せる所の最低の大きさも同じ。 */
    static final int HEIGHT_DP = 48;
    /** ⋯ の中の幅の上限（dp・横向きの時・中身が長くてもこれ以上は広げない）。 */
    static final int MENU_MAX_DP = 360;

    /** ⋯ の中の 1 行。 */
    static final class Entry {
        final String label;
        final boolean strong;
        final Runnable run;
        /** 群の見出し（押せない小さな字）。 */
        final boolean heading;
        /** 高さが足りない時に、次の項目と 1 行に左右で並べてよい（前の区切り・次の区切り）。 */
        boolean pair;
        /** ここから下は、中を送りにする時も下に固定する（設定）。 */
        boolean pinned;
        /** 開いている間に変わる字（要対応の数）。無ければ label のまま。 */
        Live live;
        /** 押せない行の字の形（0＝群の見出し・1＝中身の字・2＝小さな薄い字）。中身と小さな字は折り返す。 */
        int look;

        /** 押せない中身の行（使用量の一覧）。 */
        static Entry info(String label) {
            Entry e = heading(label);
            e.look = 1;
            return e;
        }

        /** 押せない小さな薄い字の行（戻る時刻）。 */
        static Entry note(String label) {
            Entry e = heading(label);
            e.look = 2;
            return e;
        }

        /** 今の字を返す。 */
        interface Live {
            String label();
        }

        Entry pair() {
            pair = true;
            return this;
        }

        Entry pin() {
            pinned = true;
            return this;
        }

        Entry live(Live l) {
            live = l;
            return this;
        }

        Entry(String label, boolean strong, Runnable run) {
            this(label, strong, run, false);
        }

        private Entry(String label, boolean strong, Runnable run, boolean heading) {
            this.label = label;
            this.strong = strong;
            this.run = run;
            this.heading = heading;
        }

        /** ⋯ の中の区切り線（グループを分ける・押せない）。 */
        static Entry divider() {
            return new Entry("", false, null);
        }

        /** 群の見出し（押せない小さな字・区切り線の下に置く）。 */
        static Entry heading(String label) {
            return new Entry(label, false, null, true);
        }

        boolean isDivider() {
            return run == null && !heading;
        }
    }

    interface Host {
        void back();

        void close();

        /** コンテキストの輪を押した（サイドバーの「詳細」を開く）。 */
        void contextTap();

        /** コンテキストの輪を長押し（説明を出す）。 */
        void contextExplain(String desc);

        /** 今の ⋯ の中身（空なら ⋯ を出さない）。 */
        List<Entry> menu();

        void touched();
    }

    final LinearLayout view;
    final TextView title;
    private final Button back, more, close;
    /** コンテキストの輪（⋯ のすぐ左・出し方は core/CtxRing）。 */
    private final CtxRingView ring;
    private final Context ctx;
    private final Style.Pal p;
    private final Typeface font;
    private final Host host;
    private String lastAgent = "";
    /** 狭くて題が残らない時は頭の「↑ ↓」を「⋯」の中へ畳む（題が残る幅の下限 dp）。 */
    static final int MIN_TITLE_DP = 144;
    private boolean folded;
    private final java.util.LinkedHashMap<Button, Boolean> wantVis = new java.util.LinkedHashMap<>();

    ConvHeader(Context c, Style.Pal p, Typeface font, Host host) {
        this.ctx = c;
        this.p = p;
        this.font = font;
        this.host = host;
        view = new LinearLayout(c);
        view.setOrientation(LinearLayout.HORIZONTAL);
        view.setGravity(Gravity.CENTER_VERTICAL);
        view.setMinimumHeight(dp(HEIGHT_DP));
        float d = c.getResources().getDisplayMetrics().density;
        if (p.roles.titleBar) {
            view.setBackground(NewConvSkin.titleBar(p.roles, d, false));
            view.setPadding(dp(6), 0, dp(6), 0);   // ボタンの押せる所を 48dp に（見た目の立体の箱は内側に寄せて今の大きさ）
        } else {
            view.setPadding(dp(4), 0, dp(4), 0);
        }

        back = headerBtn(Msg.t("ch.back"), Style.T_SMALL + 1, p.roles.titleBar ? p.fg : p.accentText);
        back.setContentDescription(Msg.t("ch.back_desc"));
        back.setPadding(dp(10), 0, dp(10), 0);
        back.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.back();
            }
        });
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(-2, dp(HEIGHT_DP));
        view.addView(back, blp);

        title = new TextView(c);
        title.setTextSize(Style.T_BODY + 1);
        title.setTextColor(p.roles.titleBar ? p.roles.titleFg : p.fg);
        title.setTypeface(Style.bold(c));
        title.setSingleLine(true);   // 1 行指定でないと日本語の長い題が「…」なしで切れる（折り返した 2 行目が隠れるだけになる）
        title.setEllipsize(TextUtils.TruncateAt.END);
        title.setGravity(Gravity.CENTER_VERTICAL);
        title.setPadding(dp(4), 0, dp(4), 0);
        view.addView(title, new LinearLayout.LayoutParams(0, dp(HEIGHT_DP), 1));

        more = headerBtn("⋯", Style.T_HEADING, p.fg);
        more.setContentDescription(Msg.t("ch.more_desc"));
        more.setPadding(0, 0, 0, 0);
        more.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                openMenu();
            }
        });
        LinearLayout.LayoutParams mlp = new LinearLayout.LayoutParams(dp(HEIGHT_DP), dp(HEIGHT_DP));   // レトロも 48dp
        view.addView(more, mlp);

        close = headerBtn("×", Style.T_BODY + 2, p.roles.titleBar ? p.fg : p.muted);
        close.setContentDescription(Msg.t("ch.close_desc"));
        close.setPadding(0, 0, 0, 0);
        close.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.close();
            }
        });
        view.addView(close, new LinearLayout.LayoutParams(dp(HEIGHT_DP), dp(HEIGHT_DP)));

        ring = new CtxRingView(c, p, font);
        ring.setVisibility(View.GONE);
        ring.setBackground(buttonBack());
        io.github.kobaaiapps.style.Press.on(ring);
        ring.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.contextTap();
            }
        });
        ring.setOnLongClickListener(new View.OnLongClickListener() {
            public boolean onLongClick(View v) {
                if (ring.look() != null) host.contextExplain(ring.look().desc);
                return true;
            }
        });
        view.addView(ring, view.indexOfChild(more), new LinearLayout.LayoutParams(dp(HEIGHT_DP), dp(HEIGHT_DP)));
        view.addOnLayoutChangeListener(new View.OnLayoutChangeListener() {
            public void onLayoutChange(View v, int l, int t, int r, int b, int ol, int ot, int or, int ob) {
                // 幅か「‹ 一覧」の幅が替わった時だけ（計り直しは今の畳み方に依らない＝行ったり来たりしない）
                int backW = back.getVisibility() == View.VISIBLE ? back.getWidth() : 0;
                if (r - l != or - ol || backW != fitBackW) {
                    fitBackW = backW;
                    refit();
                }
            }
        });
        // 一覧から会話に入る・題が替わるのは頭の幅が変わらない＝その時も計り直す（題が切れたままにしない）
        title.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {
            }

            public void onTextChanged(CharSequence s, int start, int before, int count) {
            }

            public void afterTextChanged(android.text.Editable s) {
                refit();
            }
        });
    }

    private int fitBackW;

    /** 今の並びが落ち着いた後に、畳むかを計り直す。 */
    private void refit() {
        view.post(new Runnable() { public void run() { fitActions(); } });
    }

    /** コンテキストの輪を出す・中身を替える（null＝出さない）。 */
    void setContext(io.github.kobaaiapps.waai.core.CtxRing.Look look) {
        if (look != null) ring.set(look);
        int v = look == null ? View.GONE : View.VISIBLE;
        if (ring.getVisibility() != v) {
            ring.setVisibility(v);
            refit();
        }
    }

    private boolean hideState, hideMark;   // 狭くて題が残らない時（core/HeaderFit）
    private String stateName, markName;    // 畳んだ時に「⋯」の先頭へ出す

    private View presenceView;
    private String presenceKey = "";
    private View markView;
    private String markKey = "";

    /** 題の左の AI のアイコン（押すと名前・tap）。key が null なら外す。同じ AI の間は作り直さない（押した時の動きは名前を出すだけ）。 */
    void setMark(String key, String name, View.OnClickListener tap) {
        String sig = key == null ? "" : key + "/" + name;
        if (sig.equals(markKey)) return;
        markKey = sig;
        if (markView != null) {
            view.removeView(markView);
            markView = null;
        }
        refit();
        markName = key == null ? null : name;
        if (key == null) return;
        markView = AgentIcon.view(ctx, key, 24, 20, p.roles.titleBar ? p.roles.titleFg : p.fg, p.roles.titleBar, name, tap);
        if (hideMark) markView.setVisibility(View.GONE);
        view.addView(markView, view.indexOfChild(title), new LinearLayout.LayoutParams(-2, dp(HEIGHT_DP)));
    }

    /**
     * 題の右（⋯ の左）の状態の印（一覧の行と同じ 5 つの印＝和紙は専用の画像・ほかは絵文字）。押すと説明（tap）。
     * mark か it が null（一覧・新しい会話の画面）なら外す。同じ状態・説明の間は作り直さない。
     */
    void setState(io.github.kobaaiapps.waai.core.StateMark mark, io.github.kobaaiapps.waai.core.Conv.Item it, View.OnClickListener tap) {
        String desc = mark == null || it == null ? "" : io.github.kobaaiapps.waai.core.StateMark.explain(mark, it);
        String key = mark == null || it == null ? "" : it.lid + "/" + mark.name() + "/" + desc;
        if (key.equals(presenceKey)) return;
        presenceKey = key;
        if (presenceView != null) {
            view.removeView(presenceView);
            presenceView = null;
        }
        refit();
        stateName = mark == null || it == null ? null : io.github.kobaaiapps.waai.core.StateMark.label(mark);
        if (mark == null || it == null) return;
        presenceView = StateIcon.headerView(ctx, p, mark, desc, tap);
        if (hideState) presenceView.setVisibility(View.GONE);
        view.addView(presenceView, view.indexOfChild(ring), new LinearLayout.LayoutParams(dp(StateIcon.ROW_TAP_W_DP), dp(HEIGHT_DP)));
    }

    /** 頭の足したボタン（↑ ↓）が畳まれて「⋯」の中にあるか（狭くて題が {@link #MIN_TITLE_DP} 残らない時）。 */
    boolean actionsFolded() {
        return folded;
    }

    /** 題に残したい幅（全角の字の数＝約 3 文字＋「…」）。 */
    private static final int TITLE_CHARS = 4;

    /**
     * 頭の 1 行の畳み方を当てる（決めは core/HeaderFit）。ボタンの数は出す物だけでなく全部数えて畳む＝出し入れで畳みが揺れない。
     * 「‹ 一覧」の幅は今の字でなく全部の字で計る＝縮めた後も同じ答え。
     */
    private void fitActions() {
        if (view.getWidth() == 0) return;
        String full = Msg.t("ch.back");
        int backFull = 0, backSmall = 0;
        if (back.getVisibility() == View.VISIBLE) {
            backSmall = dp(HEIGHT_DP);
            backFull = Math.max(backSmall, (int) Math.ceil(back.getPaint().measureText(full)) + back.getPaddingLeft() + back.getPaddingRight());
        }
        int shown = 0;
        for (Boolean want : wantVis.values()) if (want) shown++;
        int ringW = ring.getVisibility() == View.VISIBLE ? dp(HEIGHT_DP) : 0;
        int need = title.getPaddingLeft() + title.getPaddingRight() + (int) Math.ceil(title.getTextSize() * TITLE_CHARS);   // 全角の字の幅は字の大きさと同じ
        io.github.kobaaiapps.waai.core.HeaderFit.Plan f = io.github.kobaaiapps.waai.core.HeaderFit.of(
                view.getWidth() - view.getPaddingLeft() - view.getPaddingRight(), backFull, backSmall,
                markView != null ? dp(24) : 0, presenceView != null ? dp(StateIcon.ROW_TAP_W_DP) : 0,
                ringW + (more.getVisibility() == View.VISIBLE ? dp(HEIGHT_DP) : 0) + dp(HEIGHT_DP),
                wantVis.size() * dp(HEIGHT_DP), shown * dp(HEIGHT_DP),
                2 * dp(HEIGHT_DP) + dp(StateIcon.ROW_TAP_W_DP) + dp(24) + ringW,   // 出ていない間も数える（40dp＝状態の印・24dp＝AI のアイコン）
                dp(MIN_TITLE_DP), need);
        String label = f.compactBack ? "‹" : full;   // 読み上げの説明（会話の一覧へ）はそのまま
        if (!label.contentEquals(back.getText())) back.setText(label);
        hideState = f.hideState;
        hideMark = f.hideMark;
        show(presenceView, !hideState);
        show(markView, !hideMark);
        if (f.foldActions == folded) return;
        folded = f.foldActions;
        for (java.util.Map.Entry<Button, Boolean> e : wantVis.entrySet()) e.getKey().setVisibility(e.getValue() && !folded ? View.VISIBLE : View.GONE);
    }

    private static void show(View v, boolean on) {
        int want = on ? View.VISIBLE : View.GONE;
        if (v != null && v.getVisibility() != want) v.setVisibility(want);
    }

    /** 足したボタンを出す・隠す（畳まれている間は出さない）。 */
    void setActionVisible(Button b, boolean on) {
        if (!Boolean.valueOf(on).equals(wantVis.put(b, on))) refit();
        int v = on && !folded ? View.VISIBLE : View.GONE;
        if (b.getVisibility() != v) b.setVisibility(v);
    }

    private int dp(float v) {
        return Math.round(v * ctx.getResources().getDisplayMetrics().density);
    }

    /**
     * 「⋯」の左へ足す頭のボタン（会話の「↑ ↓」）。
     * 他のボタンと同じ高さ（48dp）・同じ作り。題が長い時は題の方が省略（…）になる（題は残りの幅を取る）。呼ぶ側が出入りを決める。
     */
    Button addAction(String label, int sp, int color, String desc) {
        Button b = headerBtn(label, sp, color);
        b.setTypeface(Style.bold(ctx));
        b.setContentDescription(desc);
        b.setPadding(0, 0, 0, 0);
        b.setVisibility(View.GONE);
        wantVis.put(b, false);
        view.addView(b, view.indexOfChild(ring), new LinearLayout.LayoutParams(dp(HEIGHT_DP), dp(HEIGHT_DP)));
        return b;
    }

    /** スキンに応じたヘッダー用ボタン（レトロウィンドウ時は立体ベベルボタン・それ以外は平らなボタン）。 */
    private Button headerBtn(String label, int sp, int color) {
        Button b = new Button(ctx);
        b.setText(label);
        b.setAllCaps(false);
        b.setTextSize(sp);
        b.setTextColor(color);
        b.setMinHeight(0);
        b.setMinWidth(0);
        b.setMinimumHeight(0);
        b.setMinimumWidth(dp(HEIGHT_DP));
        b.setMaxLines(1);
        b.setElevation(0);
        b.setStateListAnimator(null);
        b.setBackground(buttonBack());
        io.github.kobaaiapps.style.Press.on(b);   // 押した時の縮み（0.95 倍）と震え＝全アプリ共通の手応え
        if (font != null) b.setTypeface(font);
        return b;
    }

    /** 頭のボタンの地（レトロウィンドウは立体の箱・ほかは押した時だけ色）。 */
    private Drawable buttonBack() {
        if (!p.roles.titleBar) return ghost();
        float d = ctx.getResources().getDisplayMetrics().density;
        // 押せる所は 48dp・見た目の立体の箱は前の大きさ（約 40×38）に内側へ寄せる
        return new android.graphics.drawable.InsetDrawable(
                NewConvSkin.retroPressable(p.roles, d, p.roles.bgElev, p.pressed, p.roles.borderStrong), dp(4), dp(5), dp(4), dp(5));
    }

    private Drawable ghost() {
        return ghost(ctx, p);
    }

    /** 「‹ 一覧」の出し入れ。一覧の間は場所ごと畳み、題を行と同じ左の余白（12dp＋4dp）から始める。 */
    void setBackVisible(boolean on) {
        back.setVisibility(on ? View.VISIBLE : View.GONE);
        title.setPadding(dp(on ? 4 : 12), 0, dp(4), 0);
        refit();
    }

    /** 会話を開いている間は上のタイトル帯をエージェント別の色に変え、一覧や新しい会話へ戻ったら既定の帯へ戻す。 */
    void setAgent(String src) {
        if (!p.roles.titleBar) return;
        String key = src == null ? "" : src;
        if (key.equals(lastAgent)) return;
        lastAgent = key;
        float d = ctx.getResources().getDisplayMetrics().density;
        if (key.isEmpty()) {
            view.setBackground(NewConvSkin.titleBar(p.roles, d, false));
        } else {
            int[] cols = SkinTable.agentTitleColors(key, p.dark, p.roles);
            view.setBackground(NewConvSkin.titleBar(p.roles, d, false, cols[0], cols[1]));
        }
    }

    boolean backVisible() {
        return back.getVisibility() == View.VISIBLE;
    }

    /** ⋯ の出し入れ（中身が空なら出さない）。描き直しのたびに呼ぶ（変わった時だけ触る）。 */
    void refresh() {
        int want = host.menu().isEmpty() ? View.GONE : View.VISIBLE;
        if (more.getVisibility() != want) {
            more.setVisibility(want);
            refit();
        }
        if (want == View.GONE) dismiss();
        TopMenu.refresh();   // 開いている間に要対応が来た等＝閉じずに数だけ直す
    }

    void dismiss() {
        TopMenu.dismiss(this);
    }

    /** ⋯ の中: 縦の 1 列・1 行 48dp 以上・枠は操作部品の輪郭の色。 */
    private void openMenu() {
        host.touched();
        List<Entry> items = host.menu();
        if (items.isEmpty()) return;
        // 狭くて状態の印や AI のアイコンを畳んだ時は、その名前をメニューの先頭に出す
        String hidden = hideState && stateName != null ? stateName : "";
        if (hideMark && markName != null) hidden += (hidden.isEmpty() ? "" : Msg.t("usage.sep")) + markName;
        if (!hidden.isEmpty()) {
            items = new java.util.ArrayList<>(items);
            items.add(0, Entry.heading(hidden));
            items.add(1, Entry.divider());
        }
        TopMenu.showBy(ctx, p, font, items, close, true, this);   // 右の端（×）にそろえて開く＝幅が広くても画面の左の端に付かない
    }

    private static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    static Drawable ghost(Context c, Style.Pal p) {
        StateListDrawable s = new StateListDrawable();
        GradientDrawable pr = new GradientDrawable();
        pr.setColor(p.pressed);
        pr.setCornerRadius(dp(c, p.roles.bevel ? 2 : 12));
        s.addState(new int[]{android.R.attr.state_pressed}, pr);
        s.addState(new int[]{}, new ColorDrawable(0x00000000));
        return s;
    }
}
