package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.app.Dialog;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Matrix;
import android.graphics.RectF;
import android.os.Handler;
import android.os.Looper;
import android.util.LruCache;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

import io.github.kobaaiapps.waai.core.Objs;

/**
 * 会話の流れの画像（サーバーの物の塊）を描く部品。小さな画像（一覧用の縮小）は裏のスレッドで開いて覚え（8MB まで）、
 * 全画面の拡大（つまんで拡大・ダブルタップ・保存）はこの中の Dialog。<b>壊れた画像（途中で切れた・拡張子と中身が違う）は null を返す＝落ちない</b>
 * （サーバーは小さい画像を画素まで確かめずにそのまま渡す）。
 */
final class ObjImages {
    private ObjImages() {
    }

    interface Done {
        /** bmp が null＝開けなかった（壊れている）。主のスレッドで呼ぶ。 */
        void got(Bitmap bmp);
    }

    private static final ExecutorService POOL = Executors.newSingleThreadExecutor();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    /** 一覧の小さな画像（キー＝oid|大きさ）。8MB まで・使っていない順に捨てる。壊れた画像は BROKEN を覚える。 */
    private static final LruCache<String, Bitmap> THUMBS = new LruCache<String, Bitmap>(8 * 1024 * 1024) {
        @Override
        protected int sizeOf(String k, Bitmap b) {
            return b.getByteCount();
        }
    };
    private static final java.util.Set<String> BROKEN = java.util.Collections.synchronizedSet(new java.util.HashSet<String>());

    /** 裏のスレッドで動かす（画像を開く・ファイルへ書く・Markdown を読み直す＝画面の流れを止めない）。 */
    static void bg(Runnable r) {
        POOL.execute(r);
    }

    /** 主のスレッドへ戻す。 */
    static void main(Runnable r) {
        MAIN.post(r);
    }

    static Bitmap cached(String key) {
        return THUMBS.get(key);
    }

    static boolean broken(String key) {
        return BROKEN.contains(key);
    }

    /**
     * 透明を持ち得る画像か（PNG の色の型が灰色・RGB 以外＝パレット・透明つき・GIF・WebP は透明があり得る）。
     * JPEG と、色の型が 0（灰色）・2（RGB）の PNG は透明が無い＝RGB_565 で開いて記憶を半分にできる。
     */
    static boolean mayHaveAlpha(byte[] d) {
        if (d.length >= 3 && (d[0] & 255) == 0xFF && (d[1] & 255) == 0xD8) return false;   // JPEG
        if (d.length > 25 && (d[0] & 255) == 0x89 && d[1] == 'P' && d[2] == 'N' && d[3] == 'G') return d[25] != 0 && d[25] != 2;   // IHDR の色の型
        return true;
    }

    /** 長い辺が max px 以内になる縮め方で開く（壊れていれば null）。small＝一覧の小さな画像（透明の無い画像は RGB_565・長い辺がちょうど max 以下になるまで縮める）。 */
    static Bitmap decode(byte[] data, int max, boolean small) {
        try {
            BitmapFactory.Options o = new BitmapFactory.Options();
            o.inJustDecodeBounds = true;
            BitmapFactory.decodeByteArray(data, 0, data.length, o);
            if (o.outWidth <= 0 || o.outHeight <= 0 || (long) o.outWidth * o.outHeight > 40_000_000L) return null;
            int sample = 1;
            while (Math.max(o.outWidth, o.outHeight) / (sample * 2) >= max) sample *= 2;
            BitmapFactory.Options d = new BitmapFactory.Options();
            d.inSampleSize = sample;
            if (small && !mayHaveAlpha(data)) d.inPreferredConfig = Bitmap.Config.RGB_565;
            Bitmap b = BitmapFactory.decodeByteArray(data, 0, data.length, d);
            if (small && b != null && Math.max(b.getWidth(), b.getHeight()) > max) {   // 2 の冪で落とした後もまだ大きい分を仕上げに縮める
                float k = (float) max / Math.max(b.getWidth(), b.getHeight());
                Bitmap s = Bitmap.createScaledBitmap(b, Math.max(1, Math.round(b.getWidth() * k)), Math.max(1, Math.round(b.getHeight() * k)), true);
                if (s != b) b.recycle();
                b = s;
            }
            return b;
        } catch (RuntimeException | OutOfMemoryError e) {
            return null;
        }
    }

