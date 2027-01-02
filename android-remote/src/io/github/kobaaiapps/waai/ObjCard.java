package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.app.Dialog;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.os.Handler;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewTreeObserver;
import android.view.Window;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.util.List;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Md;
import io.github.kobaaiapps.waai.core.Objs;

/**
 * 会話の流れの「物の塊」（画像・Markdown・HTML・PDF）は、<b>1 行のカード</b>（左に種類の字・名前・大きさ・高さは道具の行と同じくらい）。
 * RemoteActivity.convRowBody が呼ぶ。<b>流れの中では中身を頼まない</b>（見えた時に頼む道・小さな画像・本文の描き出しはやめた）。押した時に頼み、来たら開く:
 * <ul>
 * <li>画像（i）: 全画面の拡大（つまんで拡大・保存）。</li>
 * <li>Markdown（m）: 全画面の読む画面（今の Md の描き方で本文・保存・閉じる）。</li>
 * <li>HTML（h）・PDF（p）: 端末のアプリへ渡す（HTML をこのアプリの中で動かさない）。</li>
 * <li>プレビュー（w・サーバーが preview を言う時）: 束を受け取り、全画面の隔離した WebView で動かす（{@link PreviewDialog}）。</li>
 * </ul>
 * 取れない時（oerr の語）はカードの 2 つ目の字に短い訳（Objs.errNote）・押すともう一度頼む。色はスキンの役（p.fg・p.muted・p.line・p.accentText）だけ（取れなかった訳は今まで通り p.hotText）。
 * <p>
 * （Orca の native-chat-tool-viewed-images）: <b>画像（i）だけはカードの下に画像をそのまま出す</b>
 * （道具が読んだ画像・貼った画像・AI が書いた画像）。見える所に来て SEEN_MS たったら中身を頼み（押さなくても）、来たら縮めた画像（長い辺 THUMB_DP）を
 * カードの下へ。画像を押すと今まで通り全画面の拡大。Markdown・HTML・PDF は 1 行のカードのまま（押した時だけ頼む）。
 */
final class ObjCard {
    private ObjCard() {
    }

    /** このカードを描く画面の側（RemoteActivity）。 */
    interface Host {
        Context ctx();

        Style.Pal pal();

        Typeface font();

        Objs.Status status(Conv.Block b);

        void renderBlocks(LinearLayout into, List<Md.Block> blocks);

        /** 押した時: 受け取っていれば開き、無ければ頼んで来たら開く（取れなかった物はもう一度頼む）。 */
        void open(Conv.Block b);

        /** 開こうとして待っている物か。 */
        boolean opening(String oid);

        /** カードの枠の背景。 */
        Drawable frame();

        int dp(float v);

        /** 画像が見える所に来た＝押さなくても中身を頼む（前に取れなかった物は頼み直さない）。 */
        void want(Conv.Block b);

        /** 今、画像の中身を頼めるか（頼めない間は画像の場所を空けない）。 */
        boolean canWant();

        /** カードの下の画像を入れ替える（行の高さが変わる）＝見えている所を動かさずに change を走らせる。 */
        void swap(Runnable change);

        Handler handler();
    }

    /** カードの高さの下限（dp・道具の行より少し高い＝押せる所・44dp 以上）。 */
    static final int ROW_DP = 44;
    /** カードの下に出す画像の長い辺（dp）。 */
    static final int THUMB_DP = 240;
    /** 見える所に来てから頼むまでの間（流れを下まで送る間に通り過ぎた物を頼まない）。 */
    static final long SEEN_MS = 350;
    /** Markdown を出す文字数の上限（それより長い所は切る）。 */
    static final int MD_CHARS = 40000;

