package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.text.SpannableStringBuilder;
import android.text.Spanned;
import android.text.TextUtils;
import android.text.style.ForegroundColorSpan;
import android.text.style.RelativeSizeSpan;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

import io.github.kobaaiapps.waai.core.AskGuard;
import io.github.kobaaiapps.waai.core.AskKey;
import io.github.kobaaiapps.waai.core.AskLayout;
import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.PermGate;

/**
 * 許可と質問のカード（入力欄のすぐ上に固定）。段 C の後半。
 * 手本は PC 版の ui/cards.rs（答えを待っているカードは流れの中でなく入力欄の真上に固定・本文だけ中でスクロール・ボタンは切れない）。
 * 前は許可の問いも質問（4 択）も会話の流れの一番下に出て、流れを読み進めると下へ流れて見えなくなり、長い命令でボタンが画面の外に出た。
 * <ul>
 * <li><b>許可のカード</b>: 題（許可を待っています: 道具の名前）・本文（命令など・最大の高さで中スクロール）・<b>ボタンの行は本文の外の下に固定</b>
 *     （⋯・断る・許す＝どれも 48dp 以上）。⋯ の中は、「命令をコピー」と、出せる時の「PC で前に出す」。
 *     <b>サーバーに「この会話の間は許可」の命令が無い</b>ので、答え方は断る・許すの 2 つだけ（新しい命令は作っていない）。</li>
 * <li><b>質問のカード</b>（4 択など・許可と別のカード）: 問いと選択肢を最大の高さで中スクロール（選ぶと、その場で今までの say の道で送る）。</li>
 * <li><b>畳む</b>: 本文が {@link AskLayout#MIN_BODY_DP} も取れない狭いパネル（キーボードが出た縦 360dp・字 150%・横向き）では 1 行の帯に畳み、押すと開く
 *     （開いた後は、その問いの間だけ開いたまま・題の右の ▾ で畳み直せる）。決める所は core/AskLayout。</li>
 * <li><b>誤タップの守り</b>（core/AskGuard）: カードが出てから、と、直前のキー入力から、の両方で 0.5 秒は押しても効かない（その間は薄く）。</li>
 * </ul>
 * 色・字は Style.Pal（スキンの役割）と Style.T_* から。直書きの色は無い。
 */
final class AskCard {
    /** 許可のカードの中身。 */
    static final class Perm {
        /** key＝問いの同一性（会話＋問いの番・core/AskKey）・content＝同じ問いの中で替わる見た目（ボタンの並び）。 */
        final String key, content, tool, detail, who;
        /** ボタンの並び（行ごと・Conv.permRows＝y・n か選び肢の種類）。 */
        final List<List<String>> rows;
        /** その問いの permk の種類（null＝来ていない）。note があれば拒否で一言の欄を開く。 */
        final List<String> kinds;
        /** このカードの会話と問いの番（押した時に今の問いと違えば送らない）。 */
        final String lid, rid;

        Perm(String lid, String rid, String tool, String detail, String who, List<List<String>> rows, List<String> kinds) {
            this.key = AskKey.perm(lid, rid, tool, detail);
            this.content = AskKey.permContent(rows, kinds != null && kinds.contains(Conv.PERM_NOTE));   // 選べる物が変わったら中身だけ作り直す（畳み・一言・守りは引き継ぐ）
            this.lid = lid;
            this.rid = rid;
            this.tool = tool;
            this.detail = detail;
            this.who = who;
            this.rows = rows;
            this.kinds = kinds;
        }
    }

    /** 質問のカードの中身。 */
    static final class Ask {
        final String key, content, question;
        /** カードの番号（文と選択肢が同じ別の質問を見分ける・答える直前にも照らす）。 */
        final long id;
        final List<String> options, notes;
        /** ボタンの外の自分の言葉も答えに受ける問い（サーバーの rother）＝「その他」の欄を出す。 */
        final boolean other;

        Ask(long id, String key, String question, List<String> options, List<String> notes, boolean other) {
            this.id = id;
            this.key = key;
            this.content = AskKey.askContent(notes, other);
            this.question = question;
            this.options = options;
            this.notes = notes;
            this.other = other;
        }

        boolean hasNotes() {
            for (String n : notes) if (n != null && !n.trim().isEmpty()) return true;
            return false;
        }
    }

    interface Host {
        void touched();

        /** 全文のウィンドウの中の指（画面の担当を通らないので、ここで触ったと数える）。 */
        void windowTouch();

        /** 許す（y）・断る（n）・以前の選び肢の種類（allow_always 等）。守りを過ぎた押しだけ来る（いつも許可は 2 回目）。サーバーへ返す既存の命令（cli perm）へ。
         *  perm＝押したカード（その会話と問いの番へ答える＝押した時の今の問いへは答えない）。 */
        void answerPerm(Perm perm, String choice);

        /** 拒否に一言を付けて答える（一言の欄から・note がある問いだけ）。サーバーへ cli perm … reject_once <一言>。 */
        void answerPermNote(Perm perm, String choice, String note);

        /** 一言を出す（「いつも許可」の 1 回目に、何が覚えられるか）。 */
        void permNote(String text);

        /** 選択肢 n 番。守りを過ぎた押しだけ来る。既存の say の道（pickConvOption）へ。 */
        void pickOption(Ask shown, int n);

        /** 「その他」の欄に書いた自分の言葉で答える（守りを過ぎた押し・自分の言葉を受ける問いだけ）。既存の say の道へ（ボタンの番号なし）。 */
        void pickOther(Ask shown, String text);

        /** 答え待ち（選択肢を薄くする）。 */
        boolean optionsBusy();

        /** 許可のカードの ⋯ の中の、呼ぶ側が足したい行（PC で前に出す等）。無ければ空。 */
        List<ConvHeader.Entry> permMore();

        /** 高さ・出入りが変わった（パネルの予算を測り直す・追っていれば一番下へ送る）。 */
        void changed();

        /** 帯を押して開く時、出ているキーボードを閉じる（狭いパネルで、答えのボタンと入力欄を両方は見せられない＝答える方を先に）。 */
        void hideKeyboard();

        /** ms 後に描き直して（押せるようになった印を出す）。 */
        void rearm(long ms);
    }

    /** 本文を最大の高さで切るスクロール。 */
    private static final class MaxScroll extends ScrollView {
        int maxPx = Integer.MAX_VALUE;
        /** 「その他」の欄を打っている間は、パネルが縮んで（キーボード）も欄（本文の一番下）が切れないよう下へ送り続ける。 */
        boolean pinBottom;

        MaxScroll(Context c) {
            super(c);
        }

        @Override
        protected void onSizeChanged(int w, int h, int ow, int oh) {
            super.onSizeChanged(w, h, ow, oh);
            if (pinBottom) post(new Runnable() {
                public void run() {
                    View ch = getChildAt(0);
                    if (ch != null) scrollTo(0, Math.max(0, ch.getHeight() - getHeight()));
                }
            });
        }

        @Override
        protected void onMeasure(int w, int h) {
            super.onMeasure(w, View.MeasureSpec.makeMeasureSpec(maxPx, View.MeasureSpec.AT_MOST));
        }
    }

    /** 1 枚のカード（許可か質問）の状態と見た目。 */
    private final class Slot {
        final boolean isPerm;
        final LinearLayout root;
        final AskGuard guard = new AskGuard();
        Perm perm;
        Ask ask;
        String key;
        String content;     // 同じ問いの中の見た目の印（替われば中身だけ作り直す）
        String laterKey;    // 使う人が「あとで」（畳む）にした問いの鍵（同じ問いの間は畳んだまま）
        String openedKey;   // 使う人が帯を開いた問いの鍵
        boolean folded;
        int maxPx = Integer.MAX_VALUE;
        int chromeDp = DEFAULT_CHROME_DP;   // 本文以外（題・ボタンの行・余白）の高さ（開いている時に測る）
        MaxScroll scroll;
        int body = -1;   // 許可の本文の見え方（core/AskLayout.BODY_*・-1＝まだ測っていない＝許可は押せない）
        final PermGate gate = new PermGate();   // ボタンの並び（許可を置くか）の決め
        int boardPx;   // budget で聞いたパネルの高さ
        TextView detail, more, probe;   // 許可の本文・「ほか N 行」の印・印の高さを測るだけの置かない字
        TextView rules;   // 覚える内容（ボタンのすぐ上・見えていなければ覚える許可を置かない）
        android.app.Dialog full;   // 「内容を確かめる」の全文のウィンドウ
        TextView fullNote;   // 全文のウィンドウの中の「いつも許可」の説明
        final List<Button> allow = new ArrayList<>();   // 許可するボタン（本文が見えるまで押せない）
        final List<Button> btns = new ArrayList<>();
        Button alwaysBtn;   // 「いつも許可」（2 回押し）・構えている「いつも」のボタン（許可・拒否）
        String alwaysChoice = "allow_always";   // 構えている「いつも」の種類（allow_always・reject_always）
        long alwaysArm;     // 1 回目を押した時刻（uptime・0＝押していない）
        boolean noteOpen;   // 拒否の一言の欄を開いている（その問いの間・作り直しても残す）
        String noteChoice = "n";   // 開いた拒否のボタンの種類（n・reject_once）
        long sentId = -1;          // 「その他」の字を送った質問の番号（次の質問へ同じ字を残さない）
        String noteText = "";      // 打っている一言（作り直しても残す）

