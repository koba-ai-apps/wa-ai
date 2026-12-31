package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.regex.Pattern;

/**
 * PC の音をスマホで鳴らす時の Android に頼らない所（試験で押さえる）。
 * - サーバーの行の読み: aframe の頭（形の確かめ・範囲）・印（sign_reply(key, nonce, 頭 + " " + sha256(中身))）・aend・astate。
 * - 形の決め（USB・Wi-Fi（従量でない）＝生の PCM・ほか＝AAC 128／詰まり中 96・「いつも AAC（試し）」・Bluetooth＝送らない）と言う行。
 * - AAC の AudioSpecificConfig（AAC-LC・率の番号・1ch＝MediaCodec の csd-0）。
 * - 溜め（Jit）: 目安まで溜めてから鳴らす・空振りで目安を増やし 10 秒ごとに減らす・溜まりすぎは間引く・一度に捨てる・pos の飛びは無音で埋める。
 * - 詰まりの数え（Choke）: 20 秒に 3 回で 96・96 で 60 秒何も無ければ 128 へ戻す。
 */
public final class Audio {
    private Audio() {}

    /** 1 行の PCM の中身の上限（バイト・48k の 0.2 秒）。 */
    public static final int PCM_MAX = 19200;
    /** AAC の 1 行の枠の数の上限・1 枠の大きさの上限（バイト）。 */
    public static final int AAC_FRAMES_MAX = 8, AAC_FRAME_MAX = 2048;
    /** AAC-LC の 1 枠のサンプルの数。 */
    public static final int AAC_SAMPLES = 1024;
    /** pos の上限（2^53 未満）。 */
    public static final long POS_LIMIT = 1L << 53;
    /** 鳴っている（振れ ≥ 1/4096）と見る一番小さい振れ（16bit）＝サーバーの無音の見分けと同じ。 */
    public static final int LOUD = 32768 / 4096;

    private static final Pattern NUM = Pattern.compile("\\d{1,16}");
    private static final Pattern LEN = Pattern.compile("\\d{1,5}");

    /** 形の名前 → 率（p48・a48＝48000・p44・a44＝44100・知らない形は 0）。 */
    public static int rateOf(String fmt) {
        if ("p48".equals(fmt) || "a48".equals(fmt)) return 48000;
        if ("p44".equals(fmt) || "a44".equals(fmt)) return 44100;
        return 0;
    }

    /** aframe の頭（印を除いた本文を読んだ物）。 */
    public static final class Head {
        public final long seq, pos, ms;
        public final String fmt;
        public final int rate, total;
        public final boolean aac, k;
        public final int[] lens;   // PCM＝1 つ・AAC＝枠ごと

        Head(long seq, long pos, long ms, String fmt, int rate, boolean aac, boolean k, int[] lens, int total) {
            this.seq = seq;
            this.pos = pos;
            this.ms = ms;
            this.fmt = fmt;
            this.rate = rate;
            this.aac = aac;
            this.k = k;
            this.lens = lens;
            this.total = total;
        }
    }

    /** 受けた音の 1 行（印を確かめた後）。at＝スマホが受けた時刻（Unix ms・遅れの見込みに使う）。 */
    public static final class Frame {
        public final long seq, pos, ms, at;
        public final String fmt;
        public final int rate;
        public final boolean aac, k;
        public final int[] lens;
        public final byte[] data;

        public Frame(Head h, byte[] data, long at) {
            this.seq = h.seq;
            this.pos = h.pos;
            this.ms = h.ms;
            this.fmt = h.fmt;
            this.rate = h.rate;
            this.aac = h.aac;
            this.k = h.k;
            this.lens = h.lens;
            this.data = data;
            this.at = at;
        }
    }

