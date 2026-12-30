package io.github.kobaaiapps.waai;

import android.content.Context;
import android.graphics.PixelFormat;
import android.graphics.SurfaceTexture;
import android.opengl.EGL14;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLSurface;
import android.opengl.GLES11Ext;
import android.opengl.GLES20;
import android.os.Handler;
import android.os.HandlerThread;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * 動画を描く面。
 * 戻し手は SurfaceTexture（GL の外部テクスチャ）へ出し、GL のスレッドが画像が来るたびに、決めた所（dst）へ・切る範囲（clip）の中だけ描いて出す。
 * TextureView（画面の描き直しに乗って次のこまで出る）より 1 こま速い見込み。拡大・移動は描く所を替えて描き直すだけ。
 * SurfaceView の面が作り直されても SurfaceTexture は残る（戻し手は onStop・onStart で面を渡し直す時に作り直す）。
 * 描く仕事はいつも1つだけ投げる（画像と所の変わりをまとめて、来ていた画像を全部取り込んでから1回だけ出す）。
 * 作った後でも面を作れない・描けないのが続いたら TextureView に戻す（cb.failed）。
 * ★既定は切（⚙「映す面を GL で描く（試し）」）＝実機で色と速さを確かめてから既定にする（GL で読む時の色の変換は端末の GPU 任せ）。
 */
final class GlVideo extends SurfaceView implements SurfaceHolder.Callback {
    /** 戻し手へ渡す面ができた（画面のスレッドで呼ぶ）・GL で描けない（TextureView に戻す・画面のスレッドで1回だけ）。 */
    interface Cb {
        void surface(Surface s);

        void failed(String why);

        /** SurfaceTexture の時刻 tsNs の画像を描いて出し終えた（GL のスレッドから）。 */
        void presented(long tsNs);

        /**
         * 番号 id の画像が全体の一部だけを切った画像なら、全体の中の割合 {左, 上, 右, 下}（GL のスレッドから）。
         * 全体の画像・知らない画像は null。
         */
        float[] roiOf(long id);
    }

    private static final String VS = "attribute vec4 aPos;\nattribute vec4 aTex;\nuniform mat4 uTex;\nvarying vec2 vTex;\n"
            + "void main() {\n  gl_Position = aPos;\n  vTex = (uTex * aTex).xy;\n}\n";
    private static final String FS = "#extension GL_OES_EGL_image_external : require\nprecision mediump float;\nvarying vec2 vTex;\n"
            + "uniform samplerExternalOES sTex;\nvoid main() {\n  gl_FragColor = texture2D(sTex, vTex);\n}\n";
    // 下敷き（全体の画像を覚えた GL の 2D テクスチャ）を描く
    private static final String FS2 = "precision mediump float;\nvarying vec2 vTex;\n"
            + "uniform sampler2D sTex;\nvoid main() {\n  gl_FragColor = texture2D(sTex, vTex);\n}\n";
    private static final float[] IDENT = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    private static final float[] TEX = {0, 0, 1, 0, 0, 1, 1, 1};   // 左下・右下・左上・右上（SurfaceTexture の行列が上下を合わせる）
    private static final int FAILS = 3;                            // 描けないのがこの回数続いたら戻す
    private static final int BASE_LONG = 1280;                     // 下敷きの長い辺（範囲の外を埋めるだけ＝粗くてよい）
    private static final int BASE_FULL_MAX = 30;                   // 全体の画像が続く間に下敷きへ描き足すこま数の上限

