package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.text.SpannableStringBuilder;
import android.text.Spanned;
import android.text.TextUtils;
import android.text.style.DynamicDrawableSpan;
import android.text.style.ImageSpan;
import android.text.style.ReplacementSpan;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.List;

import io.github.kobaaiapps.waai.core.SkinTable;
import io.github.kobaaiapps.waai.core.StatusLine;
import io.github.kobaaiapps.waai.core.UsageBar;

/**
 * 会話・一覧の画面の一番下のステータスバー（1 行・情報だけ＝押せる所は作らない）。手本は PC 版の ui/status.rs。
 * 左に「● つながりの色と PC の名前」・中に使用量（サーバーが送ってきた時だけ）・右に「要対応 N」。
 * 使用量の字をタップすると次の番へ（番が 2 つ以上の時・{@link #setUsageTap}）・長押しで全部の AI の全部の枠（{@link #setUsageLong}）。
 * 使用量の枠は落とさない: 入らない分は次の番（{@link #layout}・決めは core/StatusLine.turns）・1 枠も横に並ばない狭い時は使用量を下の段へ。
 * 位置は PC 版と同じ<b>画面の最下段（入力欄の下）</b>。上の細い線で入力欄と分け、箱にはしない（地の色のまま）。
 * 高さは minHeight（字を 150% にしても切れない）。色・字は Style.Pal の役割から。決める所は core/StatusLine（試験あり）。
 */
final class StatusBar {
    /** バーの高さの下限（dp）。押せる所を持たない情報の行＝PC 版の 28 に近い大きさ。 */
    static final int MIN_DP = 32;
    /** 会話のパネルがこの高さ（dp）より低い間（横向きでキーボードが出た時など）は畳む＝流れと入力欄に場所を渡す。 */
    static final int HIDE_BELOW_DP = 300;

    final LinearLayout view;
    private final Context ctx;
    private final Style.Pal p;
    private final Typeface font;
    private final View dot;
    private final TextView pc, urgent;
    private final FitText usage;
    private final TextView note;   // 送った・送れなかった等の一時の知らせ（左の PC 名と中央の使用量の所へ被せる）
    private final View[] noteHides;
    private final GradientDrawable dotBg = new GradientDrawable();
    private final LinearLayout row;
    private final View gap;   // 使用量を下の段へ移した時に、左の PC 名と右の要対応の間を空ける
    private boolean below;

    /**
     * 幅に合わせて「長い字」（担当の名前つき）か「短い字」（名前を外した）かを選ぶ。長いのが入れば長い・入らなければ短い・短いのも入らなければ出さない
     * （切れた数字「Claude 5…」を見せない＝以前の字 150%・縦 360dp の写真の直し）。決める所は core/StatusLine.usageTier（試験あり）。
     * 以前は測る時（onMeasure）だけで決めていた＝親が幅を決めない測り（UNSPECIFIED）の後に、最後の幅で決め直されず長い字が切れて出ることがあった。
     * 今は<b>置いた後の本当の幅</b>（onLayout）でも決め直す（変わる時だけ・次の描きで 1 回）。
     */
    private static final class FitText extends TextView {
        private CharSequence[] cands;   // 長い字から順（入る最初の物を出す）
        private int shown;   // 0＝長い字・1＝短い字・2＝（Antigravity だけ）さらに短い字・最後の番号の次＝出さない
        private final Runnable refit = new Runnable() {
            public void run() {
                fit(getWidth());
            }
        };

        FitText(Context c) {
            super(c);
        }

        void set(CharSequence... cands) {
            java.util.List<CharSequence> keep = new java.util.ArrayList<>();
            if (cands != null) {
                for (CharSequence x : cands) if (x != null) keep.add(x);
            }
            this.cands = keep.toArray(new CharSequence[0]);
            shown = 0;
            setText(this.cands.length == 0 ? "" : this.cands[0]);
            removeCallbacks(refit);
            post(refit);   // 字が替わっても幅は同じ＝再配置（onLayout）が来ないことがある（Antigravity の 4 枠で、前の字の幅で決めたまま切れて出た）ので、替えるたびに今の幅で決め直す
        }