    /** 一覧の小さな画像を裏で開く（開けたら覚えて主のスレッドで done・開けなければ BROKEN を覚えて null）。 */
    static void thumb(final String key, final byte[] data, final int maxPx, final Done done) {
        POOL.execute(new Runnable() {
            public void run() {
                final Bitmap b = decode(data, maxPx, true);
                if (b != null) THUMBS.put(key, b);
                else BROKEN.add(key);
                MAIN.post(new Runnable() {
                    public void run() {
                        done.got(b);
                    }
                });
            }
        });
    }

    /** つまんで拡大・ドラッグ・ダブルタップで 1 倍と 3 倍を行き来する画像（全画面用）。 */
    static final class ZoomView extends ImageView {
        private final Matrix m = new Matrix();
        private final float[] v = new float[9];
        private final ScaleGestureDetector sg;
        private float minScale = 1f, last0, last1;
        private long lastTap;
        private boolean multi;

        ZoomView(Context c) {
            super(c);
            setScaleType(ScaleType.MATRIX);
            sg = new ScaleGestureDetector(c, new ScaleGestureDetector.SimpleOnScaleGestureListener() {
                @Override
                public boolean onScale(ScaleGestureDetector d) {
                    scaleBy(d.getScaleFactor(), d.getFocusX(), d.getFocusY());
                    return true;
                }
            });
        }

        void fit() {
            if (getDrawable() == null || getWidth() == 0) return;
            float dw = getDrawable().getIntrinsicWidth(), dh = getDrawable().getIntrinsicHeight();
            if (dw <= 0 || dh <= 0) return;
            minScale = Math.min(getWidth() / dw, getHeight() / dh);
            m.reset();
            m.postScale(minScale, minScale);
            m.postTranslate((getWidth() - dw * minScale) / 2f, (getHeight() - dh * minScale) / 2f);
            setImageMatrix(m);
        }

        @Override
        protected void onSizeChanged(int w, int h, int ow, int oh) {
            super.onSizeChanged(w, h, ow, oh);
            fit();
        }

        private float scale() {
            m.getValues(v);
            return v[Matrix.MSCALE_X];
        }

        private void scaleBy(float f, float fx, float fy) {
            float s = scale(), to = Math.max(minScale, Math.min(minScale * 8f, s * f));
            m.postScale(to / s, to / s, fx, fy);
            clamp();
            setImageMatrix(m);
        }

        /** 画像が画面の外へ消えない（小さい間は真ん中・大きい間は端が画面の内）。 */
        private void clamp() {
            if (getDrawable() == null) return;
            RectF r = new RectF(0, 0, getDrawable().getIntrinsicWidth(), getDrawable().getIntrinsicHeight());
            m.mapRect(r);
            float dx = 0, dy = 0;
            if (r.width() <= getWidth()) dx = (getWidth() - r.width()) / 2f - r.left;
            else if (r.left > 0) dx = -r.left;
            else if (r.right < getWidth()) dx = getWidth() - r.right;
            if (r.height() <= getHeight()) dy = (getHeight() - r.height()) / 2f - r.top;
            else if (r.top > 0) dy = -r.top;
            else if (r.bottom < getHeight()) dy = getHeight() - r.bottom;
            m.postTranslate(dx, dy);
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            sg.onTouchEvent(e);
            int a = e.getActionMasked();
            if (a == MotionEvent.ACTION_DOWN) {
                last0 = e.getX();
                last1 = e.getY();
                multi = false;
                long now = e.getEventTime();
                if (now - lastTap < 300) {   // ダブルタップ
                    float s = scale();
                    scaleBy(s > minScale * 1.5f ? minScale / s : 3f, e.getX(), e.getY());
                    lastTap = 0;
                } else lastTap = now;
            } else if (a == MotionEvent.ACTION_POINTER_DOWN) {
                multi = true;
            } else if (a == MotionEvent.ACTION_MOVE && !multi && !sg.isInProgress() && e.getPointerCount() == 1) {
                m.postTranslate(e.getX() - last0, e.getY() - last1);
                last0 = e.getX();
                last1 = e.getY();
                clamp();
                setImageMatrix(m);
            } else if (a == MotionEvent.ACTION_POINTER_UP) {
                int i = e.getActionIndex() == 0 ? 1 : 0;
                last0 = e.getX(i);
                last1 = e.getY(i);
            }
            return true;
        }
    }