    private final Cb cb;
    private final android.os.Handler ui = new android.os.Handler(android.os.Looper.getMainLooper());
    private final HandlerThread th = new HandlerThread("screen-gl", android.os.Process.THREAD_PRIORITY_DISPLAY);
    private final Handler gl;
    // GL のスレッドだけが触る
    private EGLDisplay dpy = EGL14.EGL_NO_DISPLAY;
    private EGLContext ctx = EGL14.EGL_NO_CONTEXT;
    private EGLConfig cfg;
    private EGLSurface pbuf = EGL14.EGL_NO_SURFACE, win = EGL14.EGL_NO_SURFACE;
    private int prog, tex, aPos, aTexLoc, uTex, sTex;
    private SurfaceTexture st;
    private Surface out;
    private final float[] stM = new float[16];
    private final FloatBuffer posB = ByteBuffer.allocateDirect(8 * 4).order(ByteOrder.nativeOrder()).asFloatBuffer();
    private final FloatBuffer texB = ByteBuffer.allocateDirect(8 * 4).order(ByteOrder.nativeOrder()).asFloatBuffer();
    private int winW, winH, fresh, fails, curWin;   // curWin＝今のウィンドウを作った面の回（GL のスレッド）
    private int winGen;                            // 面ができた回（画面のスレッド）
    private boolean haveFrame;
    // 今の画像の全体の中の割合（null＝全体）と下敷き（拡大している間・切った画像の間だけ覚える＝
    // 来た画像を全体の中の所へ描き足していく）。範囲の外（動かした直後で PC の範囲が追いつく前）は下敷きの粗い画像が見える
    private float[] curFrac;
    private int prog2, aPos2, aTex2, uTex2, sTex2, baseTex, baseFbo, baseW, baseH;
    private boolean baseValid, baseBroken;
    private int fullPaints;   // 続けて下敷きへ描き足した全体の画像の数
    private final FloatBuffer posB2 = ByteBuffer.allocateDirect(8 * 4).order(ByteOrder.nativeOrder()).asFloatBuffer();
    // 画面のスレッドが書き、GL のスレッドが読む（替わったら描き直す）
    private volatile float[] dst, clip;   // 面の上の px（左・上・右・下）。dst は全体の画像の所（切った画像は GL のスレッドがその中の所へ）
    private volatile boolean show, keepBase;   // keepBase＝拡大している（下敷きを覚えて描く）
    private volatile int bg = 0xFF000000, fill = 0xFF101010, corner;
    private volatile boolean dead, dropFrame;
    private final AtomicBoolean queued = new AtomicBoolean(), failSent = new AtomicBoolean();

    private final Runnable drawTask = new Runnable() {
        public void run() {
            queued.set(false);
            draw();
        }
    };

    GlVideo(Context c, Cb cb) {
        super(c);
        this.cb = cb;
        getHolder().setFormat(PixelFormat.RGBA_8888);   // EGL の設定と同じ形
        getHolder().addCallback(this);
        th.start();
        gl = new Handler(th.getLooper());
        texB.put(TEX).position(0);
        gl.post(new Runnable() {
            public void run() {
                try {
                    initGl();
                } catch (RuntimeException e) {
                    freeGl();
                    fail("作れない " + e);
                    return;
                }
                android.util.Log.i("remote", "画面: 動画は GL の面（SurfaceView）へ描く（1.26 から既定）");
                final Surface s = out;
                ui.post(new Runnable() {
                    public void run() {
                        if (!dead) GlVideo.this.cb.surface(s);
                    }
                });
            }
        });
    }

    /** GL のスレッドから: 描けない＝画面のスレッドで cb.failed を1回だけ（画面が戻し手に面を放させてから release して TextureView を作る）。 */
    private void fail(final String why) {
        android.util.Log.w("remote", "画面: GL で描けない＝TextureView に戻す " + why);
        if (!failSent.compareAndSet(false, true)) return;
        ui.post(new Runnable() {
            public void run() {
                cb.failed(why);
            }
        });
    }

    /**
     * 映す画像の所（面の上の px）と切る範囲。on が false なら何も描かない。bgColor＝パネルの地の色（パッドの角の外に見える）・
     * padFill＝パッドの塗りの色（穴の外＝ずれた1こまに覗いても目立たない色）・radius＝パッドの角の丸み（px）。画面のスレッドから。
     */
    void place(float[] d, float[] c, boolean on, int bgColor, int padFill, int radius) {
        place(d, c, on, bgColor, padFill, radius, false);
    }

