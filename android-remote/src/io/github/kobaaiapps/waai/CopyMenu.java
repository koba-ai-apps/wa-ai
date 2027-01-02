package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.app.Dialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.graphics.Typeface;
import android.view.ActionMode;
import android.view.Gravity;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.util.ArrayList;
import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.CopyText;

/**
 * 会話の流れの行を長押しした時のメニュー（Claude のアプリ・Orca と同じ形）。
 * <ul>
 * <li>「コピー」＝文 1 つ全部（元の Markdown のまま・畳んでいても全文）／ツールの行は対象と差分（core/CopyText）。</li>
 * <li>「テキストを選択」＝その文だけを全画面に出し、長押しとつまみで一部を選んでコピーできる（流れの描き直しで選びが消えない）。</li>
 * <li>「コードをコピー」＝長押ししたコードの枠の中身（枠の外で長押しした時は、枠が 1 つだけの返事なら その枠）。</li>
 * <li>写したら下に「コピーしました」を少しの間出す。</li>
 * </ul>
 * 会話の本文（AI の返事・自分の吹き出し・知らせ・コードの枠）は {@code setTextIsSelectable(true)} のままにして
 * Android 標準の長押し選択（つまみドラッグ・部分コピー）を使えるようにし、ActionMode の帯に「全部コピー」「コードをコピー」「転送」を足す。
 * ツールの行・束の見出し・字の無い所は今までどおり長押しメニュー（{@link #show}）。
 */
final class CopyMenu {
    private CopyMenu() {
    }

    interface Host {
        Context ctx();

        Style.Pal pal();

        Typeface font();

        int dp(float v);

        /** 最後に指を置いた所（画面の座標・メニューを出す所）。 */
        float downX();

        float downY();

        /** 短い知らせ（「コピーしました」）。 */
        void note(String s);

        void touched();

        /** 会話の転送が使える（サーバーが xfwd を言い、見ている会話がある）。 */
        boolean fwdOk();

        /** text を別の会話へ転送する（送り先を選ばせる）。anchor＝選ぶ画面を出す足場・sent＝送れたら呼ぶ（無ければ null）。 */
        void forward(String text, View anchor, Runnable sent);

        /** 字を選んでいる間（ActionMode が開いている間）は true・終わったら false。流れの描き直しを保留する。 */
        void selecting(boolean on);
    }

    /** コードの枠の字の印（RemoteActivity.renderBlocks が付ける・本文の中で何番目の枠か）。 */
    static final class CodeTag {
        final int index;

        CodeTag(int index) {
            this.index = index;
        }
    }

    private static final int ID_COPY_ALL = 0x54410001;
    private static final int ID_COPY_CODE = 0x54410002;
    private static final int ID_FORWARD = 0x54410003;

    private static Dialog dlg;   // 開いている「テキストを選択」（回転・終了で漏らさないよう dismiss で閉じる）
    /** 開いている ActionMode とその Host（別の字へ移る時に新旧が重なっても選び中を保つ）。 */
    private static final List<ActionMode> activeModes = new ArrayList<>();
    private static final List<TextView> activeViews = new ArrayList<>();   // activeModes と同じ並び（選んでいる字）
    private static Host activeHost;

    /** まだ字を選んでいるか（開いた帯の字が画面に付いていて、選んだ範囲がある）。 */
    static boolean live() {
        for (TextView tv : activeViews) {
            if (tv != null && tv.isAttachedToWindow() && tv.hasSelection()) return true;
        }
        return false;
    }

    /**
     * 行の見た目（target）にコピーの操作を付ける。
     * ツールの行（r.tools != null）は字の選択を外して長押しをメニューに一本化。
     * 本文の行（r.tools == null）は選べる TextView（AI の返事・吹き出し・知らせ・コードの枠）を
     * そのまま Android 標準の字の選びにし、ActionMode に「全部コピー」「コードをコピー」「転送」を足す。
     * 押せる部品（「続きを開く」等）と字の無い所は今までどおり長押しメニュー。
     */
    static void arm(final Host h, final View target, final Conv.Row r) {
        View.OnLongClickListener l = new View.OnLongClickListener() {
            public boolean onLongClick(View v) {
                show(h, target, r);
                return true;
            }
        };
        if (r.tools != null) {
            walkTool(target, l);
            target.setOnLongClickListener(l);
            return;
        }
        walkBody(h, target, target, r, l);
        if (!(target instanceof TextView && ((TextView) target).isTextSelectable())) {
            target.setOnLongClickListener(l);
        }
    }