        Slot(boolean isPerm) {
            this.isPerm = isPerm;
            root = new LinearLayout(ctx);
            root.setOrientation(LinearLayout.VERTICAL);
            root.setVisibility(View.GONE);
            root.addOnLayoutChangeListener(new View.OnLayoutChangeListener() {
                public void onLayoutChange(View v, int l, int t, int r, int b, int ol, int ot, int or, int ob) {
                    if (scroll == null || folded || scroll.getHeight() <= 0 || b - t <= 0) return;
                    int c = Math.round((b - t - scroll.getHeight()) / density());
                    if (Math.abs(c - chromeDp) > 4) {
                        chromeDp = c;
                        host.changed();
                    }
                }
            });
        }

        boolean active() {
            return key != null;
        }
    }

    /** 本文以外（題・ボタンの行・余白）の高さの見積り（dp・開いて測るまで）。 */
    private static final int DEFAULT_CHROME_DP = 116;
    /** 題の道具の名前の字数の上限（超えれば中を省く）。 */
    private static final int TOOL_MAX = 28;
    /** 開いたまま狭いパネルでも、本文に最低これだけは見せる。 */
    private static final int OPEN_MIN_BODY_DP = 48;
    /** 帯の高さの見積り（もう 1 枚あるカードの分）。 */
    private static final int BAND_DP = 56;

    final LinearLayout view;
    private final Context ctx;
    private final Style.Pal p;
    private final Typeface font;
    private final Host host;
    private final Slot permSlot, askSlot;

    AskCard(Context c, Style.Pal p, Typeface font, Host host) {
        this.ctx = c;
        this.p = p;
        this.font = font;
        this.host = host;
        view = new LinearLayout(c);
        view.setOrientation(LinearLayout.VERTICAL);
        view.setPadding(dp(12), 0, dp(12), dp(2));
        view.setVisibility(View.GONE);
        permSlot = new Slot(true);
        askSlot = new Slot(false);
        view.addView(permSlot.root, new LinearLayout.LayoutParams(-1, -2));
        view.addView(askSlot.root, new LinearLayout.LayoutParams(-1, -2));
    }

    private float density() {
        return ctx.getResources().getDisplayMetrics().density;
    }

    private int dp(float v) {
        return Math.round(v * density());
    }

    /** 出ているか。 */
    boolean showing() {
        return permSlot.active() || askSlot.active();
    }

    // ---- 中身を渡す（描くたびに呼ぶ・変わった時だけ作り直す）

    /** perm・ask＝今出す物（無ければ null）。鍵が同じなら作り直さない。 */
    void set(Perm perm, Ask ask, long now) {
        boolean ch = fill(permSlot, perm == null ? null : perm.key, perm == null ? null : perm.content, perm, null, now);
        ch |= fill(askSlot, ask == null ? null : ask.key, ask == null ? null : ask.content, null, ask, now);
        boolean any = showing();
        if (view.getVisibility() != (any ? View.VISIBLE : View.GONE)) {
            view.setVisibility(any ? View.VISIBLE : View.GONE);
            ch = true;
        }
        if (ch) host.changed();
        refresh(now);
    }

    private boolean fill(Slot s, String key, String content, Perm perm, Ask ask, long now) {
        boolean same = key == null ? s.key == null : key.equals(s.key);
        s.guard.shown(key, now);
        if (ask != null) s.guard.card(ask.id, now);
        boolean next = same && ask != null && ask.id != s.ask.id && s.sentId == s.ask.id;   // 自分の言葉で答えた後の、文と選択肢が同じ次の質問
        if (next) {
            s.noteOpen = false;
            s.noteText = "";
        }
        if (same && key != null && (next || !content.equals(s.content))) {
            // 同じ問いで見た目の中身だけ替わった（注釈・ボタンの並び）＝作り直すが、畳み・一言の字・守りは引き継ぐ
            s.gate.reset();
            if (s.full != null) s.full.dismiss();   // 全文のウィンドウのボタンは作り直さない＝古い並びを残さず閉じる
            s.content = content;
            s.perm = perm;
            s.ask = ask;
            build(s);
            return true;
        }
        if (same) {
            s.ask = ask;   // 番号だけ替わった質問＝押した時に今のカードへ答える
            return false;
        }
        s.key = key;
        s.content = content;
        s.laterKey = null;
        s.perm = perm;
        s.ask = ask;
        s.openedKey = null;
        s.noteOpen = false;   // 別の問いでは一言の欄を閉じ、字も捨てる
        s.noteText = "";
        s.chromeDp = DEFAULT_CHROME_DP;
        s.maxPx = Integer.MAX_VALUE;
        s.body = -1;
        s.gate.reset();
        if (s.full != null) s.full.dismiss();   // 前の問いの全文のウィンドウは残さない
        if (key == null) {
            s.root.removeAllViews();
            s.btns.clear();
            s.scroll = null;
            s.root.setVisibility(View.GONE);
            s.folded = false;
            return true;
        }
        s.root.setVisibility(View.VISIBLE);
        build(s);
        return true;
    }

    /** 入力欄にキー入力があった（守りの間を数え直す）。 */
    void key(long now) {
        permSlot.guard.key(now);
        askSlot.guard.key(now);
        refresh(now);
    }

    /** 押せる・薄いの印を今の時刻に合わせる。押せるまでの間があれば、その後に描き直す予約を頼む。 */
    void refresh(long now) {
        long wait = 0;
        for (Slot s : new Slot[]{permSlot, askSlot}) {
            if (!s.active()) continue;
            boolean armed = s.guard.armed(now);
            boolean busy = !s.isPerm && host.optionsBusy();
            for (Button b : s.btns) {
                boolean on = PermGate.enabled(armed, busy, s.allow.contains(b), s.body);
                if (b.isEnabled() != on) b.setEnabled(on);
                float a = on ? 1f : 0.45f;
                if (b.getAlpha() != a) b.setAlpha(a);
            }
            wait = Math.max(wait, s.guard.remaining(now));
            if (s.alwaysArm > 0) {   // 「いつも許可」の 1 回目から 3 秒で元の字へ戻す
                long left = io.github.kobaaiapps.waai.core.CliKeep.ARM_MAX_MS - (now - s.alwaysArm);
                if (left < 0) {
                    s.alwaysArm = 0;
                    if (s.alwaysBtn != null) s.alwaysBtn.setText(Conv.permLabel(s.alwaysChoice));
                    if (s.fullNote != null) ((View) s.fullNote.getParent()).setVisibility(View.GONE);
                } else {
                    wait = Math.max(wait, left + 1);
                }
            }
        }
        if (wait > 0) host.rearm(wait + 20);
    }

    // ---- パネルの高さに合わせる（本文の最大・畳む）