    /** zoomed＝拡大している（範囲だけの画像が来る・下敷きを覚えて範囲の外を埋める）。 */
    void place(float[] d, float[] c, boolean on, int bgColor, int padFill, int radius, boolean zoomed) {
        float[] d0 = dst, c0 = clip;
        boolean same = on == show && bgColor == bg && padFill == fill && radius == corner && zoomed == keepBase
                && java.util.Arrays.equals(d, d0) && java.util.Arrays.equals(c, c0);
        dst = d == null ? null : d.clone();
        clip = c == null ? null : c.clone();
        show = on;
        keepBase = zoomed;
        bg = bgColor;
        fill = padFill;
        corner = radius;
        if (!same) schedule();
    }

    /** 戻し手に面を渡し直す・放させる時（onStop・onStart）: 前の画像を描かない。 */
    void forgetFrame() {
        dropFrame = true;
        schedule();
    }

    private void schedule() {
        if (!dead && queued.compareAndSet(false, true)) gl.post(drawTask);
    }

    /** しまう（画面を閉じる・戻す時・画面のスレッドから）。戻し手に面を放させてから呼ぶ。 */
    void release() {
        if (dead) return;
        dead = true;
        final CountDownLatch done = new CountDownLatch(1);
        if (gl.postAtFrontOfQueue(new Runnable() {
            public void run() {
                freeGl();
                done.countDown();
            }
        })) {
            try {
                done.await(500, TimeUnit.MILLISECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }
        th.quitSafely();
    }

    // ---- SurfaceHolder（画面のスレッド）。面を作る・無くす時は GL のスレッドが済ませるまで待つ（無くした面へ描かない・待ち行列の先頭へ）

    public void surfaceCreated(SurfaceHolder h) {
    }

    public void surfaceChanged(final SurfaceHolder h, int format, final int w, final int hh) {
        final int g = ++winGen;
        runGl(new Runnable() {
            public void run() {
                try {
                    makeWindow(h.getSurface(), w, hh, g);
                } catch (RuntimeException e) {
                    fail("面 " + e);
                }
            }
        });
    }

    public void surfaceDestroyed(SurfaceHolder h) {
        // 待ちが時間切れの後に次の面の仕事が先頭に積まれると「作る→外す」の順になる＝外すのは自分が出された時のウィンドウだけ
        final int g = winGen;
        runGl(new Runnable() {
            public void run() {
                if (curWin == g) dropWindow();
            }
        });
    }

    private void runGl(final Runnable r) {
        if (dead) return;
        final CountDownLatch done = new CountDownLatch(1);
        boolean posted = gl.postAtFrontOfQueue(new Runnable() {
            public void run() {
                try {
                    r.run();
                } catch (RuntimeException e) {
                    android.util.Log.w("remote", "画面: GL の面 " + e);
                } finally {
                    done.countDown();
                }
            }
        });
        if (!posted) return;
        try {
            done.await(500, TimeUnit.MILLISECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    // ---- GL のスレッド

    private void initGl() {
        dpy = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
        int[] v = new int[2];
        if (dpy == EGL14.EGL_NO_DISPLAY || !EGL14.eglInitialize(dpy, v, 0, v, 1)) throw new RuntimeException("eglInitialize");
        int[] attr = {EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8, EGL14.EGL_ALPHA_SIZE, 8,
                EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT, EGL14.EGL_SURFACE_TYPE, EGL14.EGL_WINDOW_BIT | EGL14.EGL_PBUFFER_BIT,
                EGL14.EGL_NONE};
        EGLConfig[] cs = new EGLConfig[1];
        int[] n = new int[1];
        if (!EGL14.eglChooseConfig(dpy, attr, 0, cs, 0, 1, n, 0) || n[0] < 1) throw new RuntimeException("eglChooseConfig");
        cfg = cs[0];
        ctx = EGL14.eglCreateContext(dpy, cfg, EGL14.EGL_NO_CONTEXT, new int[]{EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE}, 0);
        if (ctx == EGL14.EGL_NO_CONTEXT) throw new RuntimeException("eglCreateContext");
        pbuf = EGL14.eglCreatePbufferSurface(dpy, cfg, new int[]{EGL14.EGL_WIDTH, 1, EGL14.EGL_HEIGHT, 1, EGL14.EGL_NONE}, 0);
        if (!EGL14.eglMakeCurrent(dpy, pbuf, pbuf, ctx)) throw new RuntimeException("eglMakeCurrent");
        prog = program(VS, FS);
        aPos = GLES20.glGetAttribLocation(prog, "aPos");
        aTexLoc = GLES20.glGetAttribLocation(prog, "aTex");
        uTex = GLES20.glGetUniformLocation(prog, "uTex");
        sTex = GLES20.glGetUniformLocation(prog, "sTex");
        prog2 = program(VS, FS2);   // 下敷き
        aPos2 = GLES20.glGetAttribLocation(prog2, "aPos");
        aTex2 = GLES20.glGetAttribLocation(prog2, "aTex");
        uTex2 = GLES20.glGetUniformLocation(prog2, "uTex");
        sTex2 = GLES20.glGetUniformLocation(prog2, "sTex");
        int[] t = new int[1];
        GLES20.glGenTextures(1, t, 0);
        tex = t[0];
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, tex);
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR);
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR);
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE);
        GLES20.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE);
        st = new SurfaceTexture(tex);
        st.setOnFrameAvailableListener(new SurfaceTexture.OnFrameAvailableListener() {
            public void onFrameAvailable(SurfaceTexture s) {   // GL のスレッド（gl の Handler）
                fresh++;
                schedule();
            }
        }, gl);
        out = new Surface(st);
    }