    /** ツールの行用: 中の字は選択を外し、押せる所（束の見出し）にも同じ長押しメニューを付ける。 */
    private static void walkTool(View v, View.OnLongClickListener l) {
        if (v instanceof TextView && ((TextView) v).isTextSelectable()) ((TextView) v).setTextIsSelectable(false);   // 押せなくなる＝指は下の行へ通る
        if (v.isClickable()) v.setOnLongClickListener(l);
        if (v instanceof ViewGroup) {
            ViewGroup g = (ViewGroup) v;
            for (int i = 0; i < g.getChildCount(); i++) walkTool(g.getChildAt(i), l);
        }
    }

    /** 本文の行用。すでに選択できる TextView には ActionMode を付け、それ以外の押せる部品（「続きを開く」等）には長押しメニューを残す。 */
    private static void walkBody(Host h, View target, View v, Conv.Row r, View.OnLongClickListener l) {
        if (v instanceof TextView && ((TextView) v).isTextSelectable()) {
            armSelection(h, target, (TextView) v, r);
            return;
        }
        if (v.isClickable()) v.setOnLongClickListener(l);
        if (v instanceof ViewGroup) {
            ViewGroup g = (ViewGroup) v;
            for (int i = 0; i < g.getChildCount(); i++) walkBody(h, target, g.getChildAt(i), r, l);
        }
    }

