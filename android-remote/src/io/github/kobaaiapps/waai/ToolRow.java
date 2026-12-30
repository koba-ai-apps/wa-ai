package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.text.SpannableStringBuilder;
import android.text.Spanned;
import android.text.TextUtils;
import android.text.style.ForegroundColorSpan;
import android.text.style.StyleSpan;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.ToolKind;
import io.github.kobaaiapps.waai.core.ToolRun;

/**
 * 会話の流れの「道具の行」（RemoteActivity.convRowBody が呼ぶ）。段 C の後半。
 * 手本は PC 版の ui/tools.rs（動詞＝道具の名前・対象・絵文字は付けない・「変更 N 件」・実行中の印）。
 * <b>字の色は今のまま（新しく足さない・種類で色分けしない）</b>。名前は太字・説明は今までの補足の字の色。
 * <b>サーバーは道具の結果・失敗・実行中を送ってこない</b>ので（pc-remote の conv_tool は名前と説明だけ）:
 * <ul>
 * <li>道具の種類（読む／書く・直す／命令を打つ／その他）は、色でなく<b>読み上げの言葉</b>と「変更 N 件」の数え方に使う。成功・失敗の印は付けない。</li>
 * <li>実行中の印は、AI が動いている間の<b>最後の道具</b>に「実行中…」（太字・PC 版と同じ字・推測の断りは読み上げだけ）。</li>
 * <li>「変更 N 件」は、書く・直す道具が触れたファイルの数（束の行の右）。ファイル名が来ていない道具は数えない。</li>
 * </ul>
 * 束（続いた道具）は 1 行に畳み（押すと開く・押せる所は 48dp 以上）、1 つだけの道具は 1 行（押せない）。Edit・Write の差分は以前のまま下に出す。
 * <p>: 束の見出しは種類ごとの文（「ファイルを 3 件読み、1 件を編集しました」・✓ は以前に外した・動いている間は進行形＋後ろに薄く最後の呼び出し「実行中: npm test」・畳んだ見出しは 1 行）、
 * 開いた中と 1 つだけの行は「動詞  対象」（1 つだけの命令は命令そのもの）。文と動詞は core/ToolRun（Orca の決まりを訳した純粋な関数）が決め、ここは描くだけ。
 */
final class ToolRow {
    private ToolRow() {
    }