    private static int program(String vs, String fs) {
        int v = shader(GLES20.GL_VERTEX_SHADER, vs), f = shader(GLES20.GL_FRAGMENT_SHADER, fs);
        int p = GLES20.glCreateProgram();
        GLES20.glAttachShader(p, v);
        GLES20.glAttachShader(p, f);
        GLES20.glLinkProgram(p);
        int[] ok = new int[1];
        GLES20.glGetProgramiv(p, GLES20.GL_LINK_STATUS, ok, 0);
        if (ok[0] == 0) throw new RuntimeException("link: " + GLES20.glGetProgramInfoLog(p));
        return p;
    }

    private static int shader(int type, String src) {
        int s = GLES20.glCreateShader(type);
        GLES20.glShaderSource(s, src);
        GLES20.glCompileShader(s);
        int[] ok = new int[1];
        GLES20.glGetShaderiv(s, GLES20.GL_COMPILE_STATUS, ok, 0);
        if (ok[0] == 0) throw new RuntimeException("shader: " + GLES20.glGetShaderInfoLog(s));
        return s;
    }

    private void makeWindow(Surface s, int w, int h, int g) {
        if (ctx == EGL14.EGL_NO_CONTEXT || dead) return;
        dropWindow();
        win = EGL14.eglCreateWindowSurface(dpy, cfg, s, new int[]{EGL14.EGL_NONE}, 0);
        if (win == EGL14.EGL_NO_SURFACE) throw new RuntimeException("eglCreateWindowSurface 0x" + Integer.toHexString(EGL14.eglGetError()));
        curWin = g;
        winW = w;
        winH = h;
        baseBroken = false;   // 面ができ直したら下敷きを作れるか試し直す（一時のメモリ不足で起動の間ずっと無しにしない）
        draw();
    }