    /**
     * boardPx＝会話のパネルの高さ・otherPx＝パネルの中の許可・質問のカード以外で、流れ以外の全部（頭・入力欄・ステータスバー・余白）の高さ。
     * 本文の最大の高さと畳むかを core/AskLayout で決め、変わった時だけ作り直す。
     */
    void budget(int boardPx, int otherPx) {
        if (boardPx <= 0) return;
        int boardDp = Math.round(boardPx / density()), otherDp = Math.round(otherPx / density());
        boolean both = permSlot.active() && askSlot.active();
        for (Slot s : new Slot[]{permSlot, askSlot}) {
            if (!s.active()) continue;
            s.boardPx = boardPx;
            int bodyMax = AskLayout.bodyMaxDp(boardDp, otherDp + s.chromeDp + (both ? BAND_DP : 0));
            boolean folded = (AskLayout.folded(bodyMax, s.key.equals(s.openedKey) || s.noteOpen) || s.key.equals(s.laterKey)) && !s.noteOpen;   // 「あとで」にした問いは畳んだまま・一言を打っている間（キーボードでパネルが狭くなっても）畳まない
            int maxPx = dp(AskLayout.fits(bodyMax) ? bodyMax : Math.max(bodyMax, OPEN_MIN_BODY_DP));
            if (folded != s.folded) {
                s.folded = folded;
                s.maxPx = maxPx;
                build(s);
                host.changed();
            } else if (!folded && Math.abs(maxPx - (s.maxPx == Integer.MAX_VALUE ? -99999 : s.maxPx)) > dp(2)) {
                s.maxPx = maxPx;
                if (s.scroll != null) {
                    s.scroll.maxPx = maxPx;
                    s.scroll.requestLayout();
                }
                host.changed();
            }
            if (s.isPerm) judgeSoon(s);
        }
    }

    private void judgeSoon(final Slot s) {
        if (s.scroll != null) s.scroll.post(new Runnable() { public void run() { judge(s); } });
    }

