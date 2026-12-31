package io.github.kobaaiapps.waai;

import android.media.MediaCodec;
import android.media.MediaFormat;
import android.view.Surface;

import java.nio.ByteBuffer;

/**
 * PC から来た H.264 を MediaCodec（スマホのハードの戻し手）で戻す。
 * （実機スマホで戻して見せるまで 1 枚 43ms＝
 * GL に描いて Bitmap へ読み出す 2240×1400×4 の写しが大半）: 戻した画像は**画面の面（TextureView の Surface）へ直に描く**
 * （読み出し・Bitmap・画面のスレッドでの描き直しをしない）。拡大・移動・叩く位置は画面の側が行列で持つ（RemoteActivity）。
 * 入れる（put）と出す（drain）を分ける＝戻し手の中で画像を重ねて戻せる（入れてすぐ出るのを待たない）。
 * ★呼ぶのはいつも同じ thread（戻す thread）。使い終わったら同じ thread で release。
 * 戻せない（戻し手が無い・作れない・壊れた）時は例外＝呼ぶ側が JPEG の道へ戻す。
 */
final class VideoDec {
    private static final String MIME = "video/avc";
    private MediaCodec codec;
    private Surface surface;
    private int w, h;
    private boolean needKey = true;
    // 入れてまだ出ていない画像の番号（入れた順）。出た番号まで（それ以前に黙って捨てた画像も）を外す＝残りが「待つ物」
    private final java.util.ArrayDeque<Long> inFlight = new java.util.ArrayDeque<>();
    private int sinceOut;           // 最後に出てから入れた数（黙る戻し手を見つける）
    private int dryStrikes;
    private long lastPutId = -1;
    private final MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();

    /** 鍵の画像を待っている（作り直した直後・戻せなかった後）。 */
    boolean needKey() {
        return needKey;
    }

    /** 続きの画像を飛ばした（呼ぶ側が捨てた）＝次は鍵の画像から。 */
    void wantKey() {
        needKey = true;
    }

    /** 入れてまだ出ていない画像がある（呼ぶ側は短く待って drain する）。 */
    boolean pending() {
        return codec != null && !inFlight.isEmpty();
    }

    /** 最後に入れた画像の番号（詰まりをほどく時に受けたと言う番号・無ければ -1）。 */
    long lastPut() {
        return lastPutId;
    }

    /** 今描いている面（替わったら作り直す）。 */
    Surface surface() {
        return surface;
    }

    /**
     * 1枚を入れる（番号 id は描いた時に drain が返す）。入れたら true。鍵の画像を待って飛ばした・戻し手が詰まって入れられない時は
     * false（呼ぶ側はその番号を受けた扱いにし、詰まりなら鍵の画像を頼む）。壊れた時は例外（release してから投げる）。
     */
    boolean put(long id, byte[] au, int fw, int fh, boolean key, Surface s) throws Exception {
        try {
            if (codec == null || fw != w || fh != h || s != surface) {
                if (!key) {   // 新しい大きさ・新しい面・作り直しは鍵の画像から
                    needKey = true;
                    return false;
                }
                open(fw, fh, s);
            }
            if (needKey && !key) return false;
            long w0 = System.nanoTime();
            int idx = codec.dequeueInputBuffer(20000);
            lastInWait = (System.nanoTime() - w0) / 1000000L;   // 入れる口が空くまで待った ms（戻し手が入れ物を返さない形を見る）
            if (idx < 0) {   // 戻し手が詰まっている＝この画像は捨てる（続きが切れる＝鍵の画像から）
                needKey = true;
                return false;
            }
            ByteBuffer in = codec.getInputBuffer(idx);
            in.clear();
            if (in.remaining() < au.length) throw new IllegalStateException("input buffer too small " + in.remaining());
            in.put(au);
            // 出した画像の番号は時刻の欄で運ぶ（id × 1000 µs＝増えていく・戻し手は並べ替えない＝B の画像なし）
            codec.queueInputBuffer(idx, 0, au.length, id * 1000L, key ? MediaCodec.BUFFER_FLAG_KEY_FRAME : 0);
            if (key) needKey = false;
            if (id <= lastPutId) inFlight.clear();   // 番号が戻った（つなぎ直し）＝前の番号は待たない
            inFlight.addLast(id);
            sinceOut++;
            lastPutId = id;
            return true;
        } catch (Exception e) {
            release();
            throw e;
        }
    }