    private void dropWindow() {
        if (win == EGL14.EGL_NO_SURFACE) return;
        EGL14.eglMakeCurrent(dpy, pbuf, pbuf, ctx);
        EGL14.eglDestroySurface(dpy, win);
        win = EGL14.EGL_NO_SURFACE;
    }

    /** 来ていた画像を全部取り込み（面が無い間も＝戻し手を詰まらせない）、ウィンドウがあれば1回だけ描いて出す。 */
    private void draw() {
        if (ctx == EGL14.EGL_NO_CONTEXT || dead) return;
        EGLSurface target = win != EGL14.EGL_NO_SURFACE ? win : pbuf;   // つなぐのは1回
        if (!EGL14.eglMakeCurrent(dpy, target, target, ctx)) {
            failCount("eglMakeCurrent 0x" + Integer.toHexString(EGL14.eglGetError()));
            return;
        }
        if (dropFrame) {
            dropFrame = false;
            haveFrame = false;
            baseValid = false;
            curFrac = null;
        }
        boolean latched = false;
        for (; fresh > 0; fresh--) {   // 溜まった画像は全部取り込み、描くのは一番新しい1枚
            try {
                st.updateTexImage();
                st.getTransformMatrix(stM);
                haveFrame = true;
                latched = true;
            } catch (RuntimeException e) {
                android.util.Log.w("remote", "画面: GL の絵を取り込めない " + e);
                fresh = 0;
                break;
            }
        }
        float[] d = dst, cl = clip;
        if (latched) curFrac = cb.roiOf(st.getTimestamp() / 1000000L);   // 番号＝戻し手の時刻（番号×10^6 ns）
        // 拡大している（サーバーが範囲を受ける）・切った画像の間は下敷きを覚える（来た画像を全体の中の所へ描き足す）。全体の画像で拡大して
        // いなければ捨てる。全体の画像が続く間（PC が切らない＝USB の原寸・頼みが届く前）の描き足しは BASE_FULL_MAX こまで止める（GPU）
        boolean roiNow = curFrac != null;
        if (!keepBase && !roiNow || d == null) {
            baseValid = false;
            fullPaints = 0;
        } else if (haveFrame && (latched || !baseValid) && (roiNow || !baseValid || fullPaints < BASE_FULL_MAX)) {
            paintBase(d);
            fullPaints = roiNow ? 0 : fullPaints + 1;
        }
        if (win == EGL14.EGL_NO_SURFACE) return;
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);   // 下敷きを描いた後はウィンドウへ（同じ context）
        GLES20.glViewport(0, 0, winW, winH);
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        clearColor(fill);   // 穴の外はパッドの塗りと同じ色（ずれた1こまに覗いても目立たない）
        int r = Math.min(corner, Math.min(winW, winH) / 2);
        if (r > 0) {   // パッドの丸い角の外はパネルの地の色
            GLES20.glEnable(GLES20.GL_SCISSOR_TEST);
            int[][] cs = {{0, 0}, {winW - r, 0}, {0, winH - r}, {winW - r, winH - r}};
            for (int[] c : cs) {
                GLES20.glScissor(c[0], c[1], r, r);
                clearColor(bg);
            }
            GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        }
        boolean drew = show && haveFrame && d != null && winW > 0 && winH > 0;
        if (drew) {
            if (baseValid && roiNow) drawBase(d, cl);   // 切った画像の時だけ、範囲の外は下敷き（全体の画像は全部を覆う）
            float[] fc = curFrac;
            drawQuad(fc == null ? d : fracDst(d, fc), cl);   // 切った画像は全体の中の所へ
        }
        if (!EGL14.eglSwapBuffers(dpy, win)) failCount("eglSwapBuffers 0x" + Integer.toHexString(EGL14.eglGetError()));
        else {
            fails = 0;
            if (latched && drew) cb.presented(st.getTimestamp());   // 新しい画像を出し終えた（描いた時だけ）
        }
    }

    /** 全体を d に描く時、全体の中の割合 f の所。 */
    private static float[] fracDst(float[] d, float[] f) {
        float w = d[2] - d[0], h = d[3] - d[1];
        return new float[]{d[0] + f[0] * w, d[1] + f[1] * h, d[0] + f[2] * w, d[1] + f[3] * h};
    }

    /**
     * 今の画像を下敷き（全体の画像の 2D テクスチャ）の中の所へ描き足す。下敷きは全体の縦横の比（d の比）で長い辺 BASE_LONG。
     * 比が替わった・まだ無い時は作り直して地の色で塗る（全体の画像が来れば全部、切った画像ならその所だけ埋まる）。失敗したら覚えない。
     */
    private void paintBase(float[] d) {
        float w = d[2] - d[0], h = d[3] - d[1];
        if (w <= 1 || h <= 1 || baseBroken) return;
        int bw = w >= h ? BASE_LONG : Math.max(16, Math.round(BASE_LONG * w / h));
        int bh = w >= h ? Math.max(16, Math.round(BASE_LONG * h / w)) : BASE_LONG;
        boolean fresh0 = !baseValid;
        if (baseTex == 0 || Math.abs(bw - baseW) > 2 || Math.abs(bh - baseH) > 2) {
            freeBase();
            int[] t = new int[1];
            GLES20.glGenTextures(1, t, 0);
            baseTex = t[0];
            GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, baseTex);
            GLES20.glTexImage2D(GLES20.GL_TEXTURE_2D, 0, GLES20.GL_RGBA, bw, bh, 0, GLES20.GL_RGBA, GLES20.GL_UNSIGNED_BYTE, null);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE);
            GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE);
            GLES20.glGenFramebuffers(1, t, 0);
            baseFbo = t[0];
            GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, baseFbo);
            GLES20.glFramebufferTexture2D(GLES20.GL_FRAMEBUFFER, GLES20.GL_COLOR_ATTACHMENT0, GLES20.GL_TEXTURE_2D, baseTex, 0);
            if (GLES20.glCheckFramebufferStatus(GLES20.GL_FRAMEBUFFER) != GLES20.GL_FRAMEBUFFER_COMPLETE) {
                GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);
                freeBase();
                baseBroken = true;   // 作れない端末で毎こま作り直さない（この GL の間は下敷きなし＝範囲の外は地の色）
                android.util.Log.w("remote", "画面: 下敷き（FBO）を作れない＝範囲の外は地の色");
                return;
            }
            baseW = bw;
            baseH = bh;
            fresh0 = true;
        }
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, baseFbo);
        GLES20.glViewport(0, 0, baseW, baseH);
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
        if (fresh0) clearColor(fill);
        float[] f = curFrac;
        float[] q = f == null ? new float[]{0, 0, baseW, baseH} : new float[]{f[0] * baseW, f[1] * baseH, f[2] * baseW, f[3] * baseH};
        drawQuad(q, null, baseW, baseH);
        GLES20.glBindFramebuffer(GLES20.GL_FRAMEBUFFER, 0);
        baseValid = true;
    }

    /** 下敷きを全体の所 d へ（切る範囲 cl の中）。 */
    private void drawBase(float[] d, float[] cl) {
        if (!scissor(cl)) return;
        posB2.clear();
        posB2.put(io.github.kobaaiapps.waai.core.Screen.ndcQuad(d, winW, winH)).position(0);
        GLES20.glUseProgram(prog2);
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, baseTex);
        GLES20.glUniform1i(sTex2, 0);
        GLES20.glUniformMatrix4fv(uTex2, 1, false, IDENT, 0);
        GLES20.glEnableVertexAttribArray(aPos2);
        GLES20.glVertexAttribPointer(aPos2, 2, GLES20.GL_FLOAT, false, 0, posB2);
        GLES20.glEnableVertexAttribArray(aTex2);
        GLES20.glVertexAttribPointer(aTex2, 2, GLES20.GL_FLOAT, false, 0, texB);
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4);
        GLES20.glDisableVertexAttribArray(aPos2);
        GLES20.glDisableVertexAttribArray(aTex2);
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, 0);   // 次に下敷きの FBO へ描く時に下敷きが付いたままにしない
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
    }

    private void freeBase() {
        if (baseFbo != 0) GLES20.glDeleteFramebuffers(1, new int[]{baseFbo}, 0);
        if (baseTex != 0) GLES20.glDeleteTextures(1, new int[]{baseTex}, 0);
        baseFbo = baseTex = baseW = baseH = 0;
        baseValid = false;
    }

    private void failCount(String why) {
        if (++fails >= FAILS) fail(why);
    }

    private static void clearColor(int c) {
        GLES20.glClearColor(((c >> 16) & 255) / 255f, ((c >> 8) & 255) / 255f, (c & 255) / 255f, 1f);
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT);
    }

    /** 切る範囲 cl（ウィンドウの px）を GL の切りに。cl が null なら切らない。範囲が空なら false（描かない）。 */
    private boolean scissor(float[] cl) {
        if (cl == null) return true;
        int x0 = Math.max(0, (int) Math.floor(cl[0])), x1 = Math.min(winW, (int) Math.ceil(cl[2]));
        int y0 = Math.max(0, (int) Math.floor(cl[1])), y1 = Math.min(winH, (int) Math.ceil(cl[3]));
        if (x1 <= x0 || y1 <= y0) return false;
        GLES20.glEnable(GLES20.GL_SCISSOR_TEST);
        GLES20.glScissor(x0, winH - y1, x1 - x0, y1 - y0);   // GL は左下が原点
        return true;
    }

    private void drawQuad(float[] d, float[] cl) {
        drawQuad(d, cl, winW, winH);
    }

    /** 外部テクスチャ（今の画像）を w×h の面（ウィンドウか下敷き）の d の所へ。 */
    private void drawQuad(float[] d, float[] cl, int w, int h) {
        if (!scissor(cl)) return;
        posB.clear();
        posB.put(io.github.kobaaiapps.waai.core.Screen.ndcQuad(d, w, h)).position(0);
        GLES20.glUseProgram(prog);
        GLES20.glActiveTexture(GLES20.GL_TEXTURE0);
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, tex);
        GLES20.glUniform1i(sTex, 0);
        GLES20.glUniformMatrix4fv(uTex, 1, false, stM, 0);
        GLES20.glEnableVertexAttribArray(aPos);
        GLES20.glVertexAttribPointer(aPos, 2, GLES20.GL_FLOAT, false, 0, posB);
        GLES20.glEnableVertexAttribArray(aTexLoc);
        GLES20.glVertexAttribPointer(aTexLoc, 2, GLES20.GL_FLOAT, false, 0, texB);
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4);
        GLES20.glDisableVertexAttribArray(aPos);
        GLES20.glDisableVertexAttribArray(aTexLoc);
        GLES20.glDisable(GLES20.GL_SCISSOR_TEST);
    }

    private void freeGl() {
        dropWindow();
        if (out != null) {
            out.release();
            out = null;
        }
        if (st != null) {
            st.release();
            st = null;
        }
        if (ctx != EGL14.EGL_NO_CONTEXT) {
            freeBase();
            if (tex != 0) GLES20.glDeleteTextures(1, new int[]{tex}, 0);
            if (prog != 0) GLES20.glDeleteProgram(prog);
            if (prog2 != 0) GLES20.glDeleteProgram(prog2);
            EGL14.eglMakeCurrent(dpy, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT);
            if (pbuf != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(dpy, pbuf);
            EGL14.eglDestroyContext(dpy, ctx);
            EGL14.eglTerminate(dpy);
            ctx = EGL14.EGL_NO_CONTEXT;
        }
    }
}
