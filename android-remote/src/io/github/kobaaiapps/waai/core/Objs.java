package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;

/**
 * 会話の流れの「物の塊」（画像・成果物）。Android に頼らない。
 * サーバー（caps に objs）は、スマホが「sessions 11」を言った接続だけへ
 * 「co <番> <通し> <時刻ms> <oid> <種類 i|m|h|p> <大きさ> <名前 b64>」（中身は載せない・流れの中の 1 行）を送り、
 * スマホが「oget <会話> <oid>」と言った時だけ「oput <会話> <oid> <大きさ> <種類> <名前>」→「odat <oid> <位置> <中身 b64url>」…→「oend <oid> <sha256>」
 * （取れない時は「oerr <会話> <oid> <語>」）で中身を運ぶ。ここは行の読み・中身の組み立て（大きさと sha256 の照合）・記憶の上限（古い物から捨てる）・
 * 1 本ずつ頼む順番・訳の言葉を持つ。画面（描く・開く・保存）は RemoteActivity／ObjView。
 */
public final class Objs {
    private Objs() {
    }

    private static final Pattern LID = Pattern.compile("local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");
    private static final Pattern OID = Pattern.compile("[0-9a-f]{12}");
    private static final Pattern GEN = Pattern.compile("\\d{1,9}");
    private static final Pattern NUM = Pattern.compile("\\d{1,18}");
    private static final Pattern SIZE = Pattern.compile("\\d{1,10}");
    private static final Pattern KIND = Pattern.compile("[imhpfw]");
    /** SendUserFile の汎用ファイル（種類 f）の cap と宣言行。 */
    public static final String CAP_FILE = "objfile";
    public static final String CMD_FILE_ON = "objfile 1";
    public static final String CMD_FILE_OFF = "objfile 0";
    /** プレビュー（種類 w＝HTML とアーティファクトの zip の束・約束は waai-release/PREVIEW.md）の cap と宣言行。 */
    public static final String CAP_PREVIEW = "preview";
    public static final String CMD_PREVIEW_ON = "preview 1";
    public static final String CMD_PREVIEW_OFF = "preview 0";
    private static final Pattern MARK = Pattern.compile("[0-9a-f]{16}");
    private static final Pattern WORD = Pattern.compile("[a-z]{1,12}");
    private static final Pattern SHA = Pattern.compile("[0-9a-fA-F]{64}");
    private static final Pattern B64 = Pattern.compile("[A-Za-z0-9_-]+");

    /** 1 本の中身の上限（サーバーは pdf 20MB・md/html 2MB・画像 2MB＝それより大きい物は断る）。 */
    public static final long MAX_ONE = 24L * 1024 * 1024;
    /** 受け取った中身を覚えておく合計（古い物＝使っていない順に捨てる）。 */
    public static final long CACHE_MAX = 32L * 1024 * 1024;
    /** 1 行の odat の中身（base64url）の長さの上限（サーバーは 6000 字・余裕を見る）。 */
    public static final int DAT_B64_MAX = 8192;
    /** 頼んでから oput が来るまで待つ（サーバーは 120 秒で timeout を言う）。 */
    public static final long WORK_MS = 150000;
    /** 運びの途中で何も来ない間の上限。 */
    public static final long IDLE_MS = 30000;
    /** busy を言われたらこれだけ置いてもう一度頼む・最大の回数。 */
    public static final long BUSY_RETRY_MS = 2500;
    public static final int BUSY_TRIES = 3;
    /** 頼みの順番待ちの数の上限。 */
    public static final int QUEUE_MAX = 24;

    // ---- 行

    /** oid の形（12 桁の 16 進・小文字）。 */
    public static boolean oidOk(String oid) {
        return oid != null && OID.matcher(oid).matches();
    }

