package io.github.kobaaiapps.waai.core;

import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * 会話のパネルの「/」の一覧。
 * サーバー（caps に slash）へ「slash <会話> <前に受けた印|->」を送ると、サーバーは
 * 「slash <会話> <印> <名前,頭,引き金,種類…|=|->」を返す（= は前に受けた物と同じ・- は無し＝エージェントの会話・読めない）。
 * 頭が / の文は今まで通り送らない（Reply.unsafe）＝ただしこの一覧にある名前で始まる文だけは通す（{@link #ok}）。
 * 一覧はこのスマホで選んだ回数と最近さで並べる（{@link #rank}・覚えるのは名前と回数と時刻だけ）。
 */
public final class Slash {
    private static final Pattern LID = Pattern.compile("local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}");
    private static final Pattern SIG = Pattern.compile("[0-9a-f]{10}");
    public static final Pattern NAME = Pattern.compile("[A-Za-z0-9][A-Za-z0-9_.:-]{0,63}");
    private static final Pattern KIND = Pattern.compile("[upb]");
    /** 一覧の数の上限（サーバーの SLASH_MAX と同じ）。 */
    public static final int MAX = 200;
    /** 覚えておく使った名前の数（古い方から捨てる）。 */
    public static final int USE_KEEP = 60;
    private static final long DAY = 24L * 3600 * 1000;

    private Slash() {
    }

    /** 一覧の 1 行（kind＝u この PC のスキル・p 作業フォルダのスキル・b 組み込みの命令）。 */
    public static final class Item {
        public final String name, head, keys;
        public final char kind;

        public Item(String name, String head, String keys, char kind) {
            this.name = name;
            this.head = head;
            this.keys = keys;
            this.kind = kind;
        }
    }

    /** サーバーの答え（items が null＝前に受けた物と同じ）。 */
    public static final class Got {
        public final String lid, sig;
        public final List<Item> items;

        Got(String lid, String sig, List<Item> items) {
            this.lid = lid;
            this.sig = sig;
            this.items = items;
        }
    }

    /** 会話の無い一覧（スマホの上の「文字」の欄＝前の Claude の会話へ打つ時・PC のスキルと組み込みだけ）の番号の代わり。 */
    public static final String HOME = "-";

    /** 新しい会話の画面の一覧の番号の代わり（new:ccli・new:xcli・new:gcli）。 */
    private static final Pattern NEW = Pattern.compile("new:[a-z][a-z0-9]{0,10}cli");   // サーバーの表の種類も（Conv.isLive と同じ形）

    /** 新しい会話の画面の一覧の鍵（種類が CLI の会話でなければ null）。 */
    public static String newKey(String kind) {
        String k = "new:" + kind;
        return kind != null && NEW.matcher(k).matches() ? k : null;
    }

    /** 会話の番号の形（local_…）か、会話の無い一覧の「-」か、新しい会話の画面の一覧（new:<種類>）。 */
    static boolean lidOk(String lid) {
        return lid != null && (lid.equals(HOME) || LID.matcher(lid).matches() || NEW.matcher(lid).matches());
    }

    /**
     * 新しい会話の画面の一覧を頼む行（「slash new:<種類> <印|-> <作業フォルダの base64url|->」）。種類が違えば null。
     * 答えは「slash new:<種類> <印> <中身|=|->」（作業フォルダは返らない＝替えたら印を捨てて頼み直す）。
     */
    public static String askNew(String kind, String sig, String dir) {
        String k = newKey(kind);
        if (k == null) return null;
        if (dir != null && dir.length() > 400) return null;   // サーバーの作業フォルダの上限（cli new と同じ）
        String d = dir == null || dir.isEmpty() ? "-"
                : java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(dir.getBytes(java.nio.charset.StandardCharsets.UTF_8));
        return "slash " + k + " " + (sig != null && SIG.matcher(sig).matches() ? sig : "-") + " " + d;
    }

    /** 頼む行（「slash <会話|-> <印|->」）。会話の番号の形が違えば null。 */
    public static String ask(String lid, String sig) {
        if (!lidOk(lid) || NEW.matcher(lid).matches()) return null;   // 新しい会話の一覧は askNew（作業フォルダも言う形）
        return "slash " + lid + " " + (sig != null && SIG.matcher(sig).matches() ? sig : "-");
    }

    /** 「slash <会話> <印|-> <中身|=|->」→ 答え（形が違えば null・「- -」は空の一覧で印は null）。 */
    public static Got parse(String line) {
        String[] p = line == null ? new String[0] : line.split(" ", -1);
        if (p.length < 4 || !p[0].equals("slash") || !lidOk(p[1])) return null;
        if (p[2].equals("-")) return p.length == 4 && p[3].equals("-") ? new Got(p[1], null, new ArrayList<Item>()) : null;
        if (!SIG.matcher(p[2]).matches()) return null;
        if (p.length == 4 && p[3].equals("=")) return new Got(p[1], p[2], null);
        List<Item> out = new ArrayList<>();
        if (p.length == 4 && p[3].equals("-")) return new Got(p[1], p[2], out);
        if (p.length - 3 > MAX) return null;
        for (int i = 3; i < p.length; i++) {
            String[] f = p[i].split(",", -1);
            if (f.length != 4 || !NAME.matcher(f[0]).matches() || !KIND.matcher(f[3]).matches()) return null;
            String h = Conv.text(f[1]), k = Conv.text(f[2]);
            if (h == null || k == null) return null;
            out.add(new Item(f[0], h, k, f[3].charAt(0)));
        }
        return new Got(p[1], p[2], out);
    }

    /**
     * 欄の字 → 絞り込む言葉（頭が「/」で、まだ空白・改行を打っていない間だけ・「/」だけなら ""）。そうでなければ null＝一覧を閉じる。
     * 全角の「／」も一覧を開く（日本語の鍵盤で打った時）。
     */
    public static String query(String text) {
        if (text == null || text.isEmpty()) return null;
        char c = text.charAt(0);
        if (c != '/' && c != '／') return null;
        String q = text.substring(1);
        for (int i = 0; i < q.length(); i++) if (Character.isWhitespace(q.charAt(i))) return null;
        return q;
    }

    /** 選んだ名前 → 欄に入れる字（「/名前 」＝そのまま送るか、続けて引数を打つ）。 */
    public static String fill(String name) {
        return "/" + name + " ";
    }

    /** 頭が / の文のうち、一覧にある名前で始まる物（「/名前」か「/名前 …」）だけ true（サーバーの slash_ok と同じ）。 */
    public static boolean ok(String text, List<Item> items) {
        String s = text == null ? "" : text.trim();
        if (!s.startsWith("/") || items == null) return false;
        // 全角の空白（日本語の鍵盤）も区切り（サーバーの Python の \s と同じ）
        Matcher m = Pattern.compile("^/([^\\s　]+)([\\s　]|$)").matcher(s);
        if (!m.find()) return false;
        for (Item it : items) if (it.name.equals(m.group(1))) return true;
        return false;
    }

    /** 使った重み（回数を最近さで割り引く＝1 週間で半分）。 */
    static double score(long[] use, long now) {
        if (use == null) return 0;
        double days = Math.max(0, now - use[1]) / (double) DAY;
        return use[0] / (1.0 + days / 7.0);
    }

    /**
     * 絞り込んで並べる。q が空＝全部（使った物が先・重い順、その後は名前の順）。
     * q がある＝名前・頭・引き金のどれかに含む物（大文字小文字は見ない）。名前の頭が合う物 → 名前に含む物 → 説明に含む物の順、
     * 同じ段の中は使った重み → 名前の順。
     */
    public static List<Item> rank(List<Item> all, String q, Map<String, long[]> use, final long now) {
        final String k = q == null ? "" : q.toLowerCase(Locale.ROOT);
        final Map<String, long[]> u = use == null ? Collections.<String, long[]>emptyMap() : use;
        List<Item> out = new ArrayList<>();
        for (Item it : all == null ? new ArrayList<Item>() : all) {
            if (k.isEmpty() || tier(it, k) < 3) out.add(it);
        }
        Collections.sort(out, new Comparator<Item>() {
            public int compare(Item a, Item b) {
                int ta = k.isEmpty() ? 0 : tier(a, k), tb = k.isEmpty() ? 0 : tier(b, k);
                if (ta != tb) return ta - tb;
                int s = Double.compare(score(u.get(b.name), now), score(u.get(a.name), now));
                if (s != 0) return s;
                return a.name.compareToIgnoreCase(b.name);
            }
        });
        return out;
    }

    /** 0＝名前の頭が合う・1＝名前に含む・2＝説明か引き金に含む・3＝合わない。 */
    static int tier(Item it, String k) {
        String n = it.name.toLowerCase(Locale.ROOT);
        if (n.startsWith(k)) return 0;
        if (n.contains(k)) return 1;
        if (it.head.toLowerCase(Locale.ROOT).contains(k) || it.keys.toLowerCase(Locale.ROOT).contains(k)) return 2;
        return 3;
    }

    /** 選んだ時: 回数を 1 足し、時刻を今に（USE_KEEP を超えたら重みの軽い方から捨てる）。 */
    public static void used(Map<String, long[]> use, String name, long now) {
        if (use == null || name == null || !NAME.matcher(name).matches()) return;
        long[] u = use.get(name);
        use.put(name, new long[]{(u == null ? 0 : u[0]) + 1, now});
        while (use.size() > USE_KEEP) {
            String low = null;
            double ls = Double.MAX_VALUE;
            for (Map.Entry<String, long[]> e : use.entrySet()) {
                double s = score(e.getValue(), now);
                if (s < ls) {
                    ls = s;
                    low = e.getKey();
                }
            }
            use.remove(low);
        }
    }

    /** 覚えた物の字（「名前:回数:時刻;…」）→ 表（崩れた行は飛ばす）。 */
    public static Map<String, long[]> loadUse(String s) {
        Map<String, long[]> out = new LinkedHashMap<>();
        if (s == null) return out;
        for (String e : s.split(";")) {
            int b = e.lastIndexOf(':'), a = b > 0 ? e.lastIndexOf(':', b - 1) : -1;
            if (a <= 0) continue;
            String name = e.substring(0, a);
            try {
                long n = Long.parseLong(e.substring(a + 1, b)), t = Long.parseLong(e.substring(b + 1));
                if (NAME.matcher(name).matches() && n > 0 && n < 1000000 && t >= 0) out.put(name, new long[]{n, t});
            } catch (NumberFormatException x) {
                // 飛ばす
            }
            if (out.size() >= USE_KEEP) break;
        }
        return out;
    }

    /** 表 → 覚える字。 */
    public static String saveUse(Map<String, long[]> use) {
        StringBuilder b = new StringBuilder();
        for (Map.Entry<String, long[]> e : use.entrySet()) {
            if (b.length() > 0) b.append(';');
            b.append(e.getKey()).append(':').append(e.getValue()[0]).append(':').append(e.getValue()[1]);
        }
        return b.toString();
    }
}
