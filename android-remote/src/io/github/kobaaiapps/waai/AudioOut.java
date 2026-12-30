package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTimestamp;
import android.media.AudioTrack;
import android.media.MediaCodec;
import android.media.MediaFormat;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.ShortBuffer;

import io.github.kobaaiapps.waai.core.Audio;

/**
 * PC の音をスマホで鳴らす。
 * - 受けた行（Link の読むスレッド）は溜め（Audio.Jit）へ。AAC は MediaCodec（audio/mp4a-latm・生の枠・csd-0＝スマホが作る ASC）で戻してから溜めへ
 *   （戻すのは自分のスレッド＝読むスレッドを待たせない）。鳴らすスレッドが溜めから 5〜10ms 分ずつ取り出して AudioTrack へ書く（AudioTrack は鳴らすスレッドだけが触る）。
 * - AudioTrack: PERFORMANCE_MODE_LOW_LATENCY・受けた形の率（スマホの出力の率を頼んでいる）・モノ・16bit・USAGE_MEDIA。入にした時に作る。
 *   溜めは大きめで作り setBufferSizeInFrames で 2 こまへ下げる（溜めに音があったのに途切れた＝鳴らすスレッドの遅れの時だけ 1 こま上げ・上限 4 こまか 20ms・
 *   20 秒途切れなければ 1 こま戻す）。空振り（溜めの目安を上げる）は出口が途切れて、その前 40ms の内に溜めが空だった時だけ。
 * - 鳴り終わって 10 秒は無音を書いて出口を起こしておく（Android が出口を休ませると次の出だしが 約 130ms 遅れる）・過ぎたら pause・flush（電池）・
 *   次の鳴りで play。入の間は AudioTrack を放さない（30 秒何も来なければ AAC の戻し手だけ放す）。止める（前から外れた・入を切った）時に放す。
 * - 形（p48・a48 等）・接続が替わったら溜めと戻し手を作り直す。
 * - 記録: 5 秒ごとの audio: の行（受けている間だけ）・鳴り始めごとの audio-onset: の行（鳴った最初のサンプルがスピーカーへ出た時刻）。
 */
final class AudioOut {
    interface Cb {
        /** 鳴っている途中の空振り・行の番号の飛び（n 回・飛びは 1 か所で 1 回）＝AAC の詰まりの数え（呼ぶ側が AAC の時だけ数える）。鳴らすスレッド・読むスレッドから。 */
        void choke(int n, boolean gap);   // gap＝行の番号の飛び（サーバーが捨てた＝道が細い）・false＝空振り
    }

    // （実機スマホ: 出口を止めて 3 秒ほどで Android の音の出口が休み、次の音の出だしが 約 130ms 遅れた＝着いてから鳴るまで
    // 70→200ms）: 鳴り終わってから PAUSE_MS は開けたまま（続けて鳴る音を速く・空の間の電池は 10 秒分だけ）
    static final long PAUSE_MS = 10000, RELEASE_MS = 30000, LOG_MS = 5000, ONSET_GIVEUP_MS = 1000;
    /** 鳴りの途中でこれだけ行が来なければ溜めを諦める・出口の溜めを 1 こま戻すまでの途切れの無い間・出口の途切れを溜めの空に結びつける間。 */
    static final long STALL_MS = 1000, TRACK_CALM_MS = 20000, DRY_LINK_MS = 40;

    private final int burst;
    private final Cb cb;
    private final Object lock = new Object();
    // ---- lock の中
    private boolean enabled;
    private int warm;                       // 前もって AudioTrack を作る率（スマホの出力の率）
    private Audio.Jit jit;
    private String fmt;                     // 今の形（p48・a48 等）
    private int key = Integer.MIN_VALUE;    // 接続（道と何回目か）
    private long lastSeq = -1;
    private long inEnd = -1;                // 受けた最後の行の終わりの pos（サーバーが流れを作り直したかを見る）
    private long kMs = -1, kAt = -1;        // 最後の鳴り始め（k=1）の行の ms と着いた時刻（記録用）
    private int gen;                        // 形・接続が替わった数（古い戻し手の出力を捨てる）
    private Thread player;
    private long lastIn;                    // 最後に行を受けた時刻（uptime）
    private HandlerThread decTh;
    private Handler decH;
    // 記録（5 秒ごと）
    private long logAt, lines, bytes, skips, lagMin = Long.MAX_VALUE, lagMax = Long.MIN_VALUE, trackUnders;
    private int kbps;
    // ---- 戻すスレッドだけ
    private MediaCodec dec;
    private int decGen = -1, decRate, decCh = 1;
    private long decBase, decFailAt;
    private final java.util.ArrayDeque<Integer> freeIn = new java.util.ArrayDeque<>();
    private final java.util.ArrayDeque<long[]> inPos = new java.util.ArrayDeque<>();   // {pos}（inData と同じ並び）
    private final java.util.ArrayDeque<byte[]> inData = new java.util.ArrayDeque<>();
    private final java.util.HashMap<Long, Long> starts = new java.util.HashMap<>();     // 鳴り始めの枠の pos → ms