    /**
     * 「co <番> <通し> <時刻ms> <oid> <種類> <大きさ> <名前 b64>」（署名を外した形）→ 物の塊。形が違えば null。
     * 種類 w は、アーティファクトなら欄が 1 つ増える（a）＝名前の中の「題⇥a」か、名前の後ろの欄「a」。どちらでも読み、知らない欄は無視する。
     */
    public static Conv.Block co(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length < 8 || !p[0].equals("co") || !GEN.matcher(p[1]).matches() || !NUM.matcher(p[2]).matches()
                || !NUM.matcher(p[3]).matches() || !OID.matcher(p[4]).matches() || !KIND.matcher(p[5]).matches()
                || !SIZE.matcher(p[6]).matches()) return null;
        boolean preview = p[5].equals("w");
        if (!preview && p.length != 8) return null;
        String name = Conv.text(p[7]);
        if (name == null) return null;
        boolean artifact = false;
        if (preview) {   // w の名前は道ではなく題
            String[] f = name.split("\t", -1);
            artifact = f.length > 1 && f[1].equals("a") || p.length > 8 && p[8].equals("a");
            name = cleanTitle(f[0]);
        } else {
            name = cleanName(name);
        }
        Conv.Block b = new Conv.Block(Integer.parseInt(p[1]), Long.parseLong(p[2]), Long.parseLong(p[3]), p[4], p[5].charAt(0), Long.parseLong(p[6]), name);
        b.artifact = artifact;
        if (preview) for (int i = 8; i < p.length; i++) if (MARK.matcher(p[i]).matches()) b.okey = Long.parseLong(p[i].substring(0, 15), 16);
        return b;
    }

    /** 名前の表示用: 制御の字・向きを変える字を空白にし、100 字まで（道の区切りは「/」「\」以降だけ残す）。 */
    public static String cleanName(String s) {
        String r = shown(s);
        int sl = Math.max(r.lastIndexOf('/'), r.lastIndexOf('\\'));
        if (sl >= 0 && sl + 1 < r.length()) r = r.substring(sl + 1);
        return cut(r);
    }

    /** 題の表示用（{@link #cleanName} と同じ・「/」は題の字なので残す）。 */
    public static String cleanTitle(String s) {
        return cut(shown(s));
    }

    private static String cut(String r) {
        if (r.codePointCount(0, r.length()) > 100) r = r.substring(0, r.offsetByCodePoints(0, 100));
        return r.isEmpty() ? Msg.t("objs.noname") : r;
    }

    private static String shown(String s) {
        if (s == null) return "";
        StringBuilder b = new StringBuilder();
        for (int i = 0; i < s.length(); ) {
            int cp = s.codePointAt(i);
            i += Character.charCount(cp);
            int t = Character.getType(cp);
            if (t == Character.FORMAT || t == Character.SURROGATE || t == Character.UNASSIGNED || t == Character.PRIVATE_USE) continue;
            if (t == Character.CONTROL || t == Character.LINE_SEPARATOR || t == Character.PARAGRAPH_SEPARATOR) b.append(' ');
            else b.appendCodePoint(cp);
        }
        return b.toString().trim();
    }

    /** 取る頼み「oget <会話> <oid>」。形が違えば null。 */
    public static String getLine(String lid, String oid) {
        return lid != null && LID.matcher(lid).matches() && oidOk(oid) ? "oget " + lid + " " + oid : null;
    }

    /** 運びの 1 行（oput・odat・oend・oerr）。 */
    public static final class Ev {
        /** p＝oput・d＝odat・e＝oend・x＝oerr。 */
        public final char type;
        public final String lid, oid, name, word, sha;
        public final long size, pos;
        public final char kind;
        public final byte[] data;

        Ev(char type, String lid, String oid, long size, char kind, String name, long pos, byte[] data, String sha, String word) {
            this.type = type;
            this.lid = lid;
            this.oid = oid;
            this.size = size;
            this.kind = kind;
            this.name = name;
            this.pos = pos;
            this.data = data;
            this.sha = sha;
            this.word = word;
        }
    }

    /** 「oput|odat|oend|oerr …」（署名を外した形）→ Ev。形が違えば null。 */
    public static Ev parse(String body) {
        String[] p = body == null ? new String[0] : body.split(" ", -1);
        if (p.length == 0) return null;
        switch (p[0]) {
            case "oput": {
                if (p.length != 6 || !LID.matcher(p[1]).matches() || !OID.matcher(p[2]).matches() || !SIZE.matcher(p[3]).matches()
                        || !KIND.matcher(p[4]).matches()) return null;
                String name = Conv.text(p[5]);
                if (name == null) return null;
                return new Ev('p', p[1], p[2], Long.parseLong(p[3]), p[4].charAt(0), p[4].charAt(0) == 'w' ? cleanTitle(name) : cleanName(name), 0, null, null, null);
            }
            case "odat": {
                if (p.length != 4 || !OID.matcher(p[1]).matches() || !SIZE.matcher(p[2]).matches() || p[3].length() > DAT_B64_MAX
                        || !B64.matcher(p[3]).matches()) return null;
                byte[] d;
                try {
                    d = Base64.getUrlDecoder().decode(p[3]);
                } catch (IllegalArgumentException e) {
                    return null;
                }
                if (d.length == 0) return null;
                return new Ev('d', null, p[1], 0, (char) 0, null, Long.parseLong(p[2]), d, null, null);
            }
            case "oend":
                if (p.length != 3 || !OID.matcher(p[1]).matches() || !SHA.matcher(p[2]).matches()) return null;
                return new Ev('e', null, p[1], 0, (char) 0, null, 0, null, p[2].toLowerCase(java.util.Locale.ROOT), null);
            case "oerr":
                if (p.length != 4 || !LID.matcher(p[1]).matches() || !OID.matcher(p[2]).matches() || !WORD.matcher(p[3]).matches()) return null;
                return new Ev('x', p[1], p[2], 0, (char) 0, null, 0, null, null, p[3]);
            default:
                return null;
        }
    }

    /** 取れなかった訳の語 → カードに出す短い訳。 */
    public static String errNote(String word) {
        switch (word == null ? "" : word) {
            case "stop": return Msg.t("objs.stop");
            case "busy": return Msg.t("objs.busy");
            case "gone": return Msg.t("objs.gone");
            case "deny": return Msg.t("objs.deny");
            case "big": return Msg.t("objs.big");
            case "bad": return Msg.t("objs.bad");
            case "timeout": return Msg.t("objs.timeout");
            case "sha": return Msg.t("objs.sha");
            case "mem": return Msg.t("objs.mem");
            case "lost": return Msg.t("objs.lost");
            default: return Msg.t("objs.default");
        }
    }

    /** 種類 → カードの言葉。 */
    public static String kindName(char okind) {
        switch (okind) {
            case 'i': return Msg.t("obj.image");
            case 'm': return "Markdown";
            case 'h': return "HTML";
            case 'p': return "PDF";
            case 'f': return Msg.t("obj.file");
            case 'w': return Msg.t("obj.preview");
            default: return Msg.t("tab.docs");
        }
    }

    /** 種類 → 流れの 1 行のカードの左の短い字（PC 版 objects.rs の種類の字にそろえる）。 */
    public static String tag(char okind) {
        switch (okind) {
            case 'i': return Msg.t("obj.image");
            case 'm': return "MD";
            case 'h': return "HTML";
            case 'p': return "PDF";
            case 'f': return "FILE";
            case 'w': return Msg.t("obj.preview");
            default: return Msg.t("tab.docs");
        }
    }

    /** 種類 f で許す拡張子（小文字・該当なければ空文字）。 */
    public static String fileExt(String name) {
        String n = name == null ? "" : name.toLowerCase(java.util.Locale.ROOT);
        int dot = n.lastIndexOf('.');
        String e = dot >= 0 && dot + 1 < n.length() ? n.substring(dot + 1) : "";
        switch (e) {
            case "apk":
            case "zip":
            case "txt":
            case "csv":
            case "json":
            case "log":
                return e;
            default:
                return "";
        }
    }

    /** 種類 f かつ拡張子が apk か（開く前のインストール確認を出す判定）。 */
    public static boolean isApk(char okind, String name) {
        return okind == 'f' && "apk".equals(fileExt(name));
    }

    /** 大きさ → 「12 KB」「1.4 MB」。 */
    public static String sizeText(long n) {
        if (n < 1024) return n + " B";
        if (n < 1024L * 1024) return Math.max(1, Math.round(n / 1024.0)) + " KB";
        return String.format(java.util.Locale.ROOT, "%.1f MB", n / (1024.0 * 1024.0));
    }

    /** 端末のアプリへ渡す時の種類（MIME）。画像 png/jpeg・種類 f は name の拡張子から。 */
    public static String mime(char okind, String name) {
        switch (okind) {
            case 'm': return "text/markdown";
            case 'h': return "text/html";
            case 'p': return "application/pdf";
            case 'w': return "application/zip";
            case 'f': {
                switch (fileExt(name)) {
                    case "apk": return "application/vnd.android.package-archive";
                    case "zip": return "application/zip";
                    case "txt":
                    case "log": return "text/plain";
                    case "csv": return "text/csv";
                    case "json": return "application/json";
                    default: return "application/octet-stream";
                }
            }
            default: {
                String n = name == null ? "" : name.toLowerCase(java.util.Locale.ROOT);
                if (n.endsWith(".jpg") || n.endsWith(".jpeg")) return "image/jpeg";
                if (n.endsWith(".gif")) return "image/gif";
                if (n.endsWith(".webp")) return "image/webp";
                return "image/png";
            }
        }
    }

    /** 端末へ置く時の拡張子（名前の拡張子が種類に合えばそれ・合わなければ種類の既定）。 */
    public static String ext(char okind, String name) {
        String n = name == null ? "" : name.toLowerCase(java.util.Locale.ROOT);
        int dot = n.lastIndexOf('.');
        String e = dot >= 0 && dot + 1 < n.length() ? n.substring(dot + 1) : "";
        switch (okind) {
            case 'm': return "md";
            case 'h': return "html";
            case 'p': return "pdf";
            case 'w': return "zip";
            case 'f': {
                String fe = fileExt(name);
                return fe.isEmpty() ? "bin" : fe;
            }
            default: return e.equals("jpg") || e.equals("jpeg") || e.equals("gif") || e.equals("webp") || e.equals("png") ? e : "png";
        }
    }

    /** 保存・表示に使う名前（端末の道の区切りと制御の字を外す・拡張子を種類に合わせる）。 */
    public static String saveName(char okind, String name) {
        String n = cleanName(name).replace(':', '_').replace('*', '_').replace('?', '_').replace('"', '_').replace('<', '_').replace('>', '_').replace('|', '_');
        String e = ext(okind, n);
        int dot = n.lastIndexOf('.');
        String base = dot > 0 ? n.substring(0, dot) : dot == 0 ? "" : n;   // 「.png」だけの名前は拡張子の名前＝本体は無し
        if (base.trim().isEmpty()) base = "tact";
        return base + "." + e;
    }

    // ---- 受け取った物

    /** 受け取り終えた物（sha256 まで照らした中身）。coSize＝co の照らす値 okey（ふつうは大きさ・co が変われば古い物）。 */
    public static final class Entry {
        public final String oid;
        public final char kind;
        public final String name;
        public final long coSize;
        public final byte[] data;

        Entry(String oid, char kind, String name, long coSize, byte[] data) {
            this.oid = oid;
            this.kind = kind;
            this.name = name;
            this.coSize = coSize;
            this.data = data;
        }
    }

    /** 状態。 */
    public enum State { NONE, LOADING, READY, ERR }

    /** 1 つの物の今の状態の読み出し。 */
    public static final class Status {
        public final State state;
        public final Entry entry;
        public final String word;

        Status(State state, Entry entry, String word) {
            this.state = state;
            this.entry = entry;
            this.word = word;
        }
    }

    private static final class Want {
        final String lid, oid;
        final char kind;
        final long coSize;
        long notBefore;
        int tries;

        Want(String lid, String oid, char kind, long coSize) {
            this.lid = lid;
            this.oid = oid;
            this.kind = kind;
            this.coSize = coSize;
        }
    }

    /**
     * カードを押して「中身が来たら開く」の待ち（画面の側・主のスレッドだけ）。<b>最後に押した 1 つだけ</b>（続けて押しても画面は重ねない）・
     * <b>頼めなかった物は足さない</b>・<b>押した時の会話のパネルを見ている間だけ開く</b>（パネルを閉じた・会話を替えた・画面を離れたら開かない）・
     * <b>同じ物は 1 回しか開かない</b>。
     */
    public static final class Open {
        private String lid, oid;

        /**
         * 押した。asked＝頼みを順番に入れた・st＝その後の状態。頼めていない（入れられず、しかも運び中でもない）なら待ちに足さず偽（呼ぶ側が短い訳を出す）。
         * 足せたら、前の待ちはこれに置き換わる。
         */
        public boolean press(String lid, String oid, boolean asked, State st) {
            if (lid == null || oid == null) return false;
            if (!asked && st != State.LOADING) return false;
            this.lid = lid;
            this.oid = oid;
            return true;
        }

        /** その物を開くのを待っているか（カードの「取り込み中…」の元）。 */
        public boolean waiting(String oid) {
            return oid != null && oid.equals(this.oid);
        }

        /** 待っている物の番（無ければ null）。 */
        public String oid() {
            return oid;
        }

        /**
         * 中身が来た。今開いてよければ真（1 回だけ・待ちはここで空く）。shownLid＝今、パネルに出している会話（パネルが無ければ null）。
         * 待っている物でなければ偽（何も変えない）。会話が違えば待ちを空けて偽。
         */
        public boolean arrive(String oid, String shownLid) {
            if (!waiting(oid)) return false;
            boolean ok = lid != null && lid.equals(shownLid);
            clear();
            return ok;
        }

        /** その物の待ちをやめる（取れなかった・つなぎ直した）。 */
        public void cancel(String oid) {
            if (waiting(oid)) clear();
        }

        /** 待ちを全部やめる（パネルを閉じた・会話を替えた・画面を離れた）。 */
        public void clear() {
            lid = null;
            oid = null;
        }
    }

    /**
     * 頼む・受け取る・覚える担当（主のスレッドだけで触る＝同期は取らない）。時計は呼ぶ側が now（ms）で渡す。
     * サーバーは 1 接続に同時 1 本しか運ばない＝頼みは 1 本ずつ（{@link #nextLine}）。受け取った物は CACHE_MAX（32MB）まで覚え、使っていない順に捨てる。
     */
    public static final class Client {
        private final LinkedHashMap<String, Entry> cache = new LinkedHashMap<>(16, 0.75f, true);
        private long bytes;
        private final long cap;
        private final List<Want> queue = new ArrayList<>();
        private final Map<String, String> fails = new HashMap<>();   // oid → 語（coSize は failSize）
        private final Map<String, Long> failSize = new HashMap<>();
        private Want active;
        private boolean sent, putSeen, draining;
        private long startAt, lastAt;
        private long expect, got;
        private char putKind;
        private String putName;
        private byte[] buf;   // 宣言の大きさで最初から取る（途中で伸ばさない）
        private MessageDigest md;
        private String drainOid;
        private long drainAt;

        public Client() {
            this(CACHE_MAX);
        }

        public Client(long cap) {
            this.cap = cap;
        }

        /** 覚えている合計（バイト）。 */
        public long bytes() {
            return bytes;
        }

        public int cached() {
            return cache.size();
        }

        /** その物の今の様子。coSize＝今の co の照らす値 okey（違う物は「無い」と同じ）。 */
        public Status status(String oid, long coSize) {
            Entry e = cache.get(oid);
            if (e != null) {
                if (e.coSize == coSize) return new Status(State.READY, e, null);
                dropEntry(oid);
            }
            if (active != null && active.oid.equals(oid) && active.coSize == coSize) return new Status(State.LOADING, null, null);
            for (Want w : queue) if (w.oid.equals(oid) && w.coSize == coSize) return new Status(State.LOADING, null, null);
            String f = fails.get(oid);
            if (f != null && failSize.get(oid) == coSize) return new Status(State.ERR, null, f);
            return new Status(State.NONE, null, null);
        }

        /**
         * 取りたい（見える所に来た・押した）。もう持っている・頼んでいる・順番待ち＝何もしない。
         * 前に失敗した物は retry が真の時だけ頼み直す（押した時）。頼めたら（順番待ちに入れたら）真。
         */
        public boolean want(String lid, String oid, char kind, long coSize, boolean retry) {
            if (!oidOk(oid) || lid == null) return false;
            Status s = status(oid, coSize);
            if (s.state == State.READY || s.state == State.LOADING) return false;
            if (s.state == State.ERR) {
                if (!retry && !"lost".equals(s.word)) return false;   // つなぎ直しで途切れた物は、見える所に来たらまた頼む
                fails.remove(oid);
                failSize.remove(oid);
            }
            if (queue.size() >= QUEUE_MAX) return false;
            queue.add(new Want(lid, oid, kind, coSize));
            return true;
        }

        /** 今、送る行（無ければ null）。運んでいる間・busy で待つ間は null。送れたら呼ぶ側は必ず Out.conv へ渡す（失敗は {@link #sendFailed}）。 */
        public String nextLine(long now) {
            if (active != null) return null;
            if (draining) {
                if (now - drainAt < IDLE_MS) return null;
                draining = false;
                drainOid = null;
            }
            for (Iterator<Want> it = queue.iterator(); it.hasNext(); ) {
                Want w = it.next();
                if (w.notBefore > now) continue;
                String line = getLine(w.lid, w.oid);
                it.remove();
                if (line == null) continue;
                begin(w, now);
                return line;
            }
            return null;
        }

        private void begin(Want w, long now) {
            active = w;
            sent = true;
            putSeen = false;
            startAt = lastAt = now;
            expect = got = 0;
            buf = null;
            md = null;
        }

        /** 送れなかった（つながっていない）＝頼みを順番待ちへ戻す。 */
        public void sendFailed() {
            if (active == null) return;
            Want w = active;
            active = null;
            if (queue.size() < QUEUE_MAX) queue.add(0, w);
        }

        /**
         * 運びの 1 行を受ける。変わった物の oid（描き直す）か null。
         * 今頼んでいる物以外の行（前の接続の残り・取り消した物）は捨てる。
         */
        public String feed(Ev ev, long now) {
            if (ev == null) return null;
            if (draining && ev.oid.equals(drainOid)) {
                if (ev.type == 'e' || ev.type == 'x') {
                    draining = false;
                    drainOid = null;
                }
                return null;
            }
            if (active == null || !active.oid.equals(ev.oid)) return null;
            lastAt = now;
            switch (ev.type) {
                case 'x': {
                    Want w = active;
                    active = null;
                    if ("busy".equals(ev.word) && w.tries + 1 < BUSY_TRIES) {   // サーバーの用意の枠が一杯＝少し置いてもう一度
                        w.tries++;
                        w.notBefore = now + BUSY_RETRY_MS;
                        queue.add(w);
                        return w.oid;
                    }
                    fail(w, ev.word);
                    return w.oid;
                }
                case 'p': {
                    if (putSeen) return null;
                    putSeen = true;
                    if (ev.size > MAX_ONE || ev.size > cap) {
                        failDrain("big");
                        return ev.oid;
                    }
                    expect = ev.size;
                    putKind = ev.kind;
                    putName = ev.name;
                    buf = new byte[(int) expect];
                    try {
                        md = MessageDigest.getInstance("SHA-256");
                    } catch (NoSuchAlgorithmException e) {
                        failDrain("error");
                        return ev.oid;
                    }
                    return null;
                }
                case 'd': {
                    if (!putSeen || buf == null) return null;
                    if (ev.pos != got || got + ev.data.length > expect) {   // 位置が飛んだ・大きさを越えた＝壊れた運び
                        failDrain("bad");
                        return ev.oid;
                    }
                    System.arraycopy(ev.data, 0, buf, (int) got, ev.data.length);
                    md.update(ev.data);
                    got += ev.data.length;
                    return null;
                }
                case 'e': {
                    Want w = active;
                    if (!putSeen || buf == null || got != expect) {
                        active = null;
                        fail(w, "bad");
                        return w.oid;
                    }
                    String sha = hex(md.digest());
                    if (!sha.equals(ev.sha)) {
                        active = null;
                        fail(w, "sha");
                        return w.oid;
                    }
                    byte[] data = buf;
                    active = null;
                    buf = null;
                    md = null;
                    put(new Entry(w.oid, putKind, putName, w.coSize, data));
                    fails.remove(w.oid);
                    failSize.remove(w.oid);
                    return w.oid;
                }
                default:
                    return null;
            }
        }

        /** 時間切れを見る（1 秒ごとなどに）。切れた物の oid か null。 */
        public String tick(long now) {
            if (active == null) return null;
            long limit = putSeen ? IDLE_MS : WORK_MS;
            if (now - lastAt < limit) return null;
            Want w = active;
            active = null;
            buf = null;
            md = null;
            fail(w, "timeout");
            drainOid = w.oid;   // 遅れて来る行は捨てる（次の頼みはサーバーの oerr か IDLE_MS の後）
            draining = true;
            drainAt = now;
            return w.oid;
        }

        /** つなぎ直し・別の PC: 運びも順番待ちも捨てる（覚えた物は残す＝oid は PC・会話をまたいで同じ物を指す）。 */
        public void reset() {
            Want w = active;
            active = null;
            buf = null;
            md = null;
            draining = false;
            drainOid = null;
            queue.clear();
            fails.clear();
            failSize.clear();
            if (w != null) {
                fails.put(w.oid, "lost");
                failSize.put(w.oid, w.coSize);
            }
        }

        /** 全部捨てる（別の PC へ替えた）。 */
        public void clear() {
            reset();
            cache.clear();
            bytes = 0;
        }

        /** 今運んでいる物の oid（無ければ null）。 */
        public String activeOid() {
            return active == null ? null : active.oid;
        }

        /** 順番待ちの数。 */
        public int waiting() {
            return queue.size();
        }

        private void fail(Want w, String word) {
            fails.put(w.oid, word == null ? "error" : word);
            failSize.put(w.oid, w.coSize);
        }

        /** こちらで運びを諦めた（サーバーはまだ送ってくる＝oend か oerr まで捨てる）。 */
        private void failDrain(String word) {
            Want w = active;
            active = null;
            buf = null;
            md = null;
            fail(w, word);
            drainOid = w.oid;
            draining = true;
            drainAt = lastAt;
        }

        private void put(Entry e) {
            dropEntry(e.oid);
            cache.put(e.oid, e);
            bytes += e.data.length;
            while (bytes > cap && cache.size() > 1) {   // 使っていない順に捨てる（入れたばかりの物は残す）
                Iterator<Map.Entry<String, Entry>> it = cache.entrySet().iterator();
                Map.Entry<String, Entry> old = it.next();
                if (old.getKey().equals(e.oid)) break;
                bytes -= old.getValue().data.length;
                it.remove();
            }
        }

        private void dropEntry(String oid) {
            Entry old = cache.remove(oid);
            if (old != null) bytes -= old.data.length;
        }
    }

    private static String hex(byte[] b) {
        StringBuilder s = new StringBuilder();
        for (byte x : b) s.append(String.format(java.util.Locale.ROOT, "%02x", x & 255));
        return s.toString();
    }

    /** sha256（16 進・小文字）。試験と照合用。 */
    public static String sha256(byte[] b) {
        try {
            return hex(MessageDigest.getInstance("SHA-256").digest(b));
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    /** HTML を端末のアプリへ渡す前に頭へ差し込む CSP（スクリプト・外への読み込みを全部止める＝見た目の CSS と埋め込みの画像だけ）。 */
    public static final String HTML_CSP = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:\">";

    /** HTML の中身の頭に CSP の meta を差し込んだ物（元の頭の BOM は meta の前に残す）。 */
    public static byte[] htmlGuard(byte[] html) {
        int bom = html.length >= 3 && (html[0] & 255) == 0xEF && (html[1] & 255) == 0xBB && (html[2] & 255) == 0xBF ? 3 : 0;
        byte[] meta = HTML_CSP.getBytes(StandardCharsets.UTF_8);
        byte[] out = new byte[html.length + meta.length];
        System.arraycopy(html, 0, out, 0, bom);
        System.arraycopy(meta, 0, out, bom, meta.length);
        System.arraycopy(html, bom, out, bom + meta.length, html.length - bom);
        return out;
    }

    /** UTF-8 の文字として読む（md・html の中身）。 */
    public static String text(byte[] b) {
        return new String(b, StandardCharsets.UTF_8);
    }
}
