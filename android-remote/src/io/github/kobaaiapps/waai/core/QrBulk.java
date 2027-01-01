package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.List;
import java.util.regex.Pattern;

/**
 * 複数 PC の QR 一括連携（親端末がまとめて出し、子端末が読み取って vouch / vouchok で保証する）。
 * 形式: {@code KRB1 <part>/<total> <batchId 6hex> <entry1>;<entry2>;...}
 * 1 entry: {@code <host>,<label_b64u>,<new_dev>,<temp_key_b64u>,<port>,<pin_b64u>,<pc|->,<ts|->}
 * 本鍵 K や 4 桁確認番号 C は絶対に QR へ入れない。
 */
public final class QrBulk {
    private QrBulk() {}

    public static final String MAGIC = "KRB1";
    public static final int MAX_TTL = 120;
    public static final int MAX_PER_QR = 3;
    private static final int MAX_CHUNKS = 4;
    private static final Pattern DEV = Pattern.compile("q[0-9a-f]{6,12}");
    private static final Pattern BATCH = Pattern.compile("[0-9a-f]{6}");
    private static final Pattern WORD = Pattern.compile("[a-z]{1,16}");

    /** 1 台分の連携申し出。 */
    public static final class Entry {
        public final String host, label, dev, keyHex, pin, pc, ts;
        public final int port;

        public Entry(String host, String label, String dev, String keyHex, int port, String pin, String pc, String ts) {
            this.host = host;
            this.label = label;
            this.dev = dev;
            this.keyHex = keyHex;
            this.port = port;
            this.pin = pin;
            this.pc = pc;
            this.ts = ts;
        }

        public QrPair.Offer toOffer() {
            return new QrPair.Offer(host, label, dev, keyHex, port, pin, pc, ts);
        }
    }

    /** QR 1 枚分から読んだ分割片。 */
    public static final class Chunk {
        public final int part, total;
        public final String batchId;
        public final List<Entry> entries;

        Chunk(int part, int total, String batchId, List<Entry> entries) {
            this.part = part;
            this.total = total;
            this.batchId = batchId;
            this.entries = Collections.unmodifiableList(new ArrayList<>(entries));
        }
    }

    /** vouched の返事。 */
    public static final class VouchReply {
        public final String dev, word;

        public VouchReply(String dev, String word) {
            this.dev = dev;
            this.word = word;
        }
    }

    /** vouchoked の返事（left は誤り時の残り回数、省略時は -1）。 */
    public static final class VouchOkReply {
        public final String dev, word;
        public final int left;

        public VouchOkReply(String dev, String word, int left) {
            this.dev = dev;
            this.word = word;
            this.left = left;
        }
    }

    /** 一括連携用の新しい仮端末名（q + 小文字 16 進 8 桁）。 */
    public static String newDev(SecureRandom r) {
        if (r == null) throw new IllegalArgumentException("rng");
        byte[] b = new byte[4];
        r.nextBytes(b);
        return "q" + Proto.hex(b);
    }

    /** 分割 QR を束ねる 6 桁小文字 16 進の batchId。 */
    public static String batchId(SecureRandom r) {
        if (r == null) throw new IllegalArgumentException("rng");
        byte[] b = new byte[3];
        r.nextBytes(b);
        return Proto.hex(b);
    }

