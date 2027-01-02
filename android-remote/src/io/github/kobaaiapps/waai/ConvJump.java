package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.os.SystemClock;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.List;
import java.util.TimeZone;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Jump;
import io.github.kobaaiapps.waai.core.ReadMarks;

/**
 * 会話の流れの飛び先（利用者の発言・返事の区切り線）へ飛ぶ「↑ ↓」と目次の画面。
 * 飛び先の読みと前へ／次への選びはみな core の Jump（試験あり）にあり、ここは流れの ScrollView とつなぐ薄い糊
 * （画面の一番上の行を測る・飛び先の行へ送る・飛んだ行を少し光らせる・目次の一覧）。
 * 「↑ ↓」は頭のバー（‹ 一覧・題・⋯・×）の「⋯」の左に置く（前は流れの右下に重ねて字に被っていた）。
 * 長押しで目次を開く。⋯ の中の「目次」からも開ける。
 * 流れの右下（入力欄のすぐ上）には、出る時だけ浮く 1 つのボタン: 未読がある間は「未読 N ↓」（次の未読の行を画面の一番上へ・
 * 見せた行は読んだ事になるので、続けて押すと順に送れる）・未読が無くて一番下でない時は「↓ 一番下へ」（また追う）。どちらでもなければ出さない
 * （前は 2 つが並んでいた＝決めは core の {@link Jump#pill}）。
 */
final class ConvJump {
    interface Host {
        Conv.Board board();

        /** 今描いている行（本文の子と同じ順）。 */
        List<Conv.Row> rows();

        /** 前の方を読める（サーバーが cmore を言った）。 */
        boolean moreOk();

        /** 「もっと前を読む」を頼む。 */
        void more();

        void touched();

        /** 今つないでいる PC の番号（読んだ所の鍵）。 */
        String pcId();
    }

    /** 飛んだ行を光らせる長さ。 */
    private static final int FLASH_HOLD_MS = 500, FLASH_FADE_MS = 900;
    /** 流れの下に取る、右下の丸薬の高さ分の空き（丸薬 40dp＋下の余白 8dp）。最後の字・最終更新に丸薬が被らない。 */
    static final int PILL_GAP_DP = 48;
    /** 飛んだ行の上に残す空き（dp）。 */
    private static final int TOP_GAP_DP = 10;

    private final Context ctx;
    private final Style.Pal p;
    private final ScrollView scroll;
    private final LinearLayout body;
    private final ConvReader reader;
    private final Host host;
    private final float density;
    private LinearLayout panel, list;
    private TextView upBtn, downBtn, flowBtn;
    private ConvHeader header;
    private Jump.Pill mode = Jump.Pill.NONE;
    private boolean modeStyled;
    private boolean show;
    // 飛び先の控え（流れが変わった時だけ作り直す）
    private Conv.Board cachedBoard;
    private String cachedSig = "";
    private List<Jump.Target> cached = new java.util.ArrayList<>();
    private String listSig = "";
    private View flashView;
    private ValueAnimator flashAnim;

    ConvJump(Context ctx, Style.Pal p, ScrollView scroll, LinearLayout body, ConvReader reader, Host host) {
        this.ctx = ctx;
        this.p = p;
        this.scroll = scroll;
        this.body = body;
        this.reader = reader;
        this.host = host;
        density = ctx.getResources().getDisplayMetrics().density;
    }

    private int dp(float v) {
        return Math.round(v * density);
    }

    // ---- 組み立て

    /** 丸薬のボタンの見た目（accent＝朱の塗り・そうでなければ地の色に細い枠）。 */
    static void stylePill(Context c, Style.Pal p, TextView t, boolean accent) {
        float d = c.getResources().getDisplayMetrics().density;
        t.setTextColor(accent ? p.onAccent : p.fg);
        t.setTypeface(Style.bold(c));
        t.setGravity(Gravity.CENTER);
        t.setPadding(Math.round(16 * d), Math.round(6 * d), Math.round(16 * d), Math.round(6 * d));
        t.setMinHeight(Math.round(40 * d));
        GradientDrawable g = new GradientDrawable();
        g.setColor(accent ? p.accent : p.panel);
        if (!accent) g.setStroke(Math.max(1, Math.round(d)), p.controlLine);
        g.setCornerRadius(d * 24);
        t.setBackground(g);
        t.setElevation(d * 3);
    }

