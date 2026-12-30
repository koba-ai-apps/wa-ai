package io.github.kobaaiapps.waai;

import android.app.Activity;
import android.app.Dialog;
import android.content.Context;
import android.content.DialogInterface;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewTreeObserver;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

import io.github.kobaaiapps.waai.core.MenuFit;
import io.github.kobaaiapps.waai.core.Msg;

/**
 * 縦のメニュー（題の「⋯」・許可のカードの「⋯」・添付・本文の長押し）。画面の一番上の層（自分のウィンドウ）に出して後ろを少し暗くし、外を押すか「戻る」で閉じる
 * （閉じる押しは後ろへ通らない・読み上げはメニューの中だけ）。使える高さ（ステータスバーの下から操作の帯の上まで）に必ず枠ごと収める（決めは core/MenuFit）。
 * キーボードが出ていればしまってから出し、何も選ばずに閉じたら欄のフォーカスとキーボードを戻す。一度に 1 つだけ。
 */
final class TopMenu {
    private TopMenu() {
    }

    /** 出す位置（層の中の座標。origin は層の画面上の位置）。 */
    private interface Place {
        int[] at(int[] origin, int w, int h);
    }

    private static Dialog open;
    private static Object owner;
    private static final List<Object[]> lives = new ArrayList<>();   // {TextView, ConvHeader.Entry}

    /** anchor のすぐ下（end＝右の端をそろえる）。入らなければ画面の中へ寄せる（anchor に重なってよい）。 */
    static void showBy(Context c, Style.Pal p, Typeface font, List<ConvHeader.Entry> items, View anchor, final boolean end, Object who) {
        final int[] a = new int[2];
        anchor.getLocationOnScreen(a);
        final View at = anchor;
        final int aw = anchor.getWidth(), ah = anchor.getHeight(), up = end ? dp(c, 4) : 0;
        show(c, p, font, items, who, anchor, new Place() {
            public int[] at(int[] o, int w, int h) {
                if (at.isAttachedToWindow()) at.getLocationOnScreen(a);   // キーボードがしまわれて動いた後の位置で
                return new int[]{a[0] - o[0] + (end ? aw - w : 0), a[1] - o[1] + ah - up};
            }
        });
    }

    /** 押した所（画面の座標）のそば。指で隠れない上、入らなければ下。 */
    static void showAt(Context c, Style.Pal p, Typeface font, List<ConvHeader.Entry> items, final float rawX, final float rawY, Object who) {
        final int away = dp(c, 24), top = dp(c, 12);
        show(c, p, font, items, who, null, new Place() {
            public int[] at(int[] o, int w, int h) {
                int x = Math.round(rawX) - o[0] - w / 2, y = Math.round(rawY) - o[1] - h - away;
                if (y < top) y = Math.round(rawY) - o[1] + away;
                return new int[]{x, y};
            }
        });
    }

    /** who が出したメニュー（who が null なら何でも）を閉じる。 */
    static void dismiss(Object who) {
        Dialog d = open;
        if (d == null || (who != null && who != owner)) return;
        forget(d);
        if (d.isShowing()) d.dismiss();
    }

    private static void forget(Dialog d) {
        if (open != d) return;
        open = null;
        owner = null;
        lives.clear();
    }

    /** 開いている間に数が変わった（要対応が来た等）＝閉じずに字だけ直す。 */
    static void refresh() {
        for (Object[] l : lives) {
            TextView t = (TextView) l[0];
            String s = ((ConvHeader.Entry) l[1]).live.label();
            if (s != null && !s.contentEquals(t.getText())) t.setText(s);
        }
    }

