package io.github.kobaaiapps.waai;

import android.app.Dialog;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.os.Message;
import android.os.SystemClock;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.webkit.ConsoleMessage;
import android.webkit.CookieManager;
import android.webkit.DownloadListener;
import android.webkit.GeolocationPermissions;
import android.webkit.JsPromptResult;
import android.webkit.JsResult;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ServiceWorkerClient;
import android.webkit.ServiceWorkerController;
import android.webkit.ServiceWorkerWebSettings;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import java.io.ByteArrayInputStream;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.Map;

import io.github.kobaaiapps.waai.core.Msg;
import io.github.kobaaiapps.waai.core.Objs;
import io.github.kobaaiapps.waai.core.PreviewPolicy;
import io.github.kobaaiapps.waai.core.PreviewZip;

/**
 * プレビュー（物の塊の種類 w）の全画面。束（zip）を開いて、中の HTML を WebView の中の隔離した iframe で動かす。
 * 守りの約束は tact-private/waai-release/PREVIEW.md の 3 節・住所と CSP の決めは core/PreviewPolicy。
 * <ul>
 * <li>JS とアプリの間の橋は作らない（addJavascriptInterface も postMessage のサーバーも無い）。アプリから外側のページへは幅の切り替えを言うだけ。</li>
 * <li>全部の頼みに shouldInterceptRequest が束から答える。網へ出るのは「外の部品を許す」を押した後の https の GET だけ。</li>
 * <li>ファイル・content・DOM storage・cookie・位置・許可の頼み・ダウンロード・別のウィンドウ・alert・ファイル選びは全部断る。</li>
 * <li>閉じたら WebView を破棄する。「外の部品を許す」は覚えない（開くたびに止まった状態から）。</li>
 * </ul>
 */
final class PreviewDialog extends Dialog {
    /** この画面を出す側（RemoteActivity）。 */
    interface Host {
        Context ctx();

        Style.Pal pal();

        Typeface font();

        /** 指が触れた（画面を暗くする数えを戻す）。 */
        void touched();
    }

    final String oid;
    final long size;
    private final Host host;
    private final Context ctx;
    private final Style.Pal p;
    private final String token = PreviewPolicy.newToken();
    private volatile int width;
    private volatile boolean external;
    private volatile PreviewZip.Bundle bundle;
    private WebView web;
    private TextView title, badge, wait;
    private LinearLayout actions, notice;
    private FrameLayout stage;
    /** 移動を止めてエラーの頁に替わった時に、その上にかぶせる案内。 */
    private View cover;
    /** 移動を止めた知らせを最後に出した時（続けて出さない）。 */
    private long saidAt;
    /** 最後に断った移動の住所（元のページが残るので、案内をかぶせない）。 */
    private volatile String refused;
    private TextView[] widths;
    private static final int[] WIDTHS = {PreviewPolicy.PHONE, PreviewPolicy.TABLET, PreviewPolicy.PC, PreviewPolicy.FIT};
    private static final String[] WIDTH_KEYS = {"pv.w_phone", "pv.w_tablet", "pv.w_pc", "pv.w_fit"};
    private static final int ICON_CLOSE = 0, ICON_RESTART = 1, ICON_OPEN = 2;

    private PreviewDialog(Host host, String oid, long size, int width, boolean external) {
        super(host.ctx(), android.R.style.Theme_Black_NoTitleBar);   // 全画面の旗は付けない＝キーボードを出した時に縮む
        this.host = host;
        this.ctx = host.ctx();
        this.p = host.pal();
        this.oid = oid;
        this.size = size;
        this.width = width;
        this.external = external;
    }

    /** 開いて返す。width・external は回転で作り直した時の引き継ぎ（新しく開く時は FIT と false）。 */
    static PreviewDialog show(Host host, Objs.Entry e, int width, boolean external) {
        final PreviewDialog d = new PreviewDialog(host, e.oid, e.coSize, width, external);
        d.build(e.name);
        d.show();
        Style.keepBold(d);
        d.load(e.data);
        return d;
    }

