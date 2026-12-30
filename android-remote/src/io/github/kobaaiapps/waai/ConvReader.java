package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.os.Handler;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewTreeObserver;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.File;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.FoldAnchor;
import io.github.kobaaiapps.waai.core.FollowIntent;
import io.github.kobaaiapps.waai.core.OpenAnchor;
import io.github.kobaaiapps.waai.core.ReadMarks;

/**
 * 会話の流れの読み位置（計画）。
 * 判断はみな core の純粋なロジック（ReadMarks＝読んだ所・FollowIntent＝読み手の意思・OpenAnchor＝開く位置）にあり、ここは流れの ScrollView と
 * つなぐ薄い糊（指の動きを意思へ渡す・見えている行から読んだ所と位置を測る・開いた時に置く・「ここから未読」の線と「↓ 新着 N」の数）。
 * 前は RemoteActivity が「画面が一番下か」を毎回測って追従を決めていた（cvAtBottom・cvSeen・convToBottom の 21 か所）＝それをここへ置き換えた。
 */
final class ConvReader {
    /** 画面を作り直した直後・キーボードや大きさが変わった後に判定を止める間。 */
    static final long PAUSE_MS = 700;
    /** 読んだ所の保存を間引く間（打つたび・動くたびには書かない）。 */
    static final long SAVE_MS = 1500;
    /** 一番下から再開する近さ（dp）。 */
    static final int RESUME_DP = 48;

    interface Host {
        Conv.Board board();

        /** 今の流れの行（本文の子と同じ順）。 */
        List<Conv.Row> rows();

        String pcId();

        /** 見ている会話（無ければ null）。 */
        String lid();

        /** 一覧の「最後に動いた時刻」（分からなければ 0）。 */
        long itemLast();

        /** 追従・未読の数が変わった（「↓ 新着」を描き直す）。 */
        void changed();

        /** 行を描き直す（「ここから未読」の線を付ける・外す）。 */
        void redrawRow(int index);

        /** 前の方を読める（サーバーが cmore を言った）＝「これより前は読み込めません」を出さない。 */
        boolean moreOk();

        /** 指で流れの一番上まで送った（前の方を読む）。 */
        void atTop();
    }

    private final Context ctx;
    private final ScrollView scroll;
    private final View flow;
    private final LinearLayout body;
    private final Handler h;
    private final File file;
    private final Host host;
    private final float density;
    final ReadMarks marks;
    final FollowIntent follow;
    /** 開き終えた（置いた）後だけ読んだ所・位置を測る。 */
    private boolean active;
    private int openGen;
    /** 「一番下へ」の要求を捨てる印（見始め・開く位置を置いた時に進める）。 */
    private int scrollTok;
    /** 「ここから未読」の線を付ける塊の目印・「これより前は読み込めません」を出すか。 */
    private ReadMarks.Anchor unreadAt;
    private boolean beforeNote;
    private boolean saveQueued;

    ConvReader(Context ctx, ScrollView scroll, View flow, LinearLayout body, Handler h, File file, ReadMarks marks, Host host) {
        this.ctx = ctx;
        this.scroll = scroll;
        this.flow = flow;
        this.body = body;
        this.h = h;
        this.file = file;
        this.marks = marks;
        this.host = host;
        density = ctx.getResources().getDisplayMetrics().density;
        follow = new FollowIntent(dp(RESUME_DP), dp(8));
        follow.pauseUntil(SystemClock.uptimeMillis() + PAUSE_MS);   // 作り直した直後（回転・字の大きさの変更）は止める
    }

    private int dp(float v) {
        return Math.round(v * density);
    }

    /** 流れの ScrollView に指の動きと動きの知らせをつなぐ。 */
    void attach() {
        scroll.setOnTouchListener(new View.OnTouchListener() {
            public boolean onTouch(View v, MotionEvent e) {
                long now = SystemClock.uptimeMillis();
                int a = e.getActionMasked();
                if (a == MotionEvent.ACTION_DOWN) follow.down(now);
                else if (a == MotionEvent.ACTION_UP) follow.up(now);
                else if (a == MotionEvent.ACTION_CANCEL) follow.cancel(now);
                return false;
            }
        });
        scroll.setOnScrollChangeListener(new View.OnScrollChangeListener() {
            public void onScrollChange(View v, int x, int y, int ox, int oy) {
                follow.scrolled(SystemClock.uptimeMillis(), y - oy, dist());
                track();
                host.changed();
                if (active && y <= 0 && oy > 0) host.atTop();   // 上へ送って一番上に着いた
            }
        });
        scroll.addOnLayoutChangeListener(new View.OnLayoutChangeListener() {
            public void onLayoutChange(View v, int l, int t, int r, int b, int ol, int ot, int or, int ob) {
                if (b - t == ob - ot && r - l == or - ol) return;
                pauseFor(PAUSE_MS);   // キーボードの開閉・回転・字の大きさ＝大きさが変わる間は意思を決めない
                if (follow.following() && active) toBottom();   // 追っている人は、大きさが変わっても一番下のまま
            }
        });
    }