    /**
     * "aframe 3 480 1700000000010 p48 0 960"（印を除いた本文）→ Head。形が違う（数字でない・範囲の外・lens の数が合わない）は null
     * （呼ぶ側は流れを失う＝切る）。中身の大きさは頭で決まる＝PCM は 19200・AAC は 8×2048 バイトまでしか読ませない。
     */
    public static Head head(String body) {
        if (body == null) return null;
        String[] p = body.split(" ", -1);
        if (p.length != 7 || !p[0].equals("aframe")) return null;
        if (!NUM.matcher(p[1]).matches() || !NUM.matcher(p[2]).matches() || !NUM.matcher(p[3]).matches()) return null;
        long seq = Long.parseLong(p[1]), pos = Long.parseLong(p[2]), ms = Long.parseLong(p[3]);
        if (seq < 1 || pos >= POS_LIMIT) return null;
        int rate = rateOf(p[4]);
        if (rate == 0) return null;
        boolean aac = p[4].charAt(0) == 'a';
        if (!p[5].equals("0") && !p[5].equals("1")) return null;
        String[] ls = p[6].split(",", -1);
        if (aac ? ls.length > AAC_FRAMES_MAX : ls.length != 1) return null;
        int[] lens = new int[ls.length];
        int total = 0;
        for (int i = 0; i < ls.length; i++) {
            if (!LEN.matcher(ls[i]).matches()) return null;
            int v = Integer.parseInt(ls[i]);
            if (aac ? v < 1 || v > AAC_FRAME_MAX : v < 2 || v > PCM_MAX || (v & 1) != 0) return null;
            lens[i] = v;
            total += v;
        }
        return new Head(seq, pos, ms, p[4], rate, aac, p[5].equals("1"), lens, total);
    }

    /**
     * サーバーが流れを作り直した（128⇔96・撮り手の起こし直し・その形の作り直し＝pos を 0 近くから数え直す）か:
     * 鳴り始め（k=1）の行の pos が、受けた最後の行の終わり（inEnd）より前。スマホは溜めと戻し手を作り直す（前の基準のままだと新しい行を全部捨てた）。
     */
    public static boolean restarted(boolean k, long pos, long inEnd) {
        return k && pos < inEnd;
    }

    // スレッドごとに使い回す（Mac は鍵が替わった時だけ作り直す）
    private static final ThreadLocal<MessageDigest> SHA = new ThreadLocal<MessageDigest>() {
        @Override
        protected MessageDigest initialValue() {
            try {
                return MessageDigest.getInstance("SHA-256");
            } catch (NoSuchAlgorithmException e) {
                throw new IllegalStateException(e);
            }
        }
    };
    private static final ThreadLocal<Object[]> MACS = new ThreadLocal<>();   // {鍵の写し, Mac}

    private static javax.crypto.Mac mac(byte[] key) throws java.security.GeneralSecurityException {
        Object[] c = MACS.get();
        if (c != null && java.util.Arrays.equals((byte[]) c[0], key)) return (javax.crypto.Mac) c[1];
        javax.crypto.Mac m = javax.crypto.Mac.getInstance("HmacSHA256");
        m.init(new javax.crypto.spec.SecretKeySpec(key, "HmacSHA256"));
        MACS.set(new Object[]{key.clone(), m});
        return m;
    }

    /** 中身の sha256 の 16 進。 */
    public static String sha256hex(byte[] data) {
        return Proto.hex(SHA.get().digest(data));   // digest は終わりに元へ戻る＝使い回せる
    }