    AudioOut(int burst, Cb cb) {
        this.burst = burst > 0 ? burst : 256;
        this.cb = cb;
    }

    /** 鳴らしてよい（入・前）。 */
    void on(int rate) {
        synchronized (lock) {
            enabled = true;
            warm = rate;
            startPlayer();   // AudioTrack を前もって作る（最初の音を待たせない）
        }
    }

    private int warmRate() {
        synchronized (lock) {
            return warm;
        }
    }

    /** 止める（前から外れた・入を切った）: 溜めを捨て、AudioTrack と戻し手を放す。この後に来た行は捨てる。 */
    void stop() {
        synchronized (lock) {
            enabled = false;
            reset();
            quitDec();
            lock.notifyAll();
        }
    }

    /** lock の中: 戻すスレッドに戻し手を放させて終える（次の AAC の行で作り直す）。 */
    private void quitDec() {
        Handler h = decH;
        HandlerThread t = decTh;
        decH = null;
        decTh = null;
        if (h == null) return;
        h.post(new Runnable() {
            public void run() {
                closeDec();
            }
        });
        t.quitSafely();   // 並んでいる物（上の closeDec まで）を済ませてから終わる
    }

    /** lock の中: 溜め・形・番号を捨てる（戻し手は次の行で作り直す）。 */
    private void reset() {
        gen++;
        jit = null;
        fmt = null;
        lastSeq = -1;
        inEnd = -1;
    }

    /** 読むスレッドから（Link の deliver の中＝速く返す）: 音の 1 行。key＝接続（替わったら作り直す）・usb＝USB の道（目安の溜め）・sayKbps＝言った速さ（記録用）。 */
    void frame(int key, Audio.Frame f, boolean usb, int sayKbps) {
        int miss = 0, g;
        Handler h = null;
        synchronized (lock) {
            if (!enabled) return;
            long now = SystemClock.uptimeMillis();
            if (key != this.key) {   // 新しい接続＝番号も 1 から
                this.key = key;
                reset();
            }
            int base = Audio.baseMs(f.aac, usb);
            // 同じ形の名前（a48）でも、サーバーが流れを作り直した（128⇔96・撮り手の起こし直し）時は pos が 0 近くから
            // 数え直す＝鳴り始めで pos が戻ったら溜めと戻し手を作り直す（前の基準のままだと新しい枠を全部捨てて鳴らなかった）
            boolean restart = jit != null && Audio.restarted(f.k, f.pos, inEnd);
            if (jit == null || !f.fmt.equals(fmt) || restart) {   // 形が替わった＝溜めと戻し手を作り直す（番号は接続の中で続く）
                long seq = lastSeq;
                if (jit != null) reset();
                lastSeq = seq;
                if (!f.aac) quitDec();
                fmt = f.fmt;
                jit = new Audio.Jit(f.rate, base);
                // 戻し手が最後の枠を抱えても鳴り終わりにする（実機スマホの OMX.google.aac.decoder: 1 枠では足りず、鳴りの
                // 終わりごとに空振りに数えて目安が 150→330ms・3 回で 96 へ落ちた＝3 枠＝64ms・鳴りの尾の無音）
                if (f.aac) jit.endSlack(Audio.AAC_END_SLACK);
            } else {
                jit.setBase(base);
            }
            inEnd = f.pos + (f.aac ? (long) f.lens.length * Audio.AAC_SAMPLES : f.data.length / 2);
            // 鳴り始めの行の番号の飛びは数えない（無音の間・サーバーが形を替えて並べた行を捨てた＝詰まりではない）
            if (lastSeq >= 0 && f.seq > lastSeq + 1 && !f.k) miss = (int) Math.min(1000, f.seq - lastSeq - 1);
            if (f.seq > lastSeq) lastSeq = f.seq;
            skips += miss;
            lines++;
            bytes += f.data.length;
            kbps = sayKbps;
            if (f.k) {
                kMs = f.ms;
                kAt = f.at;
            }
            lagMin = Math.min(lagMin, f.at - f.ms);
            lagMax = Math.max(lagMax, f.at - f.ms);
            lastIn = now;
            g = gen;
            if (!f.aac) {
                short[] s = Audio.pcm16(f.data);
                jit.put(f.pos, f.k, f.ms, s, 0, s.length, now);
                lock.notifyAll();
            } else {
                h = decHandler();
            }
            startPlayer();
        }
        if (h != null) {
            final int fg = g;
            final Audio.Frame ff = f;
            h.post(new Runnable() {
                public void run() {
                    feed(fg, ff);
                }
            });
        }
        if (miss > 0) cb.choke(1, true);   // 番号の飛び 1 か所＝1 回（捨てた行の数は記録の skip に）
    }