    /**
     * 出てきた画像を受け、一番新しい1枚だけ面に描く（前の物は描かずに返す＝遅れを溜めない）。描いた画像の番号（無ければ -1）。
     * 例外を出さずに黙って捨てる戻し手もある＝入れた画像が 12 枚続けて出なければ鍵の画像を頼み直し、それが2回続けば壊れた扱い。
     */
    long drain() throws Exception {
        if (codec == null) return -1;
        try {
            int last = -1;
            long lastPts = 0;
            while (true) {
                int o = codec.dequeueOutputBuffer(info, 0);
                if (o >= 0) {
                    if (last >= 0) codec.releaseOutputBuffer(last, false);
                    last = o;
                    lastPts = info.presentationTimeUs;
                    continue;
                }
                if (o == MediaCodec.INFO_TRY_AGAIN_LATER) break;
                // INFO_OUTPUT_FORMAT_CHANGED 等は読み続ける（切り取り・大きさは面の側が合わせる）
            }
            if (last < 0) {
                if (sinceOut >= 12) {
                    sinceOut = 0;
                    if (++dryStrikes >= 2) {
                        // この段の印では出さない戻し手＝この起動の間はこの段を使わない（段が残っていれば失敗に数えない）。
                        // 「戻した順のまま」の印の段で出さなければ、その印の付く段をまとめて飛ばす（1段ずつ 5 秒ずつ黒いまま待たない）
                        if (tier + 1 < io.github.kobaaiapps.waai.core.DecPick.TRIES) {
                            dryTiers.add(openKey + "#" + tier);
                            if (io.github.kobaaiapps.waai.core.DecPick.qtiPictureOrder(tier, name())) {
                                for (int u = 0; u < io.github.kobaaiapps.waai.core.DecPick.TRIES; u++) {
                                    if (io.github.kobaaiapps.waai.core.DecPick.qtiPictureOrder(u, name())) dryTiers.add(openKey + "#" + u);
                                }
                            }
                            android.util.Log.w("remote", "video-dry tier=" + tier + " keys=" + how + "（この段の印では絵を出さない＝この起動の間は使わない）");
                            throw new TierException("decoder gives no output at tier " + tier);
                        }
                        throw new IllegalStateException("decoder gives no output");
                    }
                    needKey = true;
                }
                return -1;
            }
            codec.releaseOutputBuffer(last, true);   // 面へ描く（読み出さない）
            long outId = lastPts / 1000L;
            lastOutPending = inFlight.size();   // 2 以上＝後の画像を入れてから出た（戻し手が1枚溜める形）
            // 出た番号までが済み＝中に残るのはそれより後の画像だけ。
            // 前は出たら 0 に戻していた＝入れたばかりの画像がまだ中にあっても「待つ物は無い」と戻す担当が最大 5 秒眠り、
            // 次の画像が届くまで出てきた画像を拾わなかった（入れてから描くまで ≒ 画像の間）
            while (!inFlight.isEmpty() && inFlight.peekFirst() <= outId) inFlight.pollFirst();
            sinceOut = 0;
            dryStrikes = 0;
            return outId;
        } catch (Exception e) {
            release();
            throw e;
        }
    }

    private String how = "";   // 作れた段の印（記録用）
    private int tier;          // 作れた段
    private int lastOutPending;   // 最後に出た時、入れてから出ていなかった画像の数

    /** 記録用。 */
    String name() {
        try {
            return codec != null ? codec.getName() : "-";
        } catch (RuntimeException e) {
            return "-";
        }
    }

    int tier() {
        return tier;
    }

    String keys() {
        return how;
    }

    int lastOutPending() {
        return lastOutPending;
    }