        /** 幅 widthPx（余白を含む）で、どの長さの字を出すか決めて、変わる時だけ字を替える。 */
        private void fit(int widthPx) {
            if (cands == null || cands.length == 0) return;
            int w = widthPx - getPaddingLeft() - getPaddingRight();
            float[] cw = new float[cands.length];
            for (int i = 0; i < cands.length; i++) cw[i] = android.text.Layout.getDesiredWidth(cands[i], getPaint());
            int tier = StatusLine.usageFit(cw, w);
            if (widthPx <= 0 || tier == shown) return;
            shown = tier;
            setText(tier < cands.length ? cands[tier] : "");   // 短い方も入らない（字 150%・縦 360dp）時は出さない（⋯ の使用量のパネルで見られる）
        }

        @Override
        protected void onMeasure(int wSpec, int hSpec) {
            if (View.MeasureSpec.getMode(wSpec) == View.MeasureSpec.EXACTLY) fit(View.MeasureSpec.getSize(wSpec));   // 幅が決まっている測りだけ（UNSPECIFIED の大きな幅で長い字へ戻さない）
            super.onMeasure(wSpec, hSpec);
        }

        @Override
        protected void onLayout(boolean changed, int l, int t, int r, int b) {
            super.onLayout(changed, l, t, r, b);
            removeCallbacks(refit);
            post(refit);   // 置いた後の本当の幅で決め直す（置いている最中に字を替えない）
        }
    }

    StatusBar(Context c, Style.Pal p, Typeface font) {
        this.ctx = c;
        this.p = p;
        this.font = font;
        view = new LinearLayout(c);
        view.setOrientation(LinearLayout.VERTICAL);
        if (p.roles.bevel) {
            view.setBackgroundColor(p.roles.bgPanel);
            View topDark = new View(c);
            topDark.setBackgroundColor(p.roles.bevelLo);
            view.addView(topDark, new LinearLayout.LayoutParams(-1, Math.max(1, dp(1))));
            View topHi = new View(c);
            topHi.setBackgroundColor(p.roles.bevelHi);
            view.addView(topHi, new LinearLayout.LayoutParams(-1, Math.max(1, dp(1))));
        } else {
            View line = new View(c);
            line.setBackgroundColor(p.line);
            view.addView(line, new LinearLayout.LayoutParams(-1, Math.max(1, dp(1))));
        }
        row = new LinearLayout(c);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(dp(MIN_DP));
        gap = new View(c);
        row.setPadding(dp(12), dp(4), dp(12), dp(4));
        view.addView(row, new LinearLayout.LayoutParams(-1, -2));

        LinearLayout pcWell = row;
        View well0 = null;
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            LinearLayout well = new LinearLayout(c);
            well.setOrientation(LinearLayout.HORIZONTAL);
            well.setGravity(Gravity.CENTER_VERTICAL);
            well.setBackground(NewConvSkin.sunkenBox(p.roles, d, p.roles.bgPanel, p.roles.borderSub));
            well.setPadding(dp(4), dp(2), dp(4), dp(2));   // 8→4（レトロは凹みの縁が自分の余白＝使用量のチップを入れる幅を広げる）
            row.addView(well, new LinearLayout.LayoutParams(-2, -2));
            pcWell = well;
            well0 = well;
        }

        dotBg.setShape(GradientDrawable.OVAL);
        dot = new View(c);
        dot.setBackground(dotBg);
        LinearLayout.LayoutParams dl = new LinearLayout.LayoutParams(dp(10), dp(10));
        dl.rightMargin = dp(8);
        pcWell.addView(dot, dl);

        pc = label(p.muted);
        pc.setMaxWidth(Math.round(c.getResources().getDisplayMetrics().widthPixels * 0.34f));
        pcWell.addView(pc, new LinearLayout.LayoutParams(-2, -2));

        usage = new FitText(c);
        usage.setTextSize(Style.T_SMALL);
        usage.setTextColor(p.muted);
        if (font != null) usage.setTypeface(font);
        usage.setMaxLines(1);
        usage.setEllipsize(TextUtils.TruncateAt.END);
        usage.setGravity(Gravity.CENTER);
        usage.setPadding(dp(3), 0, dp(3), 0);   // 8→3（チップが自分の余白を持つ・狭い画面で入る幅を広げる）
        row.addView(usage, new LinearLayout.LayoutParams(0, -2, 1));