    /** aframe の印が合うか: mac ＝ sign_reply(key, nonce, body + " " + sha256(中身))（body＝印の前まで・sha256 は行に書かない）。 */
    public static boolean signed(String body, String mac, byte[] data, byte[] key, String nonce) {
        if (body == null || mac == null || data == null || key == null || !Proto.KEY_HEX.matcher(mac).matches()) return false;
        String want;
        try {   // Proto.sign(key, "S\n" + nonce, body + " " + sha) と同じ（HMAC(鍵, "S\n" 合言葉 "\n" 本文 " " sha)）
            want = Proto.hex(mac(key).doFinal(("S\n" + nonce + "\n" + body + " " + sha256hex(data)).getBytes(StandardCharsets.UTF_8)));
        } catch (java.security.GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
        return MessageDigest.isEqual(want.getBytes(StandardCharsets.US_ASCII), mac.getBytes(StandardCharsets.US_ASCII));
    }

    /** "aend 3 960"（印を除いた本文）→ {seq, pos}。形が違えば null（読み飛ばす）。 */
    public static long[] end(String body) {
        if (body == null) return null;
        String[] p = body.split(" ", -1);
        if (p.length != 3 || !p[0].equals("aend") || !NUM.matcher(p[1]).matches() || !NUM.matcher(p[2]).matches()) return null;
        long seq = Long.parseLong(p[1]), pos = Long.parseLong(p[2]);
        if (seq < 1 || pos >= POS_LIMIT) return null;
        return new long[]{seq, pos};
    }

    /** "astate on p48"・"astate off"・"astate err nodev"（印を除いた本文）→ {語, 値（無ければ null）}。形が違えば null（読み飛ばす）。 */
    public static String[] state(String body) {
        if (body == null) return null;
        String[] p = body.split(" ", -1);
        if (p.length < 2 || !p[0].equals("astate")) return null;
        if (p.length == 2 && p[1].equals("off")) return new String[]{"off", null};
        if (p.length == 3 && p[1].equals("on") && rateOf(p[2]) != 0) return new String[]{"on", p[2]};
        if (p.length == 3 && p[1].equals("err") && (p[2].equals("nodev") || p[2].equals("fail") || p[2].equals("build")))
            return new String[]{"err", p[2]};
        return null;
    }

    /** astate err の訳 → カードの字。 */
    public static String errNote(String why) {
        return "nodev".equals(why) ? Msg.t("audio.nodev") : Msg.t("audio.nocap");
    }

    /** 未対応のサーバーのカード。 */
    public static String NOTE_OLD() {
        return Msg.t("audio.old");
    }


    public static final String OFF = "audio off";
    /** 道（Out.Route を core の数に）: 無し・USB・網の道（Wi-Fi・Tailscale）・Bluetooth。 */
    public static final int ROUTE_NONE = 0, ROUTE_USB = 1, ROUTE_NET = 2, ROUTE_BT = 3;
    /** ⚙「音の形」: 0＝自動（既定）・1＝いつも AAC（試し・測り用）。 */
    public static final int FORM_AUTO = 0, FORM_AAC = 1;
    public static final int KBPS = 128, KBPS_LOW = 96;

    /** スマホの出力の率（AudioManager の PROPERTY_OUTPUT_SAMPLE_RATE）→ 頼む率（44100 か 48000・ほかは 48000）。 */
    public static int rate(int prop) {
        return prop == 44100 ? 44100 : 48000;
    }

    /**
     * 入の時に言う行。USB → pcm・網の道でスマホが Wi-Fi（従量でない）にいる → pcm・それ以外 → aac 128（詰まり中 96）。
     * 「いつも AAC」は道に関わらず aac。Bluetooth・道なしは null（送らない）。
     */
    public static String form(int route, boolean wifiFree, int pref, int rate, boolean low) {
        if (route != ROUTE_USB && route != ROUTE_NET) return null;
        int r = rate(rate);
        boolean pcm = pref != FORM_AAC && (route == ROUTE_USB || wifiFree);
        return pcm ? "audio pcm " + r : "audio aac " + r + " " + (low ? KBPS_LOW : KBPS);
    }

    /** 言った行の速さ（記録用・kbps）。PCM＝率×16（モノ）・AAC＝言った値・切＝0。 */
    public static int kbpsOf(String line) {
        if (line == null) return 0;
        String[] p = line.split(" ");
        try {
            if (p.length == 3 && p[1].equals("pcm")) return Integer.parseInt(p[2]) * 16 / 1000;
            if (p.length == 4 && p[1].equals("aac")) return Integer.parseInt(p[3]);
        } catch (NumberFormatException ignored) {
        }
        return 0;
    }

    /**
     * 言う行の覚え（言う中身が替わった時と接続が替わった時だけ送る）。新しい接続はサーバーが音を送らない（切）から始まる＝
     * 切のままなら何も言わない・入→切は audio off を 1 回。
     */
    public static final class Say {
        private int which = -1, conn = -1;
        private String said = OFF;

        /** 今の接続（道 which・何回目 conn）で want を言う要るなら行・要らなければ null（送れたら sent を呼ぶ）。 */
        public String next(int which, int conn, String want) {
            if (which != this.which || conn != this.conn) {
                this.which = which;
                this.conn = conn;
                said = OFF;
            }
            return want == null || want.equals(said) ? null : want;
        }

        public void sent(String line) {
            said = line;
        }

        public String said() {
            return said;
        }
    }

    /** 詰まり（AAC の時だけ数える）: 鳴っている途中の空振りと行の番号の飛びが 20 秒に 3 回で 96 へ・96 で 60 秒何も無ければ 128 へ。 */
    public static final class Choke {
        public static final long WINDOW_MS = 20000, BACK_MS = 60000, PCM_BACK_MS = 300000;
        public static final int COUNT = 3;
        private final long[] at = new long[COUNT];
        private final long back;
        private int n;
        private boolean low;
        private long last;

        public Choke() {
            this(BACK_MS);
        }

        /** back＝何も無い間がこれだけ続いたら戻す（AAC の 96→128 は 60 秒・網の道の生の音→AAC は 5 分）。 */
        public Choke(long back) {
            this.back = back;
        }

        public synchronized void event(long now) {
            System.arraycopy(at, 1, at, 0, COUNT - 1);
            at[COUNT - 1] = now;
            if (n < COUNT) n++;
            last = now;
            if (!low && n >= COUNT && now - at[0] <= WINDOW_MS) low = true;
        }

        /** PC を替えた・Wi-Fi が来た＝前の道の詰まりを忘れる（次の音は今の道の形から）。 */
        public synchronized void reset() {
            low = false;
            n = 0;
        }

        /** 今 96 か（60 秒何も無ければここで 128 に戻す）。 */
        public synchronized boolean low(long now) {
            if (low && now - last >= back) {
                low = false;
                n = 0;
            }
            return low;
        }
    }

    // ---- AAC

    private static final int[] RATES = {96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350};

    /** AudioSpecificConfig（AAC-LC＝2・率の番号・1ch・枠 1024）＝MediaCodec の csd-0。48k＝0x11 0x88・44.1k＝0x12 0x08。知らない率は null。 */
    public static byte[] asc(int rate) {
        int idx = -1;
        for (int i = 0; i < RATES.length; i++) if (RATES[i] == rate) idx = i;
        if (idx < 0) return null;
        int v = (2 << 11) | (idx << 7) | (1 << 3);
        return new byte[]{(byte) (v >> 8), (byte) v};
    }

    /** s16le の中身 → サンプル。 */
    public static short[] pcm16(byte[] b) {
        short[] s = new short[b.length / 2];
        for (int i = 0; i < s.length; i++) s[i] = (short) ((b[2 * i] & 0xff) | (b[2 * i + 1] << 8));
        return s;
    }

    // ---- 溜め

    /** 目安の溜めの始め（ms）: USB の PCM・Wi-Fi（網の道）の PCM・AAC。 */
    // AAC は 150→100ms（USB の測りで揺れ 15〜60ms・足りなければ空振りで上がる）
    public static final int BASE_USB = 30, BASE_NET = 50, BASE_AAC = 100;
    /** AAC の鳴り終わり（aend）に何サンプル届かなくても鳴り終わりとするか（戻し手が抱える最後の枠・3 枠）。 */
    public static final int AAC_END_SLACK = 3 * 1024;
    /** 空振り 1 回で目安に足す・上限・空振りの無い 10 秒ごとに引く（ms）。 */
    public static final int UNDER_ADD = 20, TARGET_MAX = 400, CALM_SUB = 5;
    public static final long CALM_MS = 10000, OVER_MS = 1000;
    /** 目安＋OVER_THIN を OVER_MS 越え続けたら間引く（THIN に 1 つ）・目安＋OVER_DROP を越えたら目安まで一度に捨てる・飛びを無音で埋める上限（ms）。 */
    public static final int OVER_THIN = 40, OVER_DROP = 200, THIN = 100, FILL_MAX = 60;

    public static int baseMs(boolean aac, boolean usb) {
        return aac ? BASE_AAC : usb ? BASE_USB : BASE_NET;
    }

    /**
     * 溜め（鳴らすスレッドが take で 5〜10ms 分ずつ取り出す・受けた行は put）。時刻は呼ぶ側の戻らない時計（ms）。錠は呼ぶ側。
     * 様子: 空（鳴っていない）→ 溜め中（目安まで溜める・鳴り終わりまで届いていればすぐ鳴らす）→ 鳴らし中（空になったら、鳴り終わりなら空へ・
     * そうでなければ空振り＝目安＋20ms して溜め直す）。
     */
    public static final class Jit {
        public final int rate;
        private short[] ring;
        private int head, size;
        private int baseMs, targetMs;
        private long nextPos = -1, endPos = -1;
        private int endSlack;
        private boolean playing, priming;
        private long calmSince = -1, overSince = -1;
        private boolean thinning;
        private int thinStep;
        private long wrote, read;   // 入れた・取り出した（捨てたも含む）サンプルの通しの数
        private boolean onsetSearch;
        private long onsetIdx = -1, onsetMs, onsetStart;
        private int lastOnset = -1;
        private long lastOnsetMs;
        private int lastOnsetOff;
        /** 記録用の数（呼ぶ側が読んで resetCounts で 0 に）: 空振り・飛び・埋めた／間引いた／捨てたサンプル。 */
        public long unders, gaps, fills, thins, drops;

        public Jit(int rate, int baseMs) {
            this.rate = rate;
            this.baseMs = baseMs;
            this.targetMs = baseMs;
            this.ring = new short[rate];   // 1 秒（目安＋200ms は 0.6 秒まで）
        }

        public int samples(int ms) {
            return (int) ((long) rate * ms / 1000);
        }

        /** 目安の始めを替える（道が替わった）＝目安もそこから。 */
        public void setBase(int ms) {
            if (ms == baseMs) return;
            baseMs = ms;
            targetMs = ms;
        }

        public int baseMs() {
            return baseMs;
        }

        public int targetMs() {
            return targetMs;
        }

        public int buffered() {
            return size;
        }

        public int bufferedMs() {
            return (int) ((long) size * 1000 / rate);
        }

        public boolean playing() {
            return playing;
        }

        public boolean priming() {
            return priming;
        }

        /** 鳴りの途中（溜め中か鳴らし中）＝鳴らすスレッドは短い間で見に来る。 */
        public boolean busy() {
            return playing || priming;
        }

        public void resetCounts() {
            unders = gaps = fills = thins = drops = 0;
        }

        /** 受けた PCM（pos はその形の率で数えた最初のサンプルの位置・k＝鳴り始め・ms＝PC が撮った時刻）。 */
        public void put(long pos, boolean k, long ms, short[] s, int off, int n, long now) {
            if (n <= 0) return;
            boolean fresh = k || nextPos < 0 || (!playing && !priming && endPos < 0);
            if (!fresh) {
                long gap = pos - nextPos;
                if (gap < 0) {   // もう入れた所（重なり）は捨てる
                    if (-gap >= n) return;
                    off += (int) -gap;
                    n -= (int) -gap;
                    pos = nextPos;
                    gap = 0;
                }
                if (gap > 0) {
                    gaps++;
                    if (gap <= samples(FILL_MAX)) {   // 同じ鳴りの中で捨てた行＝その分は無音で埋める
                        zeros((int) gap);
                        fills += gap;
                    } else {
                        fresh = true;   // 越えたら鳴り始めとして溜め直す
                    }
                }
            }
            if (fresh) {   // 鳴り始め（k=1・飛びが 60ms を越えた）＝目安まで溜めてから鳴らす（前の鳴りの残りと合わせて目安あればそのまま）
                // 先に着いたこの鳴りの aend（AAC の戻した音より先に読むスレッドから来る）は残す＝前の鳴りの物だけ消す
                if (endPos <= pos) endPos = -1;
                playing = false;
                priming = true;
                onsetSearch = k;
                if (k) {
                    onsetMs = ms;
                    onsetStart = wrote;
                    onsetIdx = -1;
                }
            } else if (!playing && !priming) {
                priming = true;   // 鳴り終わりの後に遅れて来た続き（AAC の戻し手の最後の枠）＝鳴らし切る
            }
            long at = wrote;
            append(s, off, n);
            nextPos = pos + n;
            if (onsetSearch) {
                for (int i = 0; i < n; i++) {
                    if (Math.abs(s[off + i]) >= LOUD) {
                        onsetIdx = at + i;
                        onsetSearch = false;
                        break;
                    }
                }
            }
            int drop = size - samples(targetMs + OVER_DROP);
            if (drop > 0) {   // 目安＋200ms を越えた＝目安まで一度に捨てる
                int d = size - samples(targetMs);
                skip(d);
                drops += d;
            }
            prime();
        }

        /**
         * aend: その pos まで鳴らし終えたら止める（遅れではない＝空振りに数えない）。中身より先に着いた
         * （AAC は戻した音が後から溜めへ入る）aend も覚えておく＝その pos までの中身が来て鳴らし終えたら止める。
         */
        public void end(long pos) {
            if (!playing && !priming && (nextPos < 0 || pos <= nextPos)) return;   // もう鳴らし終えた鳴りの aend
            endPos = pos;
            prime();
        }

        /** aend まで届いた（中身の終わりが aend の pos に endSlack サンプルの内で届いた）。 */
        private boolean ended() {
            return endPos >= 0 && nextPos >= endPos - endSlack;
        }

        /** aend の pos に何サンプル届かなくても鳴り終わりとするか（AAC の戻し手が最後の枠を抱える分＝1 枠）。 */
        public void endSlack(int n) {
            endSlack = Math.max(0, n);
        }

        /** 鳴らし中で溜めが空（出口にまだ残りがある間に次が来れば途切れない＝空振りかは出口の途切れで決める）。 */
        public boolean dry() {
            return playing && size == 0 && !ended();
        }

        /**
         * 出口（AudioTrack）が本当に途切れた・溜めが空だった＝空振り。目安＋20ms して溜め直す。
         */
        public void underrun(long now) {
            if (!playing) return;
            unders++;
            targetMs = Math.min(TARGET_MAX, targetMs + UNDER_ADD);
            calmSince = now;
            thinning = false;
            overSince = -1;
            if (size < samples(targetMs)) {
                playing = false;
                priming = true;   // 溜め直す
            }
        }

        /** 鳴りの途中で行が来なくなった（つなぎ直し・撮り手が止まった）＝溜めを捨てて鳴っていない様子へ。 */
        public void abandon() {
            skip(size);
            playing = priming = false;
            endPos = -1;
            nextPos = -1;
            onsetSearch = false;
            onsetIdx = -1;
        }

        private void prime() {
            if (!priming) return;
            if (size >= samples(targetMs) || (ended() && size > 0)) {
                priming = false;
                playing = true;
            }
        }

        /** 鳴らすスレッド: 最大 max サンプルを out へ。書いた数を返す（0＝今は鳴らす物が無い）。 */
        public int take(short[] out, int max, long now) {
            lastOnset = -1;
            if (calmSince < 0) calmSince = now;
            if (targetMs > baseMs && now - calmSince >= CALM_MS) {   // 空振りの無い 10 秒ごとに −5ms（下限は始めの値）
                targetMs = Math.max(baseMs, targetMs - CALM_SUB);
                calmSince = now;
            }
            if (!playing) return 0;
            if (size == 0) {
                // 空になっただけでは空振りにしない（出口に残りがある間に次の行が来れば途切れない）。
                // 鳴り終わり（aend まで届いた）なら止める・そうでなければ鳴らし中のまま待つ（空振りは呼ぶ側が出口の途切れで underrun）
                if (ended()) playing = false;
                return 0;
            }
            if (size > samples(targetMs + OVER_THIN)) {
                if (overSince < 0) overSince = now;
                else if (now - overSince >= OVER_MS) thinning = true;
            } else {
                overSince = -1;
            }
            if (thinning && size <= samples(targetMs)) thinning = false;
            int w = 0;
            while (w < max && size > 0) {
                short v = ring[head];
                long idx = read;
                head = (head + 1) % ring.length;
                size--;
                read++;
                if (thinning && ++thinStep >= THIN) {   // 100 サンプルに 1 つ間引く（1%）
                    thinStep = 0;
                    thins++;
                    if (idx == onsetIdx) onsetIdx++;   // 鳴り始めのサンプルを間引いたら次のサンプルを鳴り始めに
                    continue;
                }
                if (idx == onsetIdx) {
                    lastOnset = w;
                    lastOnsetMs = onsetMs;
                    lastOnsetOff = (int) ((idx - onsetStart) * 1000 / rate);
                    onsetIdx = -1;
                }
                out[w++] = v;
            }
            return w;
        }

        /** 直前の take の中の鳴り始めのサンプルの位置（無ければ -1）。 */
        public int onsetAt() {
            return lastOnset;
        }

        /** その鳴り始めの k=1 の ms（PC の時計）。 */
        public long onsetMs() {
            return lastOnsetMs;
        }

        /** 鳴り始めのサンプルが k=1 の行の最初から何 ms 後か。 */
        public int onsetOffMs() {
            return lastOnsetOff;
        }

        private void zeros(int n) {
            grow(n);
            for (int i = 0; i < n; i++) ring[(head + size + i) % ring.length] = 0;
            size += n;
            wrote += n;
        }

        private void append(short[] s, int off, int n) {
            grow(n);
            for (int i = 0; i < n; i++) ring[(head + size + i) % ring.length] = s[off + i];
            size += n;
            wrote += n;
        }

        private void skip(int n) {
            n = Math.min(n, size);
            if (onsetIdx >= read && onsetIdx < read + n) onsetIdx = -1;   // 鳴り始めを捨てた＝測らない
            head = (head + n) % ring.length;
            size -= n;
            read += n;
        }

        private void grow(int n) {
            if (size + n <= ring.length) return;
            short[] r = new short[Math.max(ring.length * 2, size + n)];
            for (int i = 0; i < size; i++) r[i] = ring[(head + i) % ring.length];
            ring = r;
            head = 0;
        }
    }
}