    private static void show(final Context c, Style.Pal p, Typeface font, List<ConvHeader.Entry> items, Object who, final View follow, Place place) {
        dismiss(null);
        if (items.isEmpty()) return;
        final boolean[] picked = {false};
        View focus = null;
        if (c instanceof Activity) {
            View decor = ((Activity) c).getWindow().getDecorView();
            WindowInsets in = decor.getRootWindowInsets();
            if (in != null && in.isVisible(WindowInsets.Type.ime())) {
                focus = ((Activity) c).getCurrentFocus();
                InputMethodManager im = (InputMethodManager) c.getSystemService(Context.INPUT_METHOD_SERVICE);
                if (im != null) im.hideSoftInputFromWindow(decor.getWindowToken(), 0);
            }
        }
        final View back = focus;
        final Dialog d = new Dialog(c);
        d.requestWindowFeature(Window.FEATURE_NO_TITLE);
        d.setTitle(Msg.t("menu.title"));
        Window w = d.getWindow();
        if (w != null) {
            w.setBackgroundDrawable(new ColorDrawable(0x00000000));
            w.getDecorView().setPadding(0, 0, 0, 0);
            w.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            w.setDimAmount(0.32f);
            w.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
            w.setStatusBarColor(0x00000000);
            w.setNavigationBarColor(0x00000000);   // 下の操作の帯はダイアログの黒にしない（後ろの暗くした画面のまま）
            w.setNavigationBarContrastEnforced(false);
            w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN | WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING);
        }
        final Layer layer = new Layer(c, p, font, items, place, new Runnable() {
            public void run() {
                picked[0] = true;
                dismiss(null);
            }
        });
        layer.setOnClickListener(new View.OnClickListener() {   // メニューの外＝閉じる（押しはこの層で止まる）
            public void onClick(View v) {
                d.dismiss();
            }
        });
        layer.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        d.setContentView(layer);
        if (w != null) w.setLayout(WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.MATCH_PARENT);
        final ViewTreeObserver.OnGlobalLayoutListener moved = new ViewTreeObserver.OnGlobalLayoutListener() {
            public void onGlobalLayout() {
                layer.requestLayout();   // 下の画面が組み直った＝元のボタンの位置を測り直す
            }
        };
        if (follow != null) follow.getViewTreeObserver().addOnGlobalLayoutListener(moved);
        d.setOnDismissListener(new DialogInterface.OnDismissListener() {
            public void onDismiss(DialogInterface x) {
                if (follow != null) follow.getViewTreeObserver().removeOnGlobalLayoutListener(moved);
                forget(d);
                if (picked[0] || back == null) return;
                back.postDelayed(new Runnable() {
                    public void run() {
                        if (!back.isAttachedToWindow() || open != null) return;
                        back.requestFocus();
                        InputMethodManager im = (InputMethodManager) c.getSystemService(Context.INPUT_METHOD_SERVICE);
                        if (im != null) im.showSoftInput(back, 0);
                    }
                }, 150);
            }
        });
        open = d;
        owner = who;
        d.show();
        Style.keepBold(d);
        if (w != null && c instanceof Activity) {   // ステータスバー・操作の帯の字の明暗は画面のまま
            WindowInsetsController from = ((Activity) c).getWindow().getInsetsController(), to = w.getInsetsController();
            int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (from != null && to != null) to.setSystemBarsAppearance(from.getSystemBarsAppearance(), light);
        }
    }

    private static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    /** ウィンドウいっぱいの層。大きさが決まった時に、その高さに収まる形でメニューを組んで置く（分割画面で大きさが替われば組み直す）。 */
    private static final class Layer extends ViewGroup {
        private final Style.Pal p;
        private final Typeface font;
        private final List<ConvHeader.Entry> items;
        private final Place place;
        private final Runnable picked;
        private int builtW = -1, builtH = -1, menuW, menuH;

        Layer(Context c, Style.Pal p, Typeface font, List<ConvHeader.Entry> items, Place place, Runnable picked) {
            super(c);
            this.p = p;
            this.font = font;
            this.items = items;
            this.place = place;
            this.picked = picked;
        }

        @Override
        protected void onMeasure(int ws, int hs) {
            int w = MeasureSpec.getSize(ws), h = MeasureSpec.getSize(hs);
            setMeasuredDimension(w, h);
            if (w != builtW || h != builtH) {
                builtW = w;
                builtH = h;
                fill(w, h);
            }
            if (getChildCount() > 0) {
                getChildAt(0).measure(MeasureSpec.makeMeasureSpec(menuW, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(menuH, MeasureSpec.EXACTLY));
            }
        }

        @Override
        protected void onLayout(boolean changed, int l, int t, int r, int b) {
            if (getChildCount() == 0) return;
            Context c = getContext();
            int[] o = new int[2];
            getLocationOnScreen(o);
            int[] at = place.at(o, menuW, menuH);
            int side = dp(c, 12), edge = dp(c, 4);
            int x = Math.max(side, Math.min(r - l - menuW - side, at[0]));
            int y = Math.max(edge, Math.min(b - t - menuH - edge, at[1]));
            getChildAt(0).layout(x, y, x + menuW, y + menuH);
        }

        private TextView text(ConvHeader.Entry e) {
            Context c = getContext();
            TextView t = new TextView(c);
            t.setText(e.live != null ? e.live.label() : e.label);
            t.setMaxLines(1);   // 項目名は短く＝折り返さない
            t.setEllipsize(TextUtils.TruncateAt.END);
            t.setPadding(dp(c, 16), 0, dp(c, 16), 0);
            if (e.heading) {   // 押せない行（群の見出し・中身の字・小さな字）
                t.setTextSize(e.look == 1 ? Style.T_BODY : Style.T_SMALL);
                t.setTextColor(e.look == 1 ? p.fg : p.muted);
                if (e.look == 0) t.setTypeface(Style.bold(c));
                else {
                    if (font != null) t.setTypeface(font);
                    t.setMaxLines(4);   // 長い枠の名前・戻る時刻は折り返す（切らない）
                }
                return t;
            }
            t.setTextSize(Style.T_BODY);
            t.setTextColor(p.fg);   // ⋯ の中の行はふつうの字（強めでも朱にしない＝以前の色）
            if (e.strong) t.setTypeface(Style.bold(c));
            else if (font != null) t.setTypeface(font);
            return t;
        }

        private void fill(int areaW, int areaH) {
            Context c = getContext();
            removeAllViews();
            lives.clear();
            float density = c.getResources().getDisplayMetrics().density;
            int hpad = p.roles.bevel ? dp(c, 3) : 0, vpad = dp(c, MenuFit.FRAME_DP);
            int cap = Math.min(areaW - dp(c, 24), dp(c, ConvHeader.MENU_MAX_DP));
            int n = items.size(), any = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED);
            int[] kind = new int[n], wide = new int[n];
            TextView[] view = new TextView[n];
            int itemLine = 0, headLine = 0, widest = 0, pinned = n;
            for (int i = 0; i < n; i++) {
                ConvHeader.Entry e = items.get(i);
                if (e.isDivider()) {
                    kind[i] = MenuFit.DIVIDER;
                    continue;
                }
                kind[i] = e.heading ? MenuFit.HEAD : MenuFit.ITEM;
                view[i] = text(e);
                view[i].measure(any, any);
                wide[i] = view[i].getMeasuredWidth();
                widest = Math.max(widest, wide[i]);
                if (e.heading) headLine = Math.max(headLine, view[i].getMeasuredHeight());
                else itemLine = Math.max(itemLine, view[i].getMeasuredHeight());
                if (e.pinned && pinned == n) pinned = i > 0 && items.get(i - 1).isDivider() ? i - 1 : i;
            }
            menuW = Math.min(cap, Math.max(dp(c, 200), widest + 2 * hpad));
            boolean[] pair = new boolean[n];
            int pairW = 0;
            for (int i = 0; i + 1 < n; i++) {
                if (!items.get(i).pair || kind[i + 1] != MenuFit.ITEM) continue;
                int both = 2 * Math.max(wide[i], wide[i + 1]) + 2 * hpad;
                pair[i] = both <= cap;
                if (pair[i]) pairW = Math.max(pairW, both);
            }
            int[] lines = new int[n];   // 行ごとの字の高さ（折り返す行は決まった幅で測り直す）
            for (int i = 0; i < n; i++) {
                if (kind[i] == MenuFit.DIVIDER) continue;
                lines[i] = kind[i] == MenuFit.HEAD ? headLine : itemLine;
                if (items.get(i).look == 0) continue;
                view[i].measure(MeasureSpec.makeMeasureSpec(menuW - 2 * hpad, MeasureSpec.EXACTLY), any);
                lines[i] = view[i].getMeasuredHeight();
            }
            MenuFit.Plan plan = MenuFit.of(kind, pair, pinned, lines, density, areaH - 2 * dp(c, 4));
            if (plan.level >= MenuFit.PAIRED) menuW = Math.max(menuW, pairW);
            menuH = plan.total;
            boolean dense = plan.level > MenuFit.NATURAL;

            LinearLayout frame = new LinearLayout(c);
            frame.setOrientation(LinearLayout.VERTICAL);
            frame.setClickable(true);   // 枠の中の空いた所を押しても閉じない
            if (p.roles.bevel) {
                frame.setBackground(NewConvSkin.raisedBox(p.roles, density, p.roles.bgPanel, p.roles.borderStrong));
            } else {
                GradientDrawable bg = new GradientDrawable();
                bg.setColor(p.panel);
                bg.setCornerRadius(dp(c, 12));
                bg.setStroke(dp(c, 1), p.controlLine);
                frame.setBackground(bg);
            }
            frame.setPadding(hpad, vpad, hpad, vpad);   // 背景を付けた後に決める（背景の余白で高さがずれない）
            frame.setElevation(dp(c, 8));
            LinearLayout body = frame;
            if (plan.level == MenuFit.SCROLL) {
                MoreScroll sv = new MoreScroll(c, p.roles.bevel ? p.roles.bgPanel : p.panel, p.muted);
                body = new LinearLayout(c);
                body.setOrientation(LinearLayout.VERTICAL);
                sv.addView(body, new android.widget.FrameLayout.LayoutParams(-1, -2));
                frame.addView(sv, new LinearLayout.LayoutParams(-1, plan.scroll));
            }
            for (int i = 0; i < n; i++) {
                if (plan.joined[i]) continue;   // 前の行と一緒に置いた
                LinearLayout into = plan.level == MenuFit.SCROLL && i >= plan.fixedFrom ? frame : body;
                int h = plan.height[i];
                if (kind[i] == MenuFit.DIVIDER) {
                    View line = new View(c);
                    line.setBackgroundColor(p.line);
                    int px = Math.max(1, dp(c, 1));
                    LinearLayout.LayoutParams ll = new LinearLayout.LayoutParams(-1, px);
                    ll.setMargins(dp(c, 12), (h - px) / 2, dp(c, 12), h - px - (h - px) / 2);
                    into.addView(line, ll);
                } else if (i + 1 < n && plan.joined[i + 1]) {
                    LinearLayout two = new LinearLayout(c);
                    two.setOrientation(LinearLayout.HORIZONTAL);
                    two.addView(row(items.get(i), view[i], dense), new LinearLayout.LayoutParams(0, h, 1));
                    two.addView(row(items.get(i + 1), view[i + 1], dense), new LinearLayout.LayoutParams(0, h, 1));
                    into.addView(two, new LinearLayout.LayoutParams(-1, h));
                } else {
                    into.addView(row(items.get(i), view[i], dense), new LinearLayout.LayoutParams(-1, h));
                }
            }
            addView(frame);
        }

        private View row(final ConvHeader.Entry e, TextView t, boolean dense) {
            Context c = getContext();
            if (e.live != null) lives.add(new Object[]{t, e});
            if (e.heading) {
                t.setGravity(Gravity.BOTTOM | Gravity.START);
                t.setPadding(dp(c, 16), 0, dp(c, 16), dp(c, dense ? 1 : 2));
                return t;
            }
            t.setGravity(Gravity.CENTER_VERTICAL);
            t.setClickable(true);
            t.setBackground(ConvHeader.ghost(c, p));
            t.setPadding(dp(c, 16), 0, dp(c, 16), 0);
            io.github.kobaaiapps.style.Press.on(t);
            t.setOnClickListener(new OnClickListener() {
                public void onClick(View v) {
                    picked.run();
                    e.run.run();
                }
            });
            return t;
        }
    }
}