        note = label(p.fg);
        note.setVisibility(View.GONE);
        note.setPadding(dp(3), 0, dp(3), 0);
        row.addView(note, row.indexOfChild(usage), new LinearLayout.LayoutParams(0, -2, 1));   // 使用量の前（隠れている間は場所を取らない）
        noteHides = well0 != null ? new View[]{well0, usage} : new View[]{dot, pc, usage};

        urgent = label(p.muted);
        urgent.setGravity(Gravity.END);
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            urgent.setBackground(NewConvSkin.sunkenBox(p.roles, d, p.roles.bgPanel, p.roles.borderSub));
            urgent.setPadding(dp(4), dp(2), dp(4), dp(2));
        }
        row.addView(urgent, new LinearLayout.LayoutParams(-2, -2));
    }

    private int dp(float v) {
        return Math.round(v * ctx.getResources().getDisplayMetrics().density);
    }

    private Runnable usageTap, usageLong;

    /** 使用量の字の長押し（全部の枠の一覧を出す）。null＝無し。同じ物なら触らない。 */
    void setUsageLong(Runnable r) {
        if (r == usageLong) return;
        usageLong = r;
        applyTap();
    }

    /** 下のバーの使用量の番 1 つ分。key は順番に替える番号（core/StatusLine.turnKey）。 */
    static final class Turn {
        final int key, service;
        final String name;
        final List<StatusLine.Part> parts;

        Turn(int key, int service, String name, List<StatusLine.Part> parts) {
            this.key = key;
            this.service = service;
            this.name = name;
            this.parts = parts;
        }
    }

    /**
     * 今の幅で、左の PC 名・右の要対応と、使用量の番を決める（set の前に呼ぶ）。bars＝出したい AI の使用量（担当の順）・first＝Antigravity で先に出す群。
     * 要対応が入らなければ短い字に・使用量の 1 枠が横に並ばなければ下の段へ。
     */
    List<Turn> layout(List<StatusLine.Bar> bars, int first, String pcName, int n) {
        if (!pcName.contentEquals(pc.getText())) pc.setText(pcName);
        int width = view.getWidth() > 0 ? view.getWidth() : ctx.getResources().getDisplayMetrics().widthPixels;
        int inner = width - row.getPaddingLeft() - row.getPaddingRight();
        int dotW = dp(18) + (p.roles.bevel ? dp(8) : 0);
        int pcW = dotW + Math.min(pc.getMaxWidth(), wide(pc, pc.getText()));
        urgent.setTypeface(n > 0 ? Style.bold(ctx) : (font != null ? font : Typeface.DEFAULT));
        String u = StatusLine.urgentText(n);
        if (pcW + wide(urgent, u) + urgent.getPaddingLeft() + urgent.getPaddingRight() > inner) u = Msg.t("status.urgent_short", "urgent", n > 99 ? "99+" : String.valueOf(n));
        if (!u.contentEquals(urgent.getText())) urgent.setText(u);
        urgent.setContentDescription(StatusLine.urgentText(n));
        int pad = usage.getPaddingLeft() + usage.getPaddingRight();
        int beside = inner - pcW - wide(urgent, u) - urgent.getPaddingLeft() - urgent.getPaddingRight() - pad;
        int widest = 0;
        for (StatusLine.Bar b : bars) {
            for (StatusLine.Part x : b.parts) widest = Math.max(widest, narrowest(b, java.util.Collections.singletonList(x)));
        }
        place(widest > beside);
        final int avail = (below ? inner - pad : beside) - (numbered ? wide(usage, " 9/9") : 0);
        List<Turn> out = new java.util.ArrayList<>();
        for (final StatusLine.Bar b : bars) {
            List<List<StatusLine.Part>> t = StatusLine.turns(b.parts, first, new StatusLine.Fits() {
                public boolean fits(List<StatusLine.Part> parts) {
                    return narrowest(b, parts) <= avail;
                }
            });
            for (int i = 0; i < t.size(); i++) out.add(new Turn(StatusLine.turnKey(b.service, i), b.service, b.name, t.get(i)));
        }
        return out;
    }

    private boolean numbered;
    private String index;   // 「1/2」（時間で替えない時に、ほかの番があると分かる印・null＝出さない）

    /** layout の前に numbered（番号の分の幅を残す）・set の前に番号（index）を渡す。 */
    void setNumbered(boolean on) {
        numbered = on;
    }

    void setIndex(String s) {
        if (s == null ? index == null : s.equals(index)) return;
        index = s;
        usageSig = null;   // 次の set で描き直す
    }

    private static int wide(TextView v, CharSequence s) {
        return (int) Math.ceil(android.text.Layout.getDesiredWidth(s, v.getPaint()));
    }

    /** その枠の並びを、アイコン付きの一番詰めたチップで出した時の幅。 */
    private int narrowest(StatusLine.Bar b, List<StatusLine.Part> parts) {
        String key = io.github.kobaaiapps.waai.core.AgentMark.usageKey(b.service);
        return wide(usage, usageText(key, b.name, parts, true, true, true));
    }

    /** 使用量を下の段へ移す・戻す。 */
    private void place(boolean down) {
        if (down == below) return;
        below = down;
        ((android.view.ViewGroup) usage.getParent()).removeView(usage);
        if (down) {
            row.addView(gap, row.indexOfChild(urgent), new LinearLayout.LayoutParams(0, 1, 1));
            usage.setPadding(dp(12), 0, dp(12), dp(4));
            view.addView(usage, new LinearLayout.LayoutParams(-1, -2));
        } else {
            row.removeView(gap);
            usage.setPadding(dp(3), 0, dp(3), 0);
            row.addView(usage, row.indexOfChild(urgent), new LinearLayout.LayoutParams(0, -2, 1));
        }
    }

    /** 使用量の字のタップ（次の番へ）。null＝押せない（今まで通り情報だけ）。同じ物なら触らない（毎秒呼ばれる）。 */
    void setUsageTap(final Runnable r) {
        if (r == usageTap) return;
        usageTap = r;
        applyTap();
    }

    private final Runnable noteOff = new Runnable() {
        public void run() {
            clearNote();
        }
    };

    /** 一時の知らせ（成功＝ふつうの字・失敗＝赤の太字）。PC 名と使用量の所へ被せて ms の間出し、押すと onTap（全文を見せる）。長い字は「…」。 */
    void showNote(String s, boolean ok, long ms, final Runnable onTap) {
        note.setText(s);
        note.setTextColor(ok ? p.fg : p.hotText);
        note.setTypeface(ok ? (font != null ? font : Typeface.DEFAULT) : Style.bold(ctx));
        note.setContentDescription(s);
        note.setOnClickListener(onTap == null ? null : new View.OnClickListener() {
            public void onClick(View v) {
                onTap.run();
            }
        });
        for (View v : noteHides) v.setVisibility(View.GONE);   // 場所も空ける（知らせが左から中央まで使える）
        note.setVisibility(View.VISIBLE);
        view.removeCallbacks(noteOff);
        view.postDelayed(noteOff, ms);
    }

    /** 一時の知らせを消して PC 名と使用量を戻す。 */
    void clearNote() {
        view.removeCallbacks(noteOff);
        if (note.getVisibility() != View.VISIBLE) return;
        note.setVisibility(View.GONE);
        note.setOnClickListener(null);
        for (View v : noteHides) v.setVisibility(View.VISIBLE);
    }

    /** 知らせを出している間か。 */
    boolean noteShown() {
        return note.getVisibility() == View.VISIBLE;
    }

    /** 出している知らせの字（無ければ空）。 */
    CharSequence noteText() {
        return noteShown() ? note.getText() : "";
    }

    private TextView label(int color) {
        TextView t = new TextView(ctx);
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(color);
        if (font != null) t.setTypeface(font);
        t.setMaxLines(1);
        t.setEllipsize(TextUtils.TruncateAt.END);
        return t;
    }

    private int levelColor(int level) {
        return level >= 2 ? p.hotText : p.muted;   // 90% 超えの赤だけ（70% の強め字は以前の色へ戻した）
    }

    private String markKey, markName;
    private Runnable markTap;

    /**
     * 使用量の AI の名前をアイコンに（key が null なら今まで通り字の名前）。押すと名前（tap）＝一覧の間は押すと次の AI なので長押しで名前。
     * 毎秒呼ばれる＝鍵が同じ間は tap を差し替えない。
     */
    void setMark(String key, String name, Runnable tap) {
        if (key == null ? markKey == null : key.equals(markKey)) return;
        markKey = key;
        markName = name;
        markTap = tap;
        usageSig = null;   // 次の set で描き直す
        applyTap();
    }

    private void applyTap() {
        final Runnable click = usageTap != null ? usageTap : markTap;
        if (click == null) {
            usage.setOnClickListener(null);
            usage.setClickable(false);
        } else {
            usage.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    click.run();
                }
            });
        }
        final Runnable name = usageLong != null ? usageLong : markTap;
        if (name == null) {
            usage.setOnLongClickListener(null);
            usage.setLongClickable(false);
        } else {
            usage.setOnLongClickListener(new View.OnLongClickListener() {
                public boolean onLongClick(View v) {
                    name.run();
                    return true;
                }
            });
        }
    }

    /** 使用量の頭（アイコン 1 つ分の字・アイコンが無い AI は名前の字）。大きさは字の高さに合わせる（16〜20dp）。 */
    private CharSequence head(String markKey, String name) {
        if (markKey == null) return name;
        int size = Math.round(Math.max(dpf(16), Math.min(dpf(20), usage.getTextSize())));
        SpannableStringBuilder s = new SpannableStringBuilder("\uFFFC");
        s.setSpan(new ImageSpan(new AgentIcon(ctx, markKey, size, p.muted, false), DynamicDrawableSpan.ALIGN_CENTER), 0, 1,
                Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        return s;
    }

    /**
     * 使用量の字（「Claude 5時間 42% 週 71%」）。各枠は小さなチップで、背景いっぱいに割合ぶん左から薄く塗る（{@link ChipSpan}・決めは core の UsageBar）。
     * withName＝担当の名前（markKey があればアイコン）を頭に付ける。compact＝狭い画面用の短い言い方（5h・Wk・外の枠の前は ｜）。
     * tight＝狭い画面用の詰めたチップ（左右 2dp・最小幅なし・間は 2dp）。
     */
    private CharSequence usageText(String markKey, String name, List<StatusLine.Part> parts, boolean withName, boolean compact, boolean tight) {
        SpannableStringBuilder s = new SpannableStringBuilder();
        if (withName) s.append(head(markKey, name)).append(' ');
        for (int i = 0; i < parts.size(); i++) {
            StatusLine.Part x = parts.get(i);
            if (i > 0) s.append(compact && x.group != parts.get(i - 1).group ? " ｜ " : tight ? "" : " ");   // 詰める時の間は ChipSpan の右の余白（2dp）
            int a = s.length();
            s.append('\uFFFC');   // チップ 1 つ分（字は ChipSpan が描く）
            s.setSpan(new ChipSpan(compact ? StatusLine.compactName(x.name) : x.name, x, p, dpf(1), tight), a, s.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
        return s;
    }

    /** 使用量の字の飾りなしの形（変わったかの比べ・読み上げ用）。 */
    private static String usagePlain(String name, List<StatusLine.Part> parts) {
        StringBuilder s = new StringBuilder(name).append(' ');
        for (int i = 0; i < parts.size(); i++) {
            StatusLine.Part x = parts.get(i);
            if (i > 0) s.append(Msg.t("common.dot_sep"));
            s.append(x.full).append(' ').append(x.pct);   // 読み上げはモデル名つきの枠も期間つき（字は name）
        }
        return s.toString();
    }

    /** 塗りの無い 1 行の字（一番狭い時の最後の手・名前は付けるなら頭に）。「週 63%・週 Fable 4%」。 */
    private static CharSequence usagePlainCompact(CharSequence name, List<StatusLine.Part> parts) {
        SpannableStringBuilder s = new SpannableStringBuilder();
        if (name != null) s.append(name).append(' ');
        for (int i = 0; i < parts.size(); i++) {
            StatusLine.Part x = parts.get(i);
            if (i > 0) s.append(x.group != parts.get(i - 1).group ? "｜" : Msg.t("usage.sep"));
            s.append(StatusLine.compactName(x.name)).append(' ').append(x.pct);
        }
        return s;
    }

    private float dpf(float v) {
        return v * ctx.getResources().getDisplayMetrics().density;
    }

    /**
     * 使用量の 1 枠のチップ（「週 61%」）。背景いっぱいに、割合ぶん左から薄く塗る。
     * 全幅の地（bgPanel＋borderSub の細い枠）の上に、段の色（強め／80% 以上は注意／95% 以上は上限間近）を薄く混ぜた塗り・塗りの右端に細い線。
     * 0% は塗らない・0% 超は最小 3dp。形はスキンで変える（和紙＝角 7dp・フラット暖色＝角 5dp・レトロ＝角なしの凹みの溝）。
     * 数字は等幅にしない（最小幅で揺れを抑える）。決めは core の UsageBar（試験あり）。
     */
    private static final class ChipSpan extends ReplacementSpan {
        private final String label;
        private final StatusLine.Part part;
        private final Style.Pal pal;
        private final float density, padX, minW, gap;

        ChipSpan(String name, StatusLine.Part part, Style.Pal pal, float density, boolean tight) {
            this.label = name + " " + part.pct;
            this.part = part;
            this.pal = pal;
            this.density = density;
            this.padX = (tight ? (pal.roles.bevel ? 3 : 2) : 5) * density;   // 狭い画面向け: 左右 5dp（入らない時は 2dp・レトロは凹みの縁ぶん 3dp）
            this.minW = (tight ? 0 : 52) * density;  // バーが潰れない最小の幅（詰める時は字の幅のまま）
            this.gap = (tight ? 2 : 0) * density;    // 詰める時の右の余白（間の空白の字の代わり）
        }

        private Paint textPaint(Paint base) {
            return new Paint(base);   // 等幅数字は使わない（最小幅で揺れを抑える・PC 版と同じ）
        }

        private float width(Paint base) {
            return Math.max(minW, textPaint(base).measureText(label) + padX * 2);
        }

        @Override
        public int getSize(Paint paint, CharSequence text, int start, int end, Paint.FontMetricsInt fm) {
            if (fm != null) {   // チップの上下に 2dp ずつ余白（字が枠に張り付かない・行の高さがその分だけ広がる）
                int pad = Math.round(2 * density);
                Paint.FontMetricsInt own = paint.getFontMetricsInt();
                fm.ascent = own.ascent - pad;
                fm.top = own.top - pad;
                fm.descent = own.descent + pad;
                fm.bottom = own.bottom + pad;
            }
            return Math.round(width(paint) + gap);
        }

        @Override
        public void draw(Canvas c, CharSequence text, int start, int end, float x, int top, int y, int bottom, Paint paint) {
            SkinTable.Roles r = pal.roles;
            int step = UsageBar.step(part.value);
            float w = width(paint);
            float inset = density;
            RectF box = new RectF(x, top + inset * 0.5f, x + w, bottom - inset * 0.5f);
            Paint f = new Paint(Paint.ANTI_ALIAS_FLAG);
            float one = Math.max(1f, inset);
            float rad = UsageBar.radiusDp(r) * inset;
            RectF in;
            c.save();
            if (r.bevel) {   // レトロ: 凹みの溝（左上が暗く・右下が明るい 2 本線）の中を単色で塗る
                f.setColor(r.bevelHi);
                c.drawRect(box, f);
                f.setColor(r.bevelLo);
                c.drawRect(box.left, box.top, box.right - one * 2, box.top + one * 2, f);
                c.drawRect(box.left, box.top, box.left + one * 2, box.bottom - one * 2, f);
                in = new RectF(box.left + one * 2, box.top + one * 2, box.right - one * 2, box.bottom - one * 2);
                f.setColor(UsageBar.base(r));
                c.drawRect(in, f);
            } else {
                f.setColor(UsageBar.borderColor(r, step));
                c.drawRoundRect(box, rad, rad, f);
                float b = step == UsageBar.FAIL ? one * 1.5f : one;
                in = new RectF(box.left + b, box.top + b, box.right - b, box.bottom - b);
                f.setColor(UsageBar.base(r));
                Path clip = new Path();
                clip.addRoundRect(in, Math.max(0f, rad - b), Math.max(0f, rad - b), Path.Direction.CW);
                c.clipPath(clip);
                c.drawRect(in, f);
            }
            int fillW = UsageBar.fillPx(part.value, Math.round(in.width()), Math.round(inset * UsageBar.MIN_FILL_DP));
            if (fillW > 0) {
                f.setColor(UsageBar.fillColor(r, step));
                c.drawRect(in.left, in.top, in.left + fillW, in.bottom, f);
                if (fillW < Math.round(in.width())) {   // 右端の細い線（今の位置が一目で分かる）
                    f.setColor(UsageBar.edgeColor(r, step));
                    c.drawRect(in.left + fillW - one, in.top, in.left + fillW, in.bottom, f);
                }
            }
            if (r.bevel && step == UsageBar.FAIL) {   // レトロも上限間近は赤枠（ほかのスキン・PC 版と同じ）
                f.setStyle(Paint.Style.STROKE);
                f.setStrokeWidth(one);
                f.setColor(UsageBar.borderColor(r, step));
                c.drawRect(in.left + one * 0.5f, in.top + one * 0.5f, in.right - one * 0.5f, in.bottom - one * 0.5f, f);
            }
            c.restore();
            Paint t = textPaint(paint);
            t.setColor(UsageBar.textColor(r));   // 段に関わらず本文の色（段は塗りと枠線で見せる・PC 版と同じ）
            c.drawText(label, x + (w - t.measureText(label)) / 2f, y, t);
        }
    }

    /**
     * 描き直す。pcName＝今の PC の短い名前・parts＝使用量の枠（無ければ空＝何も出さない）・service＝その担当の名前・n＝要対応の数。
     * 字が変わらなければ触らない（毎秒呼ばれる）。
     */
    void set(StatusLine.Link link, String pcName, String serviceName, List<StatusLine.Part> parts, boolean dash, int n) {
        int color = link == StatusLine.Link.UP ? p.good : link == StatusLine.Link.SEEK ? p.warn : p.hot;
        if (dotBg.getColor() == null || dotBg.getColor().getDefaultColor() != color) {
            dotBg.setColor(color);
            dot.invalidate();
        }
        String u = StatusLine.urgentText(n);   // 字は layout が入れた（入らなければ短い）・読み上げは長い方
        urgent.setTextColor(n > 0 ? p.fg : p.muted);   // 強め（朱）でなく以前のふつうの字（1 以上は太字）
        // 開いている会話の担当の数が来ていない時は、別の担当の数は出さない。
        // 前は「Codex —」＝意味が分からない。来ていない訳（まだ・サーバーが言えない）は分からないので、使用量の所は何も出さない（dash は読み上げだけ）
        boolean showDash = parts.isEmpty() && dash && !serviceName.isEmpty();
        String sig = parts.isEmpty() ? "" : usagePlain(serviceName, parts);
        if (!sig.equals(usageSig)) {
            usageSig = sig;
            if (parts.isEmpty()) {
                usage.set();
                usage.setText("");
            } else {
                List<StatusLine.Plan> plans = StatusLine.usagePlans(markKey != null);
                CharSequence[] cands = new CharSequence[plans.size()];
                for (int i = 0; i < plans.size(); i++) {
                    StatusLine.Plan pl = plans.get(i);
                    cands[i] = pl.chips
                            ? usageText(markKey, serviceName, parts, pl.withName, pl.compact, pl.tight)
                            : usagePlainCompact(pl.withName ? head(markKey, serviceName) : null, parts);
                    if (index != null) cands[i] = new SpannableStringBuilder(cands[i]).append(' ').append(index);
                }
                usage.set(cands);
            }
            usage.setContentDescription(parts.isEmpty() ? null : usagePlain(markName != null ? markName : serviceName, parts));
        }
        String uw = showDash ? Msg.t("usage.sep") + Msg.t("usage.unknown", "ai", serviceName) : parts.isEmpty() ? "" : Msg.t("usage.sep") + Msg.t("sb.usage", "u", usagePlain(markName != null ? markName : serviceName, parts));
        view.setContentDescription(pcName + " " + StatusLine.linkWord(link) + uw + Msg.t("usage.sep") + u);
    }

    private String usageSig = "";   // null＝アイコンが替わった（次の set で描き直す）
}