    /**
     * 中身が見えないまま許可を押せないようにする（core/AskLayout.permBody）: 全部見える・3 行以上と「ほか N 行」・足りなければ許可を置かず「内容を確かめる」。
     * 横向き・分割画面・キーボード・大きい字で本文の所が低い時や、パネルに切られて見えない時も同じ。
     */
    private void judge(Slot s) {
        if (s.folded || s.scroll == null || s.detail == null || s.more == null || s.maxPx == Integer.MAX_VALUE) return;
        if (s.root.isLayoutRequested() || s.scroll.isLayoutRequested()) return;   // 組み直しの途中＝置き終わるとまた呼ばれる
        int width = s.scroll.getWidth();
        int[] bottoms = lineBottoms(s.detail);
        if (bottoms == null || width <= 0) return;
        final TextView more = s.more;
        String all = Msg.t("ask.more_lines", "n", String.valueOf(bottoms.length));
        if (!all.contentEquals(s.probe.getText())) s.probe.setText(all);
        s.probe.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED));
        int top = s.detail.getPaddingTop();
        PermGate.Plan plan = PermGate.plan(bottoms, top, s.detail.getPaddingBottom(), s.maxPx, s.probe.getMeasuredHeight());
        if (s.scroll.maxPx != plan.px) {   // 行の切れ目で切る＝直してからもう一度（レイアウトの後に呼ばれる）
            s.scroll.maxPx = plan.px;
            s.scroll.requestLayout();
            return;
        }
        android.graphics.Rect r = new android.graphics.Rect();
        int visible = s.scroll.getGlobalVisibleRect(r) ? r.height() : 0;   // パネルに切られた分は見えていない
        int seen = PermGate.seen(s.scroll.getHeight(), visible, s.rules != null && !whole(s.rules));   // 覚える内容が切れている＝全文のウィンドウで
        boolean was = s.gate.open();
        int state = s.gate.decide(plan, bottoms, top, seen, s.boardPx);
        int rest = bottoms.length - plan.shown;
        PermGate.mark(new PermGate.Mark() {
            public boolean shown() {
                return more.getVisibility() == View.VISIBLE;
            }

            public String text() {
                return more.getText().toString();
            }

            public void text(String t) {
                more.setText(t);
            }

            public void shown(boolean on) {
                more.setVisibility(on ? View.VISIBLE : View.GONE);
            }
        }, state == AskLayout.BODY_FULL || rest <= 0 ? null : Msg.t("ask.more_lines", "n", String.valueOf(rest)));
        boolean swapped = was != s.gate.open();
        if (state == s.body && !swapped) return;
        s.body = state;
        long now = android.os.SystemClock.uptimeMillis();
        if (swapped) {   // 同じ場所のボタンが入れ替わる＝作り直して、押し間違いの守りを数え直す
            s.guard.swapped(now);
            build(s);
            host.changed();
        } else {
            refresh(now);
        }
    }

    /** その部品が切れずに全部見えているか。 */
    private static boolean whole(View v) {
        android.graphics.Rect r = new android.graphics.Rect();
        return v.getHeight() > 0 && v.getGlobalVisibleRect(r) && r.height() >= v.getHeight();
    }

    /** 覚える内容の字（枠つき・カードと全文のウィンドウで同じ）。 */
    private TextView rulesText(String text) {
        TextView t = new TextView(ctx);
        t.setText(text);
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(p.fg);
        t.setPadding(dp(8), dp(4), dp(8), dp(4));
        t.setBackground(card(p.roles.bevel ? p.roles.bgPanel : p.panel, p.line, 8));
        return t;
    }

    /** 押し始めの問いを覚える（離すまでに問いや中身が替わっていたら受けない・core/AskGuard）。押した時の縮みは今までと同じ。 */
    private void watch(View b, final Slot s) {
        b.setOnTouchListener(new View.OnTouchListener() {
            public boolean onTouch(View v, android.view.MotionEvent e) {
                io.github.kobaaiapps.style.Press.fx(v, e, false);
                if (e.getActionMasked() == android.view.MotionEvent.ACTION_DOWN) s.guard.down(android.os.SystemClock.uptimeMillis());
                else if (e.getActionMasked() == android.view.MotionEvent.ACTION_CANCEL) s.guard.cancel();
                return false;
            }
        });
    }

    /** 置き終わった字の各行の下端（px・まだ置いていなければ null）。 */
    private static int[] lineBottoms(TextView t) {
        android.text.Layout layout = t.getLayout();
        if (layout == null) return null;
        int[] b = new int[layout.getLineCount()];
        for (int i = 0; i < b.length; i++) b[i] = layout.getLineBottom(i);
        return b;
    }

    /** 帯から開く（その問いの間だけ開いたまま）。 */
    private void open(Slot s) {
        host.touched();
        host.hideKeyboard();
        s.openedKey = s.key;
        s.laterKey = null;
        s.folded = false;
        build(s);
        host.changed();
    }

    /** 開いているカードを帯へ畳み直す。 */
    private void fold(Slot s) {
        host.touched();
        s.openedKey = null;
        s.laterKey = s.key;
        s.folded = true;
        build(s);
        host.changed();
    }

    // ---- 作る

    private void build(final Slot s) {
        s.guard.swapped(android.os.SystemClock.uptimeMillis());   // 組み直すと同じ場所に別のボタンが出る（「開く」の 2 回目が許可に当たらない）
        TopMenu.dismiss(s);   // このカードの ⋯ は組み直すと中身が古くなるので閉じる（ほかのメニューは閉じない）
        s.root.removeAllViews();
        s.btns.clear();
        s.allow.clear();
        s.detail = s.more = s.probe = s.rules = null;
        if (s.full == null) {   // 全文のウィンドウが出ている間の「いつも」はウィンドウのボタン＝残す
            s.alwaysBtn = null;
            s.alwaysArm = 0;
        }
        s.scroll = null;
        if (s.isPerm) s.body = -1;   // 作り直した中身は測り直すまで許可を押せない
        LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(-1, -2);
        rp.topMargin = dp(6);
        s.root.setLayoutParams(rp);
        String tool = s.isPerm ? AskLayout.toolName(s.perm.tool, TOOL_MAX) : "";
        String title = s.isPerm ? Msg.t("cards.perm_waiting", "tool", tool) : Msg.t("cards.question_head");
        if (s.folded) {
            s.root.addView(band(s, s.isPerm ? Msg.t("ask.perm_band", "tool", tool) : title), new LinearLayout.LayoutParams(-1, -2));   // 帯は短く（題が「開く」に押されて道具の名前が切れない）
            return;   // 帯には答えのボタンが無い（押して開いてから答える）
        }
        LinearLayout box = new LinearLayout(ctx);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setBackground(card(p.roles.bevel ? p.roles.bgPanel : p.panel, p.accent, 12));
        box.setPadding(dp(p.roles.bevel ? 4 : 12), dp(4), dp(p.roles.bevel ? 4 : 12), dp(10));
        // 題の行（レトロウィンドウはタイトルバー風・右に狭いパネルで開いている時だけ畳み直す ▾）
        LinearLayout tr = new LinearLayout(ctx);
        tr.setOrientation(LinearLayout.HORIZONTAL);
        tr.setGravity(Gravity.CENTER_VERTICAL);
        if (p.roles.titleBar) {
            tr.setBackground(NewConvSkin.titleBar(p.roles, density(), true));
            tr.setPadding(dp(10), dp(2), dp(6), dp(2));
        }
        TextView t = new TextView(ctx);
        t.setText(title);
        t.setTextSize(Style.T_BODY);
        t.setTextColor(p.roles.titleBar ? p.roles.titleFg : p.fg);
        t.setTypeface(Style.bold(ctx));
        t.setMaxLines(s.isPerm ? 2 : 1);   // 道具の名前が先＝狭くても見える
        t.setEllipsize(TextUtils.TruncateAt.END);
        t.setMinHeight(dp(40));
        t.setGravity(Gravity.CENTER_VERTICAL);
        if (s.isPerm) t.setContentDescription(Msg.t("ask.perm_desc", "tool", s.perm.tool, "who", s.perm.who));
        tr.addView(t, new LinearLayout.LayoutParams(0, -2, 1));
        {   // 「あとで」（畳む）はいつも出す（広いパネルでも）＝畳んだ問いは同じ問いの間は畳んだまま
            Button f = flat("▾", Style.T_HEADING, p.roles.titleBar ? p.roles.titleFg : p.muted);
            f.setContentDescription(Msg.t("ask.collapse_desc"));
            f.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    fold(s);
                }
            });
            tr.addView(f, new LinearLayout.LayoutParams(dp(48), dp(48)));
        }
        LinearLayout.LayoutParams trLp = new LinearLayout.LayoutParams(-1, -2);
        if (p.roles.titleBar) trLp.bottomMargin = dp(4);
        box.addView(tr, trLp);
        if (s.isPerm) buildPermBody(s, box);
        else buildAskBody(s, box);
        s.root.addView(box, new LinearLayout.LayoutParams(-1, -2));
        if (s.isPerm) buildPermButtons(s);
        refresh(android.os.SystemClock.uptimeMillis());   // 作り直した直後も、押せない間は薄く
    }

    private int bodyDpNow(Slot s) {
        return s.maxPx == Integer.MAX_VALUE ? AskLayout.MIN_BODY_DP : Math.round(s.maxPx / density());
    }

    /** 1 行の帯（題と「開く」・押すと開く）。 */
    private View band(final Slot s, String title) {
        LinearLayout b = new LinearLayout(ctx);
        b.setOrientation(LinearLayout.HORIZONTAL);
        b.setGravity(Gravity.CENTER_VERTICAL);
        b.setMinimumHeight(dp(48));
        b.setPadding(dp(12), 0, dp(8), 0);
        b.setBackground(pressable(p.panel, p.accent, 12));
        b.setClickable(true);
        b.setContentDescription((s.isPerm ? Msg.t("cards.perm_waiting", "tool", s.perm.tool) : title) + Msg.t("ask.tap_open"));
        TextView t = new TextView(ctx);
        t.setText(title);
        t.setTextSize(Style.T_BODY);
        t.setTextColor(p.fg);
        t.setTypeface(Style.bold(ctx));
        t.setMaxLines(1);
        t.setEllipsize(TextUtils.TruncateAt.END);
        b.addView(t, new LinearLayout.LayoutParams(0, -2, 1));
        TextView o = new TextView(ctx);
        o.setText(Msg.t("ask.open_btn"));
        o.setTextSize(Style.T_SMALL + 1);
        o.setTextColor(p.fg);
        if (font != null) o.setTypeface(font);
        o.setPadding(dp(8), 0, dp(8), 0);
        b.addView(o, new LinearLayout.LayoutParams(-2, -2));
        b.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                open(s);
            }
        });
        io.github.kobaaiapps.style.Press.on(b);
        return b;
    }

    private void buildPermBody(Slot s, LinearLayout box) {
        String d = s.perm.detail == null ? "" : s.perm.detail;
        if (d.isEmpty()) {
            s.body = AskLayout.BODY_FULL;
            return;
        }
        s.scroll = new MaxScroll(ctx);
        s.scroll.maxPx = s.maxPx;
        s.scroll.setBackground(p.roles.bevel ? NewConvSkin.sunkenBox(p.roles, density(), p.roles.bgInput, p.roles.borderSub) : card(p.bg, p.line, 8));
        TextView dt = new TextView(ctx);
        dt.setText(d);
        dt.setTextSize(Style.code(Style.B_SMALL + 1));   // （D1）
        dt.setTextColor(p.fg);
        dt.setTypeface(Typeface.MONOSPACE);   // 行で切らずに全部（長い時は PC が「以下 N 字省略」を足して送る）
        dt.setTextIsSelectable(true);
        dt.setPadding(dp(8), dp(6), dp(8), dp(6));
        s.scroll.addView(dt, new android.widget.FrameLayout.LayoutParams(-1, -2));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(2);
        if (p.roles.bevel) {
            lp.leftMargin = dp(8);
            lp.rightMargin = dp(8);
        }
        box.addView(s.scroll, lp);
        TextView more = markText();   // 「▼ 続き（ほか N 行）」（本文の下・送りの外）
        more.setVisibility(View.GONE);
        box.addView(more, new LinearLayout.LayoutParams(-1, -2));
        s.detail = dt;
        s.more = more;
        s.probe = markText();
        final Slot slot = s;
        s.scroll.addOnLayoutChangeListener(new View.OnLayoutChangeListener() {
            public void onLayoutChange(View v, int l, int t, int r, int b, int ol, int ot, int or, int ob) {
                judgeSoon(slot);
            }
        });
    }

    /** 本文の下・ボタンの上の小さな太字の 1 行。 */
    private TextView markText() {
        TextView t = new TextView(ctx);
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(p.fg);
        t.setTypeface(Style.bold(ctx));
        t.setGravity(Gravity.CENTER);
        return t;
    }

    private void buildAskBody(final Slot s, LinearLayout box) {
        s.scroll = new MaxScroll(ctx);
        s.scroll.maxPx = s.maxPx;
        LinearLayout col = new LinearLayout(ctx);
        col.setOrientation(LinearLayout.VERTICAL);
        Ask a = s.ask;
        if (!a.question.trim().isEmpty()) {
            TextView q = new TextView(ctx);
            q.setText(a.question);
            q.setTextSize(Style.T_BODY);
            q.setTextColor(p.fg);
            q.setTypeface(Style.bold(ctx));
            q.setPadding(dp(2), dp(2), dp(2), dp(2));
            col.addView(q, new LinearLayout.LayoutParams(-1, -2));
        }
        boolean notes = a.hasNotes();
        for (int i = 0; i < a.options.size(); i++) {
            final int n = i;
            Button b = new Button(ctx);
            b.setAllCaps(false);
            b.setTextSize(Style.T_BODY);
            b.setTextColor(p.fg);
            if (font != null) b.setTypeface(font);
            b.setMinHeight(dp(48));
            b.setMinimumHeight(dp(48));
            b.setMinWidth(0);
            b.setMinimumWidth(0);
            b.setStateListAnimator(null);
            b.setElevation(0);
            b.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
            b.setPadding(dp(12), dp(8), dp(12), dp(8));
            b.setMaxLines(notes ? 8 : 3);
            b.setEllipsize(TextUtils.TruncateAt.END);
            b.setBackground(pressable(p.bg, p.controlLine, 12));
            String note = i < a.notes.size() ? a.notes.get(i) : "";
            if (note != null && !note.trim().isEmpty()) {
                SpannableStringBuilder sb = new SpannableStringBuilder(a.options.get(i));
                int from = sb.length();
                sb.append("\n").append(note.trim());
                sb.setSpan(new RelativeSizeSpan(0.8f), from, sb.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                sb.setSpan(new ForegroundColorSpan(p.muted), from, sb.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                b.setText(sb);
            } else {
                b.setText(a.options.get(i));
            }
            b.setContentDescription(a.options.get(i));
            b.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    if (!tap(s, "質問の選択肢 " + (n + 1))) return;
                    host.touched();
                    host.pickOption(s.ask, n);
                }
            });
            watch(b, s);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
            lp.topMargin = dp(6);
            col.addView(b, lp);
            s.btns.add(b);
        }
        if (a.other) buildOtherRow(s, col);
        s.scroll.addView(col, new android.widget.FrameLayout.LayoutParams(-1, -2));
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(-1, -2);
        if (p.roles.bevel) {
            slp.leftMargin = dp(8);
            slp.rightMargin = dp(8);
        }
        box.addView(s.scroll, slp);
    }

    /**
     * 質問のカードの「その他」の欄（選択肢の下・1 行の欄＋「送信」）。サーバーが自分の言葉を受ける問い（rother）だけ。
     * 打っている字は作り直しても残す（noteText）・欄に focus がある間と字がある間は、狭いパネルでも畳まない（noteOpen＝budget）。
     * 送ると今の問いの答えとして say の道（ボタンの番号なし）で返り、次の問いのカードに替わる（番号が替わる＝noteText・noteOpen は fill が捨てる）。
     */
    private void buildOtherRow(final Slot s, LinearLayout col) {
        final android.widget.EditText e = new android.widget.EditText(ctx);
        e.setSingleLine(true);
        e.setMaxLines(1);
        e.setHint(Msg.t("cards.other_hint"));
        e.setTextSize(Style.T_BODY);
        e.setTextColor(p.fg);
        e.setHintTextColor(p.muted);
        e.setBackground(pressable(p.bg, p.controlLine, 12));
        e.setPadding(dp(12), 0, dp(12), 0);
        e.setMinHeight(dp(48));
        e.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(io.github.kobaaiapps.waai.core.Reply.MAX_TEXT)});
        e.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEND | android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        e.setContentDescription(Msg.t("ask.other_desc"));
        e.setText(s.noteText);
        e.setSelection(e.getText().length());
        e.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence c, int a, int b, int d) {
            }

            public void onTextChanged(CharSequence c, int a, int b, int d) {
            }

            public void afterTextChanged(android.text.Editable ed) {
                s.noteText = ed.toString();
                boolean open = e.hasFocus() || !s.noteText.isEmpty();
                if (open != s.noteOpen) {
                    s.noteOpen = open;
                    host.changed();
                }
            }
        });
        e.setOnFocusChangeListener(new View.OnFocusChangeListener() {
            public void onFocusChange(View v, boolean has) {
                if (s.scroll != null) s.scroll.pinBottom = has;
                boolean open = has || !s.noteText.isEmpty();
                if (open != s.noteOpen) {
                    s.noteOpen = open;
                    host.changed();
                }
            }
        });
        e.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            public boolean onEditorAction(TextView v, int action, android.view.KeyEvent ev) {
                if (action != android.view.inputmethod.EditorInfo.IME_ACTION_SEND
                        && !(ev != null && ev.getKeyCode() == android.view.KeyEvent.KEYCODE_ENTER && ev.getAction() == android.view.KeyEvent.ACTION_DOWN)) return false;
                sendOther(s);
                return true;
            }
        });
        Button send = flat(Msg.t("input.send"), Style.T_BODY, p.fg);
        send.setBackground(pressable(p.bg, p.controlLine, 12));
        send.setPadding(dp(12), 0, dp(12), 0);
        send.setContentDescription(Msg.t("ask.other_send"));
        send.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                sendOther(s);
            }
        });
        watch(send, s);
        s.btns.add(send);
        LinearLayout row = new LinearLayout(ctx);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.addView(e, new LinearLayout.LayoutParams(0, dp(48), 1));
        LinearLayout.LayoutParams sl = new LinearLayout.LayoutParams(-2, dp(48));
        sl.leftMargin = dp(8);
        row.addView(send, sl);
        LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(-1, -2);
        rl.topMargin = dp(6);
        col.addView(row, rl);
    }

    /** 「その他」の欄の字を答えとして送る（守りの間・空は送らない）。 */
    private void sendOther(Slot s) {
        if (!tap(s, "質問の自分の言葉の送信")) return;
        String t = s.noteText == null ? "" : s.noteText.trim();
        if (t.isEmpty()) return;
        host.touched();
        host.hideKeyboard();
        s.sentId = s.ask.id;
        host.pickOther(s.ask, t);
    }

    /**
     * 許可のボタンの行（本文のスクロールの外・カードの下に固定）: ⋯・断る・許す。
     * Antigravity が「いつも」を出した問いは 2 行（1 行目＝⋯・今回だけ拒否・今回だけ許可・2 行目＝いつも拒否・いつも許可＝出ている物だけ・Conv.permRows）。
     * 「いつも許可」は 2 回押し（1 回目で何が覚えられるかの一言を出し「もう一度押す」に変わる・0.4 秒未満は無視・3 秒で戻る＝CliKeep.arm）。
     */
    private void buildPermButtons(final Slot s) {
        final Perm shown = s.perm;   // このボタンを作ったカードの問いへ答える
        if (PermGate.cut(shown.detail)) {
            TextView cut = markText();
            cut.setText(Msg.t("ask.cut_pc"));
            cut.setPadding(0, dp(4), 0, 0);
            s.root.addView(cut, new LinearLayout.LayoutParams(-1, -2));
        }
        String kept = PermGate.rulesCopy(shown.detail, shown.rows);
        if (kept != null && !s.gate.open()) {
            s.rules = rulesText(kept);
            LinearLayout.LayoutParams kl = new LinearLayout.LayoutParams(-1, -2);
            kl.topMargin = dp(6);
            s.root.addView(s.rules, kl);
        }
        for (int ri = 0; ri < s.perm.rows.size(); ri++) {
            List<String> row = PermGate.place(s.perm.rows.get(ri), s.gate.open());   // 中身が 3 行も見えない＝許可は置かず「内容を確かめる」
            if (row.isEmpty() && (ri > 0 || !checkBeside(s))) continue;
            LinearLayout r = new LinearLayout(ctx);
            r.setOrientation(LinearLayout.HORIZONTAL);
            r.setGravity(Gravity.CENTER_VERTICAL);
            if (ri == 0) {
                Button more = flat("⋯", Style.T_HEADING, p.fg);
                more.setContentDescription(Msg.t("conv.more"));
                more.setBackground(pressable(p.bg, p.controlLine, 12));
                more.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        openMenu(s, v);
                    }
                });
                LinearLayout.LayoutParams ml = new LinearLayout.LayoutParams(dp(48), dp(48));
                ml.rightMargin = dp(8);
                r.addView(more, ml);
            } else if (s.perm.rows.size() > 1) {
                r.setPadding(dp(56), 0, 0, 0);   // 2 行目は ⋯ の分だけ下げて、1 行目のボタンと縦にそろえる
            }
            for (int i = 0; i < row.size(); i++) {
                final String choice = row.get(i);
                final boolean primary = "y".equals(choice) || "allow_once".equals(choice);
                final boolean noteBtn = Conv.permNoteOpens(s.perm.kinds, choice);   // 押すと一言の欄を開く拒否
                final String label = noteBtn && s.noteOpen ? Conv.PERM_NOTE_SEND() : Conv.permLabel(choice);
                Button b = decision(label, primary);
                b.setContentDescription(Msg.t("ask.perm_btn_desc", "tool", s.perm.tool, "label", label));
                final Button self = b;
                b.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        choose(s, shown, choice, label, self);
                    }
                });
                if (AskLayout.allows(choice)) s.allow.add(b);
                watch(b, s);
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, dp(48), 1);
                if (i < row.size() - 1) lp.rightMargin = dp(8);
                r.addView(b, lp);
                s.btns.add(b);
            }
            if (ri == 0 && s.gate.open() && checkBeside(s)) {   // 「内容を確かめる」は横に並ぶ幅があれば同じ行
                LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(0, dp(48), 1);
                cl.leftMargin = row.isEmpty() ? 0 : dp(8);
                r.addView(checkButton(s), cl);
            }
            LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(-1, -2);
            rl.topMargin = dp(6);
            s.root.addView(r, rl);
        }
        if (s.gate.open() && !checkBeside(s)) {   // 狭い・字が大きい時は 1 行まるごと（字が切れない）
            LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(-1, dp(48));
            cl.topMargin = dp(6);
            s.root.addView(checkButton(s), cl);
        }
        if (s.noteOpen) buildNoteRow(s);
    }

    /** 「内容を確かめる」の字が、⋯ と拒否の横の半分の幅に入るか。 */
    private boolean checkBeside(Slot s) {
        Button probe = decision(Msg.t("ask.check_body"), true);
        float text = probe.getPaint().measureText(Msg.t("ask.check_body"));
        int row = ctx.getResources().getDisplayMetrics().widthPixels - dp(24) - dp(56) - dp(8);
        return text + dp(24) <= row / 2;
    }

    private Button checkButton(final Slot s) {
        Button check = decision(Msg.t("ask.check_body"), true);
        check.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                openFull(s);
            }
        });
        io.github.kobaaiapps.style.Press.on(check);
        s.btns.add(check);
        return check;
    }

    /** 許可・拒否のボタンの形（カードと全文のウィンドウで同じ）。 */
    private Button decision(String label, boolean primary) {
        Button b = new Button(ctx);
        b.setText(label);
        b.setAllCaps(false);
        b.setTextSize(Style.T_BODY + 1);
        b.setTextColor(primary ? p.onAccent : p.fg);
        b.setTypeface(Style.bold(ctx));
        b.setMinHeight(dp(48));
        b.setMinimumHeight(dp(48));
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setMaxLines(1);
        int max = Math.round(android.util.TypedValue.applyDimension(android.util.TypedValue.COMPLEX_UNIT_SP, Math.max(13, Style.T_BODY + 1), ctx.getResources().getDisplayMetrics()));
        b.setAutoSizeTextTypeUniformWithConfiguration(dp(11), Math.max(dp(12), max), 1, android.util.TypedValue.COMPLEX_UNIT_PX);   // 狭い・字が大きい時も「今回だけ許可」まで字が切れない（下限は字の設定に寄らない dp）
        b.setStateListAnimator(null);
        b.setElevation(0);
        b.setPadding(dp(8), 0, dp(8), 0);
        b.setBackground(primary ? primary(12) : pressable(p.bg, p.controlLine, 12));
        return b;
    }

    /** 許可・拒否のボタンが押された（カードでも全文のウィンドウでも同じ道）。守りの間は何もしない。 */
    private void choose(Slot s, Perm shown, String choice, String label, Button self) {
        if (!tap(s, "許可の" + label)) return;
        host.touched();
        if ("allow_always".equals(choice) || "reject_always".equals(choice)) {   // 2 回押し（UI の決まり: 確認は 2 回押し・いつも拒否も）
            long now = android.os.SystemClock.uptimeMillis();
            if (s.alwaysArm > 0 && !choice.equals(s.alwaysChoice)) {   // もう片方の「いつも」を構えていた＝そちらは戻して数え直す
                if (s.alwaysBtn != null) s.alwaysBtn.setText(Conv.permLabel(s.alwaysChoice));
                s.alwaysArm = 0;
            }
            int a = io.github.kobaaiapps.waai.core.CliKeep.arm(s.alwaysArm, now);
            if (a == 1) return;
            if (a == 0) {
                s.alwaysArm = now;
                s.alwaysBtn = self;
                s.alwaysChoice = choice;
                self.setText(Conv.ALWAYS_ARMED());
                if (s.full != null && s.fullNote != null) {   // 全文のウィンドウが出ている間はウィンドウの中に（裏に出すと読めない）
                    s.fullNote.setText(Conv.alwaysNote(choice));
                    ((View) s.fullNote.getParent()).setVisibility(View.VISIBLE);
                } else {
                    host.permNote(Conv.alwaysNote(choice));
                }
                refresh(now);   // 3 秒で戻す予約
                return;
            }
            s.alwaysArm = 0;
        }
        if (s.full != null) s.full.dismiss();
        if (Conv.permNoteOpens(s.perm.kinds, choice)) {   // 1 回目は一言の欄を開く・開いている時は打った一言を付けて送る（空なら一言なしの拒否）
            if (!s.noteOpen) {
                s.noteOpen = true;
                s.noteChoice = choice;
                build(s);
                host.changed();
                return;
            }
            sendNote(s);
            return;
        }
        host.answerPerm(shown, choice);
    }

    /**
     * 「内容を確かめる」: 一番上の層に全文（中で送る・下に「▼ 続き」）と、拒否・許可のボタン。開いてすぐは 0.8 秒押せない。
     * 許可は本文が 3 行（短ければ全部）見えている間だけ。外付けのキーボードの Enter は拒否の側。
     */
    private void openFull(final Slot s) {
        if (s.full != null || s.perm == null) return;
        host.touched();
        host.hideKeyboard();
        final Perm shown = s.perm;
        if (s.alwaysBtn != null) s.alwaysBtn.setText(Conv.permLabel(s.alwaysChoice));   // カードで構えた「いつも」は戻す
        s.alwaysArm = 0;
        s.alwaysBtn = null;
        final long opened = android.os.SystemClock.uptimeMillis();
        final android.app.Dialog d = new android.app.Dialog(ctx) {
            @Override
            public boolean dispatchTouchEvent(android.view.MotionEvent e) {
                host.windowTouch();   // 別のウィンドウの指は画面の担当を通らない＝ここで「触った」と数える
                return super.dispatchTouchEvent(e);
            }
        };
        d.requestWindowFeature(android.view.Window.FEATURE_NO_TITLE);
        LinearLayout panel = new LinearLayout(ctx);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setPadding(dp(12), dp(8), dp(12), dp(10));
        panel.setBackground(card(p.roles.bevel ? p.roles.bgPanel : p.panel, p.accent, 12));
        LinearLayout head = new LinearLayout(ctx);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setBaselineAligned(false);   // 大きい字の題が下で欠けない
        head.setGravity(Gravity.CENTER_VERTICAL);
        TextView t = new TextView(ctx);
        t.setText(Msg.t("cards.perm_waiting", "tool", AskLayout.toolName(shown.tool, TOOL_MAX)));
        t.setTextSize(Style.T_BODY);
        t.setTextColor(p.fg);
        t.setTypeface(Style.bold(ctx));
        t.setMaxLines(3);
        t.setEllipsize(TextUtils.TruncateAt.END);
        head.addView(t, new LinearLayout.LayoutParams(0, -2, 1));
        Button close = flat("×", Style.T_HEADING, p.muted);
        close.setContentDescription(Msg.t("common.close"));
        close.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                d.dismiss();
            }
        });
        head.addView(close, new LinearLayout.LayoutParams(dp(48), dp(48)));
        LinearLayout upper = new LinearLayout(ctx);   // 題・行数・本文＝下の注意とボタンの残り
        upper.setOrientation(LinearLayout.VERTICAL);
        panel.addView(upper, new LinearLayout.LayoutParams(-1, 0, 1));
        upper.addView(head, new LinearLayout.LayoutParams(-1, -2));
        final TextView count = new TextView(ctx);
        count.setTextSize(Style.T_SMALL);
        count.setTextColor(p.muted);
        upper.addView(count, new LinearLayout.LayoutParams(-1, -2));
        final MoreScroll sv = new MoreScroll(ctx, p.bg, p.fg);
        sv.setBackground(card(p.bg, p.line, 8));
        final TextView body = new TextView(ctx);
        String kept = PermGate.rulesCopy(shown.detail, shown.rows);
        body.setText(shown.detail);
        body.setTextSize(Style.code(Style.B_SMALL + 1));
        body.setTextColor(p.fg);
        body.setTypeface(Typeface.MONOSPACE);
        body.setTextIsSelectable(true);
        body.setPadding(dp(8), dp(6), dp(8), dp(6));
        sv.addView(body, new android.widget.FrameLayout.LayoutParams(-1, -2));
        android.widget.FrameLayout area = new android.widget.FrameLayout(ctx);   // 本文と、その上に重ねる「いつも」の説明
        area.addView(sv, new android.widget.FrameLayout.LayoutParams(-1, -1));
        upper.addView(area, new LinearLayout.LayoutParams(-1, 0, 1));
        if (PermGate.cut(shown.detail)) {
            TextView cut = markText();
            cut.setText(Msg.t("ask.cut_pc"));
            cut.setPadding(0, dp(4), 0, 0);
            panel.addView(cut, new LinearLayout.LayoutParams(-1, -2));
        }
        final TextView rules = kept == null ? null : rulesText(kept);
        final MaxScroll rulesBox = kept == null ? null : new MaxScroll(ctx);
        if (rules != null) {
            rulesBox.maxPx = ctx.getResources().getDisplayMetrics().heightPixels / 4;
            rulesBox.addView(rules, new android.widget.FrameLayout.LayoutParams(-1, -2));
            LinearLayout.LayoutParams kl = new LinearLayout.LayoutParams(-1, -2);
            kl.topMargin = dp(6);
            panel.addView(rulesBox, kl);
        }
        final TextView note = markText();   // 長い説明はボタンを押し出さない（本文の所に重ね、入らなければ送る）
        note.setPadding(dp(8), dp(6), dp(8), dp(6));
        int ground = p.roles.bevel ? p.roles.bgPanel : p.panel;
        MoreScroll noteBox = new MoreScroll(ctx, ground, p.fg);
        noteBox.setBackground(card(ground, p.accent, 8));
        noteBox.addView(note, new android.widget.FrameLayout.LayoutParams(-1, -2));
        noteBox.setVisibility(View.GONE);
        area.addView(noteBox, new android.widget.FrameLayout.LayoutParams(-1, -1));
        final List<Button> buttons = new ArrayList<>();
        final List<FullBtn> allows = new ArrayList<>(), keeps = new ArrayList<>(), denies = new ArrayList<>();
        FullBtn first = null;
        List<List<String>> lines = shown.rows;
        if (ctx.getResources().getDisplayMetrics().heightPixels < dp(500)) {   // 横向き等の低い画面は 1 行に並べて本文の高さを残す
            List<String> one = new ArrayList<>();
            for (List<String> row : shown.rows) one.addAll(row);
            lines = java.util.Collections.singletonList(one);
        }
        for (List<String> row : lines) {
            LinearLayout r = new LinearLayout(ctx);
            r.setOrientation(LinearLayout.HORIZONTAL);
            for (int i = 0; i < row.size(); i++) {
                final String choice = row.get(i);
                final String label = Conv.permLabel(choice);
                final Button b = decision(label, "y".equals(choice) || "allow_once".equals(choice));
                b.setContentDescription(Msg.t("ask.perm_btn_desc", "tool", shown.tool, "label", label));
                b.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        choose(s, shown, choice, label, b);
                    }
                });
                FullBtn f = new FullBtn(b);
                f.enable(false);
                watch(b, s);
                buttons.add(b);
                if (AskLayout.allows(choice)) {
                    (PermGate.keeps(choice) ? keeps : allows).add(f);
                } else {
                    denies.add(f);
                    if (first == null) first = f;
                }
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, dp(48), 1);
                if (i < row.size() - 1) lp.rightMargin = dp(8);
                r.addView(b, lp);
            }
            LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(-1, -2);
            rl.topMargin = dp(8);
            panel.addView(r, rl);
        }
        final FullBtn deny = first;
        final boolean[] focused = {false}, moved = {false};
        final Runnable gate = new Runnable() {
            public void run() {
                int[] bottoms = lineBottoms(body);
                if (bottoms == null) return;
                android.graphics.Rect r = new android.graphics.Rect();
                int h = sv.getGlobalVisibleRect(r) ? r.height() : 0;
                boolean seen = PermGate.fullSeen(bottoms, body.getPaddingTop(), PermGate.fullVisible(h, body.getHeight(), sv.getHeight(), sv.coverPx()));
                String line = seen ? Msg.t("ask.all_lines", "n", String.valueOf(bottoms.length)) : Msg.t("ask.too_small");
                if (!line.contentEquals(count.getText())) count.setText(line);
                if (!seen && t.getMaxLines() > 1) t.setMaxLines(1);   // 低いウィンドウでは題を 1 行にして本文へ
                else if (!seen && rulesBox != null && rulesBox.maxPx > dp(48)) {   // まだ足りなければ覚える内容も縮めて送りに（覚える許可は下まで送ってから）
                    rulesBox.maxPx = dp(48);
                    rulesBox.requestLayout();
                } else if (seen && rulesBox != null && rulesBox.maxPx < rules.getHeight() && sv.getHeight() - body.getHeight() > dp(8)) {
                    rulesBox.maxPx += sv.getHeight() - body.getHeight();   // 本文の下に空きがあれば覚える内容へ戻す
                    rulesBox.requestLayout();
                }
                boolean known = PermGate.known(rulesBox != null, rulesBox != null && whole(rulesBox), rulesBox != null && rulesBox.canScrollVertically(1));   // 長ければ下まで送った後
                boolean armed = PermGate.fullArmed(opened, android.os.SystemClock.uptimeMillis());
                PermGate.full(allows, keeps, denies, armed, seen, known, focused[0] ? null : deny);
                if (armed) focused[0] = true;
            }
        };
        if (rulesBox != null) {
            rulesBox.setOnScrollChangeListener(new View.OnScrollChangeListener() {
                public void onScrollChange(View v, int x, int y, int ox, int oy) {
                    gate.run();
                }
            });
        }
        sv.addOnLayoutChangeListener(new View.OnLayoutChangeListener() {
            public void onLayoutChange(View v, int l, int top, int r, int b, int ol, int ot, int or, int ob) {
                sv.post(gate);
            }
        });
        d.setOnKeyListener(new android.content.DialogInterface.OnKeyListener() {
            public boolean onKey(android.content.DialogInterface x, int code, android.view.KeyEvent ev) {
                if (code == android.view.KeyEvent.KEYCODE_TAB || code >= android.view.KeyEvent.KEYCODE_DPAD_UP && code <= android.view.KeyEvent.KEYCODE_DPAD_RIGHT) moved[0] = true;
                boolean enter = code == android.view.KeyEvent.KEYCODE_ENTER || code == android.view.KeyEvent.KEYCODE_NUMPAD_ENTER;
                if (!enter || moved[0] || deny == null) return false;   // 自分で選び直した後の Enter はそのまま
                if (ev.getAction() == android.view.KeyEvent.ACTION_UP && deny.b.isEnabled()) deny.b.performClick();
                return true;
            }
        });
        android.widget.FrameLayout wrap = new android.widget.FrameLayout(ctx);
        wrap.setPadding(dp(8), dp(8), dp(8), dp(8));
        wrap.addView(panel, new android.widget.FrameLayout.LayoutParams(-1, -1));
        d.setContentView(wrap);
        android.view.Window w = d.getWindow();
        if (w != null) {
            w.setBackgroundDrawable(new ColorDrawable(0x00000000));
            w.getDecorView().setPadding(0, 0, 0, 0);
            w.addFlags(android.view.WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            w.setDimAmount(0.32f);
            w.addFlags(android.view.WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
            w.setStatusBarColor(0x00000000);
            w.setNavigationBarColor(0x00000000);
            w.setLayout(android.view.WindowManager.LayoutParams.MATCH_PARENT, android.view.WindowManager.LayoutParams.MATCH_PARENT);
        }
        d.setOnDismissListener(new android.content.DialogInterface.OnDismissListener() {
            public void onDismiss(android.content.DialogInterface x) {
                if (buttons.contains(s.alwaysBtn)) {
                    s.alwaysBtn = null;
                    s.alwaysArm = 0;
                }
                if (s.full == d) {
                    s.full = null;
                    s.fullNote = null;
                }
            }
        });
        s.full = d;
        s.fullNote = note;
        d.show();
        Style.keepBold(d);
        sv.postDelayed(gate, PermGate.FULL_ARM_MS);
    }

    /** 全文のウィンドウのボタン（core/PermGate が押せる・フォーカスを決める）。 */
    private static final class FullBtn implements PermGate.Btn {
        final Button b;

        FullBtn(Button b) {
            this.b = b;
        }

        public void enable(boolean on) {
            if (b.isEnabled() != on) b.setEnabled(on);
            float a = on ? 1f : 0.45f;
            if (b.getAlpha() != a) b.setAlpha(a);
        }

        public void focus() {
            b.requestFocus();   // タッチの間は効かない（focusableInTouchMode にすると 1 回目の押しがフォーカスだけになる）＝キーボードの時の備え
        }
    }

    /** 全文のウィンドウが出ているか（出ている間は画面を暗くしない＝起こすつもりの押しで許可が通らない）。 */
    boolean fullOpen() {
        return permSlot.full != null && permSlot.full.isShowing();
    }

    /** 全文のウィンドウを閉じる（画面を離れる時・漏らさない）。 */
    void closeFull() {
        if (permSlot.full != null) permSlot.full.dismiss();
    }

    /**
     * 拒否の一言の欄（1 行・ボタンの行の下）。打った字は作り直しても残す（キーボードでパネルが狭くなっても畳まない＝budget）。
     * キーボードの送信でも送る。一言は Claude へ断る理由として届く（空なら一言なしの拒否＝Claude の番が止まる）。
     */
    private void buildNoteRow(final Slot s) {
        final android.widget.EditText e = new android.widget.EditText(ctx);
        e.setSingleLine(true);
        e.setMaxLines(1);
        e.setHint(Conv.PERM_NOTE_HINT());
        e.setTextSize(Style.T_BODY);
        e.setTextColor(p.fg);
        e.setHintTextColor(p.muted);
        e.setBackground(pressable(p.bg, p.controlLine, 12));
        e.setPadding(dp(12), 0, dp(12), 0);
        e.setMinHeight(dp(48));
        e.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(Conv.PERM_NOTE_MAX)});
        e.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEND | android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        e.setContentDescription(Msg.t("ask.deny_note_desc"));
        e.setText(s.noteText);
        e.setSelection(e.getText().length());
        e.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence c, int a, int b, int d) {
            }

            public void onTextChanged(CharSequence c, int a, int b, int d) {
            }

            public void afterTextChanged(android.text.Editable ed) {
                s.noteText = ed.toString();
            }
        });
        e.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            public boolean onEditorAction(TextView v, int action, android.view.KeyEvent ev) {
                if (action != android.view.inputmethod.EditorInfo.IME_ACTION_SEND
                        && !(ev != null && ev.getKeyCode() == android.view.KeyEvent.KEYCODE_ENTER && ev.getAction() == android.view.KeyEvent.ACTION_DOWN)) return false;
                if (tap(s, "拒否の一言の送信")) sendNote(s);
                return true;
            }
        });
        // 欄を閉じる手段（「キャンセル」・戻るキー＝closeNote）。閉じても拒否は送らない（ボタンの行で答え直せる）
        LinearLayout nr = new LinearLayout(ctx);
        nr.setOrientation(LinearLayout.HORIZONTAL);
        nr.setGravity(Gravity.CENTER_VERTICAL);
        nr.addView(e, new LinearLayout.LayoutParams(0, dp(48), 1));
        Button cancel = flat(io.github.kobaaiapps.waai.core.Words.CANCEL(), Style.T_BODY, p.fg);
        cancel.setBackground(pressable(p.bg, p.controlLine, 12));
        cancel.setPadding(dp(12), 0, dp(12), 0);
        cancel.setContentDescription(Msg.t("ask.deny_note_close"));
        cancel.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.touched();
                closeNote(s);
            }
        });
        LinearLayout.LayoutParams cl = new LinearLayout.LayoutParams(-2, dp(48));
        cl.leftMargin = dp(8);
        nr.addView(cancel, cl);
        LinearLayout.LayoutParams el = new LinearLayout.LayoutParams(-1, -2);
        el.topMargin = dp(6);
        s.root.addView(nr, el);
        e.requestFocus();
        e.post(new Runnable() {
            public void run() {
                android.view.inputmethod.InputMethodManager im = (android.view.inputmethod.InputMethodManager) ctx.getSystemService(Context.INPUT_METHOD_SERVICE);
                if (im != null && e.isAttachedToWindow()) im.showSoftInput(e, 0);
            }
        });
    }

    /** 拒否の理由の欄を開いていれば閉じる（戻るキー・true＝閉じた）。打った字は捨てる・拒否は送らない。 */
    boolean closeNote() {
        if (permSlot == null || !permSlot.noteOpen) return false;
        closeNote(permSlot);
        return true;
    }

    private void closeNote(Slot s) {
        s.noteOpen = false;
        s.noteText = "";
        host.hideKeyboard();
        build(s);
        host.changed();
    }

    /** 一言の欄の字を付けて拒否を送る（欄は閉じる・答えたカードは呼ぶ側が外す）。 */
    private void sendNote(Slot s) {
        String note = s.noteText;
        String choice = s.noteChoice;
        s.noteOpen = false;
        s.noteText = "";
        host.hideKeyboard();
        host.answerPermNote(s.perm, choice, note);
    }

    /** 押しを受け付けてよいか（守りの間は無視）。受けた・無視した、どちらも出てから・キーからの経過つきで logcat に残す（実機・エミュレーターの確かめ用）。 */
    private boolean tap(Slot s, String what) {
        long now = android.os.SystemClock.uptimeMillis();
        long shown = s.guard.shownFor(now), key = s.guard.keyAgo(now);
        boolean ok = s.guard.tap(now);
        android.util.Log.i("remote", "カードの押し: " + what + (ok ? " 受付" : " 無視（守りの間）") + "・出てから " + shown + "ms・直前のキーから " + key + "ms");
        return ok;
    }

    /** ⋯ の中: 命令の全文をコピー・（出せる時）PC で前に出す。 */
    private void openMenu(final Slot s, View anchor) {
        host.touched();
        List<ConvHeader.Entry> items = new ArrayList<>();
        final String detail = s.perm.detail == null ? "" : s.perm.detail;
        if (!detail.isEmpty()) {
            items.add(new ConvHeader.Entry(Msg.t("cards.copy_card"), false, new Runnable() {
                public void run() {
                    android.content.ClipboardManager cm = (android.content.ClipboardManager) ctx.getSystemService(Context.CLIPBOARD_SERVICE);
                    if (cm != null) cm.setPrimaryClip(android.content.ClipData.newPlainText(Msg.t("ask.clip_label"), detail));
                }
            }));
        }
        items.addAll(host.permMore());
        if (items.isEmpty()) return;
        TopMenu.showBy(ctx, p, font, items, anchor, false, s);
    }

    // ---- 部品

    private Button flat(String label, int sp, int color) {
        Button b = new Button(ctx);
        b.setText(label);
        b.setAllCaps(false);
        b.setTextSize(sp);
        b.setTextColor(color);
        b.setMinHeight(0);
        b.setMinWidth(0);
        b.setMinimumHeight(0);
        b.setMinimumWidth(dp(48));
        b.setMaxLines(1);
        b.setElevation(0);
        b.setStateListAnimator(null);
        b.setPadding(0, 0, 0, 0);
        StateListDrawable st = new StateListDrawable();
        GradientDrawable pr = new GradientDrawable();
        pr.setColor(p.pressed);
        pr.setCornerRadius(dp(12));
        st.addState(new int[]{android.R.attr.state_pressed}, pr);
        st.addState(new int[]{}, new ColorDrawable(0x00000000));
        b.setBackground(st);
        if (font != null) b.setTypeface(font);
        io.github.kobaaiapps.style.Press.on(b);
        return b;
    }

    private Drawable card(int fill, int stroke, int radiusDp) {
        if (p.roles.bevel) {
            return NewConvSkin.raisedBox(p.roles, density(), fill, stroke);
        }
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(dp(radiusDp));
        g.setStroke(Math.max(1, dp(1)), stroke);
        return g;
    }

    /** 朱塗りのボタン（押している間は暗く＝p.pressed では白い字が読めない）。 */
    private Drawable primary(int radiusDp) {
        int r = ((p.accent >> 16) & 255) * 78 / 100, g = ((p.accent >> 8) & 255) * 78 / 100, bl = (p.accent & 255) * 78 / 100;
        int dark = 0xFF000000 | (r << 16) | (g << 8) | bl;
        if (p.roles.bevel) {
            return NewConvSkin.retroPressable(p.roles, density(), p.accent, dark, p.accent);
        }
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_pressed}, card(dark, dark, radiusDp));
        s.addState(new int[]{}, card(p.accent, p.accent, radiusDp));
        return s;
    }

    /** 押している間だけ色が変わる箱（手が汚れていても押せたと分かる）。 */
    private Drawable pressable(int fill, int stroke, int radiusDp) {
        if (p.roles.bevel) {
            return NewConvSkin.retroPressable(p.roles, density(), fill, p.pressed, stroke);
        }
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_pressed}, card(p.pressed, p.accent, radiusDp));
        s.addState(new int[]{}, card(fill, stroke, radiusDp));
        return s;
    }
}
