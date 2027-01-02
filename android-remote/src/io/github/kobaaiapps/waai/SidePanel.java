package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.HashSet;
import java.util.List;
import java.util.Set;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.CtxBar;
import io.github.kobaaiapps.waai.core.UsageBar;
import io.github.kobaaiapps.waai.core.Objs;
import io.github.kobaaiapps.waai.core.Side;
import io.github.kobaaiapps.style.SettingsKit;

/**
 * 会話のサイドバー。中身は PC 版 Wa-Ai の右のサイドバー
 * （pc-client の ui/sidebar.rs）と同じ物を、縦に並べた項目（押すと開け閉め）で出す: 変わったファイル（既定で開く）・ターミナルの出力・ファイル（文書と添付ファイル）・
 * タスク（中身がある時だけ）・詳細（この会話・コンテキスト使用量のカード）。項目の並び・出し方の決めは core/Side。
 * <ul>
 * <li>横画面: 会話の右に並べる（幅は画面の 40%・最小 280dp）。開け閉めは「⋯」の中・頭の題を押す・× で、開き具合を覚える。</li>
 * <li>縦画面: 押した時だけ下から引き出す（画面の 60% の高さ・トラックパッドや PC の画面と同じく会話の上に重ねる）。つまみ（押すか下へ引く）・外を押す・戻るで閉じる。
 * 回した時は横→右・縦→閉じた形（画面は回すと作り直される＝引き出しは閉じて始まる）。</li>
 * <li>サーバーが side を言わない古い相手・一覧・新しい会話の間は出さない。</li>
 * </ul>
 * RemoteActivity への差し込みは、作る（buildConv の終わり）・描く（drawConv）・「⋯」の 1 行・題を押す・戻るの 5 か所だけ。
 */
final class SidePanel {
    interface Host {
        /** 見ている会話（一覧・新しい会話の間・担当が無い時は null）。 */
        String lid();

        /** サーバーが side を言い、この接続で side 1 を言えた。 */
        boolean sideOk();

        /** サーバーから来た物の置き場。 */
        Side.Store store();

        /** その会話の CLI の種類（できる事の表の引き先・アプリの会話・分からない時は null＝表は当てない）。 */
        String kind(String lid);

        /** 見ている会話の流れの塊（無ければ空）。 */
        List<Conv.Block> blocks();

        /** 詳細の「この会話」の題。 */
        String title(String lid);

        /** 詳細の行の値を全部見せる（コピーできる）。 */
        void full(String name, String value);

        /** 詳細の「この会話」の行（{名前, 値|null}・3 つ目に "full" があれば 1 行で途中を…にして、押すと全部）。 */
        List<String[]> about(String lid);

        /** 添付ファイルを開く（流れのカードを押した時と同じ）。 */
        void openObj(Conv.Block b);

        /** 文書の本文を Markdown で描く。 */
        void renderMd(LinearLayout into, String md);

        void touched();
    }

    /** 押せる所の最低の高さ（dp）。 */
    private static final int ROW_DP = 48;
    /** 描くターミナルの出力の数（新しい方から・持つのは Side.TERM_KEEP まで）。 */
    private static final int TERM_SHOW = 50;

    private final Context ctx;
    private final Style.Pal p;
    private final Typeface font;
    private final Host host;
    private final SharedPreferences prefs;
    private final FrameLayout parent;
    private final View page;
    private final View scrim;
    private final LinearLayout box, top, body;
    private final View grip;
    private final ScrollView scroll;
    private boolean wide, sheetOpen, placedWide, everPlaced;
    private String sig;
    private final Set<String> fileOpen = new HashSet<>(), fileShut = new HashSet<>(), docOpen = new HashSet<>();