    int width() {
        return width;
    }

    boolean external() {
        return external;
    }

    /** アプリが裏へ回った。 */
    void pause() {
        if (web != null) web.onPause();
    }

    void resume() {
        if (web != null) web.onResume();
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent e) {
        host.touched();
        return super.dispatchTouchEvent(e);
    }

    @Override
    public void dismiss() {
        super.dismiss();
        destroyWeb(false);
    }

    // ---- 画面

    private int dp(float v) {
        return Math.round(v * ctx.getResources().getDisplayMetrics().density);
    }

    private TextView label(String s, int sp, int color) {
        TextView t = new TextView(ctx);
        t.setText(s);
        t.setTextSize(sp);
        t.setTextColor(color);
        if (host.font() != null) t.setTypeface(host.font());
        return t;
    }

    private TextView button(String s, View.OnClickListener l) {
        TextView t = label(s, Style.T_SMALL, p.fg);
        t.setGravity(Gravity.CENTER);
        t.setMaxLines(1);
        t.setPadding(dp(8), 0, dp(8), 0);
        t.setMinWidth(dp(48));
        t.setMinimumHeight(dp(48));
        t.setBackground(face(p.panel, p.controlLine));
        t.setContentDescription(s);
        t.setOnClickListener(l);
        return t;
    }

    /** 幅が決まっている所のボタン（字が大きい時は縮めて 1 行に収める）。 */
    private void fitText(TextView t) {
        t.setAutoSizeTextTypeUniformWithConfiguration(9, Math.max(10, Style.T_SMALL), 1, TypedValue.COMPLEX_UNIT_SP);
    }

    private android.graphics.drawable.Drawable face(int fill, int stroke) {
        return NewConvSkin.face(p.roles, ctx.getResources().getDisplayMetrics().density, fill, stroke, p.pressed, p.accent, p.radius, 1f);
    }