    private long lastInWait;

    long lastInWait() {
        return lastInWait;
    }
    static final long BAD_KEEP_MS = 10 * 60 * 1000L;
    /** 作れなかった段（戻し手の名前＃段 → 時刻・10 分で試し直す）。戻す thread だけが触る。 */
    private static final java.util.Map<String, Long> badTiers = new java.util.HashMap<>();
    /** 作れるが画像を出さない段（戻し手の名前＃段・この起動の間＝10 分ごとに十数秒黒くならない）。戻す thread だけが触る。 */
    private static final java.util.Set<String> dryTiers = java.util.Collections.synchronizedSet(new java.util.HashSet<String>());
    private String openKey = "default";   // 作った時の戻し手の名前（既定の作り方なら default）

    /** 「画面」を入れ直した時に、画像を出さなかった段を忘れる（画面のスレッドから・戻すスレッドの作りと重なっても害は小さい＝次の作りで1回試すだけ）。 */
    static void forgetDry() {
        synchronized (dryTiers) {
            dryTiers.clear();
        }
    }

    private static boolean bad(String key, int t) {
        if (dryTiers.contains(key + "#" + t)) return true;
        Long at = badTiers.get(key + "#" + t);
        return at != null && android.os.SystemClock.elapsedRealtime() - at < BAD_KEEP_MS;
    }

    private static void markBad(String key, int t) {
        badTiers.put(key + "#" + t, android.os.SystemClock.elapsedRealtime());
    }

    /** markBad で付けた印（戻し手の名前＃段）を外す。 */
    private static void unmarkBad(String keyAndTier) {
        badTiers.remove(keyAndTier);
    }

    /** この段では出さなかった＝次の段で作り直す（呼ぶ側は失敗に数えない）。 */
    static final class TierException extends IllegalStateException {
        TierException(String m) {
            super(m);
        }
    }

    /** 戻し手の名前（io.github.kobaaiapps.waai.core.DecPick の選び方・調べられなければ null＝既定）。 */
    private static String decoderName() {
        try {
            android.media.MediaCodecInfo[] all = new android.media.MediaCodecList(android.media.MediaCodecList.REGULAR_CODECS).getCodecInfos();
            java.util.List<String> names = new java.util.ArrayList<>();
            java.util.List<Boolean> hw = new java.util.ArrayList<>();
            for (android.media.MediaCodecInfo ci : all) {
                if (ci.isEncoder()) continue;
                for (String t : ci.getSupportedTypes()) {
                    if (t.equalsIgnoreCase(MIME)) {
                        names.add(ci.getName());
                        hw.add(ci.isHardwareAccelerated() && !ci.isSoftwareOnly());
                        break;
                    }
                }
            }
            boolean[] h = new boolean[hw.size()];
            for (int i = 0; i < h.length; i++) h[i] = hw.get(i);
            return io.github.kobaaiapps.waai.core.DecPick.pickName(names.toArray(new String[0]), h);
        } catch (RuntimeException e) {
            return null;
        }
    }

    /**
     * このスマホで使う戻し手（decoderName の物）が
     * 毎秒 30 枚で戻せる長い辺（縦横 aw:ah の画像・最高の段より上・4096 まで）。分からなければ 0（今の上限のまま）。
     * スマホは 3840×2160・スマホは 4096×2176 まで（media_codecs.xml）。重い（コーデックの一覧を作る）＝比が替わった時だけ呼ぶ。
     */
    static int bigLong(int aw, int ah) {
        try {
            String name = decoderName();
            for (android.media.MediaCodecInfo ci : new android.media.MediaCodecList(android.media.MediaCodecList.REGULAR_CODECS).getCodecInfos()) {
                if (ci.isEncoder() || (name != null && !ci.getName().equals(name))) continue;
                final android.media.MediaCodecInfo.VideoCapabilities vc;
                try {
                    vc = ci.getCapabilitiesForType(MIME).getVideoCapabilities();
                } catch (IllegalArgumentException e) {
                    continue;   // この種類を戻さない（名前が無い時の最初の一つ探し）
                }
                if (vc == null) continue;
                return io.github.kobaaiapps.waai.core.Screen.bigLong(aw, ah, new io.github.kobaaiapps.waai.core.Screen.Fits() {
                    public boolean ok(int w, int h) {
                        return vc.areSizeAndRateSupported(w, h, 30);
                    }
                });
            }
        } catch (RuntimeException e) {
            android.util.Log.w("remote", "video-big " + e);
        }
        return 0;
    }