    static View build(final Host h, final Conv.Row r) {
        final Conv.Block b = r.block;
        final Context c = h.ctx();
        final Style.Pal p = h.pal();
        final Objs.Status st = h.status(b);
        final boolean err = st.state == Objs.State.ERR;
        final boolean wait = st.state == Objs.State.LOADING && h.opening(b.oid);   // 押して待っている間だけ（待ちが消えれば出ない）
        if (b.okind == 'w') return previewCard(h, b, st, err, wait);
        LinearLayout a = new LinearLayout(c);
        a.setOrientation(LinearLayout.HORIZONTAL);
        a.setGravity(Gravity.CENTER_VERTICAL);
        a.setBackground(h.frame());
        a.setMinimumHeight(h.dp(ROW_DP));
        a.setPadding(h.dp(10), h.dp(3), h.dp(10), h.dp(3));
        // 左: 種類の字（太字・accentText）
        TextView tag = label(h, Objs.tag(b.okind), p.accentText, Style.T_SMALL);
        tag.setTypeface(Style.bold(c));
        tag.setMinWidth(h.dp(44));
        tag.setPadding(0, 0, h.dp(8), 0);   // 字の幅＋右に 8dp（「HTML」が名前にくっつかない）
        tag.setGravity(Gravity.CENTER_VERTICAL);
        a.addView(tag, new LinearLayout.LayoutParams(-2, -2));
        // 真ん中: 名前（1 行・長ければ中を略す）＋ 2 つ目の字（取れなかった訳・取り込み中）
        LinearLayout mid = new LinearLayout(c);
        mid.setOrientation(LinearLayout.VERTICAL);
        TextView name = label(h, b.text, p.fg, Style.T_SMALL);
        name.setMaxLines(1);
        name.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        mid.addView(name);
        String say = Objs.tag(b.okind) + " " + b.text + " " + Objs.sizeText(b.osize);
        if (err || wait) {
            TextView note = label(h, err ? Objs.errNote(st.word) + Msg.t("objc.retry_tap") : Msg.t("objc.importing"), err ? p.hotText : p.muted, Style.T_SMALL - 1);
            mid.addView(note);
            say += Msg.t("usage.sep") + (err ? Objs.errNote(st.word) : Msg.t("objc.importing_short"));
        }
        a.addView(mid, new LinearLayout.LayoutParams(0, -2, 1));
        // 右: 大きさ
        TextView size = label(h, Objs.sizeText(b.osize), p.muted, Style.T_SMALL);
        size.setPadding(h.dp(8), 0, 0, 0);
        a.addView(size, new LinearLayout.LayoutParams(-2, -2));
        a.setContentDescription(say + Msg.t(b.okind == 'f' ? "objc.tap_download" : b.okind == 'h' || b.okind == 'p' ? "objc.tap_app" : "objc.tap_open"));
        a.setClickable(true);
        a.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                h.open(b);
            }
        });
        if (b.okind != 'i') return a;
        // 画像はカードの下に画像をそのまま（押さなくても見える所に来たら頼む）
        LinearLayout col = new LinearLayout(c);
        col.setOrientation(LinearLayout.VERTICAL);
        col.addView(a, new LinearLayout.LayoutParams(-1, -2));
        FrameLayout slot = new FrameLayout(c);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = h.dp(4);
        col.addView(slot, lp);
        picture(h, slot, col, b, st);
        return col;
    }

    /** プレビュー（種類 w）のカード: アイコン＋題（2 行目に「アーティファクト」か、取り込み中・取れなかった訳）＋「プレビュー」。 */
    private static View previewCard(final Host h, final Conv.Block b, Objs.Status st, boolean err, boolean wait) {
        final Context c = h.ctx();
        final Style.Pal p = h.pal();
        LinearLayout a = new LinearLayout(c);
        a.setOrientation(LinearLayout.HORIZONTAL);
        a.setGravity(Gravity.CENTER_VERTICAL);
        a.setBackground(h.frame());
        a.setMinimumHeight(h.dp(48));
        a.setPadding(h.dp(10), h.dp(3), h.dp(10), h.dp(3));
        ImageView icon = new ImageView(c);
        icon.setImageDrawable(windowIcon(p.accentText, h.dp(22), h.dp(18), h.dp(2)));
        icon.setScaleType(ImageView.ScaleType.CENTER);
        icon.setPadding(0, 0, h.dp(8), 0);
        a.addView(icon, new LinearLayout.LayoutParams(h.dp(36), -2));
        LinearLayout mid = new LinearLayout(c);
        mid.setOrientation(LinearLayout.VERTICAL);
        TextView name = label(h, b.text, p.fg, Style.T_SMALL);
        name.setMaxLines(1);
        name.setEllipsize(TextUtils.TruncateAt.END);
        mid.addView(name);
        String say = Msg.t("obj.preview") + " " + b.text;
        if (b.artifact) say += Msg.t("usage.sep") + Msg.t("obj.artifact");
        if (err || wait) {
            TextView note = label(h, err ? Objs.errNote(st.word) + Msg.t("objc.retry_tap") : Msg.t("objc.importing"), err ? p.hotText : p.muted, Style.T_SMALL - 1);
            mid.addView(note);
            say += Msg.t("usage.sep") + (err ? Objs.errNote(st.word) : Msg.t("objc.importing_short"));
        } else if (b.artifact) {
            mid.addView(label(h, Msg.t("obj.artifact"), p.muted, Style.T_SMALL - 2));
        }
        a.addView(mid, new LinearLayout.LayoutParams(0, -2, 1));
        TextView go = label(h, Msg.t("obj.preview"), p.accentText, Style.T_SMALL);
        go.setTypeface(Style.bold(c));
        go.setPadding(h.dp(8), 0, 0, 0);
        a.addView(go, new LinearLayout.LayoutParams(-2, -2));
        a.setContentDescription(say + Msg.t("objc.tap_open"));
        a.setClickable(true);
        a.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                h.open(b);
            }
        });
        return a;
    }

    /** 画面の形のアイコン（角の丸い枠と、上のバーの線）。 */
    private static Drawable windowIcon(int color, final int w, final int h, final int stroke) {
        final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        paint.setColor(color);
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(stroke);
        return new Drawable() {
            @Override
            public void draw(Canvas cv) {
                Rect r = getBounds();
                float half = stroke / 2f;
                cv.drawRoundRect(r.left + half, r.top + half, r.right - half, r.bottom - half, stroke * 1.5f, stroke * 1.5f, paint);
                float bar = r.top + r.height() * 0.32f;
                cv.drawLine(r.left + half, bar, r.right - half, bar, paint);
            }

            @Override
            public int getIntrinsicWidth() {
                return w;
            }

            @Override
            public int getIntrinsicHeight() {
                return h;
            }

            @Override
            public void setAlpha(int alpha) {
                paint.setAlpha(alpha);
            }

            @Override
            public void setColorFilter(ColorFilter f) {
                paint.setColorFilter(f);
            }

            @Override
            public int getOpacity() {
                return PixelFormat.TRANSLUCENT;
            }
        };
    }

    /** カードの下の画像（覚えた縮めた画像があればすぐ・受け取った物は裏で縮めて・まだ無ければカード〈seen〉が見える所に来たら頼む）。 */
    private static void picture(final Host h, final FrameLayout slot, View seen, final Conv.Block b, Objs.Status st) {
        final String key = b.oid + "|" + b.osize;
        Bitmap bm = ObjImages.cached(key);
        if (bm != null) {
            thumb(h, slot, b, bm);
            return;
        }
        if (ObjImages.broken(key)) {
            slot.addView(label(h, Msg.t("objc.broken"), h.pal().hotText, Style.T_SMALL));
            return;
        }
        // 画像が出るまで、画像の場所を先に空けておく（1 枚届くたびに下の行が動く・まだ縮んだカードが画面に並んで全部の画像を一度に頼む、を防ぐ）
        if (st.state == Objs.State.READY || st.state == Objs.State.LOADING || st.state == Objs.State.NONE && h.canWant()) slot.setMinimumHeight(h.dp(THUMB_DP));
        if (st.state == Objs.State.READY) {
            slot.addView(label(h, Msg.t("objc.opening"), h.pal().muted, Style.T_SMALL));
            ObjImages.thumb(key, st.entry.data, h.dp(THUMB_DP), new ObjImages.Done() {
                public void got(final Bitmap bmp) {
                    h.swap(new Runnable() {
                        public void run() {
                            slot.removeAllViews();
                            slot.setMinimumHeight(0);
                            if (bmp == null) slot.addView(label(h, Msg.t("objc.broken"), h.pal().hotText, Style.T_SMALL));
                            else thumb(h, slot, b, bmp);
                        }
                    });
                }
            });
            return;
        }
        if (st.state == Objs.State.LOADING) {
            slot.addView(label(h, Msg.t("objc.loading_img"), h.pal().muted, Style.T_SMALL));
        } else if (st.state == Objs.State.NONE) {
            whenVisible(h, seen, b);
        }
    }

    private static void thumb(final Host h, FrameLayout slot, final Conv.Block b, Bitmap bm) {
        ImageView iv = new ImageView(h.ctx());
        iv.setImageBitmap(bm);
        iv.setScaleType(ImageView.ScaleType.FIT_START);
        iv.setAdjustViewBounds(true);
        iv.setMaxWidth(h.dp(THUMB_DP * 2));
        iv.setMaxHeight(h.dp(THUMB_DP));
        iv.setContentDescription(Msg.t("objc.img_desc", "name", b.text));
        iv.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                h.open(b);
            }
        });
        slot.addView(iv, new FrameLayout.LayoutParams(-2, -2));
    }

    /**
     * （以前の物を画像だけに戻した）: そのカードが画面に見えて SEEN_MS 続いたら中身を頼む（見える所に来た時だけ）。画面に付いた後・動かした後の度に見る。
     * 一度頼んだら外す。
     */
    static void whenVisible(final Host h, final View v, final Conv.Block b) {
        final Rect rc = new Rect();
        final boolean[] state = new boolean[2];   // 0＝待っている（頼む前）・1＝済み
        final Runnable check = new Runnable() {
            public void run() {
                state[0] = false;
                if (state[1] || !v.isAttachedToWindow()) return;
                if (v.getGlobalVisibleRect(rc) && rc.height() > 0) {
                    state[1] = true;
                    h.want(b);
                }
            }
        };
        final ViewTreeObserver.OnPreDrawListener pd = new ViewTreeObserver.OnPreDrawListener() {
            public boolean onPreDraw() {
                if (!state[1] && !state[0] && v.getGlobalVisibleRect(rc) && rc.height() > 0) {
                    state[0] = true;
                    h.handler().postDelayed(check, SEEN_MS);
                }
                return true;
            }
        };
        v.addOnAttachStateChangeListener(new View.OnAttachStateChangeListener() {
            public void onViewAttachedToWindow(View x) {
                x.getViewTreeObserver().addOnPreDrawListener(pd);
            }

            public void onViewDetachedFromWindow(View x) {
                x.getViewTreeObserver().removeOnPreDrawListener(pd);
                h.handler().removeCallbacks(check);
                state[0] = false;
            }
        });
        if (v.isAttachedToWindow()) v.getViewTreeObserver().addOnPreDrawListener(pd);
    }

    private static TextView label(Host h, String s, int color, int sp) {
        TextView t = new TextView(h.ctx());
        t.setText(s);
        t.setTextSize(sp);
        t.setTextColor(color);
        if (h.font() != null) t.setTypeface(h.font());
        return t;
    }

    /** 読み分けた Markdown（oid|大きさ ごと・16 本まで）。 */
    private static final java.util.LinkedHashMap<String, List<Md.Block>> MD = new java.util.LinkedHashMap<>();

    /**
     * Markdown の全画面の読む画面（スキンの地・今の Md の描き方・「保存」「閉じる」）。押した時に開く。
     * 文字にする・読み分けるのは裏のスレッド（長い物でも画面を止めない）・読み分けた物は覚える。開いた Dialog を返す（画面の側が回転・終了で閉じる）。
     */
    static Dialog read(final Host h, final Objs.Entry e) {
        final Context c = h.ctx();
        final Style.Pal p = h.pal();
        final Dialog d = new Dialog(c, android.R.style.Theme_Black_NoTitleBar_Fullscreen);
        Window w = d.getWindow();
        if (w != null) w.addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
        LinearLayout root = new LinearLayout(c);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(p.bg);
        TextView title = label(h, e.name, p.fg, Style.T_BODY);
        title.setTypeface(Style.bold(c));
        title.setMaxLines(1);
        title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        title.setPadding(h.dp(14), h.dp(12), h.dp(14), h.dp(8));
        root.addView(title, new LinearLayout.LayoutParams(-1, -2));
        ScrollView sv = new ScrollView(c);
        final LinearLayout body = new LinearLayout(c);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(h.dp(14), 0, h.dp(14), h.dp(14));
        final TextView wait = label(h, Msg.t("objc.opening"), p.muted, Style.T_SMALL + 1);
        body.addView(wait);
        sv.addView(body, new FrameLayout.LayoutParams(-1, -2));
        root.addView(sv, new LinearLayout.LayoutParams(-1, 0, 1));
        LinearLayout bar = new LinearLayout(c);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER);
        bar.setBackgroundColor(p.panel);
        int pad = h.dp(8);
        bar.setPadding(pad, pad, pad, pad);
        bar.addView(ObjImages.barButton(c, p, Msg.t("objc.save"), new View.OnClickListener() {
            public void onClick(View v) {
                ObjImages.bg(new Runnable() {   // 保存（ファイルへ書く）は裏のスレッド
                    public void run() {
                        final String err = ObjFiles.saveDoc(c, e);
                        ObjImages.main(new Runnable() {
                            public void run() {
                                Toast.makeText(c, err == null ? Msg.t("objc.saved") : err, Toast.LENGTH_SHORT).show();
                            }
                        });
                    }
                });
            }
        }));
        bar.addView(ObjImages.barButton(c, p, Msg.t("objc.close"), new View.OnClickListener() {
            public void onClick(View v) {
                d.dismiss();
            }
        }));
        root.addView(bar, new LinearLayout.LayoutParams(-1, -2));
        d.setContentView(root);
        d.show();
        Style.keepBold(d);
        final String mkey = e.oid + "|" + e.coSize;
        final byte[] data = e.data;
        ObjImages.bg(new Runnable() {
            public void run() {
                List<Md.Block> got;
                synchronized (MD) {
                    got = MD.get(mkey);
                }
                if (got == null) {
                    String text = Objs.text(data);
                    if (text.length() > MD_CHARS) text = text.substring(0, MD_CHARS) + "\n\n" + Msg.t("objc.cut");
                    got = Md.parse(text);
                    synchronized (MD) {
                        MD.put(mkey, got);
                        while (MD.size() > 16) MD.remove(MD.keySet().iterator().next());
                    }
                }
                final List<Md.Block> all = got;
                ObjImages.main(new Runnable() {
                    public void run() {
                        if (!d.isShowing()) return;
                        h.renderBlocks(body, all);
                    }
                });
            }
        });
        return d;
    }
}