    /** 画像だけのボタン（48dp・読み上げの名前は name）。 */
    private View iconButton(int which, String name, View.OnClickListener l) {
        ImageView b = new ImageView(ctx);
        b.setImageDrawable(icon(which, p.fg, dp(20), dp(2)));
        b.setScaleType(ImageView.ScaleType.CENTER);
        b.setBackground(face(p.panel, p.controlLine));
        b.setContentDescription(name);
        b.setTooltipText(name);
        b.setClickable(true);
        b.setFocusable(true);
        b.setOnClickListener(l);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(48), dp(48));
        lp.leftMargin = dp(4);
        b.setLayoutParams(lp);
        return b;
    }

    /** × ・丸い矢印・外で開く（四角から斜め上へ出る矢印）の画像。 */
    private static Drawable icon(final int which, int color, final int size, final int stroke) {
        final Paint line = new Paint(Paint.ANTI_ALIAS_FLAG);
        line.setColor(color);
        line.setStyle(Paint.Style.STROKE);
        line.setStrokeWidth(stroke);
        line.setStrokeCap(Paint.Cap.ROUND);
        line.setStrokeJoin(Paint.Join.ROUND);
        return new Drawable() {
            @Override
            public void draw(Canvas c) {
                Rect r = getBounds();
                float x = r.left, y = r.top, s = r.width();
                if (which == ICON_CLOSE) {
                    c.drawLine(x + s * 0.2f, y + s * 0.2f, x + s * 0.8f, y + s * 0.8f, line);
                    c.drawLine(x + s * 0.8f, y + s * 0.2f, x + s * 0.2f, y + s * 0.8f, line);
                } else if (which == ICON_RESTART) {
                    float cx = x + s / 2, cy = y + s / 2, rad = s * 0.38f, head = s * 0.22f;
                    c.drawArc(cx - rad, cy - rad, cx + rad, cy + rad, 0, 300, false, line);
                    double a = Math.toRadians(-60);   // 弧の終わり（右上）に、進む向きの矢じり
                    float px = cx + rad * (float) Math.cos(a), py = cy + rad * (float) Math.sin(a);
                    float nx = (float) Math.cos(a), ny = (float) Math.sin(a), tx = -ny, ty = nx;
                    Path tip = new Path();
                    tip.moveTo(px + tx * head, py + ty * head);
                    tip.lineTo(px + nx * head * 0.8f, py + ny * head * 0.8f);
                    tip.lineTo(px - nx * head * 0.8f, py - ny * head * 0.8f);
                    tip.close();
                    Paint fill = new Paint(line);
                    fill.setStyle(Paint.Style.FILL_AND_STROKE);
                    fill.setStrokeWidth(stroke / 2f);
                    c.drawPath(tip, fill);
                } else {
                    Path box = new Path();
                    box.moveTo(x + s * 0.42f, y + s * 0.18f);
                    box.lineTo(x + s * 0.14f, y + s * 0.18f);
                    box.lineTo(x + s * 0.14f, y + s * 0.86f);
                    box.lineTo(x + s * 0.82f, y + s * 0.86f);
                    box.lineTo(x + s * 0.82f, y + s * 0.58f);
                    c.drawPath(box, line);
                    c.drawLine(x + s * 0.48f, y + s * 0.52f, x + s * 0.86f, y + s * 0.14f, line);
                    c.drawLine(x + s * 0.6f, y + s * 0.14f, x + s * 0.86f, y + s * 0.14f, line);
                    c.drawLine(x + s * 0.86f, y + s * 0.14f, x + s * 0.86f, y + s * 0.4f, line);
                }
            }

            @Override
            public int getIntrinsicWidth() {
                return size;
            }

            @Override
            public int getIntrinsicHeight() {
                return size;
            }

            @Override
            public void setAlpha(int alpha) {
                line.setAlpha(alpha);
            }

            @Override
            public void setColorFilter(ColorFilter f) {
                line.setColorFilter(f);
            }

            @Override
            public int getOpacity() {
                return PixelFormat.TRANSLUCENT;
            }
        };
    }

    /** 上の時計の帯と下のバーを、スキンの地の色と字の濃さに合わせる（setContentView の後）。 */
    private void bars(Window w) {
        w.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
        w.clearFlags(WindowManager.LayoutParams.FLAG_TRANSLUCENT_STATUS | WindowManager.LayoutParams.FLAG_TRANSLUCENT_NAVIGATION);
        w.setStatusBarColor(p.bg);
        w.setNavigationBarColor(p.bg);
        w.setNavigationBarDividerColor(p.bg);
        WindowInsetsController c = w.getInsetsController();
        int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        if (c != null) c.setSystemBarsAppearance(p.dark ? 0 : light, light);
    }

    /**
     * 縦長の画面: 1 段目＝題＋画像のボタン・2 段目＝幅の 4 つ。横向き・低い画面は 1 段にまとめる。
     * 外の部品がある時だけ、その下に低い 1 行。
     */
    private void build(String name) {
        Window w = getWindow();
        if (w != null) w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        LinearLayout root = new LinearLayout(ctx);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(p.bg);
        Configuration cfg = ctx.getResources().getConfiguration();
        boolean oneRow = PreviewPolicy.oneRow(cfg.screenWidthDp, cfg.screenHeightDp);

        LinearLayout head = new LinearLayout(ctx);
        head.setOrientation(LinearLayout.HORIZONTAL);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.setBaselineAligned(false);
        head.setMinimumHeight(dp(48));
        head.setPadding(dp(12), 0, dp(4), 0);
        LinearLayout names = new LinearLayout(ctx);
        names.setOrientation(LinearLayout.VERTICAL);
        title = label(name, Style.T_BODY, p.fg);
        title.setTypeface(Style.bold(ctx));
        title.setMaxLines(1);
        title.setEllipsize(TextUtils.TruncateAt.END);
        names.addView(title);
        badge = label(Msg.t("obj.artifact"), Style.T_SMALL - 2, p.muted);
        badge.setMaxLines(1);
        badge.setVisibility(View.GONE);
        names.addView(badge);
        head.addView(names, new LinearLayout.LayoutParams(0, -2, oneRow ? 2 : 1));

        LinearLayout sizes = new LinearLayout(ctx);
        sizes.setOrientation(LinearLayout.HORIZONTAL);
        sizes.setBaselineAligned(false);
        widths = new TextView[WIDTHS.length];
        for (int i = 0; i < WIDTHS.length; i++) {
            final int value = WIDTHS[i];
            widths[i] = button(Msg.t(WIDTH_KEYS[i]), new View.OnClickListener() {
                public void onClick(View v) {
                    width = value;
                    drawWidths();
                    if (web != null) web.evaluateJavascript(PreviewPolicy.widthScript(value), null);
                }
            });
            widths[i].setContentDescription(Msg.t("pv.w_desc", "name", Msg.t(WIDTH_KEYS[i])));
            fitText(widths[i]);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, dp(48), value == PreviewPolicy.FIT ? 1.4f : 1f);
            lp.setMargins(dp(2), 0, dp(2), 0);
            sizes.addView(widths[i], lp);
        }
        drawWidths();
        if (oneRow) head.addView(sizes, new LinearLayout.LayoutParams(0, -2, 3));
        actions = new LinearLayout(ctx);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        actions.addView(iconButton(ICON_RESTART, Msg.t("pv.restart"), new View.OnClickListener() {
            public void onClick(View v) {
                reload();
            }
        }));
        actions.addView(iconButton(ICON_CLOSE, Msg.t("common.close"), new View.OnClickListener() {
            public void onClick(View v) {
                dismiss();
            }
        }));
        head.addView(actions, new LinearLayout.LayoutParams(-2, -2));
        root.addView(head, new LinearLayout.LayoutParams(-1, -2));
        if (!oneRow) {
            sizes.setPadding(dp(2), 0, dp(2), 0);
            LinearLayout.LayoutParams zl = new LinearLayout.LayoutParams(-1, -2);
            zl.topMargin = dp(4);
            root.addView(sizes, zl);
        }

        notice = new LinearLayout(ctx);
        notice.setOrientation(LinearLayout.HORIZONTAL);
        notice.setGravity(Gravity.CENTER_VERTICAL);
        notice.setPadding(dp(12), 0, dp(4), 0);
        notice.setVisibility(View.GONE);
        root.addView(notice, new LinearLayout.LayoutParams(-1, -2));

        stage = new FrameLayout(ctx);
        wait = label(Msg.t("objc.opening"), Style.T_SMALL + 1, p.muted);
        wait.setGravity(Gravity.CENTER);
        wait.setPadding(dp(16), dp(16), dp(16), dp(16));
        stage.addView(wait, new FrameLayout.LayoutParams(-1, -1));
        LinearLayout.LayoutParams sl = new LinearLayout.LayoutParams(-1, 0, 1);
        sl.topMargin = dp(4);
        root.addView(stage, sl);
        setContentView(root);
        if (w != null) {
            w.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
            bars(w);
        }
    }

    /** 選んでいる幅は枠を強く・太字に（レトロウィンドウは窪み）。 */
    private void drawWidths() {
        float d = ctx.getResources().getDisplayMetrics().density;
        for (int i = 0; i < widths.length; i++) {
            boolean on = WIDTHS[i] == width;
            widths[i].setSelected(on);
            widths[i].setTypeface(on ? Style.bold(ctx) : host.font());
            widths[i].setTextColor(on ? p.fg : p.muted);
            widths[i].setBackground(!on ? face(p.pad, p.line)
                    : p.roles.bevel ? NewConvSkin.sunkenBox(p.roles, d, p.panel, p.controlLine) : NewConvSkin.flatBox(d, p.panel, p.accent, p.radius, 2f));
        }
    }

    // ---- 中身

    private void load(final byte[] zip) {
        ObjImages.bg(new Runnable() {   // 開いて確かめるのは裏のスレッド
            public void run() {
                PreviewZip.Bundle got = null;
                String word = null;
                try {
                    got = PreviewZip.open(zip);
                } catch (PreviewZip.Bad ex) {
                    word = ex.word;
                }
                final PreviewZip.Bundle b = got;
                final String why = word;
                ObjImages.main(new Runnable() {
                    public void run() {
                        if (!isShowing()) return;
                        if (b == null) wait.setText(Msg.t("pv.failed") + "\n" + Objs.errNote(why));
                        else ready(b);
                    }
                });
            }
        });
    }

    private void ready(final PreviewZip.Bundle b) {
        bundle = b;
        if (!b.title.equals(Msg.t("objs.noname"))) title.setText(b.title);
        badge.setVisibility(b.artifact ? View.VISIBLE : View.GONE);
        if (PreviewZip.claudeUrl(b.url)) actions.addView(iconButton(ICON_OPEN, Msg.t("pv.claude"), new View.OnClickListener() {
            public void onClick(View v) {
                openClaude(b.url);
            }
        }), 0);
        if (b.ext >= 1 && !external) {
            TextView say = label(Msg.t("pv.ext_blocked", "n", String.valueOf(b.ext)), Style.T_SMALL, p.fg);
            notice.addView(say, new LinearLayout.LayoutParams(0, -2, 1));
            TextView allow = button(Msg.t("pv.ext_allow"), new View.OnClickListener() {
                public void onClick(View v) {
                    allowExternal();
                }
            });
            allow.setTextColor(p.accentText);
            allow.setContentDescription(Msg.t("pv.ext_allow_desc"));
            notice.addView(allow, new LinearLayout.LayoutParams(-2, -2));
            notice.setVisibility(View.VISIBLE);
        }
        try {
            web = new WebView(ctx);
            guard(web);
        } catch (RuntimeException ex) {   // WebView が入っていない・更新中の端末
            destroyWeb(false);
            wait.setText(Msg.t("pv.failed"));
            return;
        }
        wait.setVisibility(View.GONE);
        stage.addView(web, new FrameLayout.LayoutParams(-1, -1));
        reload();
    }

    private void reload() {
        if (cover != null) {
            stage.removeView(cover);
            cover = null;
        }
        if (web != null) web.loadUrl(PreviewPolicy.frameUrl(token));
    }

    /** 移動を断った（元のページは残る）ことを短く知らせる。ページが繰り返しても続けては出さない。 */
    private void sayBlocked() {
        if (!isShowing()) return;
        long now = SystemClock.uptimeMillis();
        if (now - saidAt < 3000) return;
        saidAt = now;
        Toast.makeText(ctx, Msg.t("pv.nav_blocked"), Toast.LENGTH_SHORT).show();
    }

    /** 止めた移動で中が端末のエラーの頁に替わった: その上に、画面の言葉の案内と「最初から動かす」をかぶせる。 */
    private void coverBlocked() {
        if (!isShowing() || cover != null) return;
        LinearLayout c = new LinearLayout(ctx);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setGravity(Gravity.CENTER);
        c.setBackgroundColor(p.bg);
        c.setClickable(true);   // 下のエラーの頁を押させない
        c.setPadding(dp(16), dp(16), dp(16), dp(16));
        TextView say = label(Msg.t("pv.nav_blocked_back"), Style.T_BODY, p.fg);
        say.setGravity(Gravity.CENTER);
        say.setPadding(0, 0, 0, dp(12));
        c.addView(say, new LinearLayout.LayoutParams(-1, -2));
        c.addView(button(Msg.t("pv.restart"), new View.OnClickListener() {
            public void onClick(View v) {
                reload();
            }
        }), new LinearLayout.LayoutParams(-2, -2));
        cover = c;
        stage.addView(c, new FrameLayout.LayoutParams(-1, -1));
        Style.keepBold(c);
    }

    private void allowExternal() {
        external = true;
        notice.setVisibility(View.GONE);
        if (web == null) return;
        web.getSettings().setBlockNetworkLoads(false);
        reload();
    }

    private void openClaude(String url) {
        Intent i = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
        i.addCategory(Intent.CATEGORY_BROWSABLE);
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            ctx.startActivity(i);
        } catch (ActivityNotFoundException | SecurityException ex) {
            Toast.makeText(ctx, Msg.t("objf.no_app"), Toast.LENGTH_SHORT).show();
        }
    }

    private void destroyWeb(boolean gone) {
        WebView v = web;
        if (v == null) return;
        web = null;
        if (v.getParent() instanceof ViewGroup) ((ViewGroup) v.getParent()).removeView(v);
        if (!gone) {   // 描く担当が落ちた後は destroy の他を呼ばない
            v.stopLoading();
            v.clearCache(true);
        }
        v.destroy();
        bundle = null;
    }

    // ---- 守り

    private static WebResourceResponse denied() {
        return new WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", Collections.singletonMap("Cache-Control", "no-store"),
                new ByteArrayInputStream(new byte[0]));
    }

    /** Service Worker の頼みは全部断る。登録先はアプリ全体で 1 つなので、画面を抱えない静的な物を渡す。 */
    private static final ServiceWorkerClient NO_WORKERS = new ServiceWorkerClient() {
        @Override
        public WebResourceResponse shouldInterceptRequest(WebResourceRequest request) {
            return denied();
        }
    };

    private static WebResourceResponse ok(String mime, String charset, Map<String, String> headers, byte[] body) {
        return new WebResourceResponse(mime, charset, 200, "OK", headers, new ByteArrayInputStream(body));
    }

    /** 中の移動（iframe のページの頼み）を断る時は 204＝どこへも移らず元のページが残る・知らせを出す。部品の頼みは空の 403。 */
    private WebResourceResponse refuse(WebResourceRequest r, String url, String accept) {
        if (r.isForMainFrame() || accept == null || !accept.contains("text/html")) return denied();
        refused = url;
        ObjImages.main(new Runnable() {
            public void run() {
                sayBlocked();
            }
        });
        return new WebResourceResponse("text/plain", "utf-8", 204, "No Content", Collections.singletonMap("Cache-Control", "no-store"),
                new ByteArrayInputStream(new byte[0]));
    }

    /** 頼み 1 つへの答え（WebView の裏のスレッドから来る）。null＝WebView に任せる（data:・許した時の https の部品だけ）。 */
    private WebResourceResponse answer(WebResourceRequest r) {
        PreviewZip.Bundle b = bundle;
        if (b == null) return denied();
        String url = String.valueOf(r.getUrl());
        Map<String, String> asked = r.getRequestHeaders();
        String accept = asked == null ? null : asked.get("Accept");
        switch (PreviewPolicy.route(url, r.getMethod(), r.isForMainFrame(), accept, token, external)) {
            case PreviewPolicy.FRAME: {
                String nonce = PreviewPolicy.newToken();
                return ok("text/html", "utf-8", PreviewPolicy.frameHeaders(token, nonce),
                        PreviewPolicy.framePage(token, b.entry, width, p.bg, nonce, Msg.t("pv.nav_blocked_back")).getBytes(StandardCharsets.UTF_8));
            }
            case PreviewPolicy.FILE: {
                String name = PreviewPolicy.filePath(url, token);
                byte[] data = name == null ? null : b.files.get(name);
                if (data == null) return refuse(r, url, accept);   // 束に無いページへの移動
                String mime = PreviewPolicy.mime(name);
                return ok(mime, PreviewPolicy.charset(mime), PreviewPolicy.headers(token, external), "HEAD".equals(r.getMethod()) ? new byte[0] : data);
            }
            case PreviewPolicy.LOCAL:
            case PreviewPolicy.EXTERNAL:
                return null;
            default:
                return refuse(r, url, accept);
        }
    }

    private void guard(WebView v) {
        WebSettings s = v.getSettings();
        s.setJavaScriptEnabled(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setAllowFileAccessFromFileURLs(false);
        s.setAllowUniversalAccessFromFileURLs(false);
        s.setDomStorageEnabled(false);
        s.setDatabaseEnabled(false);
        s.setSupportMultipleWindows(false);
        s.setJavaScriptCanOpenWindowsAutomatically(false);
        s.setGeolocationEnabled(false);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        s.setSaveFormData(false);
        s.setBlockNetworkLoads(!external);   // 束の中身は shouldInterceptRequest が答える。許すまでは網の読み込み自体も止める
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(false);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        s.setTextZoom(100);
        CookieManager cookies = CookieManager.getInstance();
        cookies.setAcceptCookie(false);
        cookies.setAcceptThirdPartyCookies(v, false);
        v.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        v.setBackgroundColor(p.bg);
        v.setDownloadListener(new DownloadListener() {
            public void onDownloadStart(String url, String agent, String disposition, String mime, long length) {
                // ダウンロードはしない
            }
        });
        v.setWebViewClient(new WebViewClient() {
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                return answer(request);
            }

            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                String url = String.valueOf(request.getUrl());
                if (PreviewPolicy.navigationAllowed(url, request.isForMainFrame(), token)) return false;
                refused = url;
                sayBlocked();
                return true;
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                String url = String.valueOf(request.getUrl());
                Map<String, String> asked = request.getRequestHeaders();
                // 移動の関所より先に止まった移動（frame-src に無い形など）は、中が端末のエラーの頁に替わる
                if (!url.equals(refused) && PreviewPolicy.blockedMove(url, request.isForMainFrame(), asked == null ? null : asked.get("Accept"), token)) {
                    coverBlocked();
                }
            }

            @Override
            public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                Toast.makeText(ctx, Msg.t("pv.stopped"), Toast.LENGTH_SHORT).show();
                destroyWeb(true);
                dismiss();
                return true;   // アプリは落とさない
            }
        });
        v.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onJsAlert(WebView view, String url, String message, JsResult result) {
                result.cancel();
                return true;
            }

            @Override
            public boolean onJsConfirm(WebView view, String url, String message, JsResult result) {
                result.cancel();
                return true;
            }

            @Override
            public boolean onJsPrompt(WebView view, String url, String message, String value, JsPromptResult result) {
                result.cancel();
                return true;
            }

            @Override
            public boolean onJsBeforeUnload(WebView view, String url, String message, JsResult result) {
                result.cancel();
                return true;
            }

            @Override
            public void onPermissionRequest(PermissionRequest request) {
                request.deny();
            }

            @Override
            public void onGeolocationPermissionsShowPrompt(String origin, GeolocationPermissions.Callback callback) {
                callback.invoke(origin, false, false);
            }

            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
                callback.onReceiveValue(null);
                return true;
            }

            @Override
            public boolean onCreateWindow(WebView view, boolean dialog, boolean userGesture, Message result) {
                return false;
            }

            @Override
            public void onShowCustomView(View view, CustomViewCallback callback) {
                callback.onCustomViewHidden();
            }

            @Override
            public boolean onConsoleMessage(ConsoleMessage message) {
                return true;   // 中のページの字は端末の記録に出さない
            }
        });
        ServiceWorkerController workers = ServiceWorkerController.getInstance();
        workers.setServiceWorkerClient(NO_WORKERS);
        ServiceWorkerWebSettings ws = workers.getServiceWorkerWebSettings();
        ws.setAllowContentAccess(false);
        ws.setAllowFileAccess(false);
        ws.setBlockNetworkLoads(true);
        ws.setCacheMode(WebSettings.LOAD_NO_CACHE);
    }
}