    /** 読むスレッドから: 鳴り終わり（pos まで鳴らしたら止める・空振りに数えない）。 */
    void end(int key, long seq, long pos) {
        int miss = 0;
        synchronized (lock) {
            if (!enabled || key != this.key || jit == null) return;
            if (lastSeq >= 0 && seq > lastSeq + 1) miss = (int) Math.min(1000, seq - lastSeq - 1);
            if (seq > lastSeq) lastSeq = seq;
            skips += miss;
            lastIn = SystemClock.uptimeMillis();
            jit.end(pos);
            lock.notifyAll();
        }
        if (miss > 0) cb.choke(1, true);
    }

    // ---- AAC を戻す（自分のスレッド・MediaCodec の知らせもこのスレッド）

    private Handler decHandler() {   // lock の中
        if (decH == null) {
            decTh = new HandlerThread("audio-dec");
            decTh.start();
            decH = new Handler(decTh.getLooper());
            decH.post(new Runnable() {
                public void run() {
                    raise(android.os.Process.THREAD_PRIORITY_AUDIO);
                }
            });
        }
        return decH;
    }

    /** 今のスレッドの優先を上げる（音の優先はアプリに許されない端末がある＝断られたらそのまま）。 */
    private static void raise(int prio) {
        try {
            android.os.Process.setThreadPriority(prio);
        } catch (RuntimeException e) {
            android.util.Log.i("remote", "audio: 糸の優先を上げられない " + e);
        }
    }

    private int gen() {
        synchronized (lock) {
            return gen;
        }
    }

    private void feed(int g, Audio.Frame f) {
        if (g != gen()) return;   // 形・接続が替わった後の古い行
        if (dec == null && SystemClock.uptimeMillis() - decFailAt < 2000) return;   // 作れない・止まった直後は 2 秒待つ（行ごとに作り直さない）
        if (dec == null || decGen != g || decRate != f.rate) openDec(g, f.rate, f.pos);
        if (dec == null) return;
        int off = 0;
        for (int j = 0; j < f.lens.length; j++) {
            long pos = f.pos + (long) j * Audio.AAC_SAMPLES;
            byte[] b = java.util.Arrays.copyOfRange(f.data, off, off + f.lens[j]);
            off += f.lens[j];
            if (pos < decBase) continue;
            if (j == 0 && f.k) starts.put(pos, f.ms);
            inPos.add(new long[]{pos});
            inData.add(b);
        }
        while (inData.size() > 64) {   // 戻し手が止まっている＝古い方から捨てる
            inData.poll();
            inPos.poll();
        }
        if (starts.size() > 64) starts.clear();
        pump();
    }

    private void pump() {
        MediaCodec c = dec;
        while (c != null && !freeIn.isEmpty() && !inData.isEmpty()) {
            int i = freeIn.poll();
            byte[] b = inData.poll();
            long pos = inPos.poll()[0];
            try {
                ByteBuffer in = c.getInputBuffer(i);
                if (in == null) continue;
                in.clear();
                in.put(b);
                c.queueInputBuffer(i, 0, b.length, (pos - decBase) * 1000000L / decRate, 0);
            } catch (RuntimeException e) {
                android.util.Log.w("remote", "audio: AAC を戻し手へ入れられない " + e);
                dropDec();
                return;
            }
        }
    }