    /** キーボードの出入りなど、判定を止める。 */
    void pauseFor(long ms) {
        follow.pauseUntil(SystemClock.uptimeMillis() + ms);
    }

    boolean following() {
        return follow.following();
    }

    /** 一番下までの残り（px）。 */
    private int dist() {
        return Math.max(0, flow.getHeight() - scroll.getScrollY() - scroll.getHeight());
    }

    /** 自分で一番下へ送る（追従も再開する）。 */
    void toBottom() {
        follow.jump();
        final int tok = scrollTok;
        scroll.post(new Runnable() {
            public void run() {
                if (tok != scrollTok) return;   // 送ると言った後に、開く位置が決まった（置き直した）＝古い「一番下へ」は捨てる
                scroll.scrollTo(0, Math.max(0, flow.getHeight() - scroll.getHeight()));
                track();
                host.changed();
            }
        });
    }

    /** 自分で決めた位置へ送った（目次の飛び先・一番上）。追うかは送った先の位置で決める（一番下の近くなら追う）。 */
    void placed() {
        follow.reset(dist() <= dp(RESUME_DP));
        track();
        host.changed();
    }

    /** 見せた行まで読んだ事にする（「次の未読へ」が、画面より高い行などで測りだけでは進まない時）。 */
    void readThrough(ReadMarks.Anchor a) {
        String pc = host.pcId(), lid = host.lid();
        if (a == null || pc == null || lid == null) return;
        Conv.Board bd = host.board();
        if (marks.advance(pc, lid, a, a.ms, bd != null && lid.equals(bd.lid) ? bd.blocks : null)) saveSoon();
        host.changed();
    }

    // ---- 開く（見始めの塊が揃った時に 1 回・以前の cvSettle が呼ぶ）

    /** 流れを描き直す（見始め）。揃うまでは読んだ所も位置も測らない。 */
    void begin() {
        active = false;
        openGen++;
        scrollTok++;
        release(++holdId);   // 待っている hold は捨てる
        follow.reset(false);   // 揃うまで（隠している間）は追って送らない・開く位置で決める
        unreadAt = null;
        beforeNote = false;
    }

    /**
     * 開いた位置へ置く: 未読があれば最初の未読（線を付ける）・無ければ覚えた位置・無ければ一番下（初回は全部既読）。
     * keepPlace＝つなぎ直しで流れが送り直された時（読んでいる最中の位置を先に）。置き終えたら流れを見せる（alpha 1）。
     * resume＝アプリを開き直して同じ会話を出した（一番下で離れたなら一番下・OpenAnchor.resume）。
     */
    void open(final boolean keepPlace, boolean resume) {
        final Conv.Board bd = host.board();
        final String pc = host.pcId(), lid = host.lid();
        final List<Conv.Row> rows = host.rows();
        if (bd == null || pc == null || lid == null || !lid.equals(bd.lid) || bd.blocks.isEmpty()) {
            finishOpen(null, rows, openGen);
            return;
        }
        ReadMarks.Entry e = marks.get(pc, lid);
        if (e == null) {   // 初回は全部既読（読んだ記録を作る）
            ReadMarks.Anchor last = lastAnchor(bd.blocks, bd.blocks.size() - 1);
            marks.advance(pc, lid, last, Math.max(host.itemLast(), last == null ? 0 : last.ms));
            e = marks.get(pc, lid);
            saveSoon();
        }
        OpenAnchor oa = resume ? OpenAnchor.resume(bd.blocks, e) : OpenAnchor.decide(bd.blocks, e, keepPlace);
        unreadAt = oa.firstUnread >= 0 ? ReadMarks.Anchor.of(bd.blocks.get(oa.firstUnread)) : null;
        beforeNote = oa.beforeUnloaded;
        int lineRow = unreadAt == null ? -1 : OpenAnchor.rowOf(rows, oa.firstUnread);
        if (lineRow >= 0 && lineRow < body.getChildCount()) host.redrawRow(lineRow);   // 「ここから未読」の線を付ける
        if (beforeNote && body.getChildCount() > 0) host.redrawRow(0);
        finishOpen(oa, rows, openGen);
    }