    /** 書きかけ（cvCli）・仮の吹き出し（cvEcho）など、行のメニューを持たない選べる TextView の選択中も検知して描き直しを待たせる。 */
    static void trackSelection(final Host h, View v) {
        if (v instanceof TextView && ((TextView) v).isTextSelectable()) {
            final TextView tv = (TextView) v;
            tv.setCustomSelectionActionModeCallback(new ActionMode.Callback() {
                public boolean onCreateActionMode(ActionMode mode, Menu menu) {
                    h.touched();
                    dismissPopupOnly();
                    modeStarted(h, mode, tv);
                    return true;
                }

                public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
                    return false;
                }

                public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
                    return false;
                }

                public void onDestroyActionMode(ActionMode mode) {
                    modeEnded(h, mode);
                }
            });
            return;
        }
        if (v instanceof ViewGroup) {
            ViewGroup g = (ViewGroup) v;
            for (int i = 0; i < g.getChildCount(); i++) trackSelection(h, g.getChildAt(i));
        }
    }

    /** 本文の TextView に Android 標準の字の選びの帯（ActionMode）の項目（「全部コピー」「コードをコピー」「転送」）を足す。 */
    private static void armSelection(final Host h, final View target, final TextView tv, final Conv.Row r) {
        tv.setCustomSelectionActionModeCallback(new ActionMode.Callback() {
            private String allText;
            private String codeText;

            public boolean onCreateActionMode(ActionMode mode, Menu menu) {
                h.touched();
                dismissPopupOnly();
                modeStarted(h, mode, tv);
                allText = r.block != null ? CopyText.message(r.block.text) : "";
                if (!allText.isEmpty()) {
                    MenuItem mi = menu.add(Menu.NONE, ID_COPY_ALL, 10, Msg.t("copy.copy_all"));
                    mi.setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM);
                }
                codeText = null;
                if (r.block != null) {
                    List<String> codes = CopyText.codes(r.block.text);
                    int at = tv.getTag() instanceof CodeTag ? ((CodeTag) tv.getTag()).index : codeAt(target, h.downX(), h.downY());
                    if (at < 0 && codes.size() == 1) at = 0;
                    if (at >= 0 && at < codes.size() && !codes.get(at).isEmpty()) {
                        codeText = codes.get(at);
                        MenuItem mi = menu.add(Menu.NONE, ID_COPY_CODE, 11, Msg.t("md.copy_code"));
                        mi.setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM);
                    }
                }
                if (r.block != null && r.block.kind != 'n' && h.fwdOk() && !allText.isEmpty()) {
                    MenuItem mi = menu.add(Menu.NONE, ID_FORWARD, 12, Msg.t("fwd.forward"));
                    mi.setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM);
                }
                return true;
            }

            public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
                return false;
            }

            public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
                int id = item.getItemId();
                if (id == ID_COPY_ALL && allText != null && !allText.isEmpty()) {
                    h.touched();
                    copy(h, allText);
                    mode.finish();
                    return true;
                }
                if (id == ID_COPY_CODE && codeText != null && !codeText.isEmpty()) {
                    h.touched();
                    copy(h, codeText);
                    mode.finish();
                    return true;
                }
                if (id == ID_FORWARD) {
                    h.touched();
                    String part = selectedOrAll(tv, allText);
                    mode.finish();
                    if (part != null && !part.isEmpty()) h.forward(part, tv, null);
                    return true;
                }
                return false;
            }

            public void onDestroyActionMode(ActionMode mode) {
                modeEnded(h, mode);
            }
        });
    }

    private static void modeStarted(Host h, ActionMode mode, TextView tv) {
        activeHost = h;
        if (!activeModes.contains(mode)) {
            activeModes.add(mode);
            activeViews.add(tv);
        }
        h.selecting(true);
    }

    private static void modeEnded(Host h, ActionMode mode) {
        int i = activeModes.indexOf(mode);
        if (i < 0) return;
        activeModes.remove(i);
        activeViews.remove(i);
        if (activeModes.isEmpty()) {
            activeHost = null;
            h.selecting(false);
        }
    }

    /** 選んでいる範囲の字（選んでいなければ fallback）。 */
    private static String selectedOrAll(TextView tv, String fallback) {
        CharSequence cs = tv.getText();
        int a = tv.getSelectionStart(), b = tv.getSelectionEnd();
        if (cs != null && a >= 0 && b >= 0 && a != b) {
            int lo = Math.min(a, b), hi = Math.min(Math.max(a, b), cs.length());
            if (lo < hi) return cs.subSequence(lo, hi).toString();
        }
        return fallback;
    }

    /** 指を置いた所にあるコードの枠の番号（無ければ -1）。 */
    private static int codeAt(View v, float x, float y) {
        if (v.getVisibility() != View.VISIBLE) return -1;
        if (v.getTag() instanceof CodeTag) {
            int[] at = new int[2];
            v.getLocationOnScreen(at);
            if (x >= at[0] && x < at[0] + v.getWidth() && y >= at[1] && y < at[1] + v.getHeight()) return ((CodeTag) v.getTag()).index;
        }
        if (v instanceof ViewGroup) {
            ViewGroup g = (ViewGroup) v;
            for (int i = 0; i < g.getChildCount(); i++) {
                int k = codeAt(g.getChildAt(i), x, y);
                if (k >= 0) return k;
            }
        }
        return -1;
    }

    /** 長押しのメニュー（指を置いた所の上・入らなければ下）。 */
    static void show(final Host h, View target, Conv.Row r) {
        h.touched();
        dismiss();
        final String all = r.tools != null ? CopyText.tools(r.tools) : CopyText.message(r.block.text);
        if (all.isEmpty()) return;
        List<ConvHeader.Entry> items = new ArrayList<>();
        items.add(new ConvHeader.Entry(Msg.t("input.copy"), false, new Runnable() {
            public void run() {
                copy(h, all);
            }
        }));
        if (r.tools != null) {   // 本文は直に字を選べるので「テキストを選択」はツールの行だけに残す
            items.add(new ConvHeader.Entry(Msg.t("copy.select_text"), false, new Runnable() {
                public void run() {
                    select(h, all);
                }
            }));
        }
        if (r.tools == null && r.block != null && r.block.kind != 'n' && h.fwdOk()) {   // 返事・発言を別の会話へ（サーバーが xfwd の時だけ・全文）
            final View anchor = target;
            items.add(new ConvHeader.Entry(Msg.t("fwd.forward"), false, new Runnable() {
                public void run() {
                    h.forward(all, anchor, null);
                }
            }));
        }
        if (r.block != null) {
            List<String> codes = CopyText.codes(r.block.text);
            int at = codeAt(target, h.downX(), h.downY());
            if (at < 0 && codes.size() == 1) at = 0;
            if (at >= 0 && at < codes.size() && !codes.get(at).isEmpty()) {
                final String code = codes.get(at);
                items.add(new ConvHeader.Entry(Msg.t("md.copy_code"), false, new Runnable() {
                    public void run() {
                        copy(h, code);
                    }
                }));
            }
        }
        Context c = h.ctx();
        TopMenu.showAt(c, h.pal(), h.font(), items, h.downX(), h.downY(), CopyMenu.class);   // 押した所の上（指で隠れない）・入らなければ下
    }

    /** 出しているメニューと「テキストを選択」と字の選び（ActionMode）を閉じる（画面を回した・閉じた時）。 */
    static void dismiss() {
        dismissPopupOnly();
        finishSelection();
    }

    private static void dismissPopupOnly() {
        TopMenu.dismiss(CopyMenu.class);
        Dialog d = dlg;
        dlg = null;
        if (d != null && d.isShowing()) d.dismiss();
    }

    /** 開いている字の選び（ActionMode）を終わらせ、描き直し保留を必ず外す。 */
    static void finishSelection() {
        if (activeModes.isEmpty()) return;
        List<ActionMode> copy = new ArrayList<>(activeModes);
        for (ActionMode m : copy) {
            try {
                m.finish();
            } catch (RuntimeException e) {
                // 画面を閉じた後などで閉じられない＝下で状態だけ戻す
            }
        }
        if (!activeModes.isEmpty()) {
            activeModes.clear();
            activeViews.clear();
            Host h = activeHost;
            activeHost = null;
            if (h != null) h.selecting(false);
        }
    }

    /** クリップボードへ写して「コピーしました」。 */
    static void copy(Host h, String text) {
        ClipboardManager cm = (ClipboardManager) h.ctx().getSystemService(Context.CLIPBOARD_SERVICE);
        if (cm == null) return;
        cm.setPrimaryClip(ClipData.newPlainText("Wa-Ai", text));
        if (dlg != null && dlg.isShowing()) Toast.makeText(h.ctx(), Msg.t("copy.copied"), Toast.LENGTH_SHORT).show();   // 全画面の上（流れの知らせは隠れる）
        else h.note(Msg.t("copy.copied"));
    }

    /** 「テキストを選択」: その文だけの全画面（長押しとつまみで一部を選べる・下に「すべてコピー」「閉じる」）。 */
    static Dialog select(final Host h, final String text) {
        dismiss();
        final Context c = h.ctx();
        Style.Pal p = h.pal();
        final Dialog d = new Dialog(c, android.R.style.Theme_Black_NoTitleBar_Fullscreen);
        dlg = d;
        Window w = d.getWindow();
        if (w != null) w.addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
        LinearLayout root = new LinearLayout(c);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(p.bg);
        TextView title = label(h, Msg.t("copy.select_text"), p.fg, Style.T_BODY);
        title.setTypeface(Style.bold(c));
        title.setPadding(h.dp(14), h.dp(12), h.dp(14), h.dp(2));
        root.addView(title, new LinearLayout.LayoutParams(-1, -2));
        TextView hint = label(h, Msg.t("copy.select_hint"), p.muted, Style.T_SMALL);
        hint.setPadding(h.dp(14), 0, h.dp(14), h.dp(8));
        root.addView(hint, new LinearLayout.LayoutParams(-1, -2));
        ScrollView sv = new ScrollView(c);
        final TextView body = label(h, text, p.fg, Style.T_BODY + 1);
        body.setLineSpacing(h.dp(2), Math.max(1.25f, Style.LEADING));
        body.setPadding(h.dp(14), h.dp(4), h.dp(14), h.dp(14));
        body.setTextIsSelectable(true);
        sv.addView(body, new FrameLayout.LayoutParams(-1, -2));
        root.addView(sv, new LinearLayout.LayoutParams(-1, 0, 1));
        LinearLayout bar = new LinearLayout(c);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER);
        bar.setBackgroundColor(p.panel);
        int pad = h.dp(8);
        bar.setPadding(pad, pad, pad, pad);
        bar.addView(ObjImages.barButton(c, p, Msg.t("copy.all"), new View.OnClickListener() {
            public void onClick(View v) {
                copy(h, text);
            }
        }));
        if (h.fwdOk()) {   // 選んだ範囲（選んでいなければ全文）を別の会話へ転送（送れたら全画面を閉じて、帯を見せる）
            bar.addView(ObjImages.barButton(c, p, Msg.t("fwd.forward"), new View.OnClickListener() {
                public void onClick(View v) {
                    int a = body.getSelectionStart(), b = body.getSelectionEnd();
                    String part = a >= 0 && b >= 0 && a != b ? text.substring(Math.min(a, b), Math.max(a, b)) : text;
                    h.forward(part, d.getWindow() != null ? d.getWindow().getDecorView() : v, new Runnable() {
                        public void run() {
                            d.dismiss();
                        }
                    });
                }
            }));
        }
        bar.addView(ObjImages.barButton(c, p, Msg.t("set.close"), new View.OnClickListener() {
            public void onClick(View v) {
                d.dismiss();
            }
        }));
        root.addView(bar, new LinearLayout.LayoutParams(-1, -2));
        d.setContentView(root);
        d.show();
        return Style.keepBold(d);
    }

    private static TextView label(Host h, String s, int color, int sp) {
        TextView t = new TextView(h.ctx());
        t.setText(s);
        t.setTextSize(sp);
        t.setTextColor(color);
        if (h.font() != null) t.setTypeface(h.font());
        return t;
    }
}