    /** 戻し手を開いている（鍵の画像で作った）。 */
    boolean isOpen() {
        return codec != null;
    }

    /** 開いている戻し手（名前で作れず既定に落ちた時もその物）で bigLong。開いていなければ選ぶ戻し手で。 */
    int big(int aw, int ah) {
        MediaCodec c = codec;
        if (c != null) {
            try {
                final android.media.MediaCodecInfo.VideoCapabilities vc = c.getCodecInfo().getCapabilitiesForType(MIME).getVideoCapabilities();
                if (vc != null) {
                    return io.github.kobaaiapps.waai.core.Screen.bigLong(aw, ah, new io.github.kobaaiapps.waai.core.Screen.Fits() {
                        public boolean ok(int w, int h) {
                            return vc.areSizeAndRateSupported(w, h, 30);
                        }
                    });
                }
            } catch (RuntimeException e) {
                android.util.Log.w("remote", "video-big open " + e);
            }
        }
        return bigLong(aw, ah);
    }

    private void open(int fw, int fh, Surface s) throws Exception {
        release();
        if (s == null || !s.isValid()) throw new IllegalStateException("no surface");
        w = fw;
        h = fh;
        surface = s;
        needKey = true;
        String name = decoderName();
        Exception last = null;
        // Moonlight と同じく、危ない（効けば速い）印から順に付けて作り、作れなかったら外して作り直す。
        // start まで通った段で決める（start で落ちる段も次へ）・作れない／画像を出さない段は飛ばす（bad）
        String badKey = name != null ? name : "default";
        // この呼びで印した段を覚え、最後まで開けなかった時は外す（全部落ちた＝段のせいではない・面が無効／他が戻し手を使い切り等で
        // 7 段すべてが 10 分「悪い段」になり、次の作り直しが印なしの遅い段でしか開かなくなっていた）
        java.util.List<String> marked = new java.util.ArrayList<>();
        try {
            for (int t = 0; t < io.github.kobaaiapps.waai.core.DecPick.TRIES; t++) {
                // この戻し手で作れなかった段（10 分）・画像を出さなかった段（この起動の間）は飛ばす・最後の段はいつも試す
                if (t < io.github.kobaaiapps.waai.core.DecPick.TRIES - 1 && bad(badKey, t)) continue;
                try {
                    codec = name != null ? MediaCodec.createByCodecName(name) : MediaCodec.createDecoderByType(MIME);
                } catch (java.io.IOException | IllegalArgumentException e) {
                    if (name == null) throw e;
                    name = null;   // 名前で作れない（数の上限・使われている）＝既定の作り方へ
                    badKey = "default";   // G2b: 落ちた段は既定の戻し手の物として覚える
                    codec = MediaCodec.createDecoderByType(MIME);
                }
                try {
                    codec.configure(format(t, codec.getName()), s, null, 0);
                    codec.setVideoScalingMode(MediaCodec.VIDEO_SCALING_MODE_SCALE_TO_FIT);
                    codec.start();
                    how = io.github.kobaaiapps.waai.core.DecPick.describe(t, codec.getName());
                    tier = t;
                    openKey = badKey;
                    last = null;
                    break;
                } catch (RuntimeException e) {
                    last = e;
                    // 通らなかった段と訳を ASCII で1行
                    android.util.Log.w("remote", "video-open tier=" + t + " failed keys=" + io.github.kobaaiapps.waai.core.DecPick.describe(t, codec.getName())
                            + " err=" + e);
                    if (s.isValid()) {   // 面が無効になっての失敗は段の印にしない
                        markBad(badKey, t);
                        marked.add(badKey + "#" + t);
                    }
                    try {
                        codec.release();
                    } catch (RuntimeException ignored) {
                    }
                    codec = null;
                }
            }
            if (codec == null) throw last != null ? last : new IllegalStateException("no decoder");
        } finally {
            if (!io.github.kobaaiapps.waai.core.DecPick.keepMarks(codec != null)) {
                for (String k : marked) unmarkBad(k);   // 開けなかった＝この呼びの印は全部外す
            }
        }
        android.util.Log.i("remote", "画面: 動画の戻し手 " + codec.getName() + " " + w + "x" + h + "（面へ直に描く・" + tier + " 段目・印 " + how + "）"
                + " video-open dec=" + codec.getName() + " size=" + w + "x" + h + " tier=" + tier + " keys=" + how);   // ASCII でも grep できるように
    }