    private void finishOpen(final OpenAnchor oa, final List<Conv.Row> rows, final int gen) {
        afterLayout(new Runnable() {
            public void run() {
                if (gen != openGen) return;   // 次の見始めが来ていた＝その開きに任せる
                scrollTok++;
                int max = Math.max(0, flow.getHeight() - scroll.getHeight());
                int y = max;
                if (oa != null && oa.where != OpenAnchor.Where.BOTTOM) {
                    int k = OpenAnchor.rowOf(rows, oa.block);
                    if (k >= 0 && k < body.getChildCount()) {
                        View c = body.getChildAt(k);
                        int top = body.getTop() + c.getTop();
                        // 位置のずれは、回転・字の大きさの変更で行が縮んでいても行の中に収める（行を飛び越して次の行へ行かない）
                        y = oa.where == OpenAnchor.Where.UNREAD ? top - dp(56)   // 線の少し上（前の行）から見せる
                                : top + Math.min(dp(oa.offDp), Math.max(0, c.getHeight() - dp(8)));
                    }
                }
                scroll.scrollTo(0, Math.max(0, Math.min(max, y)));
                follow.reset(dist() <= dp(RESUME_DP));
                active = true;
                scroll.setAlpha(1f);
                track();
                host.changed();
            }
        });
    }

    /**
     * 折りたたみ（長い返事・道具の束）の開け閉め。押した行の上端をウィンドウの同じ所に置き、下へ伸ばす（core の FoldAnchor）。
     * 押した瞬間に追う意思を切り（一番下を追ったままだと、伸びた分だけ下端が動かず上へ伸びる）、並べ直す間は意思の判定を止める（置き直しの動きで意思が変わらない）。
     * index＝押した行の位置（本文の子の番号）・change＝開け閉めして行を入れ替える処理（呼ぶと本文の同じ位置の行が新しくなる）。
     */
    void fold(final int index, final boolean opening, Runnable change) {
        if (index < 0 || index >= body.getChildCount()) {
            change.run();
            return;
        }
        final int topBefore = body.getTop() + body.getChildAt(index).getTop();
        final int scrollBefore = scroll.getScrollY();
        follow.reset(false);
        pauseFor(PAUSE_MS);
        scrollTok++;   // 先に頼んだ「一番下へ」は捨てる
        final int id = claim();
        change.run();
        afterLayout(new Runnable() {
            public void run() {
                release(id);
                if (index >= body.getChildCount()) return;
                int topAfter = body.getTop() + body.getChildAt(index).getTop();
                int max = Math.max(0, flow.getHeight() - scroll.getHeight());
                scroll.scrollTo(0, FoldAnchor.scrollY(topBefore, scrollBefore, topAfter, opening, max));
                track();
                host.changed();
            }
        });
    }

    /** 次の描きの前に置き直す事が決まっている（同じ描きの中の続きの変更は、最初に測った所のまま重ねる＝二重に送らない）。 */
    private boolean holding;
    /** 置き直しの番（後から fold・claim が来たら、前の hold は何もしない）。 */
    private int holdId;

    /** 自分で次の描きの前に送る（折りたたみ・前の方を読んだ後の置き直し）＝待っている hold は捨てる。送り終えたら返り値で release。 */
    int claim() {
        holding = true;
        return ++holdId;
    }

    void release(int id) {
        if (id == holdId) holding = false;
    }

    /**
     * 行の高さが変わる入れ替え（画像が 1 枚ずつ届いた等）の間、見えている所を動かさない。
     * 追っていれば一番下のまま・追っていなければ見えている行を同じ所に置く。どちらも描く前に送る（描いた後に送ると、ずれた画面が 1 回見えてちらつく）。
     */
    void hold(Runnable change) {
        if (!active || holding || body.getChildCount() == 0) {
            change.run();
            return;
        }
        int sy = scroll.getScrollY(), seen = -1, k = -1;
        for (int i = 0; i < body.getChildCount(); i++) {
            View c = body.getChildAt(i);
            if (body.getTop() + c.getBottom() <= sy) continue;
            if (seen < 0) seen = i;
            if (body.getTop() + c.getTop() >= sy) {   // 頭が画面の中にある最初の行（上へはみ出した行の中の画像が伸び縮みしても、読んでいる所は動かない）
                if (body.getTop() + c.getTop() < sy + scroll.getHeight()) k = i;
                break;
            }
        }
        final int index = k >= 0 ? k : seen, count = body.getChildCount(), id = claim();
        final View anchor = index < 0 ? null : body.getChildAt(index);
        final int before = anchor == null ? 0 : body.getTop() + anchor.getTop();
        change.run();
        afterLayout(new Runnable() {
            public void run() {
                if (id != holdId) return;   // 開き直した・折りたたんだ・前の方を読んだ＝そちらの置き方に任せる
                release(id);
                if (follow.following()) {
                    scroll.scrollTo(0, Math.max(0, flow.getHeight() - scroll.getHeight()));
                } else {
                    View v = anchor != null && anchor.getParent() == body ? anchor   // 目当ての行そのものが入れ替わった＝同じ番の行
                            : index >= 0 && body.getChildCount() == count ? body.getChildAt(index) : null;
                    int d = v == null ? 0 : body.getTop() + v.getTop() - before;
                    if (d != 0) scroll.scrollBy(0, d);
                }
                track();
                host.changed();
            }
        });
    }