    /** 道具の行を作る。open＝束が開いているか・runningSeq＝実行中に見える道具の塊の番（無ければ -1）・onToggle＝束を押した時（束だけ）。 */
    static View build(Context c, Style.Pal p, Typeface font, Conv.Row r, boolean open, long runningSeq, View.OnClickListener onToggle) {
        final List<Conv.Block> tools = r.tools;
        final List<ToolRun.Call> calls = ToolRun.calls(tools);
        boolean many = tools.size() > 1;
        SpannableStringBuilder s = new SpannableStringBuilder();
        StringBuilder say = new StringBuilder();
        if (!many) {
            Conv.Block b = tools.get(0);
            ToolRun.Call call = calls.get(0);
            String v = ToolRun.loneVerb(call);
            line(s, v, call.target);
            say.append(v.isEmpty() ? Msg.t("trow.cmd", "t", call.target) : ToolRun.line(call));
            if (b.seq == runningSeq) {
                running(s, p);
                say.append(Msg.t("usage.sep")).append(ToolKind.RUNNING_NOTE());
            }
        } else {
            boolean run = false;
            for (Conv.Block b : tools) if (b.seq == runningSeq) run = true;
            s.append(open ? "▾ " : "▸ ");
            s.append(ToolRun.heading(calls, run));
            int n = ToolKind.changedFiles(tools);
            if (n > 0) {
                s.append("  ");
                int a = s.length();
                s.append(ToolKind.changeText(n));
                s.setSpan(new StyleSpan(Typeface.BOLD), a, s.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
            }
            // 開いている間は、動いている最後の行に「実行中…」。畳んだ見出しは 1 行で切る＝最後の呼び出しは後ろに薄い色で
            if (run && !open) {
                s.append("  ");
                int a = s.length();
                s.append(ToolRun.latest(calls));
                s.setSpan(new ForegroundColorSpan(p.faint), a, s.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
            }
            if (open) {
                for (int i = 0; i < tools.size(); i++) {
                    s.append("\n　");
                    ToolRun.Call call = calls.get(i);
                    line(s, ToolRun.verb(call.name), call.target);
                    if (tools.get(i).seq == runningSeq) running(s, p);
                }
            }
            say.append(ToolRun.sentence(calls, run));
            if (run) say.append(Msg.t("usage.sep")).append(ToolRun.latest(calls));
            else say.append(Msg.t("trow.done"));
            if (n > 0) say.append(Msg.t("usage.sep")).append(ToolKind.changeText(n));
            if (run) say.append(Msg.t("usage.sep")).append(ToolKind.RUNNING_NOTE());
            say.append(Msg.t(open ? "trow.open" : "ask.tap_open"));
        }
        TextView t = new TextView(c);
        t.setText(s);
        t.setTextSize(Style.T_SMALL);
        t.setTextColor(p.muted);
        if (font != null) t.setTypeface(font);
        if (Style.LEADING != 1f) t.setLineSpacing(0, Style.LEADING);
        t.setPadding(dp(c, 4), dp(c, 2), dp(c, 4), dp(c, 2));
        t.setContentDescription(say.toString());
        if (!many) {
            t.setMaxLines(2);
            t.setEllipsize(TextUtils.TruncateAt.END);
        } else {
            t.setMinHeight(dp(c, 48));   // 押せる所は 48dp 以上
            t.setGravity(Gravity.CENTER_VERTICAL);
            t.setOnClickListener(onToggle);
            if (!open) {   // 畳んだ束は 1 行（動いている間に字が伸びても高さが跳ねない・全文は読み上げと開いた中）
                t.setMaxLines(1);
                t.setEllipsize(TextUtils.TruncateAt.END);
            }
        }
        // Edit・Write の差分は、1 件ならそのまま・束なら開いた時に、道具の行の下へ色つきで（＋緑・－赤・前後は沈めた字）
        LinearLayout box = null;
        for (Conv.Block b : tools) {
            if (b.diff().isEmpty() || (many && !open)) continue;
            if (box == null) {
                box = new LinearLayout(c);
                box.setOrientation(LinearLayout.VERTICAL);
                box.addView(t);
            }
            box.addView(diff(c, p, b));
        }
        View out = box != null ? box : t;
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            if (box != null) {
                box.setBackground(NewConvSkin.retroCard(p.roles, d));
                box.setPadding(dp(c, 10), dp(c, 6), dp(c, 10), dp(c, 6));
                t.setPadding(0, dp(c, 2), 0, dp(c, 2));
            } else {
                t.setBackground(NewConvSkin.retroCard(p.roles, d));
                t.setPadding(dp(c, 10), dp(c, 6), dp(c, 10), dp(c, 6));
            }
        }
        return out;
    }

    /** 「動詞  対象」（動詞は太字・対象はふつうの補足の字・字の色は今のまま）。動詞が空なら対象だけ（1 つだけの命令）。 */
    private static void line(SpannableStringBuilder s, String verb, String target) {
        if (!verb.isEmpty()) {
            int a = s.length();
            s.append(verb);
            s.setSpan(new StyleSpan(Typeface.BOLD), a, s.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
        if (!target.isEmpty()) s.append(verb.isEmpty() ? "" : "  ").append(target);
    }

    /** 実行中…（推測の断りは読み上げだけ）。 */
    private static void running(SpannableStringBuilder s, Style.Pal p) {
        s.append("  ");
        int a = s.length();
        s.append(ToolKind.RUNNING());
        s.setSpan(new StyleSpan(Typeface.BOLD), a, s.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
    }

    /** 差分の色つきの枠（等幅・＋は緑・－は赤・前後と ⋯ は沈めた字）。枠なし（面の色だけ）。 */
    private static View diff(Context c, Style.Pal p, Conv.Block b) {
        LinearLayout box = new LinearLayout(c);
        box.setOrientation(LinearLayout.VERTICAL);
        if (p.roles.bevel) {
            float d = c.getResources().getDisplayMetrics().density;
            box.setBackground(NewConvSkin.sunkenBox(p.roles, d, p.roles.bgInput, p.roles.borderSub));
        } else {
            GradientDrawable g = new GradientDrawable();
            g.setColor(p.panel);
            g.setCornerRadius(dp(c, p.radius));   // 角はスキンの役割から
            g.setStroke(dp(c, Style.STROKE), p.panel);
            box.setBackground(g);
        }
        box.setPadding(dp(c, 8), dp(c, 4), dp(c, 8), dp(c, 4));
        for (String ln : b.diff()) {
            char ch = ln.charAt(0);
            TextView t = new TextView(c);
            t.setText(ln);
            t.setTextSize(Style.code(Style.B_SMALL));   // （D1）
            t.setTextColor(ch == '+' ? p.goodText : ch == '-' ? p.hotText : p.muted);
            t.setTypeface(Typeface.MONOSPACE);
            t.setTextIsSelectable(true);
            box.addView(t);
        }
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(c, 2);
        lp.bottomMargin = dp(c, 4);
        box.setLayoutParams(lp);
        return box;
    }

    private static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }
}