    private void openDec(final int g, int rate, long base) {
        closeDec();
        byte[] asc = Audio.asc(rate);
        Handler h = decHandlerNow();
        if (asc == null || h == null) return;
        MediaCodec c = null;
        try {
            MediaFormat mf = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, rate, 1);
            mf.setInteger(MediaFormat.KEY_IS_ADTS, 0);
            mf.setByteBuffer("csd-0", ByteBuffer.wrap(asc));
            c = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_AUDIO_AAC);
            c.setCallback(new MediaCodec.Callback() {
                @Override
                public void onInputBufferAvailable(MediaCodec mc, int i) {
                    if (mc != dec) return;
                    freeIn.add(i);
                    pump();
                }

                @Override
                public void onOutputBufferAvailable(MediaCodec mc, int i, MediaCodec.BufferInfo info) {
                    if (mc != dec) return;
                    try {
                        ByteBuffer b = mc.getOutputBuffer(i);
                        if (b != null && info.size > 0) {
                            b.position(info.offset);
                            b.limit(info.offset + info.size);
                            short[] s = mono(b.order(ByteOrder.nativeOrder()).asShortBuffer(), decCh);
                            long pos = decBase + Math.round(info.presentationTimeUs * (double) decRate / 1e6);
                            Long ms = starts.remove(pos);
                            synchronized (lock) {
                                if (g == gen && jit != null && enabled) {
                                    jit.put(pos, ms != null, ms != null ? ms : 0, s, 0, s.length, SystemClock.uptimeMillis());
                                    lock.notifyAll();
                                }
                            }
                        }
                        mc.releaseOutputBuffer(i, false);
                    } catch (RuntimeException e) {
                        android.util.Log.w("remote", "audio: AAC の戻した音を読めない " + e);
                        dropDec();
                    }
                }

                @Override
                public void onOutputFormatChanged(MediaCodec mc, MediaFormat of) {
                    if (mc != dec) return;
                    decCh = of.containsKey(MediaFormat.KEY_CHANNEL_COUNT) ? Math.max(1, of.getInteger(MediaFormat.KEY_CHANNEL_COUNT)) : 1;
                    android.util.Log.i("remote", "audio: AAC の戻し手の出す形 " + of);
                }

                @Override
                public void onError(MediaCodec mc, MediaCodec.CodecException e) {
                    if (mc != dec) return;
                    android.util.Log.w("remote", "audio: AAC の戻し手が止まった " + e);
                    dropDec();
                }
            }, h);
            c.configure(mf, null, null, 0);
            dec = c;
            decGen = g;
            decRate = rate;
            decBase = base;
            decCh = 1;
            c.start();
            android.util.Log.i("remote", "audio: AAC の戻し手 " + c.getName() + "（" + rate + " Hz）");
        } catch (Exception | Error e) {   // 作れない＝この形の音は鳴らさない（2 秒後の行で作り直す）
            android.util.Log.w("remote", "audio: AAC の戻し手を作れない " + e);
            decFailAt = SystemClock.uptimeMillis();
            if (dec == null && c != null) {
                try {
                    c.release();
                } catch (RuntimeException ignored) {
                }
            }
            closeDec();
        }
    }

    private Handler decHandlerNow() {
        synchronized (lock) {
            return decH;
        }
    }

    /** 戻すスレッド（MediaCodec の知らせの中）: 今の戻し手を外し、放すのは知らせを返した後に（知らせの中で stop・release を呼ばない）。 */
    private void dropDec() {
        final MediaCodec c = dec;
        dec = null;
        decGen = -1;
        decFailAt = SystemClock.uptimeMillis();
        freeIn.clear();
        if (c == null) return;
        Handler h = decHandlerNow();
        Runnable rel = new Runnable() {
            public void run() {
                release(c);
            }
        };
        if (h == null || !h.post(rel)) rel.run();
    }

    private void closeDec() {
        MediaCodec c = dec;
        dec = null;
        decGen = -1;
        freeIn.clear();
        inData.clear();
        inPos.clear();
        starts.clear();
        release(c);
    }

    private static void release(MediaCodec c) {
        if (c == null) return;
        try {
            c.stop();
        } catch (RuntimeException ignored) {
        }
        try {
            c.release();
        } catch (RuntimeException ignored) {
        }
    }

    /** 戻した PCM（ch チャンネル）→ モノ。 */
    private static short[] mono(ShortBuffer sb, int ch) {
        int n = sb.remaining() / ch;
        short[] s = new short[n];
        if (ch == 1) {
            sb.get(s);
            return s;
        }
        for (int i = 0; i < n; i++) {
            int sum = 0;
            for (int c = 0; c < ch; c++) sum += sb.get();
            s[i] = (short) (sum / ch);
        }
        return s;
    }

    // ---- 鳴らすスレッド

    private void startPlayer() {   // lock の中
        if (player != null) return;
        player = new Thread(new Runnable() {
            public void run() {
                raise(android.os.Process.THREAD_PRIORITY_URGENT_AUDIO);
                try {
                    playLoop();
                } catch (Throwable t) {
                    android.util.Log.w("remote", "audio: 鳴らす糸が止まった " + t);
                } finally {
                    synchronized (lock) {
                        player = null;
                    }
                }
            }
        }, "audio-play");
        player.start();
    }

    /** 出口の溜めを want こまに（軽微: 断られると負が返る＝その時は今の大きさのまま）。 */
    private static int frames(AudioTrack t, int want) {
        int r = t.setBufferSizeInFrames(want);
        return r > 0 ? r : t.getBufferSizeInFrames();
    }

    private static int chunkOf(int rate, int burst) {   // 1 回に取り出す数（5〜10ms）
        return Math.max(rate / 200, Math.min(burst, rate / 100));
    }

    private void playLoop() throws InterruptedException {
        AudioTrack t = null;
        int tRate = 0, tFrames = 0;
        boolean paused = true, run = false;
        long base = 0, written = 0, lastWrite = 0;
        int underBase = 0;
        int tFrames0 = 0;
        long runSince = 0, dryAt = -1000000, trackCalm = 0;
        boolean jitPlaying = false;
        long onFrame = -1, onPcms = 0, onAt = 0;
        int onOff = 0;
        AudioTimestamp ts = new AudioTimestamp();
        short[] buf = new short[480];
        short[] zero = new short[960];   // 無音（出口を起こしておく）
        boolean keep = false;
        try {
            while (true) {
                int got = 0, rate, onset = -1;
                long oms = 0;
                int ooff = 0;
                String logLine = null;
                long now = SystemClock.uptimeMillis();
                // 入にしたらスマホの出力の率で
                // 前もって作り、入の間は放さずに止めて持つ（止めている AudioTrack は電池を使わない）。放すのは切・前から外れた時（stop）
                if (t == null) {
                    int wr = warmRate();
                    if (wr > 0) {
                        t = build(wr);
                        if (t != null) {
                            tRate = wr;
                            paused = true;
                            run = false;   // 新しい AudioTrack の途切れの数は 0 から＝次に書く時に基準を読み直す
                            written = base = 0;
                            onFrame = -1;
                            tFrames = tFrames0 = frames(t, Math.min(Math.max(2 * burst, 2 * chunkOf(wr, burst)), t.getBufferCapacityInFrames()));
                            trackCalm = now;
                        }
                    }
                }
                synchronized (lock) {
                    if (!enabled) return;
                    if (jit == null) {
                        if (now - lastIn >= RELEASE_MS) quitDec();   // 30 秒何も来ない＝戻し手（MediaCodec）だけ放す
                        lock.wait(1000);   // 行が来たら起こされる
                        continue;
                    }
                    rate = jit.rate;
                    int chunk = chunkOf(rate, burst);
                    if (buf.length < chunk) buf = new short[chunk];
                    if (jit.busy() && now - lastIn >= STALL_MS) jit.abandon();   // 鳴りの途中で行が途絶えた
                    got = jit.take(buf, chunk, now);
                    jitPlaying = jit.playing();
                    if (jit.dry()) dryAt = now;
                    onset = jit.onsetAt();
                    if (onset >= 0) {
                        oms = jit.onsetMs();
                        ooff = jit.onsetOffMs();
                    }
                    if (logAt == 0) logAt = now;
                    if (now - logAt >= LOG_MS) {
                        if (lines > 0 || jit.busy()) logLine = logLine(now, tFrames);
                        logAt = now;
                    }
                    // （実機スマホ: 書く物の無い出口は Android が数秒で休ませ、次の音の出だしが 約 130ms 遅れた＝着いてから鳴る
                    // まで 70→190ms）: 鳴り終わってから PAUSE_MS は無音を書いて出口を起こしておく（鳴らし中の空＝遅れて届く間は書かない＝
                    // 出口の途切れで空振りを見分ける）
                    keep = got == 0 && !jitPlaying && t != null && !paused && now - lastWrite < PAUSE_MS;
                    if (got == 0 && !keep) {
                        boolean idle = !jit.busy() && now - lastIn >= RELEASE_MS;
                        if (idle) quitDec();   // 30 秒何も来ない＝戻し手だけ放す（AudioTrack は止めて持つ）
                        // 行が来たら起こされる（put の notifyAll）。鳴らし中で空の間は出口の途切れを見るため短く
                        lock.wait(jitPlaying ? 5 : idle ? 1000 : 100);
                    }
                }
                if (logLine != null) android.util.Log.i("remote", logLine);
                // 出口（AudioTrack）の途切れの数で決める。鳴らし中に途切れ・その前 DRY_LINK_MS の内に溜めが空＝届くのが遅れた（空振り
                // ＝溜めの目安を上げる）・溜めに音があったのに途切れた＝鳴らすスレッドが遅れた（出口の溜めを 1 こま上げる・上限あり）。
                // 鳴り始めの溜め中・鳴り終わりの後の途切れは数えない
                if (t != null && !paused) {
                    int u = t.getUnderrunCount();
                    if (u > underBase) {
                        int d = u - underBase;
                        underBase = u;
                        if (run && jitPlaying && now - runSince > DRY_LINK_MS) {
                            if (now - dryAt <= DRY_LINK_MS) {
                                int tgt;
                                synchronized (lock) {
                                    if (jit != null) jit.underrun(now);
                                    tgt = jit != null ? jit.targetMs() : -1;
                                }
                                android.util.Log.i("remote", "audio: 空振り（届くのが遅れた・目安 " + tgt + " ms へ）");
                                cb.choke(1, false);
                            } else {
                                synchronized (lock) {
                                    trackUnders += d;
                                }
                                int cap = Math.min(t.getBufferCapacityInFrames(), Math.max(4 * burst, rate / 50));
                                if (tFrames < cap) tFrames = frames(t, Math.min(cap, tFrames + burst));
                                trackCalm = now;
                            }
                        }
                    }
                    if (tFrames > tFrames0 && now - trackCalm >= TRACK_CALM_MS) {   // 途切れの無い間が続いた＝出口の溜めを 1 こま戻す
                        tFrames = frames(t, Math.max(tFrames0, tFrames - burst));
                        trackCalm = now;
                    }
                }
                if (got > 0) {
                    if (t == null || tRate != rate) {
                        if (t != null) t.release();
                        t = build(rate);
                        tRate = rate;
                        paused = true;
                        run = false;   // 途切れの基準は新しい AudioTrack で読み直す
                        written = 0;
                        base = 0;
                        onFrame = -1;
                        if (t == null) {   // 作れない＝その間の音は捨てる（0.5 秒おいて作り直す）
                            Thread.sleep(500);
                            continue;
                        }
                        int want = Math.max(2 * burst, 2 * chunkOf(rate, burst));
                        tFrames = frames(t, Math.min(want, t.getBufferCapacityInFrames()));
                        tFrames0 = tFrames;
                        trackCalm = now;
                        android.util.Log.i("remote", "audio: AudioTrack " + rate + " Hz・こま " + burst + "・溜め " + tFrames + "/"
                                + t.getBufferCapacityInFrames() + "（低遅延 " + (t.getPerformanceMode() == AudioTrack.PERFORMANCE_MODE_LOW_LATENCY ? "あり" : Msg.t("terms.effort.none")) + "）");
                    }
                    if (paused) {
                        t.play();
                        paused = false;
                    }
                    if (!run) {   // 書き続けている間だけ数える（鳴りの間・溜め直しの間の止まりは数えない）
                        run = true;
                        runSince = now;
                        underBase = t.getUnderrunCount();
                    }
                    if (onset >= 0) {
                        onFrame = base + written + onset;
                        onPcms = oms;
                        onOff = ooff;
                        onAt = now;
                    }
                    int w = t.write(buf, 0, got, AudioTrack.WRITE_BLOCKING);
                    if (w < 0) {
                        android.util.Log.w("remote", "audio: AudioTrack に書けない " + w);
                        t.release();
                        t = null;
                        continue;
                    }
                    written += w;
                    lastWrite = now;
                } else {
                    if (!jitPlaying) run = false;   // 鳴らし中の空（遅れて届く間）は続けて数える＝その間の途切れが空振り
                    if (keep) {   // 鳴り終わりの後・鳴り始めの溜め中＝無音を書いて出口を起こしておく（書けば 1 回分待つ＝刻みになる）
                        int w = t.write(zero, 0, Math.min(zero.length, chunkOf(rate, burst)), AudioTrack.WRITE_BLOCKING);
                        if (w < 0) {   // 壊れた（音の担当が落ちた等）＝音のある時と同じく放して作り直す（書けないまま 10 秒回り続けない）
                            android.util.Log.w("remote", "audio: AudioTrack に無音を書けない " + w);
                            t.release();
                            t = null;
                            continue;
                        }
                        written += w;
                    } else if (t != null && !paused && now - lastWrite >= PAUSE_MS) {   // 10 秒鳴らす物が無い＝止めて捨てる（電池）・次の鳴りで play
                        t.pause();
                        t.flush();
                        paused = true;
                        written = 0;
                        base = t.getPlaybackHeadPosition() & 0xffffffffL;   // flush で 0 に戻る（念のため読む）
                        onFrame = -1;
                    }
                }
                if (onFrame >= 0 && t != null) {   // 鳴り始めのサンプルがスピーカーへ出た時刻
                    if (t.getTimestamp(ts) && ts.framePosition >= onFrame) {
                        long playNs = ts.nanoTime - (ts.framePosition - onFrame) * 1000000000L / tRate;
                        long ago = (System.nanoTime() - playNs) / 1000000L;
                        // 位置の数え方が flush で 0 に戻らない端末だと桁違いになる＝その時は測れない（-1）
                        long play = ago < 0 || ago > 5000 ? -1 : System.currentTimeMillis() - ago;
                        long arr;
                        synchronized (lock) {
                            arr = kMs == onPcms ? kAt : -1;
                        }
                        // arr＝その鳴りの k=1 の行がスマホに着いた時刻（スマホの Unix ms・届くまでとスマホの中を分けて測る）
                        android.util.Log.i("remote", "audio-onset: pcms=" + onPcms + " play=" + play + " off=" + onOff + " arr=" + arr);
                        onFrame = -1;
                    } else if (now - onAt > ONSET_GIVEUP_MS) {
                        android.util.Log.i("remote", "audio-onset: pcms=" + onPcms + " play=-1 off=" + onOff);
                        onFrame = -1;
                    }
                }
            }
        } finally {
            if (t != null) {
                try {
                    t.release();
                } catch (RuntimeException ignored) {
                }
            }
        }
    }

    /** lock の中: 5 秒ごとの記録の 1 行（数は 0 に戻す）。 */
    private String logLine(long now, int tFrames) {
        long el = Math.max(1, now - logAt);
        String s = "audio: fmt=" + fmt + " kbps=" + kbps + " rx=" + (bytes * 8 / el) + " lines=" + lines + " buf=" + jit.bufferedMs()
                + " target=" + jit.targetMs() + " under=" + jit.unders + " skip=" + skips + " fill=" + jit.fills + " thin=" + jit.thins
                + " drop=" + jit.drops + " lag=" + (lagMin == Long.MAX_VALUE ? -1 : lagMin)
                + " jitter=" + (lagMin == Long.MAX_VALUE ? -1 : lagMax - lagMin) + " trk_under=" + trackUnders + " trk_buf=" + tFrames;
        lines = bytes = skips = trackUnders = 0;
        lagMin = Long.MAX_VALUE;
        lagMax = Long.MIN_VALUE;
        jit.resetCounts();
        return s;
    }

    /** 低遅延の AudioTrack（大きめで作る・下げるのは呼ぶ側）。作れなければ null。 */
    private static AudioTrack build(int rate) {
        try {
            int min = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT);
            int bytes = Math.max(min, rate * 2 / 5);   // 0.2 秒
            return new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                    .setAudioFormat(new AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(rate)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                    .setTransferMode(AudioTrack.MODE_STREAM)
                    .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                    .setBufferSizeInBytes(bytes)
                    .build();
        } catch (RuntimeException e) {
            android.util.Log.w("remote", "audio: AudioTrack を作れない " + e);
            return null;
        }
    }
}