    /** 次の描き（測って置いた後）に 1 回走らせる。 */
    private void afterLayout(final Runnable r) {
        scroll.getViewTreeObserver().addOnPreDrawListener(new ViewTreeObserver.OnPreDrawListener() {
            public boolean onPreDraw() {
                ViewTreeObserver o = scroll.getViewTreeObserver();
                if (o.isAlive()) o.removeOnPreDrawListener(this);
                r.run();
                return true;
            }
        });
        scroll.invalidate();
        scroll.requestLayout();
    }

    // ---- 測る（見えている行から: 読んだ所は先へ進むだけ・位置は離れた時に使う）

    private static ReadMarks.Anchor lastAnchor(List<Conv.Block> blocks, int upTo) {
        for (int i = Math.min(upTo, blocks.size() - 1); i >= 0; i--) {
            ReadMarks.Anchor a = ReadMarks.Anchor.of(blocks.get(i));
            if (a != null) return a;
        }
        return null;
    }

    private static int blocksUpTo(List<Conv.Row> rows, int rowIndex) {
        int c = 0;
        for (int i = 0; i <= rowIndex && i < rows.size(); i++) c += rows.get(i).tools != null ? rows.get(i).tools.size() : 1;
        return c;
    }

    /** 読んだ所と離れた時の位置を測って覚える（保存は間引く）。 */
    void track() {
        if (!active || scroll.getVisibility() != View.VISIBLE || scroll.getHeight() <= 0) return;
        String pc = host.pcId(), lid = host.lid();
        Conv.Board bd = host.board();
        if (pc == null || lid == null || bd == null || !lid.equals(bd.lid) || bd.gen < 0) return;
        List<Conv.Row> rows = host.rows();
        if (rows.isEmpty() || rows.size() != body.getChildCount()) return;
        int sy = scroll.getScrollY(), bottom = sy + scroll.getHeight();
        boolean atEnd = dist() <= dp(RESUME_DP);
        int lastRead = -1;
        if (atEnd) lastRead = rows.size() - 1;
        else {
            for (int k = 0; k < rows.size(); k++) {
                if (body.getTop() + body.getChildAt(k).getBottom() <= bottom + dp(4)) lastRead = k;
                else break;
            }
        }
        boolean changed = false;
        if (lastRead >= 0) {
            ReadMarks.Anchor read = lastAnchor(bd.blocks, blocksUpTo(rows, lastRead) - 1);
            long itemLast = host.itemLast();
            // 一覧の点: 最後まで読んだ時は一覧の「最後に動いた時刻」まで・途中なら読んだ塊の時刻まで（残りがあれば点が出る）
            long seen = read == null ? 0 : atEnd ? Math.max(itemLast, read.ms) : read.ms;
            changed = marks.advance(pc, lid, read, seen, bd.blocks);
        }
        ReadMarks.Anchor pos = null;
        int off = 0;
        if (!atEnd && !follow.following()) {
            for (int k = 0; k < rows.size(); k++) {
                View c = body.getChildAt(k);
                if (body.getTop() + c.getBottom() > sy) {
                    Conv.Row r = rows.get(k);
                    pos = ReadMarks.Anchor.of(r.tools != null ? r.tools.get(0) : r.block);
                    off = Math.max(0, Math.round((sy - body.getTop() - c.getTop()) / density));
                    break;
                }
            }
        }
        changed |= marks.setPos(pc, lid, pos, off);
        if (changed) saveSoon();
    }

    // ---- 保存（tmp→rename・間引く）

    private final Runnable saver = new Runnable() {
        public void run() {
            saveQueued = false;
            if (marks.dirty()) marks.save(file);
        }
    };

    private void saveSoon() {
        if (saveQueued) return;
        saveQueued = true;
        h.postDelayed(saver, SAVE_MS);
    }