    /**
     * 全画面で見る（黒地・つまんで拡大・「保存」「閉じる」）。大きな画像は長い辺 2048 px までに縮めて開く（裏のスレッド）。
     * onSave は端末へ保存した結果の短い訳（null＝保存できた）を返す。
     */
    static Dialog show(final Context c, final Objs.Entry e, final Style.Pal p, final java.util.concurrent.Callable<String> onSave) {
        final Dialog d = new Dialog(c, android.R.style.Theme_Black_NoTitleBar_Fullscreen);
        Window w = d.getWindow();
        if (w != null) w.addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
        FrameLayout root = new FrameLayout(c);
        root.setBackgroundColor(0xFF000000);
        final ZoomView z = new ZoomView(c);
        root.addView(z, new FrameLayout.LayoutParams(-1, -1));
        final TextView wait = new TextView(c);
        wait.setText(Msg.t("objc.opening"));
        wait.setTextColor(0xFFDDDDDD);
        wait.setTextSize(16);
        root.addView(wait, new FrameLayout.LayoutParams(-2, -2, Gravity.CENTER));
        LinearLayout bar = new LinearLayout(c);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER);
        bar.setBackgroundColor(p.panel);   // 黒い画面の下の操作の帯だけ、スキンの面の色
        int pad = Math.round(8 * c.getResources().getDisplayMetrics().density);
        bar.setPadding(pad, pad, pad, pad);
        bar.addView(barButton(c, p, Msg.t("objc.save"), new View.OnClickListener() {
            public void onClick(View v) {
                bg(new Runnable() {   // 保存（ファイルへ書く）は裏のスレッド
                    public void run() {
                        String r;
                        try {
                            r = onSave.call();
                        } catch (Exception ex) {
                            r = Msg.t("objf.cant_save");
                        }
                        final String err = r;
                        main(new Runnable() {
                            public void run() {
                                Toast.makeText(c, err == null ? Msg.t("objf.saved_photos") : err, Toast.LENGTH_SHORT).show();
                            }
                        });
                    }
                });
            }
        }));
        bar.addView(barButton(c, p, Msg.t("objc.close"), new View.OnClickListener() {
            public void onClick(View v) {
                d.dismiss();
            }
        }));
        FrameLayout.LayoutParams bl = new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM);
        root.addView(bar, bl);
        d.setContentView(root);
        d.show();
        Style.keepBold(d);
        final byte[] data = e.data;
        POOL.execute(new Runnable() {
            public void run() {
                final Bitmap b = decode(data, 2048, false);
                MAIN.post(new Runnable() {
                    public void run() {
                        if (!d.isShowing()) return;
                        if (b == null) {
                            wait.setText(Msg.t("objc.broken"));
                            return;
                        }
                        wait.setVisibility(View.GONE);
                        z.setImageBitmap(b);
                        z.fit();
                    }
                });
            }
        });
        return d;
    }

    static TextView barButton(Context c, Style.Pal p, String label, View.OnClickListener l) {
        TextView t = new TextView(c);
        t.setText(label);
        t.setTextColor(p.fg);
        t.setTextSize(17);
        t.setGravity(Gravity.CENTER);
        float dd = c.getResources().getDisplayMetrics().density;
        t.setMinHeight(Math.round(48 * dd));
        t.setMinWidth(Math.round(96 * dd));
        t.setPadding(Math.round(16 * dd), 0, Math.round(16 * dd), 0);
        t.setOnClickListener(l);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, -2, 1);
        t.setLayoutParams(lp);
        t.setContentDescription(label);
        return t;
    }
}