    /** host を PcStore.HOST に収まり main と衝突しない値へ安全正規化する。 */
    public static String safeHost(String host) {
        if (host != null && PcStore.HOST.matcher(host).matches() && !PcStore.MAIN.equals(host)) {
            return host;
        }
        if (host == null) return "pc1";
        String lower = host.toLowerCase(java.util.Locale.ROOT);
        StringBuilder sb = new StringBuilder();
        boolean prevDash = false;
        for (int i = 0; i < lower.length() && sb.length() < 16; i++) {
            char c = lower.charAt(i);
            if ((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9')) {
                sb.append(c);
                prevDash = false;
            } else if (c == '-' || !prevDash && sb.length() > 0) {
                if (!prevDash && sb.length() > 0) {
                    sb.append('-');
                    prevDash = true;
                }
            }
        }
        while (sb.length() > 0 && sb.charAt(sb.length() - 1) == '-') {
            sb.deleteCharAt(sb.length() - 1);
        }
        String norm = sb.toString();
        if (!PcStore.HOST.matcher(norm).matches() || PcStore.MAIN.equals(norm)) {
            return "pc1";
        }
        return norm;
    }

    private static boolean lanOrTs(String pc, String ts) {
        if (pc != null && !(Proto.validIp(pc) && Addrs.lan(pc))) return false;
        if (ts != null && !(Proto.validIp(ts) && Addrs.tailnet(ts))) return false;
        return pc != null || ts != null;
    }

    private static boolean validEntry(Entry e) {
        return e != null
                && e.host != null && PcStore.HOST.matcher(e.host).matches() && !PcStore.MAIN.equals(e.host)
                && PcStore.validLabel(e.label)
                && e.dev != null && DEV.matcher(e.dev).matches()
                && Proto.unhex(e.keyHex) != null
                && Proto.validPort(e.port)
                && Proto.unhex(e.pin) != null
                && lanOrTs(e.pc, e.ts);
    }

    /** MAX_PER_QR 件ごとに分割して KRB1 文字列リストを返す（空なら空リスト）。 */
    public static List<String> encode(List<Entry> entries, SecureRandom r) {
        if (entries == null || entries.isEmpty()) return Collections.emptyList();
        if (r == null) throw new IllegalArgumentException("rng");
        int total = (entries.size() + MAX_PER_QR - 1) / MAX_PER_QR;
        if (total > MAX_CHUNKS) throw new IllegalArgumentException("too many entries");
        for (Entry e : entries) {
            if (!validEntry(e)) throw new IllegalArgumentException("invalid entry");
        }
        String bid = batchId(r);
        Base64.Encoder enc = Base64.getUrlEncoder().withoutPadding();
        List<String> out = new ArrayList<>(total);
        for (int part = 1; part <= total; part++) {
            int from = (part - 1) * MAX_PER_QR;
            int to = Math.min(entries.size(), from + MAX_PER_QR);
            StringBuilder sb = new StringBuilder();
            sb.append(MAGIC).append(' ').append(part).append('/').append(total).append(' ').append(bid).append(' ');
            for (int i = from; i < to; i++) {
                if (i > from) sb.append(';');
                Entry e = entries.get(i);
                sb.append(e.host).append(',')
                        .append(enc.encodeToString(e.label.getBytes(StandardCharsets.UTF_8))).append(',')
                        .append(e.dev).append(',')
                        .append(QrPair.hexToB64(e.keyHex)).append(',')
                        .append(e.port).append(',')
                        .append(QrPair.hexToB64(e.pin)).append(',')
                        .append(e.pc == null ? "-" : e.pc).append(',')
                        .append(e.ts == null ? "-" : e.ts);
            }
            out.add(sb.toString());
        }
        return out;
    }

    /** KRB1 文字列を厳格検証して返す。不正は null。 */
    public static Chunk parse(String s) {
        if (s == null || s.length() > 1600) return null;
        String[] p = s.split(" ", -1);
        if (p.length != 4 || !MAGIC.equals(p[0])) return null;
        if (!p[1].matches("[1-4]/[1-4]")) return null;
        int part = p[1].charAt(0) - '0';
        int total = p[1].charAt(2) - '0';
        if (part < 1 || part > total || total > MAX_CHUNKS) return null;
        String batchId = p[2];
        if (!BATCH.matcher(batchId).matches()) return null;
        if (p[3].isEmpty()) return null;
        String[] rawEntries = p[3].split(";", -1);
        if (rawEntries.length < 1 || rawEntries.length > MAX_PER_QR) return null;
        List<Entry> entries = new ArrayList<>(rawEntries.length);
        for (String raw : rawEntries) {
            String[] f = raw.split(",", -1);
            if (f.length != 8) return null;
            String host = f[0];
            if (!PcStore.HOST.matcher(host).matches() || PcStore.MAIN.equals(host)) return null;
            if (f[1].isEmpty()) return null;
            String label;
            try {
                label = new String(Base64.getUrlDecoder().decode(f[1]), StandardCharsets.UTF_8);
            } catch (IllegalArgumentException e) {
                return null;
            }
            if (!PcStore.validLabel(label)) return null;
            String dev = f[2];
            if (!DEV.matcher(dev).matches()) return null;
            String keyHex = QrPair.b64ToHex32(f[3]);
            if (keyHex == null) return null;
            if (!f[4].matches("[0-9]{4,5}")) return null;
            int port = Integer.parseInt(f[4]);
            if (!Proto.validPort(port)) return null;
            String pin = QrPair.b64ToHex32(f[5]);
            if (pin == null) return null;
            String pc = "-".equals(f[6]) ? null : f[6];
            String ts = "-".equals(f[7]) ? null : f[7];
            if (!lanOrTs(pc, ts)) return null;
            entries.add(new Entry(host, label, dev, keyHex, port, pin, pc, ts));
        }
        return new Chunk(part, total, batchId, entries);
    }

    /** 親端末から子 PC へ送る vouch 命令を生成する。 */
    public static String vouchLine(String newDev, String tempKeyB64u, int ttlSec) {
        if (newDev == null || !DEV.matcher(newDev).matches()) {
            throw new IllegalArgumentException("bad dev");
        }
        if (QrPair.b64ToHex32(tempKeyB64u) == null) {
            throw new IllegalArgumentException("bad temp key");
        }
        if (ttlSec < 1 || ttlSec > MAX_TTL) {
            throw new IllegalArgumentException("bad ttl");
        }
        return "vouch " + newDev + " " + tempKeyB64u + " " + ttlSec;
    }

    /** 親端末から子 PC へ送る vouchok 命令を生成する。 */
    public static String vouchOkLine(String newDev, String code4) {
        if (newDev == null || !DEV.matcher(newDev).matches()) {
            throw new IllegalArgumentException("bad dev");
        }
        if (code4 == null || !code4.matches("[0-9]{4}")) {
            throw new IllegalArgumentException("bad code4");
        }
        return "vouchok " + newDev + " " + code4;
    }

    /** 「vouched <dev> <word>」を読む。不正は null。 */
    public static VouchReply parseVouched(String body) {
        if (body == null) return null;
        String[] p = body.split(" ", -1);
        if (p.length != 3 || !"vouched".equals(p[0])) return null;
        if (!DEV.matcher(p[1]).matches() || !WORD.matcher(p[2]).matches()) return null;
        return new VouchReply(p[1], p[2]);
    }

    /** 「vouchoked <dev> <word> [left]」を読む。不正は null。 */
    public static VouchOkReply parseVouchOked(String body) {
        if (body == null) return null;
        String[] p = body.split(" ", -1);
        if ((p.length != 3 && p.length != 4) || !"vouchoked".equals(p[0])) return null;
        if (!DEV.matcher(p[1]).matches() || !WORD.matcher(p[2]).matches()) return null;
        int left = -1;
        if (p.length == 4) {
            if (!p[3].matches("[0-9]{1,2}")) return null;
            left = Integer.parseInt(p[3]);
        }
        return new VouchOkReply(p[1], p[2], left);
    }
}