    /** 会話を離れる・画面が止まる: 今の位置を測って、すぐ書く。 */
    void leave() {
        track();
        active = false;
        flush();
    }

    /** 画面が止まる（裏へ回る）: 今の位置を測って、すぐ書く（戻れば続きから測る）。 */
    void save() {
        track();
        flush();
    }

    void flush() {
        h.removeCallbacks(saver);
        saveQueued = false;
        if (marks.dirty()) marks.save(file);
    }

    // ---- 「↓ 新着 N」・一覧の点・「ここから未読」の線

    /** 読んでいない行の数（読んだ所より後）。開き終える前は 0。 */
    int newCount() {
        if (!active) return 0;
        String pc = host.pcId(), lid = host.lid();
        Conv.Board bd = host.board();
        ReadMarks.Entry e = pc == null || lid == null ? null : marks.get(pc, lid);
        if (e == null || bd == null || !lid.equals(bd.lid)) return 0;
        return ReadMarks.unreadRows(bd.blocks, e.read);
    }

    /** 一覧の行の未読: 0＝なし・-1＝点（数は分からない）・1 以上＝数（今流れを持っている会話だけ）。 */
    int listMark(Conv.Item it, Conv.Board bd) {
        String pc = host.pcId();
        if (pc == null || !marks.unreadDot(pc, it.lid, it.last)) return 0;
        if (bd != null && it.lid.equals(bd.lid) && bd.gen >= 0) {
            ReadMarks.Entry e = marks.get(pc, it.lid);
            return e == null ? -1 : Math.max(0, ReadMarks.unreadRows(bd.blocks, e.read));
        }
        return -1;
    }

    /** 行の見た目に「ここから未読」の線・先頭に「これより前は読み込めません」を足す（足さない行はそのまま返す）。 */
    View decorate(Style.Pal p, Conv.Row r, View v) {
        List<Conv.Row> rows = host.rows();
        boolean first = !rows.isEmpty() && rows.get(0).key == r.key;
        boolean line = unreadAt != null && lineKey(rows) == r.key;
        boolean before = beforeNote && first && !host.moreOk();   // 前を読めるサーバーでは頭の「もっと前を読む」が代わり
        if (!line && !before) return v;
        LinearLayout w = new LinearLayout(ctx);
        w.setOrientation(LinearLayout.VERTICAL);
        if (before) w.addView(beforeView(p), new LinearLayout.LayoutParams(-1, -2));
        if (line) w.addView(unreadLine(p), new LinearLayout.LayoutParams(-1, -2));
        w.addView(v, new LinearLayout.LayoutParams(-1, -2));
        return w;
    }

    /** 「ここから未読」の線を付ける行の鍵（目印に合う塊を持つ最初の行・無ければ 0＝どこにも付けない）。 */
    private long lineKey(List<Conv.Row> rows) {
        for (Conv.Row r : rows) {
            if (r.block != null) {
                if (r.block.ms == unreadAt.ms && r.block.kind == unreadAt.kind) return r.key;
            } else {
                for (Conv.Block b : r.tools) if (b.ms == unreadAt.ms && b.kind == unreadAt.kind) return r.key;
            }
        }
        return 0;
    }

    private View unreadLine(Style.Pal p) {
        LinearLayout row = new LinearLayout(ctx);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(0, dp(10), 0, dp(4));
        row.setContentDescription(Msg.t("conv.unread_from_here"));
        View l1 = new View(ctx), l2 = new View(ctx);
        l1.setBackgroundColor(p.accent);
        l2.setBackgroundColor(p.accent);
        TextView t = new TextView(ctx);
        t.setText(Msg.t("conv.unread_from_here"));
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(p.accentText);
        t.setTypeface(Style.bold(ctx));
        t.setPadding(dp(10), 0, dp(10), 0);
        row.addView(l1, new LinearLayout.LayoutParams(0, Math.max(1, dp(1)), 1));
        row.addView(t, new LinearLayout.LayoutParams(-2, -2));
        row.addView(l2, new LinearLayout.LayoutParams(0, Math.max(1, dp(1)), 1));
        return row;
    }

    private View beforeView(Style.Pal p) {
        TextView t = new TextView(ctx);
        t.setText(Msg.t("ch.top_reached"));
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(p.muted);
        t.setGravity(Gravity.CENTER);
        t.setPadding(dp(8), dp(4), dp(8), dp(10));
        return t;
    }

    /** 「↓ 新着 N」の丸薬の地（角を高さの半分以上に丸める）。 */
    static GradientDrawable pill(Context c, int fill) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(c.getResources().getDisplayMetrics().density * 24);
        return g;
    }
}