    /** 伝達＝sRGB（MediaFormat の公開の定数には無い・枠組みの ColorUtils の値）。 */
    static final int COLOR_TRANSFER_SRGB = 2;

    private MediaFormat format(int t, String codecName) {
        MediaFormat f = MediaFormat.createVideoFormat(MIME, w, h);
        f.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, Math.max(1 << 20, w * h * 2));
        if (io.github.kobaaiapps.waai.core.DecPick.lowLatency(t, codecName)) {
            f.setInteger(MediaFormat.KEY_LOW_LATENCY, 1);    // Android 11 の公式の印（FEATURE_LowLatency の戻し手だけ効く）
            f.setInteger("vdec-lowlatency", 1);              // MediaTek・Amlogic の印
        }
        // 速く回すと実時間は同じ段に付けない（Qualcomm は一緒だと作れない・落ちる＝Moonlight と同じ）
        int rate = io.github.kobaaiapps.waai.core.DecPick.rate(t, codecName);
        if (rate > 0) f.setInteger(MediaFormat.KEY_OPERATING_RATE, rate);
        if (io.github.kobaaiapps.waai.core.DecPick.priority0(t, codecName)) f.setInteger(MediaFormat.KEY_PRIORITY, 0);
        // Qualcomm の戻し手は、並べ替えの印（SPS の bitstream_restriction）が無い H.264 だと並べ替えに備えて画像を溜め、
        // 次の画像が来るまで出さない＝戻した順のまま出す印（B の画像は無い）と低い遅れの印（Moonlight と同じ）
        if (io.github.kobaaiapps.waai.core.DecPick.qtiPictureOrder(t, codecName)) f.setInteger("vendor.qti-ext-dec-picture-order.enable", 1);
        if (io.github.kobaaiapps.waai.core.DecPick.qtiLowLatency(t, codecName)) f.setInteger("vendor.qti-ext-dec-low-latency.enable", 1);
        // サーバーは BT.709・16〜235 で作る＝色の決まりを明示する
        //（流れの SPS に色の印があればそちらが勝つ・無ければこの決まりで面へ描く＝端末ごとの既定に任せない）
        f.setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT709);
        f.setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED);
        // PC の画像は sRGB の明るさのまま＝伝達は sRGB と言う。SDK の定数には無いが枠組みの値（ColorUtils の kColorTransferSRGB＝2・
        // HAL_DATASPACE_TRANSFER_SRGB）。言わない（未指定）と既定は SMPTE170M（709）＝同じく浮く
        f.setInteger(MediaFormat.KEY_COLOR_TRANSFER, COLOR_TRANSFER_SRGB);
        return f;
    }

    /** しまう（同じ thread で）。何度呼んでもよい。面は呼ぶ側の物（ここでは放さない）。 */
    void release() {
        if (codec != null) {
            try {
                codec.stop();
            } catch (RuntimeException ignored) {
            }
            try {
                codec.release();
            } catch (RuntimeException ignored) {
            }
            codec = null;
        }
        surface = null;
        w = h = 0;
        needKey = true;
        inFlight.clear();
        sinceOut = 0;
        lastPutId = -1;
    }
}