    /**
     * 頭のバーに「↑ ↓」を足し、流れの右下に 1 つのボタン（flow＝呼ぶ側が作った丸薬の TextView・出入りと字はここが決める）と目次の画面を足す。
     */
    void attach(FrameLayout mid, TextView flow, ConvHeader header) {
        this.header = header;
        upBtn = arrow(header, "↑", Msg.t("jump.prev_desc"), -1);
        downBtn = arrow(header, "↓", Msg.t("jump.next_desc"), 1);
        flowBtn = flow;
        flowBtn.setVisibility(View.GONE);
        flowBtn.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.touched();
                if (mode == Jump.Pill.UNREAD) nextUnread();
                else if (mode == Jump.Pill.BOTTOM) reader.toBottom();
            }
        });
        FrameLayout.LayoutParams pl = new FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM | Gravity.END);
        pl.bottomMargin = dp(8);
        pl.rightMargin = dp(10);
        mid.addView(flowBtn, pl);

        panel = new LinearLayout(ctx);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackgroundColor(p.bg);
        panel.setClickable(true);   // 下の流れへ触りを通さない
        panel.setElevation(dp(12));
        LinearLayout head = new LinearLayout(ctx);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.setPadding(dp(16), 0, dp(4), 0);
        TextView title = label(Msg.t("tab.toc"), Style.T_BODY + 1, p.fg, true);
        head.addView(title, new LinearLayout.LayoutParams(0, dp(48), 1));
        title.setGravity(Gravity.CENTER_VERTICAL);
        TextView close = label("×", Style.T_HEADING, p.fg, false);
        close.setGravity(Gravity.CENTER);
        close.setContentDescription(Msg.t("jump.toc_close"));
        close.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                closeList();
            }
        });
        head.addView(close, new LinearLayout.LayoutParams(dp(48), dp(48)));
        panel.addView(head, new LinearLayout.LayoutParams(-1, -2));
        View rule = new View(ctx);
        rule.setBackgroundColor(p.line);
        panel.addView(rule, new LinearLayout.LayoutParams(-1, Math.max(1, dp(1))));
        ScrollView sv = new ScrollView(ctx);
        list = new LinearLayout(ctx);
        list.setOrientation(LinearLayout.VERTICAL);
        sv.addView(list, new FrameLayout.LayoutParams(-1, -2));
        panel.addView(sv, new LinearLayout.LayoutParams(-1, 0, 1));
        panel.setVisibility(View.GONE);
        mid.addView(panel, new FrameLayout.LayoutParams(-1, -1));
    }

    private TextView label(String s, int sp, int color, boolean bold) {
        TextView t = new TextView(ctx);
        t.setText(s);
        t.setTextSize(sp);
        t.setTextColor(color);
        if (bold) t.setTypeface(Style.bold(ctx));
        return t;
    }

    private TextView arrow(ConvHeader header, String s, String desc, final int dir) {
        TextView t = header.addAction(s, Style.T_HEADING + 2, p.fg, desc);
        t.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.touched();
                go(dir);
            }
        });
        t.setOnLongClickListener(new View.OnLongClickListener() {
            public boolean onLongClick(View v) {
                v.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
                host.touched();
                openList();
                return true;
            }
        });
        return t;
    }

    // ---- 飛び先（流れが変わった時だけ読み直す）

    private List<Jump.Target> targets() {
        Conv.Board bd = host.board();
        if (bd == null || bd.gen < 0 || bd.blocks.isEmpty()) {
            cachedBoard = null;
            cachedSig = "";
            cached = new java.util.ArrayList<>();
            return cached;
        }
        List<Conv.Block> bl = bd.blocks;
        Conv.Block last = bl.get(bl.size() - 1);
        String sig = bd.lid + "|" + bd.gen + "|" + bl.size() + "|" + bl.get(0).seq + "|" + last.seq + "|" + (last.text == null ? 0 : last.text.length());
        if (bd != cachedBoard || !sig.equals(cachedSig)) {
            cached = Jump.targets(bl);
            cachedBoard = bd;
            cachedSig = sig;
        }
        return cached;
    }

    /** 描いている行の塊の数の合計（パネルの塊と同じ数＝行とパネルがそろっている）。 */
    private static int blockCount(List<Conv.Row> rows) {
        int n = 0;
        for (Conv.Row r : rows) n += r.tools != null ? r.tools.size() : 1;
        return n;
    }

    /** 行とパネルがそろっている（描き直しの途中でない）。 */
    private boolean synced() {
        Conv.Board bd = host.board();
        List<Conv.Row> rows = host.rows();
        return bd != null && !rows.isEmpty() && rows.size() == body.getChildCount() && blockCount(rows) == bd.blocks.size();
    }

    /** 画面の一番上に見えている行の頭の塊の番号と、その行の途中まで読み進んでいるか。{番号, 0|1}・測れなければ null。 */
    private int[] here() {
        if (!synced()) return null;
        List<Conv.Row> rows = host.rows();
        int sy = scroll.getScrollY(), start = 0;
        for (int k = 0; k < rows.size(); k++) {
            View c = body.getChildAt(k);
            int top = body.getTop() + c.getTop(), bottom = body.getTop() + c.getBottom();
            if (bottom > sy + 1) return new int[]{start, sy - top > dp(8) ? 1 : 0};
            start += rows.get(k).tools != null ? rows.get(k).tools.size() : 1;
        }
        return new int[]{start, 0};   // 行より下（一番下の書きかけ）
    }

    private boolean atBottom() {
        return Math.max(0, scroll.getChildAt(0).getHeight() - scroll.getScrollY() - scroll.getHeight()) <= dp(ConvReader.RESUME_DP);
    }

    // ---- 動かす

    /** dir＝-1 前へ・+1 次へ。 */
    void go(int dir) {
        List<Jump.Target> ts = targets();
        int[] at = here();
        if (at == null) return;
        if (dir < 0) {
            int k = Jump.prev(ts, at[0], at[1] == 1);
            if (k >= 0) {
                jumpTo(ts.get(k));
            } else if (scroll.getScrollY() > 0) {   // 区切りはもう無い＝一番上（頭の「もっと前を読む」）まで
                scroll.scrollTo(0, 0);
                reader.placed();
            } else if (host.moreOk()) {
                host.more();
            }
        } else {
            int k = Jump.next(ts, at[0]);
            if (k >= 0) jumpTo(ts.get(k));
            else if (!atBottom()) reader.toBottom();   // 区切りはもう無い＝一番下へ（また追う）
        }
    }

    /** 「未読 N ↓」: 最初の未読の行を画面の一番上へ置く（見せた行は読んだ事になる＝続けて押すと次の未読へ）。 */
    void nextUnread() {
        Conv.Board bd = host.board();
        String pc = host.pcId();
        if (bd == null || pc == null || bd.lid == null || !synced()) return;
        ReadMarks.Entry e = reader.marks.get(pc, bd.lid);
        Jump.Unread u = e == null ? null : Jump.nextUnread(bd.blocks, e.read);
        if (u == null) return;
        View c = body.getChildAt(u.row);
        scroll.scrollTo(0, Math.max(0, body.getTop() + c.getTop() - dp(TOP_GAP_DP)));
        reader.placed();   // 見えている行までを読んだ事にする（ConvReader の測り）
        ReadMarks.Entry e2 = reader.marks.get(pc, bd.lid);
        Jump.Unread u2 = e2 == null ? null : Jump.nextUnread(bd.blocks, e2.read);
        if (u2 != null && u2.row == u.row) reader.readThrough(u.last);   // 画面より高い行など、測りでは進まない時は、置いた行を読んだ事にする
        flash(c);
    }

    /** 飛び先の行へ送り、光らせる（流れの中に無い＝まだ描いていない・捨てた時は何もしない）。 */
    boolean jumpTo(Jump.Target t) {
        if (!synced()) return false;
        List<Conv.Row> rows = host.rows();
        int start = 0;
        for (int k = 0; k < rows.size(); k++) {
            if (start == t.index) {
                View c = body.getChildAt(k);
                scroll.scrollTo(0, Math.max(0, body.getTop() + c.getTop() - dp(TOP_GAP_DP)));
                reader.placed();
                flash(c);
                return true;
            }
            start += rows.get(k).tools != null ? rows.get(k).tools.size() : 1;
        }
        return false;
    }

    /** 飛んだ行を少し光らせる（しばらく残して消す）。 */
    private void flash(final View v) {
        stopFlash();
        final ColorDrawable d = new ColorDrawable(p.accent);
        d.setAlpha(0x55);
        v.setForeground(d);
        flashView = v;
        ValueAnimator a = ValueAnimator.ofInt(0x55, 0);
        a.setStartDelay(FLASH_HOLD_MS);
        a.setDuration(FLASH_FADE_MS);
        a.addUpdateListener(new ValueAnimator.AnimatorUpdateListener() {
            public void onAnimationUpdate(ValueAnimator an) {
                d.setAlpha((Integer) an.getAnimatedValue());
            }
        });
        a.addListener(new AnimatorListenerAdapter() {
            private boolean done;

            private void end() {
                if (done) return;
                done = true;
                v.setForeground(null);
                if (flashView == v) flashView = null;
            }

            public void onAnimationEnd(Animator an) {
                end();
            }

            public void onAnimationCancel(Animator an) {
                end();
            }
        });
        flashAnim = a;
        a.start();
    }

    private void stopFlash() {
        if (flashAnim != null) flashAnim.cancel();
        flashAnim = null;
        if (flashView != null) flashView.setForeground(null);
        flashView = null;
    }

    // ---- 「↑ ↓」の出入り・目次の画面

    /** 目次を出せるか（飛び先がある・前の方を読める）。⋯ の中の「目次」を出すか。 */
    boolean available() {
        return !targets().isEmpty() || host.moreOk();
    }

    /**
     * 画面の様子に合わせる（流れが変わった時・動いた時に呼ぶ）。show＝流れを見せている画面か・unread＝読んでいない行の数・
     * following＝一番下にいて追っている（右下の 1 つのボタンの種類を決める＝Jump.pill）。
     */
    void refresh(boolean showNow, int unread, boolean following) {
        if (upBtn == null) return;
        show = showNow;
        if (!showNow) {
            header.setActionVisible((android.widget.Button) upBtn, false);
            header.setActionVisible((android.widget.Button) downBtn, false);
            setMode(Jump.Pill.NONE, 0);
            closeList();
            stopFlash();
            return;
        }
        setMode(Jump.pill(unread, following), unread);
        List<Jump.Target> ts = targets();
        header.setActionVisible((android.widget.Button) upBtn, !ts.isEmpty());   // 狭くて題が残らない間は畳まれる（⋯ の中の「前の区切りへ・次の区切りへ」）
        header.setActionVisible((android.widget.Button) downBtn, !ts.isEmpty());
        if (!ts.isEmpty()) {
            int[] at = here();
            boolean up = at != null && (Jump.prev(ts, at[0], at[1] == 1) >= 0 || scroll.getScrollY() > 0 || host.moreOk()),
                    down = at != null && (Jump.next(ts, at[0]) >= 0 || !atBottom());
            enable(upBtn, up);
            enable(downBtn, down);
        }
        if (panel.getVisibility() == View.VISIBLE) fillList();
    }

    /** 右下の 1 つのボタンの出入りと字・色（種類が替わった時だけ作り直す）。 */
    private void setMode(Jump.Pill m, int unread) {
        if (flowBtn == null) return;
        if (m != mode || !modeStyled) {
            mode = m;
            modeStyled = true;
            if (m != Jump.Pill.NONE) stylePill(ctx, p, flowBtn, m == Jump.Pill.UNREAD);   // 朱の塗り＝未読・枠だけ＝一番下へ
            flowBtn.setContentDescription(m == Jump.Pill.UNREAD ? Msg.t("conv.next_unread_hover") : Msg.t("conv.to_bottom"));
        }
        if (m == Jump.Pill.UNREAD) flowBtn.setText(Msg.t("conv.unread_pill_arrow", "unread", String.valueOf(unread)));
        else flowBtn.setText(Msg.t("conv.to_bottom_arrow"));
        flowBtn.setVisibility(m == Jump.Pill.NONE ? View.GONE : View.VISIBLE);
    }

    private static void enable(TextView t, boolean on) {
        t.setAlpha(on ? 1f : 0.35f);   // 薄くするだけ（長押しの目次は、押せない時も開ける）
    }

    void openList() {
        if (panel == null || !show) return;
        listSig = "";
        fillList();
        panel.setVisibility(View.VISIBLE);
    }

    /** 目次を閉じた（開いていなければ false）。 */
    boolean closeList() {
        if (panel == null || panel.getVisibility() != View.VISIBLE) return false;
        panel.setVisibility(View.GONE);
        return true;
    }

    /** 目次の一覧（新しい順・一番下に「もっと前を読む」）。中身が変わらなければ作り直さない。 */
    private void fillList() {
        final List<Jump.Target> ts = targets();
        Conv.Board bd = host.board();
        String more = bd != null && host.moreOk() ? bd.moreText() : null;
        String sig = cachedSig + "|" + more;
        if (sig.equals(listSig)) return;
        listSig = sig;
        list.removeAllViews();
        long now = System.currentTimeMillis();
        TimeZone tz = TimeZone.getDefault();
        if (ts.isEmpty()) {
            TextView t = label(Msg.t("jump.none"), Style.T_SMALL + 1, p.muted, false);
            t.setPadding(dp(16), dp(16), dp(16), dp(16));
            list.addView(t, new LinearLayout.LayoutParams(-1, -2));
        }
        for (int i = ts.size() - 1; i >= 0; i--) {
            final Jump.Target t = ts.get(i);
            LinearLayout r = new LinearLayout(ctx);
            r.setOrientation(LinearLayout.HORIZONTAL);
            r.setGravity(Gravity.CENTER_VERTICAL);
            r.setMinimumHeight(dp(48));
            r.setPadding(dp(16), dp(6), dp(16), dp(6));
            TextView tm = label(Jump.timeText(t.ms, now, tz), Style.T_SMALL, p.muted, false);
            r.addView(tm, new LinearLayout.LayoutParams(dp(78), -2));
            boolean sep = t.kind == Jump.SEP;
            TextView ti = label(t.title(), Style.T_BODY, sep ? p.accentText : p.fg, !sep);
            ti.setMaxLines(1);
            ti.setEllipsize(TextUtils.TruncateAt.END);
            LinearLayout.LayoutParams tl = new LinearLayout.LayoutParams(0, -2, 1);
            if (sep) tl.leftMargin = dp(12);   // 区切り線は発言より少し下げる
            r.addView(ti, tl);
            r.setContentDescription((sep ? Msg.t("side.reply_break") : Msg.t("side.your_message")) + t.title());
            r.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    host.touched();
                    closeList();
                    jumpTo(t);
                }
            });
            list.addView(r, new LinearLayout.LayoutParams(-1, -2));
            View rule = new View(ctx);
            rule.setBackgroundColor(p.line);
            LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(-1, Math.max(1, dp(1)));
            rl.leftMargin = dp(16);
            list.addView(rule, rl);
        }
        if (more != null) {   // 一覧の一番下（＝いちばん古い所）まで来た: 「もっと前を読む」
            final boolean click = !bd.moreBusy() && !bd.moreTop && !"no".equals(bd.moreErr) && !"full".equals(bd.moreErr);
            TextView m = label((click && bd.moreErr == null ? "↑ " : "") + more, Style.T_BODY, click ? p.accentText : p.muted, false);
            m.setGravity(Gravity.CENTER);
            m.setMinHeight(dp(56));
            m.setContentDescription(more);
            if (click) m.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    host.touched();
                    host.more();
                }
            });
            list.addView(m, new LinearLayout.LayoutParams(-1, -2));
        }
    }
}