    /** parent＝会話のページの外枠（FrameLayout）・page＝その中の会話の列（横画面はこの右の余白にサイドバーを置く）。 */
    SidePanel(Context c, Style.Pal p, Typeface font, SharedPreferences prefs, FrameLayout parent, View page, Host host) {
        this.ctx = c;
        this.p = p;
        this.font = font;
        this.prefs = prefs;
        this.parent = parent;
        this.page = page;
        this.host = host;

        scrim = new View(c);   // 縦画面の引き出しの外（押すと閉じる・会話を少し暗く）
        scrim.setBackgroundColor(0x66000000);
        scrim.setClickable(true);
        scrim.setVisibility(View.GONE);
        scrim.setElevation(dp(23));
        scrim.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                closeSheet();
            }
        });
        parent.addView(scrim, new FrameLayout.LayoutParams(-1, -1));

        box = new LinearLayout(c);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setClickable(true);   // 中を触っても下の会話へ通さない
        box.setVisibility(View.GONE);

        top = new LinearLayout(c);
        top.setOrientation(LinearLayout.VERTICAL);
        grip = new View(c);   // 縦画面のつまみ（押すか下へ引くと閉じる）
        GradientDrawable g = new GradientDrawable();
        g.setColor(p.muted);
        g.setCornerRadius(dp(2));
        grip.setBackground(g);
        LinearLayout.LayoutParams gl = new LinearLayout.LayoutParams(dp(36), dp(4));
        gl.gravity = Gravity.CENTER_HORIZONTAL;
        gl.topMargin = dp(10);
        gl.bottomMargin = dp(2);
        top.addView(grip, gl);
        LinearLayout head = new LinearLayout(c);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.setMinimumHeight(dp(ROW_DP));
        TextView t = text(Msg.t("tab.details"), Style.T_BODY, p.fg);   // 題は中身の名前（会話の題は下の「詳細」のカードに出る）
        t.setTypeface(Style.bold(c));
        t.setPadding(dp(16), 0, dp(8), 0);
        head.addView(t, new LinearLayout.LayoutParams(0, -2, 1));
        TextView x = text("×", Style.T_BODY + 2, p.muted);
        x.setGravity(Gravity.CENTER);
        x.setContentDescription(Msg.t("sp.close"));
        x.setBackground(ghost());
        x.setClickable(true);
        io.github.kobaaiapps.style.Press.on(x);
        x.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                close();
            }
        });
        head.addView(x, new LinearLayout.LayoutParams(dp(ROW_DP), dp(ROW_DP)));
        top.addView(head, new LinearLayout.LayoutParams(-1, -2));
        View line = new View(c);
        line.setBackgroundColor(p.line);
        top.addView(line, new LinearLayout.LayoutParams(-1, Math.max(1, dp(1))));
        top.setOnTouchListener(new GripDrag());
        box.addView(top, new LinearLayout.LayoutParams(-1, -2));

        scroll = new ScrollView(c);
        body = new LinearLayout(c);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(0, 0, 0, dp(16));
        scroll.addView(body, new FrameLayout.LayoutParams(-1, -2));
        box.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));
        parent.addView(box, new FrameLayout.LayoutParams(-1, -1));

        parent.addOnLayoutChangeListener(new View.OnLayoutChangeListener() {
            public void onLayoutChange(View v, int l, int t, int r, int b, int ol, int ot, int or, int ob) {
                if (r - l != or - ol || b - t != ob - ot) v.post(new Runnable() {
                    public void run() {
                        draw();
                    }
                });
            }
        });
    }

    // ---- 出し入れ

    /** 出せる時か（サーバーが side を言い・会話を見ている間）。 */
    boolean available() {
        return host.sideOk() && host.lid() != null;
    }

    /** 今の向きで開いているか。 */
    boolean isOpen() {
        return wideNow() ? rightOpen() : sheetOpen;
    }

    /** 「⋯」の中の字。 */
    String menuLabel() {
        return isOpen() ? Msg.t("sp.close") : Msg.t("sp.open");
    }

    /** 開け閉め（「⋯」・頭の題）。横画面は開き具合を覚える。 */
    void toggle() {
        host.touched();
        if (!available()) return;
        if (wideNow()) {
            prefs.edit().putBoolean("sideRight", !rightOpen()).apply();
            draw();
        } else if (sheetOpen) {
            closeSheet();
        } else {
            sheetOpen = true;
            sig = null;
            draw();
            int h = box.getLayoutParams().height;
            box.setTranslationY(h > 0 ? h : dp(400));
            box.animate().translationY(0).setDuration(200).start();
            scrim.setAlpha(0f);
            scrim.animate().alpha(1f).setDuration(200).start();
        }
    }

    private boolean toDetails;   // 次の作り直しで「詳細」を見える所へ送る

    /** 頭のコンテキストの輪を押した: サイドバーを開いて「詳細」（コンテキスト使用量のカード）を見せる。開いていれば閉じない。 */
    void openDetails() {
        if (!available()) return;
        prefs.edit().putBoolean("sideSec" + Side.DETAILS, true).apply();
        toDetails = true;
        sig = null;
        if (isOpen()) {
            host.touched();
            draw();
        } else {
            toggle();
        }
    }

    /** 戻る: 引き出しを開いていれば閉じて true。 */
    boolean back() {
        if (wideNow() || !sheetOpen || box.getVisibility() != View.VISIBLE) return false;
        closeSheet();
        return true;
    }

    private void close() {
        host.touched();
        if (wideNow()) {
            prefs.edit().putBoolean("sideRight", false).apply();
            draw();
        } else {
            closeSheet();
        }
    }

    private void closeSheet() {
        if (!sheetOpen) return;
        sheetOpen = false;
        int h = box.getHeight();
        box.animate().translationY(h > 0 ? h : dp(400)).setDuration(180).withEndAction(new Runnable() {
            public void run() {
                box.setTranslationY(0);
                draw();
            }
        }).start();
        scrim.animate().alpha(0f).setDuration(180).start();
    }

    private boolean rightOpen() {
        return prefs.getBoolean("sideRight", true);
    }

    /** 横画面か（画面の向き＝キーボードで会話の高さが縮んでも替わらない）。 */
    private boolean wideNow() {
        Configuration c = ctx.getResources().getConfiguration();
        return Side.wide(c.screenWidthDp, c.screenHeightDp);
    }

    /** 描き直す（drawConv から毎回・変わった時だけ中身を作り直す）。 */
    void draw() {
        boolean nowWide = wideNow();
        if (everPlaced) sheetOpen = Side.sheetAfterTurn(wide, nowWide, sheetOpen);
        wide = nowWide;
        boolean avail = available();
        if (!avail) sheetOpen = false;   // 一覧へ戻った・サーバーが替わった＝引き出しは閉じた形から
        boolean on = Side.shown(host.sideOk(), host.lid() != null, wide, rightOpen(), sheetOpen);
        place(on);
        if (on) fillIfChanged();
    }

    private void place(boolean on) {
        everPlaced = true;
        int pw = parent.getWidth() > 0 ? parent.getWidth() : ctx.getResources().getDisplayMetrics().widthPixels;
        int ph = parent.getHeight() > 0 ? parent.getHeight() : ctx.getResources().getDisplayMetrics().heightPixels;
        FrameLayout.LayoutParams pl = (FrameLayout.LayoutParams) page.getLayoutParams();
        int margin = on && wide ? Side.rightWidth(pw, ctx.getResources().getDisplayMetrics().density) : 0;
        if (pl.rightMargin != margin) {
            pl.rightMargin = margin;
            page.setLayoutParams(pl);
        }
        scrim.setVisibility(on && !wide ? View.VISIBLE : View.GONE);
        if (!on) {
            box.animate().cancel();
            box.setTranslationY(0);
            if (box.getVisibility() != View.GONE) box.setVisibility(View.GONE);
            return;
        }
        FrameLayout.LayoutParams bl = (FrameLayout.LayoutParams) box.getLayoutParams();
        int w = wide ? margin : -1, h = wide ? -1 : Side.sheetHeight(ph), grav = wide ? Gravity.END | Gravity.TOP : Gravity.BOTTOM;
        if (bl.width != w || bl.height != h || bl.gravity != grav || placedWide != wide || box.getVisibility() != View.VISIBLE) {
            bl.width = w;
            bl.height = h;
            bl.gravity = grav;
            box.setLayoutParams(bl);
            box.setBackground(frame(wide));
            box.setElevation(dp(wide ? 2 : 24));
            grip.setVisibility(wide ? View.GONE : View.VISIBLE);
            placedWide = wide;
            box.setVisibility(View.VISIBLE);
        }
    }

    private Drawable frame(boolean wide) {
        float d = ctx.getResources().getDisplayMetrics().density;
        if (p.roles.bevel) return NewConvSkin.raisedBox(p.roles, d, p.roles.bgPanel, p.roles.borderStrong);
        GradientDrawable g = new GradientDrawable();
        g.setColor(p.bg);
        if (wide) {
            g.setStroke(Math.max(1, dp(1)), p.line);
        } else {
            float r = dp(16);
            g.setCornerRadii(new float[]{r, r, r, r, 0, 0, 0, 0});
        }
        return g;
    }

    /** つまみ: 押すと閉じる・下へ引くと付いてきて、4 分の 1 より引いて離すと閉じる（足りなければ戻る）。横画面では何もしない。 */
    private final class GripDrag implements View.OnTouchListener {
        private float y0;
        private boolean moved;

        public boolean onTouch(View v, MotionEvent e) {
            if (wide || !sheetOpen) return false;
            float dy = e.getRawY() - y0;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    y0 = e.getRawY();
                    moved = false;
                    return true;
                case MotionEvent.ACTION_MOVE:
                    if (Math.abs(dy) > ViewConfiguration.get(ctx).getScaledTouchSlop()) moved = true;
                    box.setTranslationY(Math.max(0, dy));
                    return true;
                case MotionEvent.ACTION_UP:
                    if (!moved || dy > box.getHeight() / 4f) closeSheet();
                    else box.animate().translationY(0).setDuration(150).start();
                    return true;
                case MotionEvent.ACTION_CANCEL:
                    box.animate().translationY(0).setDuration(150).start();
                    return true;
                default:
                    return false;
            }
        }
    }

    // ---- 中身

    private boolean secOpen(int s) {
        return prefs.getBoolean("sideSec" + s, Side.openByDefault(s));
    }

    private void fillIfChanged() {
        String lid = host.lid();
        List<Conv.Block> bl = host.blocks();
        // 作り直すのは中身が変わった時だけ（塊の数・今の分は入れない＝1 分ごと・塊ごとに選んだ字が消えてちらつかない）
        StringBuilder ab = new StringBuilder();
        if (lid != null) for (String[] kv : host.about(lid)) ab.append(kv[0]).append('=').append(kv[1]).append(';');
        String kd = host.kind(lid);   // サーバーの表の side・diff が後から来ても作り直す
        String s = lid + "|" + host.store().version() + "|" + Side.contentSig(bl) + "|" + host.title(lid) + "|" + ab + "|" + p.dark
                + "|" + java.util.Arrays.toString(Side.sections(true, kd)) + Side.ctxShown(kd);
        if (s.equals(sig)) {
            refreshAgo();   // 何分前の字だけ今の時刻へ
            return;
        }
        sig = s;
        fill();
    }

    /** 何分前の字（ターミナルの出力の頭）と、その時刻。作り直さずに字だけ直す。 */
    private final List<Object[]> agoViews = new java.util.ArrayList<>();

    private void refreshAgo() {
        long now = System.currentTimeMillis();
        for (Object[] a : agoViews) {
            TextView t = (TextView) a[0];
            String w = Conv.ago((Long) a[1], now) + "  ";
            if (!w.contentEquals(t.getText())) t.setText(w);
        }
    }

    private void refill() {
        sig = null;
        fillIfChanged();
    }

    private void fill() {
        final int y = scroll.getScrollY();
        body.removeAllViews();
        agoViews.clear();
        String lid = host.lid();
        Side.Got g = host.store().of(lid);
        List<Conv.Block> bl = host.blocks();
        List<Side.Change> ch = Side.changes(bl);
        List<Side.Doc> docs = Side.docs(bl);
        List<Conv.Block> objs = Side.attachments(bl);
        String kind = host.kind(lid);   // 項目の出し分けはサーバーの表の side・diff
        View details = null;
        for (int s : Side.sections(!g.todos.isEmpty(), kind)) {
            int count = s == Side.CHANGED ? ch.size() : s == Side.TERMINAL ? g.terms.size() : s == Side.FILES ? docs.size() + objs.size()
                    : s == Side.TASKS ? Side.tasksLeft(g.todos) : -1;
            boolean open = secOpen(s);
            View sec = sectionHead(s, count, open);
            if (s == Side.DETAILS) details = sec;
            body.addView(sec);
            if (!open) continue;
            LinearLayout in = new LinearLayout(ctx);
            in.setOrientation(LinearLayout.VERTICAL);
            in.setPadding(dp(14), 0, dp(14), dp(10));
            if (s == Side.CHANGED) changes(in, lid, ch);
            else if (s == Side.TERMINAL) terminal(in, g.terms);
            else if (s == Side.FILES) files(in, lid, docs, objs);
            else if (s == Side.TASKS) tasks(in, g.todos);
            else details(in, lid, g.ctx, Side.ctxShown(kind));
            body.addView(in, new LinearLayout.LayoutParams(-1, -2));
        }
        final View jump = toDetails ? details : null;
        toDetails = false;
        scroll.post(new Runnable() {
            public void run() {
                scroll.scrollTo(0, jump != null ? jump.getTop() : y);
            }
        });
    }

    /** 項目の見出し（押すと開け閉め・右に数）。 */
    private View sectionHead(final int s, int count, boolean open) {
        LinearLayout r = new LinearLayout(ctx);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.setGravity(Gravity.CENTER_VERTICAL);
        r.setMinimumHeight(dp(ROW_DP));
        r.setPadding(dp(12), 0, dp(14), 0);
        r.setBackground(ghost());
        r.setClickable(true);
        TextView mark = text(open ? "▾" : "▸", Style.T_BODY, p.muted);
        r.addView(mark, new LinearLayout.LayoutParams(dp(22), -2));
        TextView t = text(Side.label(s), Style.T_BODY, p.fg);
        t.setTypeface(Style.bold(ctx));
        r.addView(t, new LinearLayout.LayoutParams(0, -2, 1));
        if (count > 0) r.addView(text(String.valueOf(count), Style.T_SMALL, p.muted));
        r.setContentDescription(Side.label(s) + Msg.t(open ? "sp.is_open" : "sp.is_closed"));
        r.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.touched();
                prefs.edit().putBoolean("sideSec" + s, !secOpen(s)).apply();
                refill();
            }
        });
        return r;
    }

    /** 変わったファイル: 件数と +行・−行・ファイルごとに 1 行（名前・フォルダ・+行 −行）。押すと差分（最初のファイルは開いて始まる）。 */
    private void changes(LinearLayout in, final String lid, List<Side.Change> ch) {
        if (ch.isEmpty()) {
            in.addView(faint(Msg.t("sp.no_files")));
            return;
        }
        int a = 0, r = 0;
        for (Side.Change c : ch) {
            a += c.added;
            r += c.removed;
        }
        LinearLayout sum = row();
        sum.addView(text(Msg.n("sp.n_files", ch.size()) + "  ", Style.T_SMALL, p.muted));
        sum.addView(mono("+" + a + " ", p.goodText));
        sum.addView(mono("−" + r, p.hotText));
        in.addView(sum);
        for (int i = 0; i < ch.size(); i++) {
            final Side.Change c = ch.get(i);
            final String key = lid + "\n" + c.path;
            final boolean open = fileOpen.contains(key) || i == 0 && !fileShut.contains(key);
            String[] np = Side.splitPath(c.path);
            LinearLayout fr = row();
            fr.setMinimumHeight(dp(ROW_DP - 4));
            fr.setBackground(ghost());
            fr.setClickable(true);
            fr.addView(text(open ? "▾" : "▸", Style.T_SMALL, p.faint), new LinearLayout.LayoutParams(dp(18), -2));
            TextView name = text(np[0], Style.T_BODY - 1, p.fg);
            name.setTypeface(Style.bold(ctx));
            name.setMaxLines(1);
            name.setEllipsize(TextUtils.TruncateAt.END);
            fr.addView(name, new LinearLayout.LayoutParams(-2, -2));
            TextView dir = text(np[1].isEmpty() ? "" : "  " + np[1], Style.T_SMALL, p.faint);
            dir.setMaxLines(1);
            dir.setEllipsize(TextUtils.TruncateAt.START);
            fr.addView(dir, new LinearLayout.LayoutParams(0, -2, 1));
            fr.addView(mono(" +" + c.added + " ", p.goodText));
            fr.addView(mono("−" + c.removed, p.hotText));
            fr.setContentDescription(Msg.t("sp.diff_desc", "path", c.path, "a", String.valueOf(c.added), "r", String.valueOf(c.removed)));
            fr.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    host.touched();
                    if (open) {
                        fileOpen.remove(key);
                        fileShut.add(key);
                    } else {
                        fileOpen.add(key);
                        fileShut.remove(key);
                    }
                    refill();
                }
            });
            in.addView(fr, new LinearLayout.LayoutParams(-1, -2));
            if (open) {
                LinearLayout d = sunken();
                for (String ln : c.diff) {
                    char k = ln.charAt(0);
                    TextView t = mono(ln, k == '+' ? p.goodText : k == '-' ? p.hotText : p.muted);
                    t.setTextIsSelectable(true);
                    d.addView(t);
                }
                in.addView(d, gap(2, 6));
            }
        }
    }

    /** ターミナルの出力: 新しい順に、何分前・成功／失敗・「$ 命令」・結果（等幅）。 */
    private void terminal(LinearLayout in, List<Side.TermLine> terms) {
        if (terms.isEmpty()) {
            in.addView(faint(Msg.t("sp.no_term")));
            return;
        }
        long now = System.currentTimeMillis();
        int shown = 0;
        for (int i = terms.size() - 1; i >= 0 && shown < TERM_SHOW; i--, shown++) {
            Side.TermLine t = terms.get(i);
            LinearLayout h = row();
            if (t.ms > 0) {
                TextView ag = text(Conv.ago(t.ms, now) + "  ", Style.T_SMALL, p.faint);
                agoViews.add(new Object[]{ag, t.ms});   // 1 分ごとに字だけ直す（refreshAgo）
                h.addView(ag);
            }
            h.addView(text(t.ok ? Msg.t("side.ok") : Msg.t("state.failed"), Style.T_SMALL, t.ok ? p.goodText : p.hotText));
            in.addView(h, gap(shown == 0 ? 4 : 10, 0));
            TextView c = mono("$ " + t.command, p.fg);
            c.setTextIsSelectable(true);
            in.addView(c);
            if (!t.output.isEmpty()) {
                LinearLayout o = sunken();
                TextView ot = mono(t.output, p.muted);
                ot.setTextIsSelectable(true);
                o.addView(ot);
                in.addView(o, gap(2, 0));
            }
        }
        if (terms.size() > TERM_SHOW) in.addView(faint(Msg.n("sp.more_old", terms.size() - TERM_SHOW)), gap(8, 0));
    }

    /** ファイル: 文書（Write で書いた Markdown・押すとここで読む）と添付ファイル（押すと流れのカードと同じに開く）。 */
    private void files(LinearLayout in, final String lid, List<Side.Doc> docs, List<Conv.Block> objs) {
        if (docs.isEmpty() && objs.isEmpty()) {
            in.addView(faint(Msg.t("sp.no_docs")));
            return;
        }
        if (!docs.isEmpty()) {
            in.addView(text(Msg.t("side.docs_head"), Style.T_SMALL, p.muted), gap(4, 2));
            for (final Side.Doc d : docs) {
                final String key = lid + "\n" + d.title;
                final boolean open = docOpen.contains(key);
                String[] np = Side.splitPath(d.title);
                LinearLayout r = row();
                r.setMinimumHeight(dp(ROW_DP - 4));
                r.setBackground(ghost());
                r.setClickable(true);
                r.addView(text(open ? "▾" : "▸", Style.T_SMALL, p.faint), new LinearLayout.LayoutParams(dp(18), -2));
                TextView name = text(np[0], Style.T_BODY - 1, p.fg);
                name.setMaxLines(1);
                name.setEllipsize(TextUtils.TruncateAt.END);
                r.addView(name, new LinearLayout.LayoutParams(-2, -2));
                TextView dir = text(np[1].isEmpty() ? "" : "  " + np[1], Style.T_SMALL, p.faint);
                dir.setMaxLines(1);
                dir.setEllipsize(TextUtils.TruncateAt.START);
                r.addView(dir, new LinearLayout.LayoutParams(0, -2, 1));
                r.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        host.touched();
                        if (open) docOpen.remove(key);
                        else docOpen.add(key);
                        refill();
                    }
                });
                in.addView(r, new LinearLayout.LayoutParams(-1, -2));
                if (open) {
                    LinearLayout md = card();
                    host.renderMd(md, d.body);
                    in.addView(md, gap(2, 6));
                }
            }
        }
        if (!objs.isEmpty()) {
            in.addView(text(Msg.t("side.attachments"), Style.T_SMALL, p.muted), gap(docs.isEmpty() ? 4 : 10, 2));
            for (final Conv.Block b : objs) {
                LinearLayout r = new LinearLayout(ctx);
                r.setOrientation(LinearLayout.VERTICAL);
                r.setGravity(Gravity.CENTER_VERTICAL);
                r.setMinimumHeight(dp(ROW_DP));
                r.setPadding(dp(6), dp(4), dp(6), dp(4));
                r.setBackground(ghost());
                r.setClickable(true);
                TextView name = text(b.text, Style.T_BODY - 1, p.fg);
                name.setMaxLines(1);
                name.setEllipsize(TextUtils.TruncateAt.MIDDLE);
                r.addView(name);
                r.addView(text(Objs.kindName(b.okind) + Msg.t("common.dot_sep") + Objs.sizeText(b.osize), Style.T_SMALL, p.faint));
                r.setContentDescription(Msg.t("sp.open_file", "name", b.text));
                r.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        host.openObj(b);
                    }
                });
                in.addView(r, new LinearLayout.LayoutParams(-1, -2));
            }
        }
    }

    /** タスク: [ ] まだ・[>] 作業中（太字）・[x] 済み（打ち消し線・薄い字）。 */
    private void tasks(LinearLayout in, List<Side.Todo> todos) {
        for (Side.Todo t : todos) {
            LinearLayout r = row();
            r.setGravity(Gravity.TOP);
            r.setPadding(0, dp(4), 0, dp(4));
            String m = t.state == Side.COMPLETED ? "[x] " : t.state == Side.IN_PROGRESS ? "[>] " : "[ ] ";
            TextView mk = mono(m, t.state == Side.COMPLETED ? p.goodText : t.state == Side.IN_PROGRESS ? p.accentText : p.muted);
            mk.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
            r.addView(mk);
            TextView tx = text(t.text, Style.T_BODY - 1, t.state == Side.COMPLETED ? p.faint : p.fg);
            if (t.state == Side.IN_PROGRESS) tx.setTypeface(Style.bold(ctx));
            if (t.state == Side.COMPLETED) tx.setPaintFlags(tx.getPaintFlags() | Paint.STRIKE_THRU_TEXT_FLAG);
            r.addView(tx, new LinearLayout.LayoutParams(0, -2, 1));
            in.addView(r, new LinearLayout.LayoutParams(-1, -2));
        }
    }

    /** 詳細: この会話（題・PC・AI・モデル・エフォート・作業フォルダ・作った時刻）とコンテキスト使用量のカード。 */
    private void details(LinearLayout in, String lid, Side.Ctx c, boolean ctxCard) {
        LinearLayout a = card();
        TextView title = text(host.title(lid), Style.T_BODY, p.fg);
        title.setTypeface(Style.bold(ctx));
        a.addView(title);
        for (String[] kv : host.about(lid)) {
            LinearLayout r = row();
            r.setGravity(Gravity.TOP);
            r.setPadding(0, dp(4), 0, 0);
            r.addView(text(kv[0], Style.T_SMALL, p.faint), new LinearLayout.LayoutParams(dp(96), -2));
            TextView value = text(kv[1] == null ? "—" : kv[1], Style.T_SMALL + 1, kv[1] == null ? p.faint : p.fg);
            r.addView(value, new LinearLayout.LayoutParams(0, -2, 1));
            if (kv.length > 2 && kv[1] != null) {   // 長い道・枝: 途中を…で切り、行を押すと全部（コピーできる）
                value.setSingleLine(true);
                value.setEllipsize(TextUtils.TruncateAt.MIDDLE);
                final String name = kv[0], full = kv[1];
                r.setMinimumHeight(dp(44));
                r.setGravity(Gravity.CENTER_VERTICAL);
                r.setBackground(SettingsKit.pressable(ctx, 0x00000000, 0x00000000, p.pressed, p.accent, p.roles.bevel ? 2f : 8f, 0f));
                r.setContentDescription(name + " " + full);
                r.setOnClickListener(new View.OnClickListener() { public void onClick(View v) { host.full(name, full); } });
            }
            a.addView(r, new LinearLayout.LayoutParams(-1, -2));
        }
        in.addView(a, gap(4, 0));
        if (!ctxCard) return;   // サーバーの表の side に ctx が無い種類はコンテキスト使用量のカードを出さない
        LinearLayout u = card();
        TextView h = text(Msg.t("sp.ctx_head"), Style.T_BODY, p.fg);
        h.setTypeface(Style.bold(ctx));
        u.addView(h);
        if (CtxBar.hasBar(c)) {   // 使用量と同じ形の細いバー（色は CtxBar.color＝藍・80% 黄・90% 赤）・枠が分からない種類は下の数字だけ
            int step = CtxBar.step(c);
            float rad = dp(UsageBar.radiusDp(p.roles));
            LinearLayout bar = new LinearLayout(ctx);
            bar.setOrientation(LinearLayout.HORIZONTAL);
            if (p.roles.bevel) {
                float d = ctx.getResources().getDisplayMetrics().density;
                bar.setBackground(NewConvSkin.sunkenBox(p.roles, d, UsageBar.base(p.roles), CtxBar.borderColor(p.roles, step)));
                int pad = Math.max(1, dp(2));
                bar.setPadding(pad, pad, pad, pad);
            } else {
                GradientDrawable bg = new GradientDrawable();
                bg.setColor(UsageBar.base(p.roles));
                bg.setCornerRadius(rad);
                bg.setStroke(Math.max(1, dp(1)), CtxBar.borderColor(p.roles, step));
                bar.setBackground(bg);
                bar.setPadding(1, 1, 1, 1);
                bar.setClipToOutline(true);
            }
            View fill = new View(ctx);
            GradientDrawable fg = new GradientDrawable();
            fg.setColor(CtxBar.color(p.roles, step));   // 頭の輪と同じ色（薄めない）
            fg.setCornerRadius(rad);
            fill.setBackground(fg);
            float f = (float) CtxBar.fill(c);
            fill.setMinimumWidth(f > 0 ? dp(UsageBar.MIN_FILL_DP) : 0);
            bar.addView(fill, new LinearLayout.LayoutParams(0, -1, f));
            bar.addView(new View(ctx), new LinearLayout.LayoutParams(0, -1, 100 - f));
            bar.setContentDescription(Msg.t("sp.ctx_desc", "p", String.valueOf(CtxBar.percent(c))));
            LinearLayout.LayoutParams bl = new LinearLayout.LayoutParams(-1, dp(p.roles.bevel ? 12 : 10));
            bl.topMargin = dp(8);
            u.addView(bar, bl);
        }
        u.addView(text(Side.ctxText(c), Style.T_SMALL + 1, c == null ? p.faint : p.muted), gap(6, 0));
        in.addView(u, gap(8, 0));
    }

    // ---- 部品

    private TextView text(String s, int sp, int color) {
        TextView t = new TextView(ctx);
        t.setText(s);
        t.setTextSize(sp);
        t.setTextColor(color);
        if (font != null) t.setTypeface(font);
        return t;
    }

    private TextView mono(String s, int color) {
        TextView t = new TextView(ctx);
        t.setText(s);
        t.setTextSize(Style.code(Style.B_SMALL));   // （D1）
        t.setTextColor(color);
        t.setTypeface(Typeface.MONOSPACE);
        return t;
    }

    private TextView faint(String s) {
        TextView t = text(s, Style.T_SMALL + 1, p.faint);
        t.setPadding(0, dp(4), 0, dp(4));
        return t;
    }

    private LinearLayout row() {
        LinearLayout r = new LinearLayout(ctx);
        r.setOrientation(LinearLayout.HORIZONTAL);
        r.setGravity(Gravity.CENTER_VERTICAL);
        return r;
    }

    /** 差分・結果の沈めた枠（ToolRow の差分と同じ見た目）。 */
    private LinearLayout sunken() {
        LinearLayout box = new LinearLayout(ctx);
        box.setOrientation(LinearLayout.VERTICAL);
        float d = ctx.getResources().getDisplayMetrics().density;
        if (p.roles.bevel) {
            box.setBackground(NewConvSkin.sunkenBox(p.roles, d, p.roles.bgInput, p.roles.borderSub));
        } else {
            GradientDrawable g = new GradientDrawable();
            g.setColor(p.panel);
            g.setCornerRadius(dp(p.roles.legacy ? 8 : p.roles.radiusDp - 4));   // 角はスキンの役割から（沈めた枠は一回り小さく）
            box.setBackground(g);
        }
        box.setPadding(dp(8), dp(4), dp(8), dp(4));
        return box;
    }

    /** カード（詳細・文書の本文）。 */
    private LinearLayout card() {
        LinearLayout c = new LinearLayout(ctx);
        c.setOrientation(LinearLayout.VERTICAL);
        float d = ctx.getResources().getDisplayMetrics().density;
        if (p.roles.bevel) {
            c.setBackground(NewConvSkin.raisedBox(p.roles, d, p.roles.bgCard, p.roles.borderSub));
        } else {
            GradientDrawable g = new GradientDrawable();
            g.setColor(p.panel);
            g.setCornerRadius(dp(p.roles.radiusDp));
            g.setStroke(Math.max(1, dp(1)), p.line);
            c.setBackground(g);
        }
        c.setPadding(dp(12), dp(10), dp(12), dp(12));
        return c;
    }

    private LinearLayout.LayoutParams gap(int topDp, int bottomDp) {
        LinearLayout.LayoutParams l = new LinearLayout.LayoutParams(-1, -2);
        l.topMargin = dp(topDp);
        l.bottomMargin = dp(bottomDp);
        return l;
    }

    private Drawable ghost() {
        android.graphics.drawable.StateListDrawable s = new android.graphics.drawable.StateListDrawable();
        GradientDrawable pr = new GradientDrawable();
        pr.setColor(p.pressed);
        pr.setCornerRadius(dp(p.roles.bevel ? 2 : 8));
        s.addState(new int[]{android.R.attr.state_pressed}, pr);
        s.addState(new int[]{}, new ColorDrawable(0x00000000));
        return s;
    }

    private int dp(float v) {
        return Math.round(v * ctx.getResources().getDisplayMetrics().density);
    }
}
